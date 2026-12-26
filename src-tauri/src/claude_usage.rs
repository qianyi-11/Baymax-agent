//! Live token counts for Claude Code, read from its own log files.
//!
//! Claude Code keeps a log of every session on this PC, in
//! `%USERPROFILE%\.claude\projects`. Each reply from the AI is one line of
//! JSON that includes how many tokens it cost, which model answered and when.
//! This module adds those numbers up so the usage window can show them.
//!
//! What it is careful about:
//!
//! - **One fixed folder, read-only.** The folder comes from Windows (the
//!   user's home folder) plus a fixed name. No page, setting or file content
//!   can point it anywhere else. Links and junctions are not followed, and
//!   nothing is ever written there.
//! - **Numbers only.** The same lines hold the whole conversation. Each line
//!   passes through memory once so the numbers can be found; only the token
//!   counts, the model's name and the time are kept. No conversation text is
//!   stored, shown, written to disk or sent anywhere.
//! - **Untrusted input.** The files belong to another program and could hold
//!   anything, so every size is capped and everything that is not exactly the
//!   expected shape is skipped.
//! - **Cheap, with a hard time limit.** A file is read once; later only what
//!   was added to it is read. Each refresh stops after a short time, wherever
//!   it has got to, and carries on from there at the next one.
//!
//! The same reply is often logged more than once (once per part of the
//! reply, and again when a session is resumed into a new file), so replies
//! are counted by their id, once each.

use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::hash::{Hash, Hasher};
use std::io::{self, BufRead, BufReader, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// Fixed location of Claude Code's logs inside the user's home folder.
const LOG_FOLDER: [&str; 2] = [".claude", "projects"];

/// How far back the totals go.
const DAYS_KEPT: i64 = 7;
const DAY: i64 = 86_400;

/// A longer line than this is passed over without being kept in memory.
const MAX_LINE_BYTES: usize = 16 * 1024 * 1024;
/// Work done per refresh before pausing until the next one. The mutex is
/// held for this long at most (plus one line or one folder listing).
const TIME_PER_REFRESH: Duration = Duration::from_millis(350);
/// Of that, how long the search for log files may take.
const TIME_PER_SEARCH: Duration = Duration::from_millis(250);
/// The folder is searched for new files this often; in between, only the
/// files already known are looked at.
const SEARCH_EVERY: Duration = Duration::from_secs(30);
/// A file that has not changed for a while is looked at this often.
const QUIET_FILE_EVERY: Duration = Duration::from_secs(15);
/// A file changed within this many seconds is looked at on every refresh.
const BUSY_SECONDS: i64 = 600;
/// Upper limits, so a strange folder cannot make the app use much memory
/// or time. When one is reached the window says the numbers are partial.
const MAX_FILES: usize = 1_000;
const MAX_REPLIES: usize = 400_000;
const MAX_FOLDER_ENTRIES: usize = 20_000;
const MAX_MODEL_NAMES: usize = 200;
const MAX_MODEL_NAME: usize = 48;
/// Models listed by name; the rest are shown together as "other".
const MODELS_SHOWN: usize = 8;
const OTHER: &str = "other";

/// Token counts for some set of replies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Tokens {
    /// Replies from the AI (one message of yours can cause many).
    pub replies: u64,
    /// New text sent to the AI.
    pub input: u64,
    /// Text the AI wrote, including its thinking.
    pub output: u64,
    /// Text stored by the AI service for re-use in the same conversation.
    pub cache_write: u64,
    /// Stored text read again. Usually by far the largest number.
    pub cache_read: u64,
    pub total: u64,
}

impl Tokens {
    fn add(&mut self, reply: &Reply) {
        self.merge(&Tokens {
            replies: 1,
            input: reply.input,
            output: reply.output,
            cache_write: reply.cache_write,
            cache_read: reply.cache_read,
            total: 0,
        });
    }

