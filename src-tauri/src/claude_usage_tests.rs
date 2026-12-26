//! Tests for claude_usage.rs. They use made-up log lines in temporary
//! folders; only the one marked `#[ignore]` touches the real log folder.

use super::*;
use std::io::Write;

const NOON: i64 = 1_798_027_200; // 2026-12-23T12:00:00Z
const MIDNIGHT: i64 = NOON - 12 * 3_600;

fn at(now: i64, today_start: i64) -> Clock {
    Clock { now, today_start, week_start: today_start - 6 * DAY }
}

/// A time in the form the logs use.
fn iso(time: i64) -> String {
    let (year, month, day) = civil_from_days(time.div_euclid(DAY));
    let rest = time.rem_euclid(DAY);
    format!("{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}.000Z", rest / 3_600, rest % 3_600 / 60, rest % 60)
}

fn line(id: &str, time: &str, model: &str, numbers: [u64; 4]) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"{time}","cwd":"C:\\secret\\place","message":{{"id":"{id}","model":"{model}","content":[{{"type":"text","text":"PRIVATE WORDS"}}],"usage":{{"input_tokens":{},"output_tokens":{},"cache_creation_input_tokens":{},"cache_read_input_tokens":{},"service_tier":"standard","iterations":[]}}}}}}"#,
        numbers[0], numbers[1], numbers[2], numbers[3]
    )
}

fn record(id: &str, time: i64, model: &str, numbers: [u64; 4]) -> Record {
    let text = line(id, "2026-12-23T12:00:00.000Z", model, numbers);
    Record { time, ..read_line(text.as_bytes()).unwrap() }
}

