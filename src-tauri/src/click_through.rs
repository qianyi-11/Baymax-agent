//! Lets mouse clicks pass through the empty parts of the pet window.
//!
//! The window is much larger than the character so armour pieces have room to
//! fly in. Without this module that whole transparent square would swallow
//! clicks meant for the apps underneath.
//!
//! How it works: the frontend reports which rectangles of the window hold
//! something clickable (the character, later also menus). A background thread
//! checks the cursor position a few times a second and switches the window
//! between "ignore the mouse" and "receive the mouse" as the cursor leaves or
//! enters those rectangles.
//!
//! Privacy note: the cursor position is compared against those rectangles and
//! then discarded. It is never stored, logged or sent anywhere, and nothing
//! here reads the keyboard or mouse buttons.

use std::sync::Mutex;
use std::time::Duration;

use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

use crate::MAIN_WINDOW;

/// How often the cursor is checked. Fast enough to feel instant on hover.
const POLL_INTERVAL: Duration = Duration::from_millis(40);

/// How often to look again while the pet is hidden (nothing to do until it is shown).
const HIDDEN_POLL_INTERVAL: Duration = Duration::from_millis(400);

/// The pet needs a handful of rectangles at most; anything beyond this is refused.
const MAX_REGIONS: usize = 16;

/// Larger than any real window; keeps nonsense values out of the arithmetic.
const MAX_COORDINATE: f64 = 100_000.0;

/// A clickable rectangle, in physical pixels relative to the window's top-left corner.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
pub struct HitRegion {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

impl HitRegion {
    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    /// True for a rectangle that could really be part of a window.
    fn is_valid(&self) -> bool {
        let in_range = |value: f64| value.is_finite() && value.abs() <= MAX_COORDINATE;
        in_range(self.x)
            && in_range(self.y)
            && in_range(self.width)
            && in_range(self.height)
            && self.width > 0.0
            && self.height > 0.0
    }
}

/// Keeps only rectangles that make sense, and never more than `MAX_REGIONS`.
fn sanitise(regions: Vec<HitRegion>) -> Vec<HitRegion> {
    regions
        .into_iter()
        .filter(HitRegion::is_valid)
        .take(MAX_REGIONS)
        .collect()
}

/// Shared between the `set_hit_regions` command and the polling thread.
#[derive(Default)]
pub struct ClickThrough {
    regions: Mutex<Vec<HitRegion>>,
}

/// Called by the frontend whenever the clickable areas change.
///
/// While the list is empty (nothing reported yet, or nothing valid), the whole
/// window lets the mouse through: an invisible square must never block the
/// apps underneath. The pet stays reachable from the system tray.
#[tauri::command]
pub fn set_hit_regions(state: State<'_, ClickThrough>, regions: Vec<HitRegion>) {
    if let Ok(mut current) = state.regions.lock() {
        *current = sanitise(regions);
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, IsWindowVisible};

    /// Cursor position relative to the window's client area, in physical pixels.
    pub fn cursor_in_window(hwnd: isize) -> Option<(f64, f64)> {
        let mut cursor = POINT { x: 0, y: 0 };
        let mut origin = POINT { x: 0, y: 0 };
        // SAFETY: both calls only write to the POINT structs we own. An invalid
        // window handle makes ClientToScreen return 0, which we treat as "unknown".
        unsafe {
            if GetCursorPos(&mut cursor) == 0 {
                return None;
            }
            if ClientToScreen(hwnd as _, &mut origin) == 0 {
                return None;
            }
        }
        Some(((cursor.x - origin.x) as f64, (cursor.y - origin.y) as f64))
    }

    pub fn is_visible(hwnd: isize) -> bool {
        // SAFETY: a read-only query; an invalid handle simply returns 0.
        unsafe { IsWindowVisible(hwnd as _) != 0 }
    }
}

/// Starts the background thread. Call once, after the main window exists.
#[cfg(windows)]
pub fn start(app: &AppHandle) {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return;
    };
    // The raw handle is only used for read-only position queries.
    let Ok(hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = hwnd.0 as isize;
    let app = app.clone();

    std::thread::spawn(move || {
        let mut passing_through = false;
        loop {
            if !platform::is_visible(hwnd) {
                std::thread::sleep(HIDDEN_POLL_INTERVAL);
                continue;
            }
            std::thread::sleep(POLL_INTERVAL);

            let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
                continue;
            };

            let should_pass_through = {
                let state = app.state::<ClickThrough>();
                let Ok(regions) = state.regions.lock() else {
                    continue;
                };
                if regions.is_empty() {
                    true
                } else {
                    match platform::cursor_in_window(hwnd) {
                        Some((x, y)) => !regions.iter().any(|region| region.contains(x, y)),
                        // If the cursor cannot be read, stay clickable rather than unreachable.
                        None => false,
                    }
                }
            };

            if should_pass_through != passing_through
                && window.set_ignore_cursor_events(should_pass_through).is_ok()
            {
                passing_through = should_pass_through;
            }
        }
    });
}

#[cfg(not(windows))]
pub fn start(_app: &AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn region(x: f64, y: f64, width: f64, height: f64) -> HitRegion {
        HitRegion { x, y, width, height }
    }

    #[test]
    fn contains_is_inclusive_of_top_left_only() {
        let r = region(10.0, 20.0, 30.0, 40.0);
        assert!(r.contains(10.0, 20.0));
        assert!(r.contains(39.9, 59.9));
        assert!(!r.contains(40.0, 30.0));
        assert!(!r.contains(20.0, 60.0));
        assert!(!r.contains(9.9, 30.0));
    }

    #[test]
    fn sanitise_drops_nonsense() {
        let cleaned = sanitise(vec![
            region(0.0, 0.0, 10.0, 10.0),
            region(f64::NAN, 0.0, 10.0, 10.0),
            region(0.0, f64::INFINITY, 10.0, 10.0),
            region(0.0, 0.0, -5.0, 10.0),
            region(0.0, 0.0, 10.0, 0.0),
            region(1e12, 0.0, 10.0, 10.0),
            region(0.0, 0.0, 1e12, 10.0),
        ]);
        assert_eq!(cleaned, vec![region(0.0, 0.0, 10.0, 10.0)]);
    }

    #[test]
    fn sanitise_caps_the_count() {
        let many = vec![region(0.0, 0.0, 1.0, 1.0); 5_000];
        assert_eq!(sanitise(many).len(), MAX_REGIONS);
    }
}