    fn merge(&mut self, other: &Tokens) {
        self.replies = self.replies.saturating_add(other.replies);
        self.input = self.input.saturating_add(other.input);
        self.output = self.output.saturating_add(other.output);
        self.cache_write = self.cache_write.saturating_add(other.cache_write);
        self.cache_read = self.cache_read.saturating_add(other.cache_read);
        self.total = self
            .input
            .saturating_add(self.output)
            .saturating_add(self.cache_write)
            .saturating_add(self.cache_read);
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTokens {
    pub model: String,
    pub tokens: Tokens,
}

/// What the usage window shows for Claude Code.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClaudeCodeUsage {
    /// False if Claude Code's log folder does not exist on this PC.
    pub found: bool,
    /// False while the logs are still being read for the first time.
    pub complete: bool,
    /// True if a limit was reached and some logs were left out.
    pub partial: bool,
    pub last_hour: Tokens,
    pub today: Tokens,
    /// Today and the six days before it.
    pub week: Tokens,
    /// Today's tokens per model, largest first.
    pub models_today: Vec<ModelTokens>,
    /// Seconds since the newest reply, if there is one in the last week.
    pub seconds_since_last_reply: Option<u64>,
}

// ---------------------------------------------------------------------------
// One line of a log file
// ---------------------------------------------------------------------------

/// The only parts of a log line this app looks at. Everything else in the
/// line (the conversation itself) is skipped by the parser without being kept.
#[derive(Deserialize)]
struct LogLine {
    #[serde(default)]
    timestamp: Option<String>,
    #[serde(default)]
    message: Option<LogMessage>,
}

#[derive(Deserialize)]
struct LogMessage {
    #[serde(default)]
    id: Option<String>,
    #[serde(default)]
    model: Option<String>,
    #[serde(default)]
    usage: Option<LogUsage>,
}

#[derive(Deserialize)]
struct LogUsage {
    #[serde(default)]
    input_tokens: u64,
    #[serde(default)]
    output_tokens: u64,
    #[serde(default)]
    cache_creation_input_tokens: u64,
    #[serde(default)]
    cache_read_input_tokens: u64,
}

/// One reply's cost, as read from a line.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Record {
    /// A number made from the reply's id, to count each reply once.
    key: u64,
    /// When the reply was written, in seconds since 1970 (UTC).
    time: i64,
    model: String,
    input: u64,
    output: u64,
    cache_write: u64,
    cache_read: u64,
}

/// Every line with token counts contains this text; others are not parsed.
const MARKER: &[u8] = b"\"input_tokens\"";

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.len() >= needle.len() && haystack.windows(needle.len()).any(|window| window == needle)
}

/// Reads the numbers out of one log line. `None` for every line that is not
/// a reply with token counts in exactly the expected shape.
fn read_line(line: &[u8]) -> Option<Record> {
    if !contains(line, MARKER) {
        return None;
    }
    let parsed: LogLine = serde_json::from_slice(line).ok()?;
    let message = parsed.message?;
    let usage = message.usage?;
    let id = message.id.filter(|id| !id.is_empty() && id.len() <= 128)?;
    let time = parse_time(parsed.timestamp.as_deref()?)?;
    let model = tidy_model(message.model.as_deref().unwrap_or(""))?;

    let mut hasher = DefaultHasher::new();
    id.hash(&mut hasher);
    Some(Record {
        key: hasher.finish(),
        time,
        model,
        input: usage.input_tokens,
        output: usage.output_tokens,
        cache_write: usage.cache_creation_input_tokens,
        cache_read: usage.cache_read_input_tokens,
    })
}

/// A model name safe to show: short, and only letters, digits, dot, dash and
/// underscore. Entries Claude Code wrote itself ("<synthetic>") give `None`.
fn tidy_model(name: &str) -> Option<String> {
    if name.starts_with('<') {
        return None;
    }
    let ok = !name.is_empty()
        && name.len() <= MAX_MODEL_NAME
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'));
    Some(if ok { name.to_string() } else { OTHER.to_string() })
}

/// Days from 1970-01-01 to the given date (proleptic Gregorian calendar).
pub(crate) fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// The date that is `days` days after 1970-01-01, as (year, month, day).
pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Turns "2026-12-21T09:04:34.123Z" into seconds since 1970. Only this
/// exact form (UTC, with or without a fraction) is accepted.
fn parse_time(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || bytes.len() > 32 || !text.is_ascii() || bytes[bytes.len() - 1] != b'Z' {
        return None;
    }
    let separators = [(4, b'-'), (7, b'-'), (10, b'T'), (13, b':'), (16, b':')];
    if separators.iter().any(|(at, byte)| bytes[*at] != *byte) {
        return None;
    }
    if bytes.len() > 20 && (bytes[19] != b'.' || !bytes[20..bytes.len() - 1].iter().all(u8::is_ascii_digit)) {
        return None;
    }
    let number = |from: usize, to: usize| -> Option<i64> {
        let part = &text[from..to];
        if part.bytes().all(|b| b.is_ascii_digit()) {
            part.parse().ok()
        } else {
            None
        }
    };
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    Some(days_from_civil(year, month, day) * DAY + hour * 3_600 + minute * 60 + second)
}

