//! The hover bubble: point at Baymax for 3 seconds and a small card above
//! him shows today's screen time and token counts.
//!
//! The desktop shell decides when it appears (see click_through.rs, which
//! already watches whether the cursor is over him). The bubble:
//! - never takes the keyboard focus, so typing elsewhere is not interrupted;
//! - lets every click pass through it to whatever is underneath;
//! - is a window of its own whose page can ask for its numbers and nothing else.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde::Serialize;
use tauri::{AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::claude_usage::ClaudeUsageState;
use crate::screen_time::{self, AppTime, ScreenTimeState};
use crate::usage::UsageState;
use crate::MAIN_WINDOW;

/// Label of the bubble window. Its permissions are in capabilities/glance.json.
pub const GLANCE_WINDOW: &str = "glance";
/// Sent to the bubble's page each time it is shown, so it refreshes at once.
const SHOWN_EVENT: &str = "glance://shown";

const WIDTH: f64 = 270.0;
const HEIGHT: f64 = 124.0;
/// Space kept between the bubble and the edge of the screen.
const EDGE_MARGIN: i32 = 8;

/// Set by the pet's page when Baymax is pressed or his menu opens: the
/// bubble goes away and stays away until the cursor has left him.
static DISMISSED: AtomicBool = AtomicBool::new(false);
/// True while a thread is busy creating or showing the bubble.
static SHOWING: AtomicBool = AtomicBool::new(false);
/// True from a request to show the bubble until a request to hide it. The
/// showing thread checks it, so a hide that arrives while the bubble is
/// still being created or placed is not lost.
static WANTED: AtomicBool = AtomicBool::new(false);

/// Takes (and resets) the "dismissed" request from the pet's page.
pub fn take_dismissed() -> bool {
    DISMISSED.swap(false, Ordering::Relaxed)
}

/// Asked by the pet's page when Baymax is pressed, dragged or right-clicked.
#[tauri::command]
pub fn dismiss_glance(window: WebviewWindow) {
    if window.label() == MAIN_WINDOW {
        DISMISSED.store(true, Ordering::Relaxed);
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        IsWindowVisible, SetWindowPos, ShowWindowAsync, HWND_TOPMOST, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE,
        SWP_NOSIZE, SW_HIDE, SW_SHOWNOACTIVATE,
    };

    // The window library's own "show" would make the bubble the active
    // window, taking the keyboard away from whatever the user is typing in,
    // so it is shown and hidden directly. The calls are asynchronous: they
    // never wait for the window's thread.

    pub fn show_without_focus(hwnd: isize) {
        // SAFETY: handle-only calls; an invalid handle makes them fail harmlessly.
        unsafe {
            ShowWindowAsync(hwnd as _, SW_SHOWNOACTIVATE);
            SetWindowPos(
                hwnd as _,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
            );
        }
    }

    pub fn hide(hwnd: isize) {
        // SAFETY: as above.
        unsafe {
            ShowWindowAsync(hwnd as _, SW_HIDE);
        }
    }

    pub fn is_visible(hwnd: isize) -> bool {
        // SAFETY: a read-only query.
        unsafe { IsWindowVisible(hwnd as _) != 0 }
    }
}

#[cfg(not(windows))]
mod platform {
    pub fn show_without_focus(_hwnd: isize) {}
    pub fn hide(_hwnd: isize) {}
    pub fn is_visible(_hwnd: isize) -> bool {
        false
    }
}

fn handle(window: &WebviewWindow) -> Option<isize> {
    window.hwnd().ok().map(|hwnd| hwnd.0 as isize)
}

/// True while the bubble can be seen.
pub fn is_shown(app: &AppHandle) -> bool {
    app.get_webview_window(GLANCE_WINDOW).and_then(|window| handle(&window)).is_some_and(platform::is_visible)
}

/// Shows the bubble above Baymax, creating it the first time. Runs on a
/// thread of its own: creating a window takes a moment, and must not happen
/// on the main thread (see chat_window::open).
pub fn show(app: &AppHandle) {
    WANTED.store(true, Ordering::SeqCst);
    if SHOWING.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        let (window, new) = match app.get_webview_window(GLANCE_WINDOW) {
            Some(window) => (Some(window), false),
            None => (create(&app), true),
        };
        if let Some(window) = window.filter(|_| WANTED.load(Ordering::SeqCst)) {
            place_above_pet(&app, &window);
            if let Some(hwnd) = handle(&window).filter(|_| WANTED.load(Ordering::SeqCst)) {
                platform::show_without_focus(hwnd);
                // Showing is asynchronous. The page only asks for numbers
                // once told, and is answered only while the bubble can be
                // seen, so wait (briefly) until it can.
                for _ in 0..30 {
                    if platform::is_visible(hwnd) {
                        break;
                    }
                    std::thread::sleep(Duration::from_millis(10));
                }
                // Put away while it was on its way: hide it again.
                if !WANTED.load(Ordering::SeqCst) {
                    platform::hide(hwnd);
                }
            }
            let _ = app.emit_to(GLANCE_WINDOW, SHOWN_EVENT, ());
            SHOWING.store(false, Ordering::SeqCst);
            if new {
                // A brand-new page may not be listening yet: tell it again.
                std::thread::sleep(Duration::from_millis(1_000));
                let _ = app.emit_to(GLANCE_WINDOW, SHOWN_EVENT, ());
            }
            return;
        }
        SHOWING.store(false, Ordering::SeqCst);
    });
}

