//! Screen time: how long the screen was on each day, and which apps were in
//! front while it was.
//!
//! **Off until the user turns it on** (in the "Screen time & AI usage"
//! window). While it is on, a background thread looks every few seconds at:
//!
//! - whether the screen is on (Windows tells the app when the display turns
//!   off or on) and whether the PC is locked;
//! - which program owns the window in front, and that program's own name as
//!   its maker labelled it (for example "Google Chrome").
//!
//! What it never looks at: **window titles** (they hold web page names,
//! document names and message text), the contents of any window, the
//! keyboard, the mouse, the screen itself, or any file the user made.
//!
//! What is kept: for each of the last 7 days, the seconds the screen was on
//! and the seconds each app was in front. Only those names and numbers are
//! saved, in `screen_time.json` in the app's own folder. Program paths are
//! held in memory only, to avoid looking up the same name again. Nothing is
//! sent anywhere, and the assistant (Gemini) is never given any of it.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::AtomicU32;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::claude_usage::{civil_from_days, days_from_civil, ClaudeUsageState};
use crate::settings::{self, SettingsState};
use crate::{glance_window, storage, usage_window};

const FILE_NAME: &str = "screen_time.json";
/// A week of names and numbers is a few kilobytes; anything far larger is
/// not this app's file and is ignored.
const MAX_FILE_BYTES: u64 = 256 * 1024;

/// How often the screen and the app in front are looked at.
const TICK: Duration = Duration::from_secs(5);
/// A longer gap than this (the PC was asleep, or the thread was held up) is
/// not counted beyond this much.
const LONGEST_TICK_MS: u64 = 15_000;
/// How often new numbers are written to disk (and on Exit). At most this
/// much is lost if the PC loses power.
const SAVE_EVERY: Duration = Duration::from_secs(60);
/// Claude Code's numbers are forgotten this long after they were last shown
/// (in the usage window or the hover bubble).
const FORGET_CLAUDE_AFTER: Duration = Duration::from_secs(600);

const DAYS_KEPT: i64 = 7;
const MAX_APPS_PER_DAY: usize = 60;
const MAX_NAME_CHARS: usize = 40;
/// No day has more seconds than this (a day can be 25 hours when the clocks change).
const MAX_DAY_SECONDS: u64 = 25 * 3_600;
const APPS_SHOWN: usize = 8;
const MAX_CACHED_NAMES: usize = 256;

const OTHER_APPS: &str = "Other apps";
const UNKNOWN_APP: &str = "Unknown app";
const THIS_APP: &str = "Baymax";