// ---------------------------------------------------------------------------
// Adding up
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Reply {
    time: i64,
    model: u8,
    input: u64,
    output: u64,
    cache_write: u64,
    cache_read: u64,
}

/// The moments the totals are measured from, in seconds since 1970 (UTC).
#[derive(Clone, Copy, Debug)]
struct Clock {
    now: i64,
    /// Local midnight today.
    today_start: i64,
    /// Local midnight six days ago.
    week_start: i64,
}

/// Every reply of the last week, once each.
#[derive(Default)]
struct Ledger {
    replies: HashMap<u64, Reply>,
    /// Model names seen; replies refer to them by position.
    models: Vec<String>,
    /// True once a reply had to be left out because of a limit.
    full: bool,
}

impl Ledger {
    fn model_index(&mut self, name: &str) -> u8 {
        if let Some(index) = self.models.iter().position(|model| model == name) {
            return index as u8;
        }
        // Past the limit, further names are counted together.
        let name = if self.models.len() >= MAX_MODEL_NAMES { OTHER } else { name };
        match self.models.iter().position(|model| model == name) {
            Some(index) => index as u8,
            None => {
                // At most MAX_MODEL_NAMES + 1 entries, which fits in a u8.
                self.models.push(name.to_string());
                (self.models.len() - 1) as u8
            }
        }
    }

    /// Adds one reply, or updates it if it was seen before. Replies older
    /// than `oldest` are ignored.
    fn add(&mut self, record: Record, oldest: i64) {
        if record.time < oldest {
            return;
        }
        if let Some(known) = self.replies.get_mut(&record.key) {
            // The same reply logged again: keep the fullest numbers (a later
            // copy is sometimes all zeros).
            known.input = known.input.max(record.input);
            known.output = known.output.max(record.output);
            known.cache_write = known.cache_write.max(record.cache_write);
            known.cache_read = known.cache_read.max(record.cache_read);
            return;
        }
        if self.replies.len() >= MAX_REPLIES {
            self.full = true;
            return;
        }
        let model = self.model_index(&record.model);
        self.replies.insert(
            record.key,
            Reply {
                time: record.time,
                model,
                input: record.input,
                output: record.output,
                cache_write: record.cache_write,
                cache_read: record.cache_read,
            },
        );
    }

    /// Drops replies older than `oldest`, and model names no reply uses any more.
    fn forget_before(&mut self, oldest: i64) {
        self.replies.retain(|_, reply| reply.time >= oldest);

        let mut used = vec![false; self.models.len()];
        for reply in self.replies.values() {
            if let Some(slot) = used.get_mut(reply.model as usize) {
                *slot = true;
            }
        }
        if used.iter().all(|in_use| *in_use) {
            return;
        }
        let mut moved_to = vec![0u8; self.models.len()];
        let mut kept = Vec::new();
        for (index, name) in self.models.drain(..).enumerate() {
            if used[index] {
                moved_to[index] = kept.len() as u8;
                kept.push(name);
            }
        }
        self.models = kept;
        for reply in self.replies.values_mut() {
            reply.model = moved_to.get(reply.model as usize).copied().unwrap_or(0);
        }
    }