#[test]
fn times_are_read_exactly() {
    assert_eq!(parse_time("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(parse_time("2026-12-23T12:00:00.000Z"), Some(NOON));
    assert_eq!(parse_time("2026-12-23T12:00:00Z"), Some(NOON));
    assert_eq!(parse_time("2024-02-29T00:00:00.5Z"), Some(1_709_164_800));
    assert_eq!(parse_time("2000-03-01T00:00:00Z"), Some(951_868_800));
}

#[test]
fn dates_convert_both_ways() {
    for days in [-1, 0, 58, 59, 60, 365, 11_016, 11_017, 19_782, 20_810, 2_932_896] {
        let (year, month, day) = civil_from_days(days);
        assert_eq!(days_from_civil(year, month, day), days, "{year}-{month}-{day}");
    }
    assert_eq!(civil_from_days(20_810), (2026, 12, 23));
    assert_eq!(civil_from_days(19_782), (2024, 2, 29));
    assert_eq!(iso(NOON), "2026-12-23T12:00:00.000Z");
}

#[test]
fn odd_times_are_refused() {
    for text in [
        "",
        "yesterday",
        "2026-12-23",
        "2026-12-23T12:00:00",
        "2026-12-23T12:00:00+08:00",
        "2026-13-01T00:00:00Z",
        "2026-12-23T25:00:00Z",
        "2026-12-23 12:00:00Z",
        "2026-12-23T12:00:00.abcZ",
        "-026-12-23T12:00:00Z",
        "2026-12-23T12:00:00.00000000000000000000000000000Z",
        "２０２６-12-23T12:00:00Z",
    ] {
        assert_eq!(parse_time(text), None, "{text}");
    }
}

#[test]
fn a_reply_line_gives_numbers_and_nothing_else() {
    let text = line("msg_01", "2026-12-23T12:00:00.000Z", "claude-opus-5-5", [3, 500, 2_000, 340_000]);
    let record = read_line(text.as_bytes()).unwrap();
    assert_eq!(record.time, NOON);
    assert_eq!(record.model, "claude-opus-5-5");
    assert_eq!((record.input, record.output, record.cache_write, record.cache_read), (3, 500, 2_000, 340_000));
    // Nothing of the conversation, the folder name or the id is in what is kept.
    let kept = format!("{record:?}");
    assert!(!kept.contains("PRIVATE") && !kept.contains("secret") && !kept.contains("msg_01"));
    // Windows line endings make no difference.
    assert_eq!(read_line(format!("{text}\r").as_bytes()), Some(record));
}

#[test]
fn other_lines_are_skipped() {
    let no_usage = r#"{"type":"user","timestamp":"2026-12-23T12:00:00.000Z","message":{"role":"user","content":"hello \"input_tokens\" 5"}}"#;
    let no_id = r#"{"timestamp":"2026-12-23T12:00:00.000Z","message":{"model":"m","usage":{"input_tokens":1}}}"#;
    let no_time = r#"{"message":{"id":"a","model":"m","usage":{"input_tokens":1}}}"#;
    let negative = r#"{"timestamp":"2026-12-23T12:00:00.000Z","message":{"id":"a","model":"m","usage":{"input_tokens":-5}}}"#;
    let text_number = r#"{"timestamp":"2026-12-23T12:00:00.000Z","message":{"id":"a","model":"m","usage":{"input_tokens":"9"}}}"#;
    let too_big = r#"{"timestamp":"2026-12-23T12:00:00.000Z","message":{"id":"a","model":"m","usage":{"input_tokens":99999999999999999999999999}}}"#;
    let twice = r#"{"timestamp":"2026-12-23T12:00:00.000Z","message":{"id":"a","model":"m","usage":{"input_tokens":1,"input_tokens":2}}}"#;
    let synthetic = line("msg_02", "2026-12-23T12:00:00.000Z", "<synthetic>", [0, 0, 0, 0]);
    for text in [
        no_usage,
        no_id,
        no_time,
        negative,
        text_number,
        too_big,
        twice,
        synthetic.as_str(),
        "",
        "not json \"input_tokens\"",
        "[1,2]",
    ] {
        assert!(read_line(text.as_bytes()).is_none(), "{text}");
    }
}

#[test]
fn deeply_nested_content_does_no_harm() {
    // 50,000 brackets deep in a part of the line this app does not look at.
    let deep = format!(
        r#"{{"timestamp":"2026-12-23T12:00:00.000Z","x":{}1{},"message":{{"id":"a","model":"m","usage":{{"input_tokens":1}}}}}}"#,
        "[".repeat(50_000),
        "]".repeat(50_000)
    );
    // Whether the parser accepts or refuses it, it must come back.
    let _ = read_line(deep.as_bytes());
}

#[test]
fn a_strange_model_name_is_not_shown_as_written() {
    assert_eq!(tidy_model("claude-opus-5-5").as_deref(), Some("claude-opus-5-5"));
    assert_eq!(tidy_model("<script>alert(1)</script>"), None);
    assert_eq!(tidy_model("a b").as_deref(), Some("other"));
    assert_eq!(tidy_model("").as_deref(), Some("other"));
    assert_eq!(tidy_model(&"x".repeat(200)).as_deref(), Some("other"));
}

#[test]
fn a_reply_logged_twice_is_counted_once() {
    let mut ledger = Ledger::default();
    ledger.add(record("msg_a", NOON, "opus", [2, 100, 10, 1_000]), 0);
    ledger.add(record("msg_a", NOON, "opus", [2, 100, 10, 1_000]), 0);
    // A later copy with zeros must not wipe the numbers, nor add to them.
    ledger.add(record("msg_a", NOON, "opus", [0, 0, 0, 0]), 0);
    ledger.add(record("msg_b", NOON, "opus", [1, 50, 0, 2_000]), 0);

    let usage = ledger.summary(at(NOON + 10, MIDNIGHT));
    assert_eq!(usage.today.replies, 2);
    assert_eq!(usage.today.input, 3);
    assert_eq!(usage.today.output, 150);
    assert_eq!(usage.today.cache_write, 10);
    assert_eq!(usage.today.cache_read, 3_000);
    assert_eq!(usage.today.total, 3_163);
}

#[test]
fn totals_are_split_by_hour_day_and_week() {
    let mut ledger = Ledger::default();
    let oldest = MIDNIGHT - 6 * DAY;
    let now = NOON;
    ledger.add(record("now", now - 60, "opus", [1, 10, 0, 0]), oldest);
    ledger.add(record("morning", MIDNIGHT + 3_600, "sonnet", [1, 20, 0, 0]), oldest);
    ledger.add(record("yesterday", MIDNIGHT - 60, "opus", [1, 40, 0, 0]), oldest);
    ledger.add(record("six-days", oldest + 60, "opus", [1, 80, 0, 0]), oldest);
    ledger.add(record("too-old", oldest - 60, "opus", [1, 160, 0, 0]), oldest);
    ledger.add(record("future", now + 86_400, "opus", [1, 320, 0, 0]), oldest);

    let usage = ledger.summary(at(now, MIDNIGHT));
    assert_eq!((usage.last_hour.replies, usage.last_hour.output), (1, 10));
    assert_eq!((usage.today.replies, usage.today.output), (2, 30));
    assert_eq!((usage.week.replies, usage.week.output), (4, 150));
    assert_eq!(usage.seconds_since_last_reply, Some(60));
    // Today per model, largest first.
    let models: Vec<_> = usage.models_today.iter().map(|m| (m.model.as_str(), m.tokens.output)).collect();
    assert_eq!(models, [("sonnet", 20), ("opus", 10)]);

    // A reply dated ahead of a wrong clock is counted once the clock is right.
    let later = ledger.summary(at(now + 86_400, MIDNIGHT + 86_400));
    assert_eq!((later.today.replies, later.today.output), (1, 320));
}

#[test]
fn huge_numbers_do_not_overflow() {
    let mut ledger = Ledger::default();
    ledger.add(record("a", NOON, "opus", [u64::MAX, u64::MAX, u64::MAX, u64::MAX]), 0);
    ledger.add(record("b", NOON, "opus", [u64::MAX, 1, 1, 1]), 0);
    let usage = ledger.summary(at(NOON, MIDNIGHT));
    assert_eq!(usage.today.total, u64::MAX);
    assert_eq!(usage.today.input, u64::MAX);
}

#[test]
fn many_model_names_are_grouped_without_losing_a_reply() {
    let mut ledger = Ledger::default();
    for n in 0..600u64 {
        // Later models are larger, so the first ones are not the ones shown.
        ledger.add(record(&format!("id{n}"), NOON, &format!("model-{n:03}"), [1, n + 1, 0, 0]), 0);
    }
    assert!(ledger.models.len() <= MAX_MODEL_NAMES + 1);
    let usage = ledger.summary(at(NOON, MIDNIGHT));
    assert_eq!(usage.today.replies, 600);
    assert_eq!(usage.models_today.len(), MODELS_SHOWN + 1);
    assert_eq!(usage.models_today.last().unwrap().model, "other");
    assert_eq!(usage.models_today.iter().map(|m| m.tokens.replies).sum::<u64>(), 600);
    assert_eq!(usage.models_today.iter().map(|m| m.tokens.output).sum::<u64>(), usage.today.output);
    // A model keeps its own name and numbers however many came after it.
    assert!(usage.models_today.iter().any(|m| m.model == "model-199" && m.tokens.output == 200));
}

#[test]
fn names_no_longer_used_are_forgotten() {
    let mut ledger = Ledger::default();
    ledger.add(record("old1", NOON - 10 * DAY, "retired-a", [1, 1, 0, 0]), 0);
    ledger.add(record("new1", NOON, "current", [1, 5, 0, 0]), 0);
    ledger.add(record("old2", NOON - 10 * DAY, "retired-b", [1, 1, 0, 0]), 0);
    ledger.add(record("new2", NOON, "newest", [1, 7, 0, 0]), 0);
    ledger.forget_before(MIDNIGHT - 6 * DAY);
    assert_eq!(ledger.models, ["current", "newest"]);
    let usage = ledger.summary(at(NOON, MIDNIGHT));
    let models: Vec<_> = usage.models_today.iter().map(|m| (m.model.as_str(), m.tokens.output)).collect();
    assert_eq!(models, [("newest", 7), ("current", 5)]);
}

/// A folder of its own for one test, removed afterwards.
struct TestFolder(PathBuf);

impl TestFolder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("baymax-usage-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        TestFolder(path)
    }

    fn write(&self, relative: &str, text: &str) -> PathBuf {
        let path = self.0.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, text).unwrap();
        path
    }

    /// The folder's "projects" folder as the app would address it.
    fn log_root(&self) -> PathBuf {
        fs::canonicalize(self.0.join("projects")).unwrap()
    }
}

