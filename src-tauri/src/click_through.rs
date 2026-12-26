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
//! The same thread notices when the cursor has rested on Baymax for a few
//! seconds, and shows the hover bubble (see glance_window.rs).
//!
//! Privacy note: the cursor position is compared against those rectangles and
//! then discarded. It is never stored, logged or sent anywhere, and nothing
//! here reads the keyboard or mouse buttons.

use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::Deserialize;
use tauri::{AppHandle, Manager, State};

use crate::{glance_window, MAIN_WINDOW};

/// How long the cursor must rest on Baymax before the bubble appears.
const HOVER_DELAY: Duration = Duration::from_secs(3);
/// The cursor may leave him this briefly (slipping between two of his
/// rectangles) without the bubble going away.
const LEAVE_GRACE: Duration = Duration::from_millis(300);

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

/// What the hover bubble should do after one look at the cursor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HoverAction {
    Nothing,
    Show,
    Hide,
}

/// Decides when the hover bubble appears and goes. Kept apart from Windows
/// so it can be tested on its own.
#[derive(Default)]
struct Hover {
    /// Since when the cursor has been resting on Baymax.
    since: Option<Instant>,
    /// When the cursor left him (he may come back within the grace time).
    left_at: Option<Instant>,
    /// Where his window was at the last look. If it moves (dragged, or put
    /// back on screen) the bubble would be left behind, so it goes and the
    /// three seconds start again. Dragging itself starts with a press, which
    /// already puts the bubble away until the cursor leaves.
    position: Option<(i32, i32)>,
    /// True while the bubble is meant to be showing.
    shown: bool,
    /// True after a click or the menu, until the cursor leaves him.
    dismissed: bool,
}

impl Hover {
    fn update(&mut self, over: bool, position: (i32, i32), dismissed: bool, now: Instant) -> HoverAction {
        let moved = self.position.is_some_and(|last| last != position);
        self.position = Some(position);
        if dismissed {
            // Clicked, dragged or his menu opened: no bubble until the
            // cursor has left him and come back.
            self.dismissed = true;
            self.since = None;
        }
        if moved {
            self.since = None;
            if self.shown {
                return self.hide();
            }
        }

        if over {
            self.left_at = None;
            if self.dismissed {
                return self.hide();
            }
            let since = *self.since.get_or_insert(now);
            if !self.shown && now.duration_since(since) >= HOVER_DELAY {
                self.shown = true;
                return HoverAction::Show;
            }
            return HoverAction::Nothing;
        }

        let left_at = *self.left_at.get_or_insert(now);
        if now.duration_since(left_at) >= LEAVE_GRACE {
            self.since = None;
            self.dismissed = false;
            return self.hide();
        }
        if self.dismissed {
            return self.hide();
        }
        HoverAction::Nothing
    }

    /// The pet was hidden: everything starts again.
    fn reset(&mut self) -> HoverAction {
        let was_shown = self.shown;
        *self = Hover::default();
        if was_shown {
            HoverAction::Hide
        } else {
            HoverAction::Nothing
        }
    }

    fn hide(&mut self) -> HoverAction {
        if self.shown {
            self.shown = false;
            HoverAction::Hide
        } else {
            HoverAction::Nothing
        }
    }
}

fn act(app: &AppHandle, action: HoverAction) {
    match action {
        HoverAction::Show => glance_window::show(app),
        HoverAction::Hide => glance_window::hide(app),
        HoverAction::Nothing => {}
    }
}

