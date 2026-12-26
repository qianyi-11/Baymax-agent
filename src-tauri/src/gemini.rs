//! Talking to Google's Gemini service.
//!
//! This is the only code in the app that uses the network, and it can reach
//! exactly one place: `https://generativelanguage.googleapis.com`. The address
//! is a constant; neither the page, the settings file nor anything the AI
//! says can change it. Redirects are not followed, so the API key can never
//! be forwarded to another site. Proxy settings in environment variables are
//! ignored, so nothing outside the app can route the connection elsewhere.
//!
//! The wire format follows Google's `generateContent` REST reference
//! (checked 21 Dec 2026): camelCase field names, `x-goog-api-key` header.

use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

use crate::usage::Counts;

/// Used until the user picks another model. Stable and on the free tier.
pub const DEFAULT_MODEL: &str = "gemini-3.8-flash";

/// Offered in the chat window's settings. Any valid name can be typed instead.
pub const SUGGESTED_MODELS: [&str; 3] = ["gemini-3.8-flash", "gemini-3.5-flash-lite", "gemini-3.1-flash-lite"];

const API_BASE: &str = "https://generativelanguage.googleapis.com";

/// A normal reply is a few kilobytes. Anything this large is not one.
const MAX_RESPONSE_BYTES: u64 = 2 * 1024 * 1024;

/// How long one request may take in total before the app gives up.
const ANSWER_TIMEOUT_SECONDS: u64 = 90;

/// Upper limit on one reply, including any "thinking" the model does.
const MAX_OUTPUT_TOKENS: u32 = 4096;

/// True for names shaped like "gemini-3.8-flash". The name becomes part of
/// the web address, so nothing that could change the address is allowed: no
/// slashes, colons, question marks, spaces or dots in a row.
pub fn is_valid_model(name: &str) -> bool {
    let bytes = name.as_bytes();
    !bytes.is_empty()
        && bytes.len() <= 64
        && bytes[0].is_ascii_lowercase()
        && bytes.iter().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-' || *b == b'.')
        && !name.contains("..")
}

/// Where requests go. Always Google, except that a development build can be
/// pointed at a test server on this same PC. That switch does not exist in
/// the released program.
fn api_base() -> String {
    #[cfg(debug_assertions)]
    if let Ok(base) = std::env::var("BAYMAX_DEV_API_BASE") {
        if is_local_test_server(&base) {
            return base;
        }
    }
    API_BASE.to_string()
}

/// True only for `http://127.0.0.1:<port>`.
#[cfg_attr(not(debug_assertions), allow(dead_code))]
fn is_local_test_server(base: &str) -> bool {
    base.strip_prefix("http://127.0.0.1:")
        .is_some_and(|port| !port.is_empty() && port.len() <= 5 && port.bytes().all(|b| b.is_ascii_digit()))
}

fn endpoint(base: &str, model: &str) -> String {
    format!("{base}/v1beta/models/{model}:generateContent")
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        // Windows' own TLS and Windows' own list of trusted certificates.
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            // The released program refuses to send anything unencrypted.
            .https_only(!cfg!(debug_assertions))
            .max_redirects(0)
            // Connect straight to Google; do not pick up HTTPS_PROXY and
            // friends from the environment.
            .proxy(None)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(ANSWER_TIMEOUT_SECONDS)))
            .user_agent("BaymaxDesktopPet")
            .build();
        config.into()
    })
}

// --- Building requests ------------------------------------------------------

/// One message typed by the user.
pub fn user_text(text: &str) -> Value {
    json!({ "role": "user", "parts": [{ "text": text }] })
}

/// One reply from the model, as plain text.
pub fn model_text(text: &str) -> Value {
    json!({ "role": "model", "parts": [{ "text": text }] })
}

/// The results of the actions the model asked for, to send back to it.
pub fn function_results(results: &[(&FunctionCall, Value)]) -> Value {
    let parts: Vec<Value> = results
        .iter()
        .map(|(call, response)| {
            let mut result = json!({ "name": call.name, "response": response });
            if let Some(id) = &call.id {
                result["id"] = json!(id);
            }
            json!({ "functionResponse": result })
        })
        .collect();
    json!({ "role": "user", "parts": parts })
}