impl Drop for TestFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn far_deadline() -> Instant {
    Instant::now() + Duration::from_secs(30)
}

/// Reads what is new in `path`, collecting the lines as text.
fn read(path: &Path, place: Place, deadline: Instant) -> (Vec<String>, Place, bool) {
    let (file, stamp) = open_plain(path).unwrap();
    let mut seen = Vec::new();
    let (place, end) =
        read_new_lines(file, stamp.length, place, deadline, |l| seen.push(String::from_utf8_lossy(l).into_owned())).unwrap();
    (seen, place, end)
}

fn append(path: &Path, text: &[u8]) {
    fs::OpenOptions::new().append(true).open(path).unwrap().write_all(text).unwrap();
}

#[test]
fn only_new_complete_lines_are_read() {
    let folder = TestFolder::new("lines");
    let path = folder.write("a.jsonl", "one\ntwo\nthr");
    let (seen, place, end) = read(&path, Place::default(), far_deadline());
    assert_eq!((seen, place.offset, end), (vec!["one".to_string(), "two".to_string()], 8, true));

    // The unfinished line is completed and another is added.
    append(&path, b"ee\nfour\n");
    let (seen, place, _) = read(&path, place, far_deadline());
    assert_eq!((seen, place.offset), (vec!["three".to_string(), "four".to_string()], 19));

    // Nothing new: nothing read.
    let (seen, place, _) = read(&path, place, far_deadline());
    assert_eq!((seen.len(), place.offset), (0, 19));

    // Replaced by a shorter file: read again from the start.
    fs::write(&path, "new\n").unwrap();
    let (seen, place, _) = read(&path, place, far_deadline());
    assert_eq!((seen, place.offset), (vec!["new".to_string()], 4));
}

