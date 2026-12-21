//! The token meter: how much of the AI service this app has used.
//!
//! Every reply from Gemini says how many tokens the request cost. Those
//! numbers are added up here, on this PC only. Nothing about what was said is
//! kept: the file holds counts per day and nothing else.
//!
//! Three totals are shown to the user: this session (since the app started),
//! today, and all time. The file is `%APPDATA%\com.baymax.desktoppet\usage.json`
//! and, like the settings file, is treated as untrusted when read back.

use std::collections::BTreeMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::AppHandle;

use crate::storage;

const FILE_NAME: &str = "usage.json";
const MAX_FILE_BYTES: u64 = 64 * 1024;

/// Days of history kept. Older days are dropped (their tokens stay in the
/// all-time total).
const MAX_DAYS: usize = 60;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Counts {
    /// Calls made to the AI service. One message can take more than one call
    /// when Baymax performs an action.
    pub requests: u64,
    /// Tokens sent: the message, the conversation so far and the instructions.
    pub input_tokens: u64,
    /// Tokens received: the reply, plus any "thinking" the model did.
    pub output_tokens: u64,
    pub total_tokens: u64,
}

impl Counts {
    pub fn add(&mut self, other: &Counts) {
        self.requests = self.requests.saturating_add(other.requests);
        self.input_tokens = self.input_tokens.saturating_add(other.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(other.output_tokens);
        self.total_tokens = self.total_tokens.saturating_add(other.total_tokens);
    }
}

/// What is saved to disk.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct UsageLog {
    pub all_time: Counts,
    /// Keyed by local date, "2026-12-21".
    pub days: BTreeMap<String, Counts>,
}

impl UsageLog {
    fn record(&mut self, day: &str, counts: &Counts) {
        self.all_time.add(counts);
        self.days.entry(day.to_string()).or_default().add(counts);
        self.prune();
    }

    /// Drops anything that is not a date, then all but the newest days.
    fn prune(&mut self) {
        self.days.retain(|day, _| is_date(day));
        while self.days.len() > MAX_DAYS {
            self.days.pop_first();
        }
    }
}

/// True for text shaped exactly like "2026-12-21".
fn is_date(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() == 10
        && bytes.iter().enumerate().all(|(i, b)| if i == 4 || i == 7 { *b == b'-' } else { b.is_ascii_digit() })
}

/// Turns file contents into a log. Anything unreadable gives an empty log.
fn parse(text: &str) -> UsageLog {
    let mut log: UsageLog = serde_json::from_str(text).unwrap_or_default();
    log.prune();
    log
}

/// What the chat window shows.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageSnapshot {
    pub session: Counts,
    pub today: Counts,
    pub all_time: Counts,
    /// The local date "today" refers to.
    pub day: String,
}

#[derive(Default)]
struct Tracker {
    log: UsageLog,
    session: Counts,
}

#[derive(Default)]
pub struct UsageState(Mutex<Tracker>);

impl UsageState {
    pub fn load(app: &AppHandle) -> Self {
        let log = storage::read(app, FILE_NAME, MAX_FILE_BYTES).map(|text| parse(&text)).unwrap_or_default();
        UsageState(Mutex::new(Tracker { log, session: Counts::default() }))
    }

    /// Adds one call's cost to all three totals and saves.
    pub fn record(&self, app: &AppHandle, counts: &Counts) {
        let Ok(mut tracker) = self.0.lock() else {
            return;
        };
        tracker.session.add(counts);
        tracker.log.record(&today(), counts);
        save(app, &tracker.log);
    }

    pub fn snapshot(&self) -> UsageSnapshot {
        let day = today();
        let (session, today, all_time) = match self.0.lock() {
            Ok(tracker) => (
                tracker.session,
                tracker.log.days.get(&day).copied().unwrap_or_default(),
                tracker.log.all_time,
            ),
            Err(_) => Default::default(),
        };
        UsageSnapshot { session, today, all_time, day }
    }

    /// Sets every total back to zero.
    pub fn reset(&self, app: &AppHandle) {
        if let Ok(mut tracker) = self.0.lock() {
            *tracker = Tracker::default();
            save(app, &tracker.log);
        }
    }
}

fn save(app: &AppHandle, log: &UsageLog) {
    if let Ok(text) = serde_json::to_string(log) {
        storage::write(app, FILE_NAME, &text);
    }
}

/// Today's date on this PC's clock, as "2026-12-21".
#[cfg(windows)]
fn today() -> String {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;

    // SAFETY: an all-zero SYSTEMTIME is valid, and GetLocalTime only writes to it.
    let now = unsafe {
        let mut now: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut now);
        now
    };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}

#[cfg(not(windows))]
fn today() -> String {
    // Days since 1970 in UTC, converted to a calendar date.
    let seconds = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let z = (seconds / 86_400) as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counts(requests: u64, input: u64, output: u64) -> Counts {
        Counts { requests, input_tokens: input, output_tokens: output, total_tokens: input + output }
    }

    #[test]
    fn adds_up_per_day_and_all_time() {
        let mut log = UsageLog::default();
        log.record("2026-12-20", &counts(1, 100, 20));
        log.record("2026-12-21", &counts(1, 50, 10));
        log.record("2026-12-21", &counts(2, 30, 5));

        assert_eq!(log.days["2026-12-20"], counts(1, 100, 20));
        assert_eq!(log.days["2026-12-21"], counts(3, 80, 15));
        assert_eq!(log.all_time, counts(4, 180, 35));
    }

    #[test]
    fn keeps_only_the_newest_days_but_all_time_stays() {
        let mut log = UsageLog::default();
        for day in 0..(MAX_DAYS + 15) {
            log.record(&format!("2026-{:02}-{:02}", 1 + day / 28, 1 + day % 28), &counts(1, 10, 1));
        }
        assert_eq!(log.days.len(), MAX_DAYS);
        assert!(!log.days.contains_key("2026-01-01"));
        assert_eq!(log.all_time.requests, (MAX_DAYS + 15) as u64);
    }

    #[test]
    fn huge_numbers_do_not_overflow() {
        let mut total = Counts { requests: u64::MAX, ..Counts::default() };
        total.add(&counts(5, 5, 5));
        assert_eq!(total.requests, u64::MAX);
    }

    #[test]
    fn round_trips() {
        let mut log = UsageLog::default();
        log.record("2026-12-21", &counts(2, 300, 40));
        assert_eq!(parse(&serde_json::to_string(&log).unwrap()), log);
    }

    #[test]
    fn bad_files_give_an_empty_log() {
        for text in ["", "not json", "[]", "null", r#"{"allTime":"lots"}"#, r#"{"days":[1,2]}"#, r#"{"allTime":{"requests":-1}}"#] {
            assert_eq!(parse(text), UsageLog::default(), "input: {text}");
        }
    }

    #[test]
    fn entries_that_are_not_dates_are_dropped() {
        let text = r#"{"allTime":{"requests":3},"days":{"2026-12-21":{"requests":1},"yesterday":{"requests":1},"../../x":{"requests":1},"2026-12-211":{"requests":1}}}"#;
        let log = parse(text);
        assert_eq!(log.days.len(), 1);
        assert!(log.days.contains_key("2026-12-21"));
        assert_eq!(log.all_time.requests, 3);
    }

    #[test]
    fn today_is_a_date() {
        assert!(is_date(&today()), "{}", today());
    }
}