/// Hides the bubble (it is kept, hidden, for next time).
pub fn hide(app: &AppHandle) {
    WANTED.store(false, Ordering::SeqCst);
    if let Some(hwnd) = app.get_webview_window(GLANCE_WINDOW).and_then(|window| handle(&window)) {
        platform::hide(hwnd);
    }
}

fn create(app: &AppHandle) -> Option<WebviewWindow> {
    let built = WebviewWindowBuilder::new(app, GLANCE_WINDOW, WebviewUrl::App("glance.html".into()))
        .title("Baymax glance")
        .inner_size(WIDTH, HEIGHT)
        .resizable(false)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        // Never the active window: typing elsewhere is never interrupted.
        .focused(false)
        .focusable(false)
        .browser_accelerator_keys(false)
        .visible(false)
        .build();
    match built {
        Ok(window) => {
            let _ = window.set_size(LogicalSize::new(WIDTH, HEIGHT));
            // Clicks go straight through to whatever is underneath.
            let _ = window.set_ignore_cursor_events(true);
            // Give the page a moment to load before it is first seen.
            std::thread::sleep(Duration::from_millis(250));
            Some(window)
        }
        Err(error) => {
            eprintln!("[glance] could not create the bubble: {error}");
            None
        }
    }
}

/// Where the bubble goes: centred over Baymax, just above his head, or
/// below him if there is no room above. Always inside the screen.
fn place_above_pet(app: &AppHandle, bubble: &WebviewWindow) {
    let Some(pet) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let (Ok(pet_position), Ok(pet_size), Ok(size)) = (pet.outer_position(), pet.outer_size(), bubble.outer_size()) else {
        return;
    };
    let Ok(Some(monitor)) = pet.current_monitor() else {
        return;
    };
    let area = monitor.work_area();
    let (pet_height, width, height) = (pet_size.height as i32, size.width as i32, size.height as i32);

    // Baymax's head is near the top of his window; his feet near the bottom.
    let head = pet_position.y + pet_height * 12 / 100;
    let feet = pet_position.y + pet_height * 92 / 100;
    let top = area.position.y + EDGE_MARGIN;
    let bottom = area.position.y + area.size.height as i32 - EDGE_MARGIN;
    let y = if head - height >= top { head - height } else { (feet).min(bottom - height) };

    let left = area.position.x + EDGE_MARGIN;
    let right = (area.position.x + area.size.width as i32 - EDGE_MARGIN - width).max(left);
    let x = (pet_position.x + (pet_size.width as i32 - width) / 2).clamp(left, right);
    let _ = bubble.set_position(PhysicalPosition::new(x, y.max(top)));
}

/// Everything the bubble shows. Numbers and app names only.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Glance {
    screen_time_on: bool,
    screen_seconds_today: u64,
    top_app: Option<AppTime>,
    /// `None` if Claude Code's logs are not on this PC.
    claude_tokens_today: Option<u64>,
    /// False while Claude Code's logs are still being read.
    claude_complete: bool,
    baymax_tokens_today: u64,
}

/// The bubble's numbers, or nothing while it is hidden (then nothing is read).
#[tauri::command]
pub async fn glance_data(app: AppHandle, window: WebviewWindow) -> Result<Option<Glance>, String> {
    if window.label() != GLANCE_WINDOW {
        return Err("Not available here.".to_string());
    }
    if !handle(&window).is_some_and(platform::is_visible) {
        return Ok(None);
    }
    tauri::async_runtime::spawn_blocking(move || {
        let enabled = screen_time::is_enabled(&app);
        let screen = app.state::<ScreenTimeState>().summary(enabled);
        let claude = match app.path().home_dir() {
            Ok(home) => app.state::<ClaudeUsageState>().refresh(&home),
            Err(_) => Default::default(),
        };
        Some(Glance {
            screen_time_on: enabled,
            screen_seconds_today: screen.today_seconds,
            top_app: screen.today_apps.into_iter().find(|app| app.name != "Other apps"),
            claude_tokens_today: claude.found.then_some(claude.today.total),
            claude_complete: claude.complete,
            baymax_tokens_today: app.state::<UsageState>().snapshot().today.total_tokens,
        })
    })
    .await
    .map_err(|_| "The numbers could not be read.".to_string())
}