#[test]
fn an_enormous_line_is_passed_over() {
    let folder = TestFolder::new("long");
    let mut text = "before\n".to_string();
    text.push_str(&"x".repeat(MAX_LINE_BYTES + 1_000));
    text.push_str("\nafter\n");
    let path = folder.write("a.jsonl", &text);
    let (seen, place, end) = read(&path, Place::default(), far_deadline());
    assert_eq!(seen, ["before", "after"]);
    assert_eq!(place, Place { offset: text.len() as u64, skipping: false });
    assert!(end);
}

#[test]
fn an_enormous_unfinished_line_is_read_only_once() {
    let folder = TestFolder::new("tail");
    let mut text = "before\n".to_string();
    text.push_str(&"x".repeat(MAX_LINE_BYTES + 1_000));
    let path = folder.write("a.jsonl", &text);

    // The whole file counts as dealt with, although its last line has no end yet.
    let (seen, place, end) = read(&path, Place::default(), far_deadline());
    assert_eq!(seen, ["before"]);
    assert_eq!(place, Place { offset: text.len() as u64, skipping: true });
    assert!(end);

    // More of the same line, then its end, then an ordinary line.
    append(&path, b"yyyy");
    let (seen, place, _) = read(&path, place, far_deadline());
    assert_eq!((seen.len(), place), (0, Place { offset: text.len() as u64 + 4, skipping: true }));
    append(&path, b"zz\nafter\n");
    let (seen, place, _) = read(&path, place, far_deadline());
    assert_eq!(seen, ["after"]);
    assert_eq!(place, Place { offset: text.len() as u64 + 4 + 9, skipping: false });
}

#[test]
fn a_passed_deadline_stops_the_reading_and_keeps_its_place() {
    let folder = TestFolder::new("deadline");
    let path = folder.write("a.jsonl", "one\ntwo\n");
    let (seen, place, end) = read(&path, Place::default(), Instant::now());
    assert_eq!((seen.len(), place, end), (0, Place::default(), false));
    // Also in the middle of passing over a long line.
    let skipping = Place { offset: 2, skipping: true };
    let (seen, place, end) = read(&path, skipping, Instant::now());
    assert_eq!((seen.len(), place, end), (0, skipping, false));
    // With time, the rest of that line is passed over and the next one read.
    let (seen, place, end) = read(&path, skipping, far_deadline());
    assert_eq!((seen, place.offset, end), (vec!["two".to_string()], 8, true));
}

/// The real clock, with "today" starting two hours ago.
fn real_clock() -> Clock {
    let now = seconds(SystemTime::now());
    at(now, now - 7_200)
}