pub fn build_request(system: &str, contents: &[Value], function_declarations: &Value) -> Value {
    json!({
        "systemInstruction": { "parts": [{ "text": system }] },
        "contents": contents,
        "tools": [{ "functionDeclarations": function_declarations }],
        "generationConfig": {
            "maxOutputTokens": MAX_OUTPUT_TOKENS,
            // Gemini 3 models "think" before answering, and by default take
            // their time over it. A companion's small talk does not need
            // that; "LOW" is the quickest setting every current model accepts
            // (Google's thinking guide, checked 21 Dec 2026).
            "thinkingConfig": { "thinkingLevel": THINKING_LEVEL },
        },
    })
}

const THINKING_LEVEL: &str = "LOW";

/// Models that turned out not to accept a thinking level (older ones do
/// not). Remembered until the app exits so only the first message to such a
/// model costs an extra round trip.
fn models_without_thinking_level() -> &'static Mutex<Vec<String>> {
    static MODELS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();
    MODELS.get_or_init(|| Mutex::new(Vec::new()))
}

fn skips_thinking_level(model: &str) -> bool {
    models_without_thinking_level().lock().map(|models| models.iter().any(|m| m == model)).unwrap_or(false)
}

fn remember_no_thinking_level(model: &str) {
    if let Ok(mut models) = models_without_thinking_level().lock() {
        if !models.iter().any(|m| m == model) {
            // The list can only hold names the user typed; keep it small anyway.
            if models.len() >= 16 {
                models.remove(0);
            }
            models.push(model.to_string());
        }
    }
}

/// The same request with the thinking level left to the model's default.
fn without_thinking_level(request: &Value) -> Value {
    let mut request = request.clone();
    if let Some(config) = request.get_mut("generationConfig").and_then(Value::as_object_mut) {
        config.remove("thinkingConfig");
    }
    request
}

// --- Reading replies --------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct FunctionCall {
    pub name: String,
    pub args: Value,
    pub id: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// The model's turn exactly as received. It must be sent back unchanged
    /// when answering a function call (it can carry signatures the service
    /// checks).
    pub content: Option<Value>,
    pub text: String,
    pub calls: Vec<FunctionCall>,
    pub usage: Counts,
    /// Set when the service refused to answer.
    pub blocked: Option<String>,
    pub finish_reason: String,
}

#[derive(Clone, Debug, PartialEq)]
pub enum GeminiError {
    BadKey,
    RateLimited,
    ModelNotFound,
    Blocked(String),
    Offline,
    /// Google could not be reached in time.
    ConnectTimedOut,
    /// Google was reached but did not answer in time.
    TimedOut,
    /// The request was refused because of its thinking setting.
    ThinkingRefused(String),
    Service(u16, String),
    Unreadable,
}

impl GeminiError {
    /// A short word the chat window can act on.
    pub fn kind(&self) -> &'static str {
        match self {
            GeminiError::BadKey => "bad_key",
            GeminiError::RateLimited => "rate_limited",
            GeminiError::ModelNotFound => "model_not_found",
            GeminiError::Blocked(_) => "blocked",
            GeminiError::Offline | GeminiError::ConnectTimedOut => "offline",
            GeminiError::TimedOut => "slow",
            GeminiError::ThinkingRefused(_) | GeminiError::Service(..) | GeminiError::Unreadable => "service",
        }
    }

    /// Removes the API key from any text that came back from the service, in
    /// case an error message ever quotes it.
    fn without_key(self, key: &str) -> Self {
        match self {
            GeminiError::Service(code, detail) if !key.is_empty() => {
                GeminiError::Service(code, detail.replace(key, "[key removed]"))
            }
            GeminiError::Blocked(reason) if !key.is_empty() => GeminiError::Blocked(reason.replace(key, "[key removed]")),
            GeminiError::ThinkingRefused(detail) if !key.is_empty() => {
                GeminiError::ThinkingRefused(detail.replace(key, "[key removed]"))
            }
            other => other,
        }
    }

    /// What to tell the user. Never contains the API key (see `without_key`).
    pub fn message(&self) -> String {
        match self {
            GeminiError::BadKey => {
                "Google did not accept the API key. Open Settings and enter it again.".into()
            }
            GeminiError::RateLimited => {
                "The Gemini usage limit has been reached for now. Try again in a minute. Daily limits reset at midnight Pacific time."
                    .into()
            }
            GeminiError::ModelNotFound => {
                "Google does not offer that model to this key. Choose another model in Settings.".into()
            }
            GeminiError::Blocked(reason) => {
                format!("Google's safety filter did not allow a reply ({}).", reason.to_lowercase())
            }
            GeminiError::Offline => "Could not reach Google. Check the internet connection.".into(),
            GeminiError::ConnectTimedOut => {
                "Could not connect to Google in time. Check the internet connection and try again.".into()
            }
            GeminiError::TimedOut => format!(
                "Google did not answer within {ANSWER_TIMEOUT_SECONDS} seconds. Try again. If it keeps happening, pick a \"lite\" model in Settings; they answer faster."
            ),
            GeminiError::ThinkingRefused(detail) if detail.is_empty() => "Google returned an error (400).".into(),
            GeminiError::ThinkingRefused(detail) => format!("Google returned an error (400): {detail}"),
            GeminiError::Service(code, detail) if detail.is_empty() => {
                format!("Google returned an error ({code}).")
            }
            GeminiError::Service(code, detail) => format!("Google returned an error ({code}): {detail}"),
            GeminiError::Unreadable => "Google's reply could not be understood.".into(),
        }
    }
}

