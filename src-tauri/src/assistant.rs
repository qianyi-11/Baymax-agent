//! The AI assistant: chatting with Baymax through Google's Gemini.
//!
//! Safety rules this file keeps:
//! - **Off until the user adds their own API key.** With no key, nothing here
//!   can reach the network.
//! - **The page never talks to Google.** It hands a message to this code,
//!   which makes the request and hands back plain text.
//! - **The AI can only ask for the actions listed in `actions`.** Each is a
//!   fixed function with checked arguments. There is no way for it to run a
//!   command, read a file or open anything else, whatever it is told.
//! - **Conversations are kept in memory only** and are gone when the app
//!   exits. Only token counts are saved (usage.rs).
//!
//! These commands are granted to the chat window only (capabilities/chat.json).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use crate::gemini::{self, GeminiError};
use crate::settings::{self, SettingsState};
use crate::usage::{UsageSnapshot, UsageState};
use crate::{events, secrets, MAIN_WINDOW};

/// Longest message the user can send, in characters.
const MAX_MESSAGE_CHARS: usize = 4000;

/// Past exchanges remembered within one chat (one exchange = a message and
/// its reply). Older ones are forgotten, which also keeps token use down.
const MAX_EXCHANGES: usize = 20;

/// How many times in a row the AI may act before it must answer.
const MAX_ACTION_ROUNDS: usize = 3;

/// How many actions are carried out from a single reply.
const MAX_ACTIONS_PER_ROUND: usize = 4;

const SYSTEM_INSTRUCTION: &str = "You are Baymax, a gentle and caring personal companion. You live on the user's Windows desktop as a small 3D desktop pet, and the user is talking to you in a small chat window beside you.\n\
\n\
How to talk: warm, calm and simple. Keep replies short, one to three sentences, unless the user asks for more. Reply in plain text only: no Markdown, no asterisks, no headings, no bullet symbols.\n\
\n\
What you can do: you can move your own body with the functions provided. You can wave, go to sleep or wake up, put your red armour on or take it off, and change your size. Use them when the user asks. You may also wave when greeted. Do not claim to have done something unless you called the function for it.\n\
\n\
What you cannot do: you cannot see the screen, open programs or websites, read or change files, or look anything up on the internet. If asked, say so plainly and kindly.\n\
\n\
You are not a doctor. For health questions give general, careful information and suggest seeing a medical professional.";

/// The conversation so far, as plain user and model turns.
#[derive(Default)]
pub struct AssistantState {
    history: Mutex<Vec<Value>>,
    /// The message being answered right now, if any. While it is set, a
    /// second message is refused. "Stop" empties it, which both lets the
    /// user send again at once and tells the running answer it is no longer
    /// wanted.
    in_flight: Mutex<Option<u64>>,
    /// Gives each message its own number.
    next_message: AtomicU64,
    /// Goes up each time the chat is cleared (new chat, key removed, chat
    /// window reloaded). An answer that was started before the latest clear
    /// is abandoned and never added to the history.
    generation: AtomicU64,
}

impl AssistantState {
    /// Forgets the conversation and abandons any answer still on its way.
    fn forget(&self) {
        self.generation.fetch_add(1, Ordering::SeqCst);
        self.stop();
        if let Ok(mut history) = self.history.lock() {
            history.clear();
        }
    }

    /// Abandons the answer on its way, if there is one. The conversation so
    /// far is kept. The request already sent to Google cannot be recalled;
    /// its reply is simply dropped when it arrives.
    fn stop(&self) {
        if let Ok(mut in_flight) = self.in_flight.lock() {
            *in_flight = None;
        }
    }

    /// Marks a new message as being answered. None if one already is.
    fn begin(&self) -> Option<u64> {
        let mut in_flight = self.in_flight.lock().ok()?;
        if in_flight.is_some() {
            return None;
        }
        let id = self.next_message.fetch_add(1, Ordering::SeqCst) + 1;
        *in_flight = Some(id);
        Some(id)
    }

    fn is_current(&self, id: u64) -> bool {
        self.in_flight.lock().map(|in_flight| *in_flight == Some(id)).unwrap_or(false)
    }
}

/// Marks the message as finished when a request ends, however it ends.
/// Leaves a newer message alone (one started after this one was stopped).
struct InFlight<'a> {
    state: &'a AssistantState,
    id: u64,
}

impl Drop for InFlight<'_> {
    fn drop(&mut self) {
        if let Ok(mut in_flight) = self.state.in_flight.lock() {
            if *in_flight == Some(self.id) {
                *in_flight = None;
            }
        }
    }
}

/// Why something could not be done, in words for the user.
#[derive(Clone, Debug, Serialize)]
pub struct Failure {
    /// A short word the chat window can act on, e.g. "bad_key".
    kind: &'static str,
    message: String,
}