#[test]
fn the_folder_is_read_in_claude_codes_layout_only() {
    let folder = TestFolder::new("layout");
    let clock = real_clock();
    let time = iso(clock.now - 3_000);
    let reply = |id: &str, model: &str, output: u64| line(id, &time, model, [1, output, 0, 0]);
    folder.write("projects/app/s1.jsonl", &format!("{}\n", reply("m1", "opus", 10)));
    folder.write("projects/app/s1/subagents/agent.jsonl", &format!("{}\r\n", reply("m2", "haiku", 20)));
    // The same reply again in a resumed session's file.
    folder.write("projects/app/s2.jsonl", &format!("{}\n{}\n", reply("m1", "opus", 10), reply("m3", "opus", 40)));
    // Places and files that must not be read.
    folder.write("projects/app/s1/tool-results/out.jsonl", &format!("{}\n", reply("x1", "opus", 1_000)));
    folder.write("projects/app/notes.txt", &format!("{}\n", reply("x2", "opus", 1_000)));
    folder.write("projects/stray.jsonl", &format!("{}\n", reply("x3", "opus", 1_000)));
    folder.write("projects/app/s1/subagents/deeper/a.jsonl", &format!("{}\n", reply("x4", "opus", 1_000)));

    let root = folder.log_root();
    let mut reader = Reader::default();
    let usage = reader.refresh(&root, clock);
    assert!(usage.found && usage.complete && !usage.partial);
    assert_eq!((usage.today.replies, usage.today.output), (3, 70));
    assert_eq!(reader.files.len(), 3);

    // A reply added to a file shows up at the next refresh.
    let newer = line("m4", &iso(clock.now - 30), "opus", [1, 80, 0, 0]);
    append(&folder.0.join("projects/app/s2.jsonl"), format!("{newer}\n").as_bytes());
    let usage = reader.refresh(&root, clock);
    assert_eq!((usage.today.replies, usage.today.output), (4, 150));
    assert_eq!(usage.seconds_since_last_reply, Some(30));
    assert_eq!((usage.last_hour.replies, usage.last_hour.output), (4, 150));
}

#[test]
fn a_changed_clock_does_not_lose_replies() {
    let folder = TestFolder::new("clock");
    let clock = real_clock();
    folder.write("projects/app/s1.jsonl", &format!("{}\n", line("m1", &iso(clock.now - 600), "opus", [1, 10, 0, 0])));
    let root = folder.log_root();
    let mut reader = Reader::default();
    assert_eq!(reader.refresh(&root, clock).today.replies, 1);

    // The clock jumps forty days ahead: nothing is from "this week" any more.
    let ahead = at(clock.now + 40 * DAY, clock.today_start + 40 * DAY);
    assert_eq!(reader.refresh(&root, ahead).week.replies, 0);

    // Set right again: the reply is back, read again from the file.
    let usage = reader.refresh(&root, clock);
    assert_eq!((usage.today.replies, usage.today.output), (1, 10));
}

#[test]
fn a_missing_folder_reports_not_found() {
    let folder = TestFolder::new("missing");
    let mut reader = Reader::default();
    let usage = reader.refresh(&folder.0.join("nothing-here"), at(NOON, MIDNIGHT));
    assert!(!usage.found);
    assert_eq!(usage.week, Tokens::default());
    assert_eq!(log_root(&folder.0), None);
}

#[test]
fn the_folder_is_found_inside_the_home_folder() {
    let folder = TestFolder::new("home");
    folder.write(".claude/projects/app/s1.jsonl", "");
    let root = log_root(&folder.0).unwrap();
    assert!(root.ends_with(Path::new(".claude").join("projects")));
    assert!(root.is_absolute());
}

#[test]
fn many_files_are_all_reached() {
    let folder = TestFolder::new("many");
    let clock = real_clock();
    let time = iso(clock.now - 60);
    for n in 0..40 {
        let text = format!("{}\n", line(&format!("m{n}"), &time, "opus", [1, 1, 0, 0]));
        folder.write(&format!("projects/p{}/s{n}.jsonl", n % 4), &text);
    }
    let root = folder.log_root();
    let mut reader = Reader::default();
    let mut usage = reader.refresh(&root, clock);
    for _ in 0..50 {
        if usage.complete {
            break;
        }
        usage = reader.refresh(&root, clock);
    }
    assert!(usage.complete);
    assert_eq!(usage.today.replies, 40);
}

/// Makes `link` a junction to `target`. False if this PC would not allow it.
#[cfg(windows)]
fn junction(link: &Path, target: &Path) -> bool {
    std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}

#[cfg(windows)]
#[test]
fn links_out_of_the_folder_are_not_followed() {
    let folder = TestFolder::new("links");
    let clock = real_clock();
    let time = iso(clock.now - 60);
    let leak = |id: &str| format!("{}\n", line(id, &time, "opus", [1, 999, 0, 0]));
    folder.write("outside/secret/s9.jsonl", &leak("leak1"));
    folder.write("outside/agents/a.jsonl", &leak("leak2"));
    folder.write("projects/app/s1.jsonl", &format!("{}\n", line("m1", &time, "opus", [1, 10, 0, 0])));
    folder.write("projects/app/s1/keep.txt", "");

    // Junctions inside the log folder pointing at folders outside it:
    // one as a project, one as a session's "subagents" folder.
    let as_project = folder.0.join("projects").join("linked");
    let as_subagents = folder.0.join("projects").join("app").join("s1").join("subagents");
    let made = junction(&as_project, &folder.0.join("outside").join("secret"))
        && junction(&as_subagents, &folder.0.join("outside").join("agents"));
    assert!(made, "could not create junctions for the test");

    let mut reader = Reader::default();
    let usage = reader.refresh(&folder.log_root(), clock);
    // Remove the junctions themselves before the folder is cleaned up.
    let _ = fs::remove_dir(&as_project);
    let _ = fs::remove_dir(&as_subagents);
    assert_eq!((usage.today.replies, usage.today.output), (1, 10));
}