#[cfg(windows)]
mod platform {
    use windows_sys::Win32::Foundation::{POINT, RECT};
    use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetWindowRect, IsWindowVisible};

    /// Where the window's top-left corner is, in physical pixels.
    pub fn window_origin(hwnd: isize) -> (i32, i32) {
        let mut rect = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: only writes to the RECT we own; an invalid handle leaves it zero.
        unsafe {
            GetWindowRect(hwnd as _, &mut rect);
        }
        (rect.left, rect.top)
    }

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
        let mut hover = Hover::default();
        loop {
            if !platform::is_visible(hwnd) {
                act(&app, hover.reset());
                if glance_window::is_shown(&app) {
                    glance_window::hide(&app);
                }
                std::thread::sleep(HIDDEN_POLL_INTERVAL);
                continue;
            }
            std::thread::sleep(POLL_INTERVAL);

            let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
                continue;
            };

            // `over`: the cursor is known to be on Baymax (an unreadable
            // cursor keeps him clickable but does not count as resting on him).
            let (should_pass_through, over) = {
                let state = app.state::<ClickThrough>();
                let Ok(regions) = state.regions.lock() else {
                    continue;
                };
                if regions.is_empty() {
                    (true, false)
                } else {
                    match platform::cursor_in_window(hwnd) {
                        Some((x, y)) => {
                            let over = regions.iter().any(|region| region.contains(x, y));
                            (!over, over)
                        }
                        // If the cursor cannot be read, stay clickable rather than unreachable.
                        None => (false, false),
                    }
                }
            };

            let action = hover.update(
                over,
                platform::window_origin(hwnd),
                glance_window::take_dismissed(),
                Instant::now(),
            );
            act(&app, action);
            // Backstop: the bubble must never stay up when it is not meant to be.
            if !hover.shown && glance_window::is_shown(&app) {
                glance_window::hide(&app);
            }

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

    const HERE: (i32, i32) = (100, 100);

    /// Feeds `steps` of (milliseconds since start, over, dismissed) and
    /// returns every action that was not "nothing", with its time.
    fn run(steps: &[(u64, bool, bool)]) -> Vec<(u64, HoverAction)> {
        run_moving(&steps.iter().map(|(at, over, dismissed)| (*at, *over, *dismissed, HERE)).collect::<Vec<_>>())
    }

    fn run_moving(steps: &[(u64, bool, bool, (i32, i32))]) -> Vec<(u64, HoverAction)> {
        let start = Instant::now();
        let mut hover = Hover::default();
        steps
            .iter()
            .map(|(at, over, dismissed, position)| {
                (*at, hover.update(*over, *position, *dismissed, start + Duration::from_millis(*at)))
            })
            .filter(|(_, action)| *action != HoverAction::Nothing)
            .collect()
    }

    /// The cursor on him from `from` to `to`, looked at every 40 ms.
    fn resting(from: u64, to: u64) -> Vec<(u64, bool, bool)> {
        (from..=to).step_by(40).map(|at| (at, true, false)).collect()
    }

    #[test]
    fn the_bubble_appears_after_three_seconds_and_goes_when_the_cursor_leaves() {
        let mut steps = resting(0, 4_000);
        steps.extend([(4_040, false, false), (4_200, false, false), (4_400, false, false)]);
        let actions = run(&steps);
        assert_eq!(actions.len(), 2);
        assert_eq!(actions[0].1, HoverAction::Show);
        assert!((3_000..3_080).contains(&actions[0].0));
        assert_eq!(actions[1], (4_400, HoverAction::Hide));
    }

    #[test]
    fn a_short_rest_shows_nothing() {
        let mut steps = resting(0, 2_800);
        steps.extend((2_840..=3_560).step_by(40).map(|at| (at, false, false)));
        steps.extend(resting(3_600, 6_800));
        let actions = run(&steps);
        // The second rest starts its own three seconds.
        assert_eq!(actions.len(), 1);
        assert!(actions[0].0 >= 6_600 && actions[0].1 == HoverAction::Show);
    }

    #[test]
    fn slipping_off_for_a_moment_does_not_hide_it() {
        let mut steps = resting(0, 3_500);
        steps.push((3_540, false, false));
        steps.extend(resting(3_600, 4_000));
        let actions = run(&steps);
        assert_eq!(actions.iter().map(|(_, action)| *action).collect::<Vec<_>>(), [HoverAction::Show]);
    }

    #[test]
    fn a_click_puts_it_away_until_the_cursor_leaves() {
        let mut steps = resting(0, 3_500);
        steps.push((3_540, true, true)); // clicked
        steps.extend(resting(3_580, 9_000)); // still resting on him: stays away
        steps.extend([(9_100, false, false), (9_500, false, false)]); // leaves
        steps.extend(resting(9_600, 12_700)); // comes back
        let actions = run(&steps);
        let kinds: Vec<_> = actions.iter().map(|(_, action)| *action).collect();
        assert_eq!(kinds, [HoverAction::Show, HoverAction::Hide, HoverAction::Show]);
        assert_eq!(actions[1].0, 3_540);
        assert!(actions[2].0 >= 12_600);
    }

    #[test]
    fn dragging_him_hides_it() {
        let mut steps: Vec<_> = (0..=3_500).step_by(40).map(|at| (at, true, false, HERE)).collect();
        steps.push((3_540, true, true, HERE)); // the press that starts the drag
        steps.extend((3_580..=9_000).step_by(40).map(|at| (at, true, false, (100 + (at as i32 - 3_540) / 10, 100))));
        let actions = run_moving(&steps);
        let kinds: Vec<_> = actions.iter().map(|(_, action)| *action).collect();
        // Gone at the press, and not back however long the drag takes.
        assert_eq!(kinds, [HoverAction::Show, HoverAction::Hide]);
        assert_eq!(actions[1].0, 3_540);
    }

    #[test]
    fn when_he_is_moved_without_a_press_the_three_seconds_start_again() {
        // Put back on screen (or moved by the tray) while the cursor rests on him.
        let mut steps: Vec<_> = (0..=3_500).step_by(40).map(|at| (at, true, false, HERE)).collect();
        steps.extend((3_540..=7_000).step_by(40).map(|at| (at, true, false, (400, 300))));
        let actions = run_moving(&steps);
        let kinds: Vec<_> = actions.iter().map(|(_, action)| *action).collect();
        assert_eq!(kinds, [HoverAction::Show, HoverAction::Hide, HoverAction::Show]);
        assert_eq!(actions[1].0, 3_540);
        assert!(actions[2].0 >= 6_540);
    }

    #[test]
    fn hiding_the_pet_hides_it() {
        let mut hover = Hover::default();
        let start = Instant::now();
        for at in (0..=3_200).step_by(40) {
            hover.update(true, HERE, false, start + Duration::from_millis(at));
        }
        assert!(hover.shown);
        assert_eq!(hover.reset(), HoverAction::Hide);
        assert_eq!(hover.reset(), HoverAction::Nothing);
    }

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
