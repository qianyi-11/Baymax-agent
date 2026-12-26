//! The pet's saved preferences.
//!
//! Stored as one small JSON file in the app's own settings folder
//! (`%APPDATA%\com.baymax.desktoppet\settings.json`). It holds preferences
//! only, never anything about the user. The Gemini API key is NOT stored
//! here; see secrets.rs.
//!
//! The file is treated as untrusted when read back: it may be missing,
//! damaged or edited by hand. Anything that does not parse cleanly is ignored
//! and the defaults are used, so a bad file can never stop the pet starting.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::{gemini, storage};

const FILE_NAME: &str = "settings.json";

/// A real settings file is well under 200 bytes; anything bigger is not ours.
const MAX_FILE_BYTES: u64 = 4096;

/// How big the pet is drawn. The window is a square of `window_side` logical
/// pixels and Baymax is 2/5 of that tall (see src/three/camera.ts).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PetSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl PetSize {
    pub const ALL: [PetSize; 3] = [PetSize::Small, PetSize::Medium, PetSize::Large];

    /// Side of the square pet window, in logical pixels.
    pub fn window_side(self) -> f64 {
        match self {
            PetSize::Small => 230.0,
            PetSize::Medium => 300.0,
            PetSize::Large => 400.0,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            PetSize::Small => "Small",
            PetSize::Medium => "Medium",
            PetSize::Large => "Large",
        }
    }

    /// The word used in the settings file and by the assistant.
    pub fn word(self) -> &'static str {
        match self {
            PetSize::Small => "small",
            PetSize::Medium => "medium",
            PetSize::Large => "large",
        }
    }

    pub fn from_word(word: &str) -> Option<PetSize> {
        PetSize::ALL.into_iter().find(|size| size.word() == word)
    }

    /// Menu item id for this size.
    pub fn menu_id(self) -> &'static str {
        match self {
            PetSize::Small => "size-small",
            PetSize::Medium => "size-medium",
            PetSize::Large => "size-large",
        }
    }

    pub fn from_menu_id(id: &str) -> Option<PetSize> {
        PetSize::ALL.into_iter().find(|size| size.menu_id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub size: PetSize,
    /// Which Gemini model the assistant uses. Always a valid model name.
    pub model: String,
    /// Whether screen time is being recorded. Off until the user turns it on.
    #[serde(rename = "screenTime")]
    pub screen_time: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { size: PetSize::default(), model: gemini::DEFAULT_MODEL.to_string(), screen_time: false }
    }
}

/// The current settings, shared across the app.
#[derive(Default)]
pub struct SettingsState(pub Mutex<Settings>);

/// Turns file contents into settings. Anything unreadable gives the defaults.
fn parse(text: &str) -> Settings {
    let mut settings: Settings = serde_json::from_str(text).unwrap_or_default();
    // The model name ends up inside a web address, so only a known-safe
    // shape is ever accepted from the file.
    if !gemini::is_valid_model(&settings.model) {
        settings.model = gemini::DEFAULT_MODEL.to_string();
    }
    settings
}

/// Reads the saved settings, falling back to defaults on any problem.
pub fn load(app: &AppHandle) -> Settings {
    storage::read(app, FILE_NAME, MAX_FILE_BYTES).map(|text| parse(&text)).unwrap_or_default()
}

/// Saves the settings. Failure is not fatal: the pet simply forgets next time.
pub fn save(app: &AppHandle, settings: &Settings) {
    if let Ok(text) = serde_json::to_string(settings) {
        storage::write(app, FILE_NAME, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_valid_file() {
        assert_eq!(parse(r#"{"size":"small"}"#).size, PetSize::Small);
        assert_eq!(parse(r#"{"size":"large"}"#).size, PetSize::Large);
        assert_eq!(parse(r#"{"model":"gemini-3.5-flash-lite"}"#).model, "gemini-3.5-flash-lite");
    }

    #[test]
    fn round_trips() {
        for size in PetSize::ALL {
            for screen_time in [false, true] {
                let settings = Settings { size, model: "gemini-3.1-flash-lite".into(), screen_time };
                let text = serde_json::to_string(&settings).unwrap();
                assert_eq!(parse(&text), settings);
            }
            let settings = Settings { size, model: "gemini-3.1-flash-lite".into(), screen_time: false };
            let text = serde_json::to_string(&settings).unwrap();
            assert_eq!(parse(&text), settings);
        }
    }

    #[test]
    fn bad_files_give_defaults() {
        for text in [
            "",
            "not json",
            "[]",
            "null",
            r#"{"size":"enormous"}"#,
            r#"{"size":12}"#,
            r#"{"size":{"evil":true}}"#,
            r#"{"size":"small""#,
            r#"{"model":12}"#,
        ] {
            assert_eq!(parse(text), Settings::default(), "input: {text}");
        }
    }

    #[test]
    fn unsafe_model_names_are_replaced() {
        for model in ["", "../../other", "a/b", "model?key=x", "model:other", "UPPER", "a b", "x#y"] {
            let text = serde_json::json!({ "size": "small", "model": model }).to_string();
            let settings = parse(&text);
            assert_eq!(settings.model, gemini::DEFAULT_MODEL, "model: {model}");
            // The rest of the file is still honoured.
            assert_eq!(settings.size, PetSize::Small);
        }
    }

    #[test]
    fn screen_time_is_off_unless_the_file_says_true() {
        assert!(!parse(r#"{"size":"small"}"#).screen_time);
        assert!(parse(r#"{"screenTime":true}"#).screen_time);
        // Anything but a real true/false makes the whole file unreadable: defaults (off).
        assert!(!parse(r#"{"screenTime":"yes"}"#).screen_time);
        assert!(!parse(r#"{"screenTime":1}"#).screen_time);
    }

    #[test]
    fn unknown_fields_are_ignored() {
        assert_eq!(parse(r#"{"size":"small","other":123}"#).size, PetSize::Small);
        assert_eq!(parse(r#"{"other":123}"#), Settings::default());
    }

    #[test]
    fn ids_and_words_map_back() {
        for size in PetSize::ALL {
            assert_eq!(PetSize::from_menu_id(size.menu_id()), Some(size));
            assert_eq!(PetSize::from_word(size.word()), Some(size));
        }
        assert_eq!(PetSize::from_menu_id("size-huge"), None);
        assert_eq!(PetSize::from_menu_id(""), None);
        assert_eq!(PetSize::from_word("Small"), None);
    }
}
