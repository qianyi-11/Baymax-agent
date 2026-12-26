//! The small chat window where the user talks to Baymax.
//!
//! It is a second window, separate from the pet, so that the pet's own page
//! never needs any of the assistant's abilities. It is only created the first
//! time the user opens it; people who never use the assistant never pay for it.

use tauri::{AppHandle, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use crate::MAIN_WINDOW;

/// Label of the chat window. Its permissions are in capabilities/chat.json.
pub const CHAT_WINDOW: &str = "chat";

const WIDTH: f64 = 360.0;
const HEIGHT: f64 = 520.0;
const MIN_WIDTH: f64 = 300.0;
const MIN_HEIGHT: f64 = 380.0;

/// Gap kept between the chat window and the edge of the screen, in pixels.
const EDGE_MARGIN: i32 = 12;

/// Shows the chat window, creating it the first time.
///
/// Must not be called from the main thread: creating a window from inside an
/// event handler deadlocks on Windows (a WebView2 limitation).
pub fn open(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CHAT_WINDOW) {
        if !window.is_visible().unwrap_or(false) {
            place_beside_pet(app, &window);
        }
        reveal(&window);
        return;
    }

    let built = WebviewWindowBuilder::new(app, CHAT_WINDOW, WebviewUrl::App("chat.html".into()))
        .title("Chat with Baymax")
        .inner_size(WIDTH, HEIGHT)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true)
        .maximizable(false)
        .always_on_top(true)
        // No browser shortcuts (F5 reload, Ctrl+P print, and so on).
        .browser_accelerator_keys(false)
        // Hidden until it has been moved next to Baymax.
        .visible(false)
        .build();

    match built {
        Ok(window) => {
            // Keep the requested size regardless of display scaling quirks.
            let _ = window.set_size(LogicalSize::new(WIDTH, HEIGHT));
            place_beside_pet(app, &window);
            reveal(&window);
        }
        Err(error) => eprintln!("[chat] could not open the chat window: {error}"),
    }
}

/// Closing the chat window only hides it, so the conversation on screen is
/// still there when it is opened again.
pub fn hide(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(CHAT_WINDOW) {
        let _ = window.hide();
    }
}

pub(crate) fn reveal(window: &WebviewWindow) {
    let _ = window.show();
    let _ = window.unminimize();
    let _ = window.set_focus();
}

/// Works out where a window `size` wide/tall should start along one axis:
/// beside the pet if it fits on that side, otherwise on the other side, and
/// always inside the screen.
fn beside(pet_start: i32, pet_size: i32, size: i32, area_start: i32, area_size: i32) -> i32 {
    // Baymax and his raised arm stay inside the middle 70% of his window;
    // the rest is empty, so the chat window may cover it.
    let body_right = pet_start + pet_size * 85 / 100;
    let body_left = pet_start + pet_size * 15 / 100;
    let area_end = area_start + area_size;

    let preferred = if body_right + size + EDGE_MARGIN <= area_end { body_right } else { body_left - size };
    let highest = (area_end - size - EDGE_MARGIN).max(area_start + EDGE_MARGIN);
    preferred.clamp(area_start + EDGE_MARGIN, highest)
}

/// Works out where to start a span of `size` so it is centred on the pet but
/// stays on the screen.
fn centred(pet_start: i32, pet_size: i32, size: i32, area_start: i32, area_size: i32) -> i32 {
    let preferred = pet_start + (pet_size - size) / 2;
    let highest = (area_start + area_size - size - EDGE_MARGIN).max(area_start + EDGE_MARGIN);
    preferred.clamp(area_start + EDGE_MARGIN, highest)
}

pub(crate) fn place_beside_pet(app: &AppHandle, chat: &WebviewWindow) {
    let Some(pet) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    let (Ok(pet_position), Ok(pet_size), Ok(chat_size)) = (pet.outer_position(), pet.outer_size(), chat.outer_size())
    else {
        return;
    };
    let Ok(Some(monitor)) = pet.current_monitor() else {
        return;
    };
    let area = monitor.work_area();

    let x = beside(
        pet_position.x,
        pet_size.width as i32,
        chat_size.width as i32,
        area.position.x,
        area.size.width as i32,
    );
    let y = centred(
        pet_position.y,
        pet_size.height as i32,
        chat_size.height as i32,
        area.position.y,
        area.size.height as i32,
    );
    let _ = chat.set_position(PhysicalPosition::new(x, y));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_to_the_right_when_there_is_room() {
        // Pet 450 wide at x=700 on a 1920-wide screen; chat 540 wide.
        assert_eq!(beside(700, 450, 540, 0, 1920), 700 + 382);
    }

    #[test]
    fn opens_to_the_left_near_the_right_edge() {
        let x = beside(1400, 450, 540, 0, 1920);
        assert_eq!(x, 1400 + 67 - 540);
        assert!(x + 540 <= 1920);
    }

    #[test]
    fn never_leaves_the_screen() {
        for pet_x in [-400, 0, 500, 1500, 2500] {
            let x = beside(pet_x, 450, 540, 0, 1920);
            assert!(x >= EDGE_MARGIN && x + 540 <= 1920 - EDGE_MARGIN, "pet at {pet_x} gave {x}");
            let y = centred(pet_x, 450, 780, 0, 1128);
            assert!(y >= EDGE_MARGIN && y + 780 <= 1128 - EDGE_MARGIN, "pet at {pet_x} gave {y}");
        }
    }

    #[test]
    fn a_window_bigger_than_the_screen_starts_at_the_margin() {
        assert_eq!(beside(100, 450, 3000, 0, 1920), EDGE_MARGIN);
        assert_eq!(centred(100, 450, 3000, 0, 1128), EDGE_MARGIN);
    }

    #[test]
    fn works_on_a_second_monitor_to_the_left() {
        let x = beside(-1500, 450, 540, -1920, 1920);
        assert!(x >= -1920 + EDGE_MARGIN && x + 540 <= -EDGE_MARGIN);
    }
}