/// Keeps a message from the service short and on one line before it is shown.
fn tidy(message: &str) -> String {
    let line = message.lines().next().unwrap_or("").trim();
    let mut short: String = line.chars().take(240).collect();
    if line.chars().count() > 240 {
        short.push('…');
    }
    short
}

fn count(usage: &Value, field: &str) -> u64 {
    usage.get(field).and_then(Value::as_u64).unwrap_or(0)
}

fn read_usage(body: &Value) -> Counts {
    let Some(usage) = body.get("usageMetadata") else {
        return Counts { requests: 1, ..Counts::default() };
    };
    // The numbers come from the network, so they are added without trusting
    // them to be small.
    let input = count(usage, "promptTokenCount").saturating_add(count(usage, "toolUsePromptTokenCount"));
    let output = count(usage, "candidatesTokenCount").saturating_add(count(usage, "thoughtsTokenCount"));
    let total = match count(usage, "totalTokenCount") {
        0 => input.saturating_add(output),
        total => total,
    };
    Counts { requests: 1, input_tokens: input, output_tokens: output, total_tokens: total }
}

fn read_error(status: u16, body: &Value) -> GeminiError {
    let error = body.get("error");
    let message = error.and_then(|e| e.get("message")).and_then(Value::as_str).unwrap_or("");
    let state = error.and_then(|e| e.get("status")).and_then(Value::as_str).unwrap_or("");
    let about_key = message.to_ascii_lowercase().contains("api key") || body.to_string().contains("API_KEY_INVALID");

    match (status, state) {
        (429, _) | (_, "RESOURCE_EXHAUSTED") => GeminiError::RateLimited,
        (401 | 403, _) | (_, "UNAUTHENTICATED" | "PERMISSION_DENIED") => GeminiError::BadKey,
        _ if about_key => GeminiError::BadKey,
        (404, _) | (_, "NOT_FOUND") => GeminiError::ModelNotFound,
        (400, _) if message.to_ascii_lowercase().contains("thinking") => GeminiError::ThinkingRefused(tidy(message)),
        _ => GeminiError::Service(status, tidy(message)),
    }
}

/// Finish reasons that mean "the service chose not to say this".
const REFUSALS: [&str; 6] = ["SAFETY", "RECITATION", "BLOCKLIST", "PROHIBITED_CONTENT", "SPII", "LANGUAGE"];