    fn summary(&self, clock: Clock) -> ClaudeCodeUsage {
        let hour_start = clock.now - 3_600;
        let mut usage = ClaudeCodeUsage::default();
        let mut per_model = vec![Tokens::default(); self.models.len()];
        let mut newest: Option<i64> = None;

        for reply in self.replies.values() {
            // A time in the future means a wrong clock somewhere: leave it out.
            if reply.time < clock.week_start || reply.time > clock.now + 300 {
                continue;
            }
            usage.week.add(reply);
            newest = Some(newest.map_or(reply.time, |time| time.max(reply.time)));
            if reply.time >= clock.today_start {
                usage.today.add(reply);
                if let Some(tokens) = per_model.get_mut(reply.model as usize) {
                    tokens.add(reply);
                }
            }
            if reply.time >= hour_start {
                usage.last_hour.add(reply);
            }
        }

        let mut models: Vec<ModelTokens> = self
            .models
            .iter()
            .zip(per_model)
            .filter(|(_, tokens)| tokens.replies > 0)
            .map(|(model, tokens)| ModelTokens { model: model.clone(), tokens })
            .collect();
        models.sort_by(|a, b| b.tokens.total.cmp(&a.tokens.total).then_with(|| a.model.cmp(&b.model)));

        // The largest few by name, everything else together.
        let mut other = Tokens::default();
        let mut shown = Vec::new();
        for entry in models {
            if entry.model == OTHER || shown.len() >= MODELS_SHOWN {
                other.merge(&entry.tokens);
            } else {
                shown.push(entry);
            }
        }
        if other.replies > 0 {
            shown.push(ModelTokens { model: OTHER.to_string(), tokens: other });
        }
        usage.models_today = shown;
        usage.seconds_since_last_reply = newest.map(|time| (clock.now - time).max(0) as u64);
        usage
    }
}

// ---------------------------------------------------------------------------
// Reading the files
// ---------------------------------------------------------------------------

/// What a file looked like when it was last opened.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    length: u64,
    modified: i64,
    created: i64,
}

fn seconds(time: SystemTime) -> i64 {
    time.duration_since(UNIX_EPOCH).map(|elapsed| elapsed.as_secs() as i64).unwrap_or(0)
}

/// Opens a log for reading, and only if it is an ordinary file. A link is
/// opened as the link itself (never its target) and then refused, so the
/// check and the open cannot disagree.
fn open_plain(path: &Path) -> io::Result<(File, Stamp)> {
    let mut options = OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
        options.custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
    }
    let file = options.open(path)?;
    // Describes what was actually opened, not what the name points to now.
    let info = file.metadata()?;
    if !info.is_file() || info.file_type().is_symlink() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not an ordinary file"));
    }
    let stamp = Stamp {
        length: info.len(),
        modified: info.modified().map(seconds).unwrap_or(0),
        created: info.created().map(seconds).unwrap_or(0),
    };
    Ok((file, stamp))
}

/// Where reading a file has got to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Place {
    /// Bytes dealt with so far.
    offset: u64,
    /// True while in the middle of a line too long to keep.
    skipping: bool,
}

/// Reads the complete lines of `file` after `place`, handing each to
/// `handle`, until the end of the file or `deadline`. Returns where to carry
/// on next time, and whether the end was reached. A last line with no line
/// break yet (still being written) is left for next time.
fn read_new_lines(
    mut file: File,
    length: u64,
    mut place: Place,
    deadline: Instant,
    mut handle: impl FnMut(&[u8]),
) -> io::Result<(Place, bool)> {
    // Shorter than what was already read: the file was replaced. Start again;
    // replies are counted by id, so reading one twice changes nothing.
    if length < place.offset {
        place = Place::default();
    }
    if length == place.offset {
        return Ok((place, true));
    }
    file.seek(SeekFrom::Start(place.offset))?;
    let mut reader = BufReader::with_capacity(256 * 1024, file);
    let mut line = Vec::new();

    loop {
        if Instant::now() >= deadline {
            return Ok((place, false));
        }
        if place.skipping {
            // Pass over the rest of an over-long line, a piece at a time.
            let available = reader.fill_buf()?;
            if available.is_empty() {
                return Ok((place, true));
            }
            match available.iter().position(|byte| *byte == b'\n') {
                Some(at) => {
                    reader.consume(at + 1);
                    place.offset += at as u64 + 1;
                    place.skipping = false;
                }
                None => {
                    let all = available.len();
                    reader.consume(all);
                    place.offset += all as u64;
                }
            }
            continue;
        }

        line.clear();
        let read = (&mut reader).take(MAX_LINE_BYTES as u64 + 1).read_until(b'\n', &mut line)?;
        if read == 0 {
            return Ok((place, true));
        }
        if line.last() == Some(&b'\n') {
            place.offset += read as u64;
            handle(&line[..read - 1]);
        } else if read <= MAX_LINE_BYTES {
            // The end of the file in the middle of a line.
            return Ok((place, true));
        } else {
            // Too long to keep: what was read counts as dealt with.
            place.offset += read as u64;
            place.skipping = true;
        }
    }
}