// ---------------------------------------------------------------------------
// The record
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct Day {
    /// Seconds the screen was on and the PC unlocked.
    #[serde(rename = "screenOn", default)]
    screen_on: u64,
    /// Seconds each app was in front, by its name.
    #[serde(default)]
    apps: BTreeMap<String, u64>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
struct ScreenLog {
    /// By date, "2026-12-22".
    #[serde(default)]
    days: BTreeMap<String, Day>,
}

fn date_key(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

/// "2026-12-22" as days since 1970, only if it is exactly that form.
fn parse_date(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let digits = |from: usize, to: usize| -> Option<i64> {
        let part = &text[from..to];
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok()).flatten()
    };
    let (year, month, day) = (digits(0, 4)?, digits(5, 7)?, digits(8, 10)?);
    if !(1970..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    let days = days_from_civil(year, month, day);
    // Rejects dates such as 31 February, which would land on another day.
    (date_key(days) == text).then_some(days)
}

/// An app name safe and short enough to keep and show: letters and digits of
/// any language, spaces and a little punctuation, at most 40 characters.
/// `None` if nothing usable is left.
fn tidy_name(raw: &str) -> Option<String> {
    let kept: String = raw
        .chars()
        .map(|c| if c.is_whitespace() { ' ' } else { c })
        .filter(|c| c.is_alphanumeric() || " .-_()&+'!,:".contains(*c))
        .collect();
    let words: Vec<&str> = kept.split(' ').filter(|word| !word.is_empty()).collect();
    let joined = words.join(" ");
    let short: String = joined.chars().take(MAX_NAME_CHARS).collect();
    let short = short.trim().to_string();
    (!short.is_empty()).then_some(short)
}

impl ScreenLog {
    /// Adds `seconds` of screen time on `today` (days since 1970), with
    /// `app` in front.
    fn add(&mut self, today: i64, app: &str, seconds: u64) {
        let day = self.days.entry(date_key(today)).or_default();
        day.screen_on = day.screen_on.saturating_add(seconds).min(MAX_DAY_SECONDS);
        // Past the limit, further apps are counted together.
        let name = if day.apps.contains_key(app) || day.apps.len() < MAX_APPS_PER_DAY { app } else { OTHER_APPS };
        let time = day.apps.entry(name.to_string()).or_default();
        *time = time.saturating_add(seconds).min(MAX_DAY_SECONDS);
    }

    /// Called on every look with the day it was before and the day it is
    /// now. Old days are dropped only when the date moves on by exactly one
    /// day, as it does at midnight: a clock that jumps (set wrong, or put
    /// right again) must not wipe the week. Loading the file drops old days
    /// too. Returns true if anything was dropped.
    fn new_day(&mut self, previous: Option<i64>, today: i64) -> bool {
        if previous != Some(today - 1) {
            return false;
        }
        let before = self.days.len();
        self.forget_old(today);
        self.days.len() != before
    }

    /// Keeps the last `DAYS_KEPT` days up to `today`; drops anything else,
    /// including days dated after it (from a clock that was wrong).
    fn forget_old(&mut self, today: i64) {
        // (`today` must come from a clock believed to be right: see new_day.)
        let oldest = today - (DAYS_KEPT - 1);
        self.days.retain(|key, _| parse_date(key).is_some_and(|day| (oldest..=today).contains(&day)));
    }

    fn summary(&self, today: i64, enabled: bool) -> ScreenTimeSummary {
        let mut days = Vec::new();
        let mut week_seconds = 0u64;
        for day in (today - (DAYS_KEPT - 1))..=today {
            let seconds = self.days.get(&date_key(day)).map_or(0, |entry| entry.screen_on);
            week_seconds = week_seconds.saturating_add(seconds);
            days.push(DayTime { date: date_key(day), seconds });
        }
        let today_entry = self.days.get(&date_key(today)).cloned().unwrap_or_default();

        let mut apps: Vec<AppTime> =
            today_entry.apps.iter().map(|(name, seconds)| AppTime { name: name.clone(), seconds: *seconds }).collect();
        apps.sort_by(|a, b| b.seconds.cmp(&a.seconds).then_with(|| a.name.cmp(&b.name)));
        let mut other = 0u64;
        let mut shown = Vec::new();
        for app in apps {
            if app.name == OTHER_APPS || shown.len() >= APPS_SHOWN {
                other = other.saturating_add(app.seconds);
            } else {
                shown.push(app);
            }
        }
        if other > 0 {
            shown.push(AppTime { name: OTHER_APPS.to_string(), seconds: other });
        }

        ScreenTimeSummary {
            enabled,
            today_seconds: today_entry.screen_on,
            today_apps: shown,
            week_seconds,
            days,
            stored: !self.days.is_empty(),
        }
    }
}

/// Turns file contents into a record. The file may have been edited, so
/// everything is checked again: dates, names, numbers and counts.
fn parse(text: &str, today: i64) -> ScreenLog {
    let raw: ScreenLog = serde_json::from_str(text).unwrap_or_default();
    let mut log = ScreenLog::default();
    for (date, day) in raw.days {
        let Some(when) = parse_date(&date) else {
            continue;
        };
        let mut clean = Day { screen_on: day.screen_on.min(MAX_DAY_SECONDS), apps: BTreeMap::new() };
        for (name, seconds) in day.apps {
            let name = tidy_name(&name).unwrap_or_else(|| OTHER_APPS.to_string());
            let name = if clean.apps.contains_key(&name) || clean.apps.len() < MAX_APPS_PER_DAY {
                name
            } else {
                OTHER_APPS.to_string()
            };
            let time = clean.apps.entry(name).or_default();
            *time = time.saturating_add(seconds).min(MAX_DAY_SECONDS);
        }
        log.days.insert(date_key(when), clean);
    }
    // Drop old days, unless the clock looks wrong: earlier than the newest
    // day saved, or more than a year after it (a PC whose clock reset).
    // Then everything is kept until the date can be trusted again.
    let newest = log.days.keys().filter_map(|key| parse_date(key)).max();
    if newest.is_none_or(|newest| newest <= today && today - newest <= 366) {
        log.forget_old(today);
    }
    log
}

// ---------------------------------------------------------------------------
// What the pages are given
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppTime {
    pub name: String,
    pub seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DayTime {
    pub date: String,
    pub seconds: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScreenTimeSummary {
    /// False while the user has not turned screen time on.
    pub enabled: bool,
    pub today_seconds: u64,
    /// Today's apps, most used first; the rest together as "Other apps".
    pub today_apps: Vec<AppTime>,
    /// Today and the six days before it.
    pub week_seconds: u64,
    /// The last seven days, oldest first.
    pub days: Vec<DayTime>,
    /// True if anything at all is stored, so it can be deleted.
    pub stored: bool,
}

// ---------------------------------------------------------------------------
// Keeping count
// ---------------------------------------------------------------------------

#[derive(Default)]
struct Tracker {
    log: ScreenLog,
    /// True when there are numbers not yet written to disk.
    unsaved: bool,
    last_tick: Option<Instant>,
    last_save: Option<Instant>,
    /// Milliseconds not yet making up a whole second.
    carry_ms: u64,
    /// Program path to its name, so each program's name is looked up once.
    names: HashMap<String, String>,
    /// The window in front at the last look, its process and its app name.
    /// While the same window stays in front the process is not asked again.
    front: Option<(isize, u32, String)>,
    /// The date at the last look, to notice midnight.
    day: Option<i64>,
    /// Goes up when the history is deleted, so time measured just before
    /// is not added back afterwards.
    generation: u64,
}

#[derive(Default)]
pub struct ScreenTimeState(Mutex<Tracker>);

impl ScreenTimeState {
    pub fn load(app: &AppHandle) -> Self {
        let today = platform::today();
        let saved = storage::read(app, FILE_NAME, MAX_FILE_BYTES);
        let log = saved.as_deref().map(|text| parse(text, today)).unwrap_or_default();
        // Old days (or anything cleaned away) leave the file now, even if
        // screen time has been switched off since.
        if saved.is_some_and(|text| serde_json::to_string(&log).is_ok_and(|clean| clean != text)) {
            save(app, &log);
        }
        ScreenTimeState(Mutex::new(Tracker { log, day: Some(today), ..Tracker::default() }))
    }

    fn tracker(&self) -> std::sync::MutexGuard<'_, Tracker> {
        self.0.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn summary(&self, enabled: bool) -> ScreenTimeSummary {
        self.tracker().log.summary(platform::today(), enabled)
    }

    /// Writes unsaved numbers to disk now (for example when the app exits).
    pub fn save_now(&self, app: &AppHandle) {
        let mut tracker = self.tracker();
        if tracker.unsaved {
            save(app, &tracker.log);
            tracker.unsaved = false;
            tracker.last_save = Some(Instant::now());
        }
    }

    /// Deletes everything recorded, in memory and on disk.
    pub fn clear(&self, app: &AppHandle) {
        let mut tracker = self.tracker();
        tracker.log = ScreenLog::default();
        tracker.unsaved = false;
        tracker.carry_ms = 0;
        tracker.generation = tracker.generation.wrapping_add(1);
        save(app, &tracker.log);
    }

    /// One look at the screen. `enabled` is the user's choice.
    fn tick(&self, app: &AppHandle, enabled: bool) {
        let now = Instant::now();
        let (elapsed_ms, generation, mut names, mut front) = {
            let mut tracker = self.tracker();
            let elapsed_ms = tracker
                .last_tick
                .map_or(0, |last| now.duration_since(last).as_millis().min(u128::from(LONGEST_TICK_MS)) as u64);
            tracker.last_tick = Some(now);
            (elapsed_ms, tracker.generation, std::mem::take(&mut tracker.names), tracker.front.take())
        };

        // Asking Windows can be slow (a program on a network drive, say), so
        // it happens without holding the lock the commands need.
        let in_front = (enabled && platform::screen_in_use()).then(|| platform::app_in_front(&mut names, &mut front));
        let today = platform::today();

        let mut tracker = self.tracker();
        tracker.names = names;
        tracker.front = front;
        let previous_day = tracker.day.replace(today);
        if tracker.log.new_day(previous_day, today) {
            tracker.unsaved = true;
        }

        match in_front {
            Some(name) if tracker.generation == generation => {
                let total = elapsed_ms + tracker.carry_ms;
                tracker.carry_ms = total % 1_000;
                if total >= 1_000 {
                    tracker.log.add(today, &name, total / 1_000);
                    tracker.unsaved = true;
                }
            }
            _ => tracker.carry_ms = 0,
        }

        if tracker.unsaved && tracker.last_save.is_none_or(|last| now.duration_since(last) >= SAVE_EVERY) {
            save(app, &tracker.log);
            tracker.unsaved = false;
            tracker.last_save = Some(now);
        }
    }
}

fn save(app: &AppHandle, log: &ScreenLog) {
    if let Ok(text) = serde_json::to_string(log) {
        storage::write(app, FILE_NAME, &text);
    }
}

fn enabled(app: &AppHandle) -> bool {
    app.state::<SettingsState>().0.lock().map(|settings| settings.screen_time).unwrap_or(false)
}

/// Starts the background thread. It also forgets Claude Code's numbers once
/// nothing has shown them for a while.
pub fn start(app: &AppHandle) {
    platform::watch_display();
    let app = app.clone();
    std::thread::spawn(move || loop {
        std::thread::sleep(TICK);
        app.state::<ScreenTimeState>().tick(&app, enabled(&app));

        let usage_open = app.get_webview_window(usage_window::USAGE_WINDOW).is_some();
        if !usage_open && !glance_window::is_shown(&app) {
            app.state::<ClaudeUsageState>().clear_if_unused_for(FORGET_CLAUDE_AFTER);
        }
    });
}

// ---------------------------------------------------------------------------
// Commands for the usage window
// ---------------------------------------------------------------------------

/// Turns screen time on or off. Only the usage window may ask.
#[tauri::command]
pub async fn screen_time_set_enabled(app: AppHandle, window: WebviewWindow, enabled: bool) -> Result<(), String> {
    if window.label() != usage_window::USAGE_WINDOW {
        return Err("Not available here.".to_string());
    }
    // Off the main thread: it writes files and may wait for the tracker.
    tauri::async_runtime::spawn_blocking(move || set_enabled(&app, enabled))
        .await
        .map_err(|_| "That did not work.".to_string())?
}

fn set_enabled(app: &AppHandle, enabled: bool) -> Result<(), String> {
    let state = app.state::<SettingsState>();
    let mut settings = state.0.lock().map_err(|_| "Settings are unavailable.".to_string())?;
    settings.screen_time = enabled;
    settings::save(app, &settings);
    drop(settings);
    if !enabled {
        app.state::<ScreenTimeState>().save_now(app);
    }
    Ok(())
}

/// Deletes all recorded screen time. Only the usage window may ask.
#[tauri::command]
pub async fn screen_time_clear(app: AppHandle, window: WebviewWindow) -> Result<(), String> {
    if window.label() != usage_window::USAGE_WINDOW {
        return Err("Not available here.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || app.state::<ScreenTimeState>().clear(&app))
        .await
        .map_err(|_| "That did not work.".to_string())?;
    Ok(())
}

pub fn is_enabled(app: &AppHandle) -> bool {
    enabled(app)
}

// ---------------------------------------------------------------------------
// Asking Windows
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::atomic::Ordering;

    use windows_sys::core::GUID;
    use windows_sys::Win32::Foundation::{CloseHandle, SYSTEMTIME};
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    use windows_sys::Win32::System::Power::{
        PowerSettingRegisterNotification, DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING,
    };
    use windows_sys::Win32::System::StationsAndDesktops::{CloseDesktop, OpenInputDesktop, DESKTOP_SWITCHDESKTOP};
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId, DEVICE_NOTIFY_CALLBACK};

    use super::{days_from_civil, tidy_name, DISPLAY_STATE, MAX_CACHED_NAMES, THIS_APP, UNKNOWN_APP};

    /// Windows' name for "the display turned on or off".
    const CONSOLE_DISPLAY_STATE: GUID = GUID::from_u128(0x6fe69556_704a_47a0_8f24_c28d936fda47);
    /// A version resource larger than this is not read.
    const MAX_VERSION_INFO: u32 = 4 * 1024 * 1024;
    /// The power event that says a watched setting changed (winuser.h).
    const PBT_POWERSETTINGCHANGE: u32 = 0x8013;

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// Today's local date, as days since 1970.
    pub fn today() -> i64 {
        // SAFETY: an all-zero SYSTEMTIME is valid, and GetLocalTime only writes to it.
        let now = unsafe {
            let mut now: SYSTEMTIME = std::mem::zeroed();
            GetLocalTime(&mut now);
            now
        };
        days_from_civil(i64::from(now.wYear), i64::from(now.wMonth), i64::from(now.wDay))
    }

    unsafe extern "system" fn display_changed(
        _context: *const core::ffi::c_void,
        kind: u32,
        setting: *const core::ffi::c_void,
    ) -> u32 {
        // Only a power-setting change carries a POWERBROADCAST_SETTING.
        if kind != PBT_POWERSETTINGCHANGE || setting.is_null() {
            return 0;
        }
        // SAFETY: Windows passes a POWERBROADCAST_SETTING followed by
        // `DataLength` bytes of data, valid for the duration of this call.
        // The data is read unaligned and only if it is long enough.
        unsafe {
            let message = &*(setting as *const POWERBROADCAST_SETTING);
            let id = message.PowerSetting;
            let wanted = CONSOLE_DISPLAY_STATE;
            let same = id.data1 == wanted.data1 && id.data2 == wanted.data2 && id.data3 == wanted.data3 && id.data4 == wanted.data4;
            if same && message.DataLength >= 4 {
                let state = std::ptr::read_unaligned(message.Data.as_ptr() as *const u32);
                DISPLAY_STATE.store(state, Ordering::Relaxed);
            }
        }
        0
    }

    /// Asks Windows to say when the display turns off or on (0 off, 1 on,
    /// 2 dimmed). It sends the current state straight away. If this fails,
    /// the display is assumed to be on.
    pub fn watch_display() {
        // Kept for the life of the app, as Windows requires.
        let parameters: &'static mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS = Box::leak(Box::new(
            DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(display_changed), Context: std::ptr::null_mut() },
        ));
        let mut registration: *mut core::ffi::c_void = std::ptr::null_mut();
        // SAFETY: the GUID and the parameters outlive the registration (the
        // parameters are leaked on purpose); Windows writes only to `registration`.
        unsafe {
            PowerSettingRegisterNotification(
                &CONSOLE_DISPLAY_STATE,
                DEVICE_NOTIFY_CALLBACK,
                parameters as *mut DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS as _,
                &mut registration,
            );
        }
    }

    /// True while the screen is on and the PC is not locked.
    pub fn screen_in_use() -> bool {
        if DISPLAY_STATE.load(Ordering::Relaxed) == 0 {
            return false;
        }
        // While the PC is locked (or a sign-in or permission screen is
        // showing), the desktop the user works on cannot be opened.
        // SAFETY: a query with no pointers; a returned handle is closed at once.
        unsafe {
            let desktop = OpenInputDesktop(0, 0, DESKTOP_SWITCHDESKTOP);
            if desktop.is_null() {
                return false;
            }
            CloseDesktop(desktop);
        }
        true
    }

    /// The name of the app whose window is in front. Never the window's title.
    pub fn app_in_front(names: &mut HashMap<String, String>, front: &mut Option<(isize, u32, String)>) -> String {
        // SAFETY: read-only queries; the process handle is closed before returning.
        let (window, process_id) = unsafe {
            let window = GetForegroundWindow();
            let mut process_id = 0u32;
            if !window.is_null() {
                GetWindowThreadProcessId(window, &mut process_id);
            }
            (window as isize, process_id)
        };
        if window == 0 || process_id == 0 {
            return UNKNOWN_APP.to_string();
        }
        if process_id == std::process::id() {
            return THIS_APP.to_string();
        }
        // A window belongs to one process for its whole life, so the same
        // window and process id mean the same app as last time.
        if let Some((last_window, last_process, name)) = front.as_ref() {
            if *last_window == window && *last_process == process_id {
                return name.clone();
            }
        }
        let name = look_up(names, process_id);
        *front = Some((window, process_id, name.clone()));
        name
    }

    /// The app name of a process: its program's description, or file name.
    fn look_up(names: &mut HashMap<String, String>, process_id: u32) -> String {
        // SAFETY: read-only queries; the process handle is closed before returning.
        let path = unsafe {
            // The least access there is: enough to read the program's path.
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id);
            if process.is_null() {
                // Some system programs (protected processes) cannot be asked.
                return UNKNOWN_APP.to_string();
            }
            let mut buffer = vec![0u16; 1_024];
            let mut length = buffer.len() as u32;
            let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, buffer.as_mut_ptr(), &mut length);
            CloseHandle(process);
            if ok == 0 || length as usize > buffer.len() {
                return UNKNOWN_APP.to_string();
            }
            String::from_utf16_lossy(&buffer[..length as usize])
        };

        if let Some(name) = names.get(&path) {
            return name.clone();
        }
        let name = program_name(&path);
        if names.len() >= MAX_CACHED_NAMES {
            names.clear();
        }
        names.insert(path, name.clone());
        name
    }

    /// The program's own name ("Google Chrome"), or else its file name ("chrome").
    fn program_name(path: &str) -> String {
        let file = Path::new(path);
        let file_name = file.file_name().and_then(|name| name.to_str()).unwrap_or("");
        // Windows' own host for apps from the Microsoft Store: the real app
        // cannot be told without reading the window, so it is not named.
        if file_name.eq_ignore_ascii_case("ApplicationFrameHost.exe") {
            return "Windows app".to_string();
        }
        // Some programs' description is just their file name ("SnippingTool.exe").
        if let Some(description) = file_description(path).and_then(|text| tidy_name(without_exe(&text))) {
            return description;
        }
        file.file_stem().and_then(|stem| stem.to_str()).and_then(tidy_name).unwrap_or_else(|| UNKNOWN_APP.to_string())
    }

    pub(super) fn without_exe(text: &str) -> &str {
        let trimmed = text.trim();
        match trimmed.len().checked_sub(4) {
            Some(cut) if trimmed.is_char_boundary(cut) && trimmed[cut..].eq_ignore_ascii_case(".exe") => &trimmed[..cut],
            _ => trimmed,
        }
    }

    /// The "File description" a program's maker put in it, if any.
    fn file_description(path: &str) -> Option<String> {
        let path = wide(path);
        // SAFETY: every pointer handed to Windows is valid for the call. The
        // text Windows points to is checked to lie inside `data` before it is
        // read, and `data` outlives that read.
        unsafe {
            let mut ignored = 0u32;
            let size = GetFileVersionInfoSizeW(path.as_ptr(), &mut ignored);
            if size == 0 || size > MAX_VERSION_INFO {
                return None;
            }
            let mut data = vec![0u8; size as usize];
            if GetFileVersionInfoW(path.as_ptr(), 0, size, data.as_mut_ptr().cast()) == 0 {
                return None;
            }
            let start = data.as_ptr() as usize;
            let end = start + data.len();
            let inside = |pointer: *mut core::ffi::c_void, bytes: usize| {
                let at = pointer as usize;
                !pointer.is_null() && at >= start && at.checked_add(bytes).is_some_and(|stop| stop <= end)
            };

            let mut languages = Vec::new();
            let mut pointer: *mut core::ffi::c_void = std::ptr::null_mut();
            let mut length = 0u32;
            let key = wide("\\VarFileInfo\\Translation");
            if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut pointer, &mut length) != 0
                && length >= 4
                && inside(pointer, 4)
            {
                let pair = pointer as *const u16;
                languages.push((std::ptr::read_unaligned(pair), std::ptr::read_unaligned(pair.add(1))));
            }
            // US English, the most common, as a fallback.
            languages.push((0x0409, 0x04b0));
            languages.push((0x0409, 0x04e4));

            for (language, code_page) in languages {
                let key = wide(&format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"));
                let mut pointer: *mut core::ffi::c_void = std::ptr::null_mut();
                let mut length = 0u32;
                if VerQueryValueW(data.as_ptr().cast(), key.as_ptr(), &mut pointer, &mut length) == 0 || length == 0 {
                    continue;
                }
                let chars = (length as usize).min(256);
                if !inside(pointer, chars * 2) {
                    continue;
                }
                // Read one character at a time, unaligned: a damaged
                // resource could point at an odd address.
                let start = pointer as *const u16;
                let text: Vec<u16> =
                    (0..chars).map(|index| std::ptr::read_unaligned(start.add(index))).take_while(|c| *c != 0).collect();
                return Some(String::from_utf16_lossy(&text));
            }
            None
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use std::collections::HashMap;

    pub fn today() -> i64 {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|elapsed| elapsed.as_secs() as i64 / 86_400)
            .unwrap_or(0)
    }
    pub fn watch_display() {}
    pub fn screen_in_use() -> bool {
        false
    }
    pub fn app_in_front(_names: &mut HashMap<String, String>, _front: &mut Option<(isize, u32, String)>) -> String {
        super::UNKNOWN_APP.to_string()
    }
}