/// Turns the service's answer into a `Reply`, or says what went wrong.
pub fn parse_reply(status: u16, body: &str) -> Result<Reply, GeminiError> {
    let Ok(body) = serde_json::from_str::<Value>(body) else {
        return Err(if status == 200 { GeminiError::Unreadable } else { GeminiError::Service(status, String::new()) });
    };
    if status != 200 {
        return Err(read_error(status, &body));
    }

    let usage = read_usage(&body);
    let candidate = body.get("candidates").and_then(|c| c.get(0));
    let finish_reason =
        candidate.and_then(|c| c.get("finishReason")).and_then(Value::as_str).unwrap_or("").to_string();

    let mut blocked = body
        .get("promptFeedback")
        .and_then(|f| f.get("blockReason"))
        .and_then(Value::as_str)
        .filter(|reason| *reason != "BLOCK_REASON_UNSPECIFIED")
        .map(tidy);
    if blocked.is_none() && REFUSALS.contains(&finish_reason.as_str()) {
        blocked = Some(finish_reason.clone());
    }

    let content = candidate.and_then(|c| c.get("content")).filter(|c| c.is_object()).cloned();
    let mut text = String::new();
    let mut calls = Vec::new();
    let parts = content.as_ref().and_then(|c| c.get("parts")).and_then(Value::as_array);
    for part in parts.into_iter().flatten() {
        // "Thought" parts are the model's private working, not part of the reply.
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            continue;
        }
        if let Some(piece) = part.get("text").and_then(Value::as_str) {
            text.push_str(piece);
        }
        if let Some(call) = part.get("functionCall") {
            if let Some(name) = call.get("name").and_then(Value::as_str) {
                calls.push(FunctionCall {
                    name: name.to_string(),
                    args: call.get("args").cloned().unwrap_or_else(|| json!({})),
                    id: call.get("id").and_then(Value::as_str).map(str::to_string),
                });
            }
        }
    }

    Ok(Reply { content, text: text.trim().to_string(), calls, usage, blocked, finish_reason })
}

fn transport_error(error: ureq::Error) -> GeminiError {
    match error {
        ureq::Error::Timeout(ureq::Timeout::Connect | ureq::Timeout::Resolve) => GeminiError::ConnectTimedOut,
        ureq::Error::Timeout(_) => GeminiError::TimedOut,
        ureq::Error::BodyExceedsLimit(_) => GeminiError::Unreadable,
        _ => GeminiError::Offline,
    }
}

fn generate_at(base: &str, model: &str, key: &str, request: &Value) -> Result<Reply, GeminiError> {
    if !is_valid_model(model) {
        return Err(GeminiError::ModelNotFound);
    }
    let payload = serde_json::to_vec(request).map_err(|_| GeminiError::Unreadable)?;

    // The key travels in a header, never in the address, so it cannot end up
    // in a log of web addresses.
    let mut response = agent()
        .post(endpoint(base, model))
        .header("x-goog-api-key", key)
        .content_type("application/json")
        .send(&payload[..])
        .map_err(transport_error)?;

    let status = response.status().as_u16();
    let body = response
        .body_mut()
        .with_config()
        .limit(MAX_RESPONSE_BYTES)
        .read_to_string()
        .map_err(transport_error)?;
    parse_reply(status, &body).map_err(|error| error.without_key(key))
}

/// Sends one request to Gemini and waits for the answer. Blocks the calling
/// thread, so it must not be called on the main thread.
pub fn generate(model: &str, key: &str, request: &Value) -> Result<Reply, GeminiError> {
    generate_with_fallback(&api_base(), model, key, request)
}