/// A log file found in the folder.
struct Found {
    path: PathBuf,
    modified: i64,
}

/// What a search of the folder gave.
struct Search {
    logs: Vec<Found>,
    /// False if a limit stopped it early.
    finished: bool,
}

/// Lists a folder's real files and folders: links and junctions are left
/// out, so nothing placed in the log folder can lead the reader elsewhere.
/// `budget` is how many more entries may be looked at in this search.
fn plain_entries(folder: &Path, budget: &mut usize) -> Vec<(PathBuf, bool)> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut plain = Vec::new();
    for entry in entries.flatten() {
        if *budget == 0 {
            break;
        }
        *budget -= 1;
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if !kind.is_symlink() {
            plain.push((entry.path(), kind.is_dir()));
        }
    }
    plain
}

fn is_log(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension.eq_ignore_ascii_case("jsonl"))
}

/// True for a real folder (not a link or junction to one).
fn is_plain_folder(path: &Path) -> bool {
    fs::symlink_metadata(path).map(|info| info.is_dir() && !info.file_type().is_symlink()).unwrap_or(false)
}

/// The log files changed since `oldest`, newest first. Claude Code's layout:
///
/// ```text
/// projects\<project>\<session>.jsonl
/// projects\<project>\<session>\subagents\<agent>.jsonl
/// ```
///
/// Only these two places are looked at; other folders (saved tool output,
/// notes) are never opened. `turn` changes which project is looked at first,
/// so that a search cut short by its limits does not always miss the same ones.
fn find_logs(root: &Path, oldest: i64, deadline: Instant, turn: usize) -> Search {
    let mut budget = MAX_FOLDER_ENTRIES;
    let mut logs = Vec::new();
    let consider = |path: PathBuf, logs: &mut Vec<Found>| {
        if !is_log(&path) {
            return;
        }
        // `symlink_metadata` describes the entry itself, never a link's target.
        let Ok(info) = fs::symlink_metadata(&path) else {
            return;
        };
        if !info.is_file() {
            return;
        }
        let modified = info.modified().map(seconds).unwrap_or(0);
        if modified >= oldest {
            logs.push(Found { path, modified });
        }
    };

    let mut projects: Vec<PathBuf> =
        plain_entries(root, &mut budget).into_iter().filter(|(_, is_folder)| *is_folder).map(|(path, _)| path).collect();
    projects.sort();
    if !projects.is_empty() {
        let first = turn % projects.len();
        projects.rotate_left(first);
    }

    let mut finished = true;
    'search: for project in projects {
        for (entry, is_folder) in plain_entries(&project, &mut budget) {
            if budget == 0 || Instant::now() >= deadline {
                finished = false;
                break 'search;
            }
            if !is_folder {
                consider(entry, &mut logs);
                continue;
            }
            let subagents = entry.join("subagents");
            if !is_plain_folder(&subagents) {
                continue;
            }
            for (agent_log, is_folder) in plain_entries(&subagents, &mut budget) {
                if !is_folder {
                    consider(agent_log, &mut logs);
                }
            }
        }
    }
    finished &= budget > 0;

    logs.sort_by(|a, b| b.modified.cmp(&a.modified).then_with(|| a.path.cmp(&b.path)));
    if logs.len() > MAX_FILES {
        logs.truncate(MAX_FILES);
        finished = false;
    }
    Search { logs, finished }
}

/// A log file being followed.
struct Tracked {
    path: PathBuf,
    place: Place,
    /// What the file looked like when it was last read.
    stamp: Option<Stamp>,
    /// True once it has been read to its end at least once.
    read_to_end: bool,
    /// When to look at it again.
    next_look: Instant,
}

#[derive(Default)]
struct Reader {
    ledger: Ledger,
    /// The files being followed, most recently changed first.
    files: Vec<Tracked>,
    /// Where to carry on if the last refresh ran out of time.
    cursor: usize,
    last_search: Option<Instant>,
    searches: usize,
    /// True once a search of the folder has run to its end.
    searched_fully: bool,
    /// True if the last search was cut short by a limit.
    search_cut_short: bool,
    /// The clock at the last refresh, to notice when it is changed.
    last_now: Option<i64>,
    /// When the numbers were last asked for.
    last_used: Option<Instant>,
}