/// The display's state as Windows last reported it: 0 off, 1 on, 2 dimmed.
static DISPLAY_STATE: AtomicU32 = AtomicU32::new(1);

#[cfg(test)]
mod tests {
    use super::*;

    const TODAY: i64 = 20_809; // 2026-12-22

    #[cfg(windows)]
    #[test]
    fn a_description_that_is_a_file_name_loses_exe() {
        assert_eq!(platform::without_exe("SnippingTool.exe"), "SnippingTool");
        assert_eq!(platform::without_exe(" Notepad.EXE "), "Notepad");
        assert_eq!(platform::without_exe("Google Chrome"), "Google Chrome");
        assert_eq!(platform::without_exe(".exe"), "");
        assert_eq!(platform::without_exe("é"), "é");
    }

    #[test]
    fn dates_are_read_exactly() {
        assert_eq!(date_key(TODAY), "2026-12-22");
        assert_eq!(parse_date("2026-12-22"), Some(TODAY));
        for text in ["", "2026-12-2", "2026/12/22", "2026-13-01", "2026-02-31", "２０２６-12-22", "2026-12-22 ", "0000-01-01"] {
            assert_eq!(parse_date(text), None, "{text}");
        }
    }

    #[test]
    fn names_are_tidied() {
        assert_eq!(tidy_name("Google Chrome").as_deref(), Some("Google Chrome"));
        assert_eq!(tidy_name("  Visual\tStudio   Code ").as_deref(), Some("Visual Studio Code"));
        assert_eq!(tidy_name("微信").as_deref(), Some("微信"));
        assert_eq!(tidy_name("<script>alert(1)</script>").as_deref(), Some("scriptalert(1)script"));
        assert_eq!(tidy_name("\u{202e}evil\u{0}").as_deref(), Some("evil"));
        assert_eq!(tidy_name("<>/\\"), None);
        assert_eq!(tidy_name(""), None);
        assert_eq!(tidy_name(&"x".repeat(500)).map(|name| name.chars().count()), Some(MAX_NAME_CHARS));
    }