#[cfg(windows)]
#[test]
fn a_link_in_place_of_the_folder_itself_is_refused() {
    let folder = TestFolder::new("rootlink");
    let time = iso(seconds(SystemTime::now()) - 60);
    folder.write("elsewhere/projects/app/s1.jsonl", &format!("{}\n", line("m1", &time, "opus", [1, 10, 0, 0])));

    // "<home>\.claude" is a junction to another folder.
    fs::create_dir_all(folder.0.join("home1")).unwrap();
    let dot_claude = folder.0.join("home1").join(".claude");
    assert!(junction(&dot_claude, &folder.0.join("elsewhere")));
    let refused_first = log_root(&folder.0.join("home1"));
    let _ = fs::remove_dir(&dot_claude);

    // "<home>\.claude\projects" is a junction to another folder.
    fs::create_dir_all(folder.0.join("home2").join(".claude")).unwrap();
    let projects = folder.0.join("home2").join(".claude").join("projects");
    assert!(junction(&projects, &folder.0.join("elsewhere").join("projects")));
    let refused_second = log_root(&folder.0.join("home2"));
    let _ = fs::remove_dir(&projects);

    assert_eq!((refused_first, refused_second), (None, None));
}

#[cfg(windows)]
#[test]
fn a_link_to_a_file_is_not_opened() {
    let folder = TestFolder::new("filelink");
    let real = folder.write("outside/real.jsonl", "secret\n");
    assert!(open_plain(&real).is_ok());
    assert!(open_plain(&folder.0).is_err(), "a folder is not a log");

    let link = folder.0.join("link.jsonl");
    // Needs Developer Mode or administrator rights; without them the link
    // cannot exist, so there is nothing to open.
    if std::os::windows::fs::symlink_file(&real, &link).is_err() {
        eprintln!("file links are not allowed for this user; that part was skipped");
        return;
    }
    assert!(open_plain(&link).is_err());
}

/// Reads this PC's real Claude Code logs and prints the totals (numbers
/// only), to compare with an independent count. Run by hand:
/// `cargo test --release the_real_folder -- --ignored --nocapture`
#[test]
#[ignore = "reads the real log folder of whoever runs it"]
fn the_real_folder_can_be_read() {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")) else {
        return;
    };
    let Some(root) = log_root(Path::new(&home)) else {
        println!("no log folder");
        return;
    };
    let clock = clock();
    let mut reader = Reader::default();
    let started = Instant::now();
    let mut refreshes = 0;
    let mut longest = Duration::ZERO;
    let usage = loop {
        refreshes += 1;
        let before = Instant::now();
        let usage = reader.refresh(&root, clock);
        longest = longest.max(before.elapsed());
        if !usage.found || usage.complete || refreshes > 2_000 {
            break usage;
        }
    };
    println!(
        "found {} complete {} partial {} refreshes {refreshes} seconds {:.2} longest refresh {:.0} ms files {}",
        usage.found,
        usage.complete,
        usage.partial,
        started.elapsed().as_secs_f32(),
        longest.as_secs_f32() * 1000.0,
        reader.files.len()
    );
    for (name, tokens) in [("hour", usage.last_hour), ("today", usage.today), ("week", usage.week)] {
        println!(
            "{name}: replies {} input {} output {} cache_write {} cache_read {} total {}",
            tokens.replies, tokens.input, tokens.output, tokens.cache_write, tokens.cache_read, tokens.total
        );
    }
    for model in &usage.models_today {
        println!("model {}: replies {} total {}", model.model, model.tokens.replies, model.tokens.total);
    }
    let again = Instant::now();
    reader.refresh(&root, clock);
    println!("a later refresh took {:.1} ms", again.elapsed().as_secs_f32() * 1000.0);
}