impl Reader {
    /// Reads what is new in `root`, for at most about `TIME_PER_REFRESH`.
    fn refresh(&mut self, root: &Path, clock: Clock) -> ClaudeCodeUsage {
        // The clock was set back, or jumped: what was kept or dropped by the
        // old clock may be wrong, so start again from the files.
        if self.last_now.is_some_and(|last| clock.now < last - 300 || clock.now > last + DAY) {
            *self = Reader::default();
        }
        self.last_now = Some(clock.now);

        if !is_plain_folder(root) {
            *self = Reader::default();
            return ClaudeCodeUsage::default();
        }

        // A day's slack on the file dates, so nothing near the edge is missed.
        let oldest_reply = clock.week_start;
        let oldest_file = oldest_reply - DAY;
        let started = Instant::now();
        let deadline = started + TIME_PER_REFRESH;

        if self.last_search.is_none_or(|last| started.duration_since(last) >= SEARCH_EVERY) {
            let search = find_logs(root, oldest_file, started + TIME_PER_SEARCH, self.searches);
            self.searches = self.searches.wrapping_add(1);
            self.last_search = Some(started);
            self.searched_fully |= search.finished;
            self.search_cut_short = !search.finished;
            self.follow(search, started);
        }
        self.ledger.forget_before(oldest_reply);
        self.read_files(deadline, clock.now, oldest_reply);

        let mut usage = self.ledger.summary(clock);
        usage.found = true;
        usage.complete = self.searched_fully && self.files.iter().all(|file| file.read_to_end);
        usage.partial = self.search_cut_short || self.ledger.full;
        usage
    }

    /// Takes the result of a search as the list of files to follow, keeping
    /// the place reached in the ones already known.
    fn follow(&mut self, search: Search, now: Instant) {
        let mut known: HashMap<PathBuf, Tracked> = self.files.drain(..).map(|file| (file.path.clone(), file)).collect();
        for found in search.logs {
            let tracked = known.remove(&found.path).unwrap_or(Tracked {
                path: found.path,
                place: Place::default(),
                stamp: None,
                read_to_end: false,
                next_look: now,
            });
            self.files.push(tracked);
        }
        if !search.finished {
            // The search did not see everything: files it did not reach are
            // not assumed gone.
            let mut rest: Vec<Tracked> = known.into_values().collect();
            rest.sort_by(|a, b| a.path.cmp(&b.path));
            let room = MAX_FILES.saturating_sub(self.files.len());
            self.files.extend(rest.into_iter().take(room));
        }
        self.cursor = 0;
    }