    #[test]
    fn time_is_added_per_day_and_app() {
        let mut log = ScreenLog::default();
        log.add(TODAY, "Google Chrome", 60);
        log.add(TODAY, "Google Chrome", 30);
        log.add(TODAY, "Notepad", 10);
        log.add(TODAY - 1, "Notepad", 5);
        let summary = log.summary(TODAY, true);
        assert_eq!(summary.today_seconds, 100);
        assert_eq!(
            summary.today_apps,
            vec![AppTime { name: "Google Chrome".into(), seconds: 90 }, AppTime { name: "Notepad".into(), seconds: 10 }]
        );
        assert_eq!(summary.week_seconds, 105);
        assert_eq!(summary.days.len(), 7);
        assert_eq!(summary.days[6], DayTime { date: "2026-12-22".into(), seconds: 100 });
        assert_eq!(summary.days[5].seconds, 5);
        assert_eq!(summary.days[0].date, "2026-12-16");
    }

    #[test]
    fn only_a_week_is_kept() {
        let mut log = ScreenLog::default();
        let mut previous = None;
        for day in 0..20 {
            let today = TODAY - 19 + day;
            log.new_day(previous, today);
            log.add(today, "App", 1);
            previous = Some(today);
        }
        assert_eq!(log.days.len(), 7);
        assert!(log.days.contains_key("2026-12-16") && !log.days.contains_key("2026-12-15"));
    }

