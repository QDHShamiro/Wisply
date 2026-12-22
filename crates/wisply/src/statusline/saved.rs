//! What Wisply kept out of this Claude session: the tokens of tool output it cut, stubbed or dropped, and the steps
//! Spark saved by placing a missed click by meaning, both from the squeeze log. Each look reads only the rows added
//! since the last one, so the line stays quick on a long log.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::config;
use super::render::paint;

/// The acts of the squeeze log that keep characters out of the session, as `wisply board headroom` counts them.
const SAVING: [&str; 3] = ["\"act\":\"cut\"", "\"act\":\"stub\"", "\"act\":\"junk\""];
/// The hook's count of Spark's picks in one tool output.
const SPARK: &str = "\"spark\":";
const TOKEN_CHARS: u64 = 4;
/// The first look reads at most this much from the end of the log; rows before it belong to older sessions.
const FIRST_READ: u64 = 4 << 20;
/// A session without a saving row for this long leaves the kept counts.
const KEEP_MS: u64 = 3 * 86_400_000;
/// Fewer tokens than this are not worth a place on the line.
const SHOWN: u64 = 1_000;
const GREEN: u8 = 70;
const KILO: f64 = 1000.0;
const FILE: &str = "saved.json";
/// The start of the log's first row tells one log file from the next after it was turned over.
const HEAD: u64 = 40;

/// One session's saved characters, Spark's saved steps and the time of its newest such row.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Tally {
    chars: u64,
    steps: u64,
    last: u64,
}

/// The tallies per session up to byte `at` of the log whose first row starts with `head`.
#[derive(Debug, Default, PartialEq)]
struct Seen {
    at: u64,
    head: String,
    sids: BTreeMap<String, Tally>,
}

pub fn field(home: &Path, session: Option<&str>, german: bool) -> Option<String> {
    let sid = session.filter(|s| !s.is_empty())?;
    let log = home.join("headroom").join("log.jsonl");
    let len = fs::metadata(&log).ok()?.len();
    let _one = super::cache::changing();
    let mut seen = load(home);
    if catch_up(&mut seen, &log, len) {
        save(home, &seen);
    }
    part(seen.sids.get(sid).copied().unwrap_or_default(), german)
}

fn part(t: Tally, german: bool) -> Option<String> {
    let tokens = t.chars / TOKEN_CHARS;
    let mut bits = Vec::new();
    if tokens >= SHOWN {
        let k = format!("{:.1}", tokens as f64 / KILO);
        let k = k.strip_suffix(".0").unwrap_or(&k);
        bits.push(if german { format!("{k}k Tokens") } else { format!("{k}k tokens") });
    }
    if t.steps > 0 {
        let one = t.steps == 1;
        bits.push(match (german, one) {
            (true, true) => "1 Schritt".to_string(),
            (true, false) => format!("{} Schritte", t.steps),
            (false, true) => "1 step".to_string(),
            (false, false) => format!("{} steps", t.steps),
        });
    }
    if bits.is_empty() {
        return None;
    }
    let label = if german { "gespart" } else { "saved" };
    Some(paint(GREEN, &format!("{label} {}", bits.join(" + "))))
}

/// Reads the log from where the last look stopped; true when something moved.
fn catch_up(seen: &mut Seen, log: &Path, len: u64) -> bool {
    if len < HEAD {
        return false;
    }
    let Some(head) = read_from(log, 0, HEAD).map(|b| String::from_utf8_lossy(&b).into_owned()) else { return false };
    if head != seen.head || len < seen.at {
        // A new log: the old one's rows went to log.1.jsonl, the counts so far stay.
        seen.at = 0;
        seen.head = head;
    }
    if len == seen.at {
        return false;
    }
    let start = if seen.at == 0 { len.saturating_sub(FIRST_READ) } else { seen.at };
    let Some(bytes) = read_from(log, start, len) else { return false };
    let text = String::from_utf8_lossy(&bytes);
    // Only whole lines count; a row still being written is read next time.
    let Some(end) = text.rfind('\n') else { return false };
    let skip = if start > 0 && seen.at == 0 { text.find('\n').map_or(end, |i| i + 1) } else { 0 };
    for line in text[skip.min(end)..end].lines() {
        add(seen, line);
    }
    seen.at = start + end as u64 + 1;
    let newest = seen.sids.values().map(|t| t.last).max().unwrap_or(0);
    seen.sids.retain(|_, t| newest.saturating_sub(t.last) <= KEEP_MS);
    true
}

fn read_from(log: &Path, start: u64, len: u64) -> Option<Vec<u8>> {
    let mut f = File::open(log).ok()?;
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut bytes = Vec::with_capacity(usize::try_from(len - start).unwrap_or(0));
    f.take(len - start).read_to_end(&mut bytes).ok()?;
    Some(bytes)
}

fn add(seen: &mut Seen, line: &str) {
    let saving = SAVING.iter().any(|act| line.contains(act));
    if !saving && !line.contains(SPARK) {
        return;
    }
    let Ok(row) = serde_json::from_str::<Value>(line) else { return };
    let Some(sid) = row["sid"].as_str().filter(|s| !s.is_empty()) else { return };
    let t = seen.sids.entry(sid.to_string()).or_default();
    if saving {
        let chars_in = row["in"].as_u64().unwrap_or(0);
        t.chars += chars_in.saturating_sub(row["out"].as_u64().unwrap_or(chars_in));
    }
    t.steps += row["spark"].as_u64().unwrap_or(0);
    t.last = t.last.max(row["t"].as_u64().unwrap_or(0));
}

fn file(home: &Path) -> PathBuf {
    config::dir(home).join(FILE)
}