    /// Reads what is new in the followed files, starting where the last
    /// refresh stopped, until `deadline`.
    fn read_files(&mut self, deadline: Instant, now: i64, oldest_reply: i64) {
        let count = self.files.len();
        let start = if self.cursor < count { self.cursor } else { 0 };
        self.cursor = 0;

        for step in 0..count {
            let index = (start + step) % count;
            let moment = Instant::now();
            if moment >= deadline {
                self.cursor = index;
                return;
            }
            let file = &mut self.files[index];
            if file.next_look > moment {
                continue;
            }
            // Unreadable right now (locked, removed, not an ordinary file):
            // look again later. A removed file is dropped by the next search.
            file.next_look = moment + QUIET_FILE_EVERY;
            let Ok((handle, stamp)) = open_plain(&file.path) else {
                continue;
            };
            if file.stamp.is_some_and(|known| known.created != stamp.created) {
                // A different file under the same name: read it from the start.
                file.place = Place::default();
            }
            let unchanged = file.read_to_end && file.stamp == Some(stamp);
            let mut reached_end = true;
            if !unchanged {
                let ledger = &mut self.ledger;
                match read_new_lines(handle, stamp.length, file.place, deadline, |line| {
                    if let Some(record) = read_line(line) {
                        ledger.add(record, oldest_reply);
                    }
                }) {
                    Ok((place, end)) => {
                        file.place = place;
                        reached_end = end;
                        if end {
                            file.read_to_end = true;
                            file.stamp = Some(stamp);
                        }
                    }
                    Err(_) => continue,
                }
            }
            if !reached_end {
                // Out of time in the middle of this file: carry on with it.
                file.next_look = moment;
                self.cursor = index;
                return;
            }
            if now - stamp.modified <= BUSY_SECONDS {
                file.next_look = moment;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// What the rest of the app uses
// ---------------------------------------------------------------------------

/// The log folder inside `home`, if it is there and every part of the way to
/// it is a real folder (not a link or junction). The result is a full path
/// that Windows takes literally, so no file name in the folder can be read
/// as a device name or anything else special.
fn log_root(home: &Path) -> Option<PathBuf> {
    let mut path = home.to_path_buf();
    for part in LOG_FOLDER {
        path = path.join(part);
        if !is_plain_folder(&path) {
            return None;
        }
    }
    fs::canonicalize(&path).ok()
}

#[derive(Default)]
pub struct ClaudeUsageState(Mutex<Reader>);

impl ClaudeUsageState {
    fn reader(&self) -> std::sync::MutexGuard<'_, Reader> {
        self.0.lock().unwrap_or_else(|poisoned| {
            // A refresh failed half-way: what it left cannot be trusted.
            let mut reader = poisoned.into_inner();
            *reader = Reader::default();
            reader
        })
    }

    /// The current totals. `home` is the user's home folder.
    pub fn refresh(&self, home: &Path) -> ClaudeCodeUsage {
        let mut reader = self.reader();
        let Some(root) = log_root(home) else {
            *reader = Reader::default();
            return ClaudeCodeUsage::default();
        };
        let usage = reader.refresh(&root, clock());
        reader.last_used = Some(Instant::now());
        usage
    }

    /// Forgets everything that was read. Called when the usage window closes.
    pub fn clear(&self) {
        *self.reader() = Reader::default();
    }

    /// Forgets everything that was read if nothing has asked for the numbers
    /// for `idle` (the hover bubble reads them too, and has no "close").
    pub fn clear_if_unused_for(&self, idle: Duration) {
        let mut reader = self.reader();
        if reader.last_used.is_some_and(|last| last.elapsed() >= idle) {
            *reader = Reader::default();
        }
    }
}

fn clock() -> Clock {
    let now = seconds(SystemTime::now());
    let today_start = local_day_start(0).unwrap_or(now - now.rem_euclid(DAY));
    let week_start = local_day_start(DAYS_KEPT - 1).unwrap_or(today_start - (DAYS_KEPT - 1) * DAY);
    Clock { now, today_start, week_start }
}

/// The moment the local day began, `days_ago` days back, in seconds since
/// 1970. Asked of Windows for each day, so a clock change (summer time) in
/// between is accounted for.
#[cfg(windows)]
fn local_day_start(days_ago: i64) -> Option<i64> {
    use windows_sys::Win32::Foundation::SYSTEMTIME;
    use windows_sys::Win32::System::SystemInformation::GetLocalTime;
    use windows_sys::Win32::System::Time::TzSpecificLocalTimeToSystemTime;

    // SAFETY: an all-zero SYSTEMTIME is valid, and GetLocalTime only writes to it.
    let today = unsafe {
        let mut today: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut today);
        today
    };
    let day = days_from_civil(i64::from(today.wYear), i64::from(today.wMonth), i64::from(today.wDay)) - days_ago;
    let (year, month, day) = civil_from_days(day);
    let midnight = SYSTEMTIME {
        wYear: u16::try_from(year).ok()?,
        wMonth: month as u16,
        wDayOfWeek: 0,
        wDay: day as u16,
        wHour: 0,
        wMinute: 0,
        wSecond: 0,
        wMilliseconds: 0,
    };
    // SAFETY: both pointers are to valid SYSTEMTIME values that outlive the
    // call; a null time zone means "the current one".
    let utc = unsafe {
        let mut utc: SYSTEMTIME = std::mem::zeroed();
        if TzSpecificLocalTimeToSystemTime(std::ptr::null(), &midnight, &mut utc) == 0 {
            return None;
        }
        utc
    };
    Some(
        days_from_civil(i64::from(utc.wYear), i64::from(utc.wMonth), i64::from(utc.wDay)) * DAY
            + i64::from(utc.wHour) * 3_600
            + i64::from(utc.wMinute) * 60
            + i64::from(utc.wSecond),
    )
}

#[cfg(not(windows))]
fn local_day_start(_days_ago: i64) -> Option<i64> {
    None
}

#[cfg(test)]
#[path = "claude_usage_tests.rs"]
mod tests;