impl Failure {
    fn new(kind: &'static str, message: &str) -> Self {
        Failure { kind, message: message.to_string() }
    }
}

impl From<GeminiError> for Failure {
    fn from(error: GeminiError) -> Self {
        Failure { kind: error.kind(), message: error.message() }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// Whether an API key is saved. The key itself is never sent to the page.
    has_key: bool,
    model: String,
    default_model: &'static str,
    suggested_models: [&'static str; 3],
    usage: UsageSnapshot,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Answer {
    text: String,
    /// What Baymax did while answering, e.g. "Waved".
    actions: Vec<String>,
    usage: UsageSnapshot,
}

fn current_model(app: &AppHandle) -> String {
    app.state::<SettingsState>()
        .0
        .lock()
        .map(|settings| settings.model.clone())
        .unwrap_or_else(|_| gemini::DEFAULT_MODEL.to_string())
}

/// Removes surrounding space and checks the length.
fn clean_message(message: &str) -> Result<&str, Failure> {
    let message = message.trim();
    if message.is_empty() {
        return Err(Failure::new("empty", "Type a message first."));
    }
    if message.chars().count() > MAX_MESSAGE_CHARS {
        return Err(Failure::new("too_long", "That message is too long. Please shorten it."));
    }
    Ok(message)
}

/// Forgets the oldest exchanges once there are more than `MAX_EXCHANGES`.
fn trim_history(history: &mut Vec<Value>) {
    let limit = MAX_EXCHANGES * 2;
    if history.len() > limit {
        history.drain(..history.len() - limit);
    }
}

/// Sends one message and works through any actions the AI asks for.
/// Blocks while waiting for Google, so it runs on a background thread.
fn answer(app: &AppHandle, message: &str) -> Result<Answer, Failure> {
    let message = clean_message(message)?;
    let Some(key) = secrets::load() else {
        return Err(Failure::new("no_key", "Add your Gemini API key in Settings first."));
    };
    let model = current_model(app);

    let state = app.state::<AssistantState>();
    let Some(id) = state.begin() else {
        return Err(Failure::new("busy", "Baymax is still answering your last message."));
    };
    let _in_flight = InFlight { state: &state, id };

    let usage = app.state::<UsageState>();
    let generation = state.generation.load(Ordering::SeqCst);
    // True once the chat was cleared, the key removed or Stop pressed.
    let cleared = || state.generation.load(Ordering::SeqCst) != generation || !state.is_current(id);
    let remembered = state.history.lock().map(|history| history.clone()).unwrap_or_default();

    // The working copy holds this exchange in full, exactly as the service
    // sent it. It is thrown away afterwards; only the plain text is kept.
    let mut turns = remembered.clone();
    turns.push(gemini::user_text(message));

    let declarations = actions::declarations();
    let mut text = String::new();
    let mut done: Vec<String> = Vec::new();

    for round in 0..=MAX_ACTION_ROUNDS {
        // Stopped, cleared or the key removed meanwhile: send nothing more.
        if cleared() {
            return Err(Failure::new("cancelled", "Stopped before Baymax finished answering."));
        }
        let request = gemini::build_request(SYSTEM_INSTRUCTION, &turns, &declarations);
        let reply = gemini::generate(&model, &key, &request)?;
        // Counted even if the reply turns out to be unusable: it was still spent.
        usage.record(app, &reply.usage);

        // Checked again now the reply is here, before anything acts on it.
        if cleared() {
            return Err(Failure::new("cancelled", "Stopped before Baymax finished answering."));
        }
        if let Some(reason) = reply.blocked {
            return Err(GeminiError::Blocked(reason).into());
        }
        if !reply.text.is_empty() {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(&reply.text);
        }
        if reply.calls.is_empty() || round == MAX_ACTION_ROUNDS {
            break;
        }

        let Some(content) = reply.content else {
            break;
        };
        turns.push(content);

        let mut results = Vec::new();
        for (index, call) in reply.calls.iter().enumerate() {
            let outcome = if index < MAX_ACTIONS_PER_ROUND {
                actions::run(app, call)
            } else {
                actions::Outcome::refused("too many actions at once")
            };
            if let Some(label) = outcome.label {
                done.push(label);
            }
            results.push((call, outcome.response));
        }
        turns.push(gemini::function_results(&results));
    }

    if text.is_empty() {
        if done.is_empty() {
            return Err(Failure::new("service", "Baymax had nothing to say. Try asking in another way."));
        }
        text = "Done.".to_string();
    }

    if let Ok(mut history) = state.history.lock() {
        // If the chat was cleared while this was in flight, respect that.
        // Checked with the lock held, so a clear cannot slip in between.
        if cleared() {
            return Err(Failure::new("cancelled", "Stopped before Baymax finished answering."));
        }
        history.push(gemini::user_text(message));
        history.push(gemini::model_text(&text));
        trim_history(&mut history);
    }

    // Lets Baymax react on the desktop. Does not bring his window forward.
    let _ = app.emit_to(MAIN_WINDOW, events::REPLIED, ());

    Ok(Answer { text, actions: done, usage: usage.snapshot() })
}

/// The fixed list of things the AI may ask Baymax to do.
mod actions {
    use serde::Serialize;
    use serde_json::{json, Value};
    use tauri::{AppHandle, Emitter};

    use crate::gemini::FunctionCall;
    use crate::settings::PetSize;
    use crate::{events, menu, show_pet_quietly, MAIN_WINDOW};

    pub struct Outcome {
        /// Sent back to the AI so it knows what happened.
        pub response: Value,
        /// Shown to the user under the reply. None if nothing was done.
        pub label: Option<String>,
    }

    impl Outcome {
        fn did(label: &str) -> Self {
            Outcome { response: json!({ "ok": true }), label: Some(label.to_string()) }
        }

        pub fn refused(reason: &str) -> Self {
            Outcome { response: json!({ "error": reason }), label: None }
        }
    }

    /// Described to Gemini in its function-calling format.
    pub fn declarations() -> Value {
        json!([
            {
                "name": "wave",
                "description": "Baymax raises his arm and waves hello or goodbye."
            },
            {
                "name": "set_sleeping",
                "description": "Sends Baymax to sleep, or wakes him up.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "asleep": { "type": "BOOLEAN", "description": "true to go to sleep, false to wake up" }
                    },
                    "required": ["asleep"]
                }
            },
            {
                "name": "set_armour",
                "description": "Puts Baymax's red flying armour on, or takes it off. The change takes about five seconds.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "on": { "type": "BOOLEAN", "description": "true to put the armour on, false to take it off" }
                    },
                    "required": ["on"]
                }
            },
            {
                "name": "set_size",
                "description": "Changes how big Baymax appears on the desktop.",
                "parameters": {
                    "type": "OBJECT",
                    "properties": {
                        "size": { "type": "STRING", "format": "enum", "enum": ["small", "medium", "large"] }
                    },
                    "required": ["size"]
                }
            }
        ])
    }

    /// Makes sure Baymax is visible, then tells his window what to do.
    fn tell_pet<T: Serialize + Clone>(app: &AppHandle, event: &str, payload: T) {
        show_pet_quietly(app);
        let _ = app.emit_to(MAIN_WINDOW, event, payload);
    }

    /// Carries out one action. Anything not on the list, or with arguments
    /// that are not exactly what is expected, is refused.
    pub fn run(app: &AppHandle, call: &FunctionCall) -> Outcome {
        match call.name.as_str() {
            "wave" => {
                tell_pet(app, events::WAVE, ());
                Outcome::did("Waved")
            }
            "set_sleeping" => match call.args.get("asleep").and_then(Value::as_bool) {
                Some(asleep) => {
                    tell_pet(app, events::SET_SLEEPING, asleep);
                    Outcome::did(if asleep { "Went to sleep" } else { "Woke up" })
                }
                None => Outcome::refused("asleep must be true or false"),
            },
            "set_armour" => match call.args.get("on").and_then(Value::as_bool) {
                Some(on) => {
                    tell_pet(app, events::SET_ARMOUR, on);
                    Outcome::did(if on { "Armour on" } else { "Armour off" })
                }
                None => Outcome::refused("on must be true or false"),
            },
            "set_size" => match call.args.get("size").and_then(Value::as_str).and_then(PetSize::from_word) {
                Some(size) => {
                    menu::choose_size(app, size, false);
                    Outcome::did(&format!("Size: {}", size.label()))
                }
                None => Outcome::refused("size must be small, medium or large"),
            },
            _ => Outcome::refused("unknown action"),
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn every_declared_action_has_a_name_and_description() {
            let declared = declarations();
            let list = declared.as_array().unwrap();
            assert_eq!(list.len(), 4);
            for action in list {
                let name = action["name"].as_str().unwrap();
                assert!(name.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'), "{name}");
                assert!(!action["description"].as_str().unwrap().is_empty());
            }
        }
    }
}

// --- Commands the chat window can call --------------------------------------

#[tauri::command]
pub fn assistant_status(app: AppHandle, usage: State<'_, UsageState>) -> Status {
    Status {
        has_key: secrets::exists(),
        model: current_model(&app),
        default_model: gemini::DEFAULT_MODEL,
        suggested_models: gemini::SUGGESTED_MODELS,
        usage: usage.snapshot(),
    }
}

/// Saves the user's API key. This is what switches the assistant on.
#[tauri::command]
pub fn assistant_set_key(key: String) -> Result<(), Failure> {
    let key = key.trim();
    if !secrets::is_plausible_key(key) {
        return Err(Failure::new(
            "bad_key",
            "That does not look like an API key. Copy the whole key, with no spaces.",
        ));
    }
    if !secrets::store(key) {
        return Err(Failure::new("storage", "Windows could not save the key."));
    }
    Ok(())
}

/// Removes the API key and forgets the conversation. Switches the assistant off.
#[tauri::command]
pub fn assistant_clear_key(state: State<'_, AssistantState>) -> Result<(), Failure> {
    state.forget();
    if secrets::delete() {
        Ok(())
    } else {
        Err(Failure::new("storage", "Windows could not remove the key."))
    }
}

#[tauri::command]
pub fn assistant_set_model(app: AppHandle, model: String) -> Result<String, Failure> {
    let model = model.trim().to_string();
    if !gemini::is_valid_model(&model) {
        return Err(Failure::new(
            "model_not_found",
            "Model names look like gemini-3.8-flash: small letters, numbers, dots and dashes.",
        ));
    }
    let state = app.state::<SettingsState>();
    let Ok(mut current) = state.0.lock() else {
        return Err(Failure::new("storage", "The setting could not be changed."));
    };
    current.model = model.clone();
    // Saved while the lock is held; see menu::choose_size.
    settings::save(&app, &current);
    Ok(model)
}

#[tauri::command]
pub async fn assistant_send(app: AppHandle, message: String) -> Result<Answer, Failure> {
    tauri::async_runtime::spawn_blocking(move || answer(&app, &message))
        .await
        .unwrap_or_else(|_| Err(Failure::new("service", "Something went wrong inside Baymax. Try again.")))
}

/// Stops waiting for the answer on its way. The conversation so far is kept;
/// the stopped message and its answer are not added to it.
#[tauri::command]
pub fn assistant_cancel(state: State<'_, AssistantState>) {
    state.stop();
}

/// Starts a fresh conversation. Also called each time the chat page loads,
/// so what is remembered here can never be more than what is on screen.
#[tauri::command]
pub fn assistant_new_chat(state: State<'_, AssistantState>) {
    state.forget();
}

/// Sets the token meter back to zero.
#[tauri::command]
pub fn assistant_reset_usage(app: AppHandle, usage: State<'_, UsageState>) -> UsageSnapshot {
    usage.reset(&app);
    usage.snapshot()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn messages_are_trimmed_and_limited() {
        assert_eq!(clean_message("  hello \n").unwrap(), "hello");
        assert_eq!(clean_message("   ").unwrap_err().kind, "empty");
        assert_eq!(clean_message(&"a".repeat(MAX_MESSAGE_CHARS)).unwrap().len(), MAX_MESSAGE_CHARS);
        assert_eq!(clean_message(&"a".repeat(MAX_MESSAGE_CHARS + 1)).unwrap_err().kind, "too_long");
        // Counted in characters, not bytes.
        assert!(clean_message(&"好".repeat(MAX_MESSAGE_CHARS)).is_ok());
    }

    #[test]
    fn old_exchanges_are_forgotten_in_pairs() {
        let mut history = Vec::new();
        for n in 0..(MAX_EXCHANGES + 5) {
            history.push(gemini::user_text(&format!("question {n}")));
            history.push(gemini::model_text(&format!("answer {n}")));
        }
        trim_history(&mut history);
        assert_eq!(history.len(), MAX_EXCHANGES * 2);
        assert_eq!(history[0]["role"], "user");
        assert_eq!(history[0]["parts"][0]["text"], "question 5");
        assert_eq!(history.last().unwrap()["role"], "model");
    }

    #[test]
    fn forgetting_clears_the_history_and_abandons_answers_in_flight() {
        let state = AssistantState::default();
        state.history.lock().unwrap().push(gemini::user_text("hello"));
        let before = state.generation.load(Ordering::SeqCst);
        state.forget();
        assert!(state.history.lock().unwrap().is_empty());
        assert_ne!(state.generation.load(Ordering::SeqCst), before);
    }

    #[test]
    fn one_message_at_a_time_unless_the_first_is_stopped() {
        let state = AssistantState::default();
        let first = state.begin().unwrap();
        assert!(state.begin().is_none(), "a second message is refused while the first is answered");
        assert!(state.is_current(first));

        state.stop();
        assert!(!state.is_current(first), "the stopped answer must know it is unwanted");
        let second = state.begin().unwrap();
        assert_ne!(first, second);

        // The stopped answer finishing late must not free the newer one's slot.
        drop(InFlight { state: &state, id: first });
        assert!(state.is_current(second));
        drop(InFlight { state: &state, id: second });
        assert!(state.begin().is_some());
    }

    #[test]
    fn the_instructions_do_not_promise_abilities_baymax_lacks() {
        assert!(SYSTEM_INSTRUCTION.contains("cannot see the screen"));
        assert!(SYSTEM_INSTRUCTION.contains("plain text only"));
    }
}