    #[test]
    fn a_clock_that_jumps_does_not_wipe_the_week() {
        let mut log = ScreenLog::default();
        for day in 0..7 {
            log.add(TODAY - day, "App", 60);
        }
        // Set to 2099 for a while, then put right.
        let wrong = TODAY + 26_000;
        assert!(!log.new_day(Some(TODAY), wrong));
        log.add(wrong, "App", 5);
        assert!(!log.new_day(Some(wrong), TODAY));
        assert_eq!(log.summary(TODAY, true).week_seconds, 7 * 60);
        // The next real midnight drops the wrong day and the oldest real one.
        assert!(log.new_day(Some(TODAY), TODAY + 1));
        assert_eq!(log.days.len(), 6);
        assert!(!log.days.contains_key(&date_key(wrong)));
    }

    #[test]
    fn a_file_read_with_a_wrong_clock_keeps_its_days() {
        let mut log = ScreenLog::default();
        log.add(TODAY - 1, "App", 60);
        log.add(TODAY, "App", 60);
        let text = serde_json::to_string(&log).unwrap();
        assert_eq!(parse(&text, TODAY + 26_000).days.len(), 2); // 2099
        assert_eq!(parse(&text, TODAY - 400).days.len(), 2); // 2025
        assert_eq!(parse(&text, TODAY + 30).days.len(), 0); // a month away: really old
    }