/// Sends the request; if the model refuses the thinking setting, sends it
/// once more without one and remembers that for next time.
fn generate_with_fallback(base: &str, model: &str, key: &str, request: &Value) -> Result<Reply, GeminiError> {
    if skips_thinking_level(model) {
        return generate_at(base, model, key, &without_thinking_level(request));
    }
    match generate_at(base, model, key, request) {
        Err(GeminiError::ThinkingRefused(_)) => {
            remember_no_thinking_level(model);
            generate_at(base, model, key, &without_thinking_level(request))
        }
        other => other,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    #[test]
    fn model_names() {
        for name in ["gemini-3.8-flash", "gemini-3.5-flash-lite", "gemini-2.5-flash-lite", "g"] {
            assert!(is_valid_model(name), "{name}");
        }
        for name in ["", "Gemini", "a/b", "../x", "a..b", "a:b", "a?b=c", "a b", "a#b", "-a", "3x", &"a".repeat(65)] {
            assert!(!is_valid_model(name), "{name}");
        }
    }

    #[test]
    fn the_address_is_built_only_from_the_model_name() {
        assert_eq!(
            endpoint(API_BASE, "gemini-3.8-flash"),
            "https://generativelanguage.googleapis.com/v1beta/models/gemini-3.8-flash:generateContent"
        );
    }

    #[test]
    fn only_this_pc_counts_as_a_test_server() {
        assert!(is_local_test_server("http://127.0.0.1:8787"));
        for base in [
            "http://127.0.0.1:",
            "http://127.0.0.1:8787/x",
            "http://127.0.0.1:8787@evil.example",
            "http://127.0.0.1.evil.example:80",
            "https://evil.example",
            "http://localhost:8787",
            "http://127.0.0.1:999999",
        ] {
            assert!(!is_local_test_server(base), "{base}");
        }
    }

    #[test]
    fn request_shape() {
        let request = build_request("be kind", &[user_text("hi")], &json!([{ "name": "wave" }]));
        assert_eq!(request["systemInstruction"]["parts"][0]["text"], "be kind");
        assert_eq!(request["contents"][0]["role"], "user");
        assert_eq!(request["contents"][0]["parts"][0]["text"], "hi");
        assert_eq!(request["tools"][0]["functionDeclarations"][0]["name"], "wave");
        assert_eq!(request["generationConfig"]["maxOutputTokens"], MAX_OUTPUT_TOKENS);
        assert_eq!(request["generationConfig"]["thinkingConfig"]["thinkingLevel"], "LOW");

        let plain = without_thinking_level(&request);
        assert!(plain["generationConfig"].get("thinkingConfig").is_none());
        assert_eq!(plain["generationConfig"]["maxOutputTokens"], MAX_OUTPUT_TOKENS);
        assert_eq!(plain["contents"], request["contents"]);
    }

    #[test]
    fn a_refused_thinking_setting_is_recognised() {
        let body = r#"{ "error": { "code": 400, "message": "Thinking level is not supported for this model.", "status": "INVALID_ARGUMENT" } }"#;
        assert!(matches!(parse_reply(400, body), Err(GeminiError::ThinkingRefused(_))));
        // Any other 400 is still an ordinary error.
        let other = r#"{ "error": { "code": 400, "message": "Invalid JSON payload.", "status": "INVALID_ARGUMENT" } }"#;
        assert!(matches!(parse_reply(400, other), Err(GeminiError::Service(400, _))));
    }

    #[test]
    fn slow_answers_and_failed_connections_read_differently() {
        assert_eq!(GeminiError::TimedOut.kind(), "slow");
        assert!(GeminiError::TimedOut.message().contains("did not answer within 90 seconds"));
        assert_eq!(GeminiError::ConnectTimedOut.kind(), "offline");
        assert!(GeminiError::ConnectTimedOut.message().contains("Could not connect"));
    }

    #[test]
    fn function_results_shape() {
        let call = FunctionCall { name: "wave".into(), args: json!({}), id: Some("c1".into()) };
        let other = FunctionCall { name: "set_size".into(), args: json!({}), id: None };
        let turn = function_results(&[(&call, json!({ "ok": true })), (&other, json!({ "error": "no" }))]);
        assert_eq!(turn["role"], "user");
        assert_eq!(turn["parts"][0]["functionResponse"]["name"], "wave");
        assert_eq!(turn["parts"][0]["functionResponse"]["id"], "c1");
        assert_eq!(turn["parts"][0]["functionResponse"]["response"]["ok"], true);
        assert!(turn["parts"][1]["functionResponse"].get("id").is_none());
    }

    const TEXT_REPLY: &str = r#"{
      "candidates": [{ "content": { "role": "model", "parts": [
        { "text": "private working", "thought": true },
        { "text": "Hello. I am Baymax." } ] }, "finishReason": "STOP" }],
      "usageMetadata": { "promptTokenCount": 120, "candidatesTokenCount": 9, "thoughtsTokenCount": 30, "totalTokenCount": 159 },
      "modelVersion": "gemini-3.8-flash" }"#;

    #[test]
    fn reads_a_text_reply_and_its_cost() {
        let reply = parse_reply(200, TEXT_REPLY).unwrap();
        assert_eq!(reply.text, "Hello. I am Baymax.");
        assert!(reply.calls.is_empty());
        assert_eq!(reply.blocked, None);
        assert_eq!(reply.usage, Counts { requests: 1, input_tokens: 120, output_tokens: 39, total_tokens: 159 });
    }

    #[test]
    fn reads_function_calls_and_keeps_the_turn_unchanged() {
        let body = r#"{ "candidates": [{ "content": { "role": "model", "parts": [
            { "functionCall": { "name": "set_size", "args": { "size": "large" }, "id": "call-1" }, "thoughtSignature": "c2ln" },
            { "functionCall": { "name": "wave" } } ] }, "finishReason": "STOP" }],
          "usageMetadata": { "promptTokenCount": 50, "candidatesTokenCount": 12 } }"#;
        let reply = parse_reply(200, body).unwrap();
        assert_eq!(reply.text, "");
        assert_eq!(reply.calls.len(), 2);
        assert_eq!(reply.calls[0].name, "set_size");
        assert_eq!(reply.calls[0].args["size"], "large");
        assert_eq!(reply.calls[0].id.as_deref(), Some("call-1"));
        assert_eq!(reply.calls[1].args, json!({}));
        // The signature must survive, because the turn is echoed back as is.
        assert_eq!(reply.content.unwrap()["parts"][0]["thoughtSignature"], "c2ln");
        // No total given: it is worked out.
        assert_eq!(reply.usage.total_tokens, 62);
    }

    #[test]
    fn reports_blocked_prompts_and_refused_replies() {
        let prompt = r#"{ "promptFeedback": { "blockReason": "SAFETY" }, "usageMetadata": { "promptTokenCount": 7, "totalTokenCount": 7 } }"#;
        let reply = parse_reply(200, prompt).unwrap();
        assert_eq!(reply.blocked.as_deref(), Some("SAFETY"));
        assert_eq!(reply.usage.total_tokens, 7);

        let refused = r#"{ "candidates": [{ "finishReason": "PROHIBITED_CONTENT" }] }"#;
        assert_eq!(parse_reply(200, refused).unwrap().blocked.as_deref(), Some("PROHIBITED_CONTENT"));
    }

    #[test]
    fn a_reply_with_no_usage_still_counts_as_one_request() {
        let reply = parse_reply(200, r#"{ "candidates": [{ "content": { "parts": [{ "text": "hi" }] } }] }"#).unwrap();
        assert_eq!(reply.usage, Counts { requests: 1, ..Counts::default() });
    }

    #[test]
    fn maps_service_errors() {
        let error = |status: u16, body: &str| parse_reply(status, body).unwrap_err();
        assert_eq!(
            error(400, r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#),
            GeminiError::BadKey
        );
        assert_eq!(error(403, r#"{"error":{"code":403,"message":"denied","status":"PERMISSION_DENIED"}}"#), GeminiError::BadKey);
        assert_eq!(error(429, r#"{"error":{"code":429,"message":"quota","status":"RESOURCE_EXHAUSTED"}}"#), GeminiError::RateLimited);
        assert_eq!(error(404, r#"{"error":{"code":404,"message":"models/x is not found","status":"NOT_FOUND"}}"#), GeminiError::ModelNotFound);
        assert_eq!(
            error(500, r#"{"error":{"code":500,"message":"internal\nsecond line","status":"INTERNAL"}}"#),
            GeminiError::Service(500, "internal".into())
        );
        assert_eq!(error(502, "<html>bad gateway</html>"), GeminiError::Service(502, String::new()));
        assert_eq!(error(200, "not json"), GeminiError::Unreadable);
    }

    #[test]
    fn absurd_token_counts_do_not_overflow() {
        let body = format!(
            r#"{{ "candidates": [{{ "content": {{ "role": "model", "parts": [{{ "text": "hi" }}] }}, "finishReason": "STOP" }}],
                 "usageMetadata": {{ "promptTokenCount": {max}, "toolUsePromptTokenCount": {max}, "candidatesTokenCount": {max}, "thoughtsTokenCount": {max} }} }}"#,
            max = u64::MAX
        );
        let reply = parse_reply(200, &body).unwrap();
        assert_eq!(reply.usage.input_tokens, u64::MAX);
        assert_eq!(reply.usage.output_tokens, u64::MAX);
        assert_eq!(reply.usage.total_tokens, u64::MAX);
    }

    #[test]
    fn a_key_quoted_by_the_service_is_removed() {
        let key = "made-up-key-0000000000000000";
        let error = GeminiError::Service(500, format!("bad thing with {key} inside")).without_key(key);
        assert!(!error.message().contains(key));
        assert!(error.message().contains("[key removed]"));
    }

    #[test]
    fn a_block_reason_is_kept_short_and_on_one_line() {
        let body = format!(r#"{{ "promptFeedback": {{ "blockReason": "SAFETY\nsecond line {}" }} }}"#, "x".repeat(5000));
        let reply = parse_reply(200, &body).unwrap();
        assert_eq!(reply.blocked.as_deref(), Some("SAFETY"));
    }

    #[test]
    fn long_service_messages_are_cut() {
        let body = json!({ "error": { "code": 500, "message": "x".repeat(1000) } }).to_string();
        let GeminiError::Service(_, detail) = parse_reply(500, &body).unwrap_err() else {
            panic!("expected a service error");
        };
        assert_eq!(detail.chars().count(), 241);
    }

    /// Answers exactly one request with `status` and `body`, and returns what
    /// the client sent.
    fn one_shot_server(status: u16, body: &'static str) -> (String, std::thread::JoinHandle<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let mut received = Vec::new();
            let mut buffer = [0u8; 4096];
            loop {
                let read = stream.read(&mut buffer).unwrap();
                received.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&received);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text
                        .lines()
                        .find_map(|line| line.to_ascii_lowercase().strip_prefix("content-length:").map(|v| v.trim().parse::<usize>().unwrap()))
                        .unwrap_or(0);
                    if received.len() >= end + 4 + length || read == 0 {
                        break;
                    }
                }
                if read == 0 {
                    break;
                }
            }
            let response = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(response.as_bytes()).unwrap();
            String::from_utf8_lossy(&received).into_owned()
        });
        (base, handle)
    }

    #[test]
    fn sends_the_key_in_a_header_and_never_in_the_address() {
        let (base, server) = one_shot_server(200, TEXT_REPLY);
        let request = build_request("be kind", &[user_text("hello")], &json!([]));
        let reply = generate_at(&base, "gemini-3.8-flash", "test-key-not-real-000000", &request).unwrap();
        assert_eq!(reply.text, "Hello. I am Baymax.");

        let sent = server.join().unwrap();
        let first_line = sent.lines().next().unwrap();
        assert_eq!(first_line, "POST /v1beta/models/gemini-3.8-flash:generateContent HTTP/1.1");
        assert!(!first_line.contains("test-key"));
        assert!(sent.to_ascii_lowercase().contains("x-goog-api-key: test-key-not-real-000000"));
        assert!(sent.to_ascii_lowercase().contains("content-type: application/json"));
        assert!(sent.contains(r#""text":"hello""#));
    }

    #[test]
    fn a_rate_limit_from_the_server_is_reported_as_one() {
        let (base, server) = one_shot_server(429, r#"{"error":{"code":429,"message":"quota","status":"RESOURCE_EXHAUSTED"}}"#);
        let error = generate_at(&base, "gemini-3.8-flash", "test-key-not-real-000000", &json!({})).unwrap_err();
        assert_eq!(error, GeminiError::RateLimited);
        server.join().unwrap();
    }

    #[test]
    fn a_dead_server_is_reported_as_offline() {
        // Nothing is listening on this port once the listener is dropped.
        let port = TcpListener::bind("127.0.0.1:0").unwrap().local_addr().unwrap().port();
        let error = generate_at(&format!("http://127.0.0.1:{port}"), "gemini-3.8-flash", "test-key-not-real-000000", &json!({}))
            .unwrap_err();
        assert_eq!(error, GeminiError::Offline);
    }

    #[test]
    fn an_unsafe_model_name_never_reaches_the_network() {
        let error = generate_at("http://127.0.0.1:1", "../other", "test-key-not-real-000000", &json!({})).unwrap_err();
        assert_eq!(error, GeminiError::ModelNotFound);
    }

    /// Talks to the real Gemini service with a key that cannot be valid, to
    /// prove that encrypted connections work and that Google's "bad key"
    /// answer is recognised. Needs the internet, so it only runs on request:
    /// `cargo test -- --ignored`
    #[test]
    #[ignore]
    fn the_real_service_refuses_a_made_up_key() {
        let request = build_request("test", &[user_text("hello")], &json!([]));
        let error = generate_at(API_BASE, DEFAULT_MODEL, "this-is-not-a-real-key-0000000000000", &request).unwrap_err();
        assert_eq!(error, GeminiError::BadKey);
    }
}