fn load(home: &Path) -> Seen {
    let Ok(text) = fs::read_to_string(file(home)) else { return Seen::default() };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return Seen::default() };
    let tally =
        |p: &Value| Some(Tally { chars: p.get(0)?.as_u64()?, steps: p.get(1)?.as_u64()?, last: p.get(2)?.as_u64()? });
    let sids = v["sids"]
        .as_object()
        .map(|m| m.iter().filter_map(|(k, p)| Some((k.clone(), tally(p)?))).collect())
        .unwrap_or_default();
    Seen { at: v["at"].as_u64().unwrap_or(0), head: v["head"].as_str().unwrap_or("").to_string(), sids }
}

/// Written whole and renamed into place, so a second status line reading at the same time never sees half a file.
fn save(home: &Path, seen: &Seen) {
    let sids: Map<String, Value> =
        seen.sids.iter().map(|(k, t)| (k.clone(), json!([t.chars, t.steps, t.last]))).collect();
    let path = file(home);
    let tmp = super::cache::temp_of(&path);
    let text = json!({"at": seen.at, "head": seen.head, "sids": sids}).to_string();
    let _ = fs::create_dir_all(config::dir(home))
        .and_then(|()| fs::write(&tmp, text))
        .and_then(|()| fs::rename(&tmp, &path));
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::super::render::plain;
    use super::*;

    fn row(sid: &str, act: &str, chars_in: u64, chars_out: u64, t: u64) -> String {
        format!("{}\n", json!({"t": t, "sid": sid, "tool": "Bash", "in": chars_in, "out": chars_out, "act": act}))
    }

    fn home() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-saved-{}-{}", std::process::id(), rand_tag()));
        fs::create_dir_all(dir.join("headroom")).unwrap();
        dir
    }

    fn rand_tag() -> u128 {
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
    }

    fn append(home: &Path, text: &str) {
        let log = home.join("headroom").join("log.jsonl");
        fs::OpenOptions::new().create(true).append(true).open(log).unwrap().write_all(text.as_bytes()).unwrap();
    }

    #[test]
    fn the_session_sees_what_was_cut_stubbed_or_dropped_for_it() {
        let h = home();
        append(&h, &row("a", "cut", 9_000, 1_000, 10));
        append(&h, &row("a", "stub", 4_100, 100, 11));
        append(&h, &row("a", "exact", 50_000, 50_000, 12));
        append(&h, &row("b", "cut", 90_000, 2_000, 13));
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 3k tokens");
        assert_eq!(plain(&field(&h, Some("b"), true).unwrap()), "gespart 22k Tokens");
        assert_eq!(field(&h, Some("c"), false), None, "a session without savings shows nothing");
        assert_eq!(field(&h, None, false), None);
        let _ = fs::remove_dir_all(h);
    }

    #[test]
    fn spark_steps_join_the_tokens() {
        let h = home();
        let spark = |n: u64, t: u64| {
            format!("{}\n", json!({"t": t, "sid": "a", "tool": "Bash", "in": 90, "act": "own", "spark": n}))
        };
        append(&h, &spark(1, 10));
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 1 step");
        append(&h, &row("a", "cut", 9_000, 1_000, 11));
        append(&h, &spark(2, 12));
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 2k tokens + 3 steps");
        assert_eq!(plain(&field(&h, Some("a"), true).unwrap()), "gespart 2k Tokens + 3 Schritte");
        let _ = fs::remove_dir_all(h);
    }

    #[test]
    fn later_looks_read_only_new_rows_and_a_half_written_row_waits() {
        let h = home();
        append(&h, &row("a", "cut", 8_000, 0, 10));
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 2k tokens");
        append(&h, &row("a", "cut", 8_000, 0, 11));
        let half = row("a", "cut", 80_000, 0, 12);
        append(&h, &half[..half.len() / 2]);
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 4k tokens", "counted once each");
        append(&h, &half[half.len() / 2..]);
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 24k tokens");
        let _ = fs::remove_dir_all(h);
    }

    #[test]
    fn a_turned_over_log_keeps_the_counts_and_reads_the_new_file() {
        let h = home();
        append(&h, &row("a", "cut", 8_000, 0, 10));
        assert!(field(&h, Some("a"), false).is_some());
        let log = h.join("headroom").join("log.jsonl");
        fs::rename(&log, h.join("headroom").join("log.1.jsonl")).unwrap();
        append(&h, &row("a", "junk", 400, 0, 11));
        assert_eq!(plain(&field(&h, Some("a"), false).unwrap()), "saved 2.1k tokens");
        let _ = fs::remove_dir_all(h);
    }

    #[test]
    fn quiet_sessions_leave_the_counts() {
        let mut seen = Seen::default();
        let h = home();
        let log = h.join("headroom").join("log.jsonl");
        append(&h, &row("old", "cut", 8_000, 0, 1));
        append(&h, &row("new", "cut", 8_000, 0, KEEP_MS + 2));
        let len = fs::metadata(&log).unwrap().len();
        assert!(catch_up(&mut seen, &log, len));
        assert_eq!(seen.sids.keys().collect::<Vec<_>>(), ["new"]);
        assert!(!catch_up(&mut seen, &log, len), "nothing new, nothing to save");
        append(&h, &row("new", "cut", 4_000, 0, KEEP_MS + 3));
        let more = fs::metadata(&log).unwrap().len();
        assert!(catch_up(&mut seen, &log, more));
        assert_eq!(seen.sids["new"], Tally { chars: 12_000, steps: 0, last: KEEP_MS + 3 });
        let _ = fs::remove_dir_all(h);
    }
}