    #[test]
    fn days_go_at_midnight_even_when_nothing_is_added() {
        let mut log = ScreenLog::default();
        log.add(TODAY - 6, "App", 60);
        assert!(!log.new_day(Some(TODAY - 1), TODAY));
        assert!(log.new_day(Some(TODAY), TODAY + 1));
        assert!(log.days.is_empty());
    }

    #[test]
    fn many_apps_are_grouped_without_losing_time() {
        let mut log = ScreenLog::default();
        for n in 0..200u64 {
            log.add(TODAY, &format!("App {n}"), n + 1);
        }
        let day = &log.days["2026-12-22"];
        assert!(day.apps.len() <= MAX_APPS_PER_DAY + 1);
        assert_eq!(day.apps.values().sum::<u64>(), (1..=200).sum::<u64>());
        let summary = log.summary(TODAY, true);
        assert_eq!(summary.today_apps.len(), APPS_SHOWN + 1);
        assert_eq!(summary.today_apps.last().unwrap().name, OTHER_APPS);
        assert_eq!(summary.today_apps.iter().map(|app| app.seconds).sum::<u64>(), summary.today_seconds);
    }

    #[test]
    fn numbers_cannot_run_away() {
        let mut log = ScreenLog::default();
        log.add(TODAY, "App", u64::MAX);
        log.add(TODAY, "App", u64::MAX);
        assert_eq!(log.days["2026-12-22"].screen_on, MAX_DAY_SECONDS);
        assert_eq!(log.days["2026-12-22"].apps["App"], MAX_DAY_SECONDS);
    }

