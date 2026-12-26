//! The "Screen time & AI usage" window.
//!
//! It shows three things, all worked out on this PC:
//! - screen time, if the user has turned it on (see screen_time.rs);
//! - Claude Code's tokens, read from its log files (see claude_usage.rs);
//! - the tokens Baymax's own chat has used (see usage.rs).
//!
//! It is a window of its own so that its page needs exactly one ability:
//! asking for these numbers. It cannot use the assistant, the API key, the
//! pet or anything else, and the chat page in turn cannot read these numbers.

use serde::Serialize;
use tauri::{AppHandle, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::chat_window::{place_beside_pet, reveal};
use crate::claude_usage::{ClaudeCodeUsage, ClaudeUsageState};
use crate::screen_time::{self, ScreenTimeState, ScreenTimeSummary};
use crate::usage::{UsageSnapshot, UsageState};

/// Label of the usage window. Its permissions are in capabilities/usage.json.
pub const USAGE_WINDOW: &str = "usage";

const WIDTH: f64 = 340.0;
const HEIGHT: f64 = 560.0;
const MIN_WIDTH: f64 = 280.0;
const MIN_HEIGHT: f64 = 320.0;

/// Shows the usage window, creating it if it is not open.
///
/// Must not be called from the main thread (see chat_window::open).
/// Closing the window really closes it: nothing is read while it is shut,
/// and what was read is forgotten (see `closed`).
pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(USAGE_WINDOW) {
        reveal(&window);
        return;
    }

    let built = WebviewWindowBuilder::new(app, USAGE_WINDOW, WebviewUrl::App("usage.html".into()))
        .title("Screen time & AI usage")
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true)
        .maximizable(false)
        // No minimise button. Windows can still minimise it another way, so
        // `ai_usage` also checks that the window is on screen before reading.
        .minimizable(false)
        .always_on_top(true)
        // No browser shortcuts (F5 reload, Ctrl+P print, and so on).
        .browser_accelerator_keys(false)
        // Hidden until it has been moved next to Baymax.
        .visible(false)
        .build();

    match built {
        Ok(window) => {
            let _ = window.set_size(LogicalSize::new(WIDTH, HEIGHT));
            place_beside_pet(app, &window);
            reveal(&window);
        }
        Err(error) => eprintln!("[usage] could not open the usage window: {error}"),
    }
}

/// Called when the usage window has closed: forget what was read.
pub fn closed(app: &AppHandle) {
    app.state::<ClaudeUsageState>().clear();
}

/// Everything the usage window shows. Numbers and model names only.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AiUsage {
    screen_time: ScreenTimeSummary,
    claude_code: ClaudeCodeUsage,
    /// Baymax's own chat with Gemini.
    baymax: UsageSnapshot,
}

/// True while the usage window can actually be seen. If Windows will not
/// say, it is treated as not seen, so nothing is read.
fn on_screen(window: &WebviewWindow) -> bool {
    window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(true)
}

/// The current numbers, or nothing while the window cannot be seen (hidden
/// or minimised): then no file is opened. Takes no input: the page cannot
/// choose what is read.
#[tauri::command]
pub async fn ai_usage(app: AppHandle, window: WebviewWindow) -> Result<Option<AiUsage>, String> {
    // The permission file already limits this command to the usage window;
    // this is a second check in case that file is ever changed by mistake.
    if window.label() != USAGE_WINDOW {
        return Err("Not available here.".to_string());
    }
    if !on_screen(&window) {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let claude_code = match app.path().home_dir() {
            Ok(home) => app.state::<ClaudeUsageState>().refresh(&home),
            Err(_) => ClaudeCodeUsage::default(),
        };
        let screen_time = app.state::<ScreenTimeState>().summary(screen_time::is_enabled(&app));
        Some(AiUsage { screen_time, claude_code, baymax: app.state::<UsageState>().snapshot() })
    })
    .await
    .map_err(|_| "The usage numbers could not be read.".to_string())
}