    #[test]
    fn a_saved_file_reads_back() {
        let mut log = ScreenLog::default();
        log.add(TODAY, "Google Chrome", 90);
        log.add(TODAY - 2, "Notepad", 15);
        let text = serde_json::to_string(&log).unwrap();
        assert_eq!(parse(&text, TODAY), log);
    }

    #[test]
    fn an_edited_file_is_cleaned() {
        let text = serde_json::json!({
            "days": {
                "2026-12-22": { "screenOn": 999_999_999u64, "apps": { "<b>Chrome</b>": 10, "": 5, "Notepad": 99_999_999u64 } },
                "2026-02-31": { "screenOn": 1, "apps": {} },
                "not a date": { "screenOn": 1, "apps": {} },
                "2026-01-01": { "screenOn": 1, "apps": {} }
            }
        })
        .to_string();
        let log = parse(&text, TODAY);
        assert_eq!(log.days.keys().collect::<Vec<_>>(), ["2026-12-22"]);
        // A day after today means the clock (or the file) cannot be trusted:
        // nothing is dropped, and that day is never shown.
        let future = text.replacen("\"2026-01-01\"", "\"2030-01-01\"", 1);
        let kept = parse(&future, TODAY);
        assert_eq!(kept.days.len(), 2);
        assert_eq!(kept.summary(TODAY, true).week_seconds, MAX_DAY_SECONDS);
        let day = &log.days["2026-12-22"];
        assert_eq!(day.screen_on, MAX_DAY_SECONDS);
        assert_eq!(day.apps.get("bChromeb"), Some(&10));
        assert_eq!(day.apps.get(OTHER_APPS), Some(&5));
        assert_eq!(day.apps.get("Notepad"), Some(&MAX_DAY_SECONDS));

        for bad in ["", "null", "[]", "{\"days\":5}", "{\"days\":{\"2026-12-22\":{\"screenOn\":-1}}}", "{"] {
            assert_eq!(parse(bad, TODAY), ScreenLog::default(), "{bad}");
        }
    }

    #[test]
    fn too_many_apps_in_a_file_are_grouped() {
        let apps: serde_json::Map<String, serde_json::Value> =
            (0..500).map(|n| (format!("App {n}"), serde_json::json!(1))).collect();
        let text = serde_json::json!({ "days": { "2026-12-22": { "screenOn": 500, "apps": apps } } }).to_string();
        let log = parse(&text, TODAY);
        let day = &log.days["2026-12-22"];
        assert!(day.apps.len() <= MAX_APPS_PER_DAY + 1);
        assert_eq!(day.apps.values().sum::<u64>(), 500);
    }

    #[cfg(windows)]
    #[test]
    fn this_pc_can_be_asked() {
        // Whatever is in front while the tests run: some name comes back,
        // tidy, and never a window title (there is no way to ask for one here).
        let mut names = HashMap::new();
        let mut front = None;
        let name = platform::app_in_front(&mut names, &mut front);
        // Asked again with the same window in front: the same answer.
        assert_eq!(platform::app_in_front(&mut names, &mut front), name);
        assert!(!name.is_empty() && name.chars().count() <= MAX_NAME_CHARS);
        let _ = platform::screen_in_use();
        assert!(platform::today() > 20_000);
    }
}
