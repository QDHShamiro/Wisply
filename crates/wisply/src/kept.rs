//! Context mode around the kept outputs in ~/.wisply/headroom: the cap level with its
//! brake, the list of kept outputs for the
//! resume after a compaction, and pages that `wisply read` keeps. The search is `search.rs`
//! (only in wisply-full, so the hook binary stays without SQLite).

use serde_json::{Value, json};
use std::collections::HashSet;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use wisply_squeeze::FOCUS_CAP;

/// Level 3 turns the cap off; each level below doubles it from `FOCUS_CAP`.
const LEVEL_OFF: u8 = 3;
/// Characters the view of a big file aims for at brake level 0.
const FIT_CAP: usize = 8000;
const FOCUS_FILE: &str = "focus.json";
const FIT_FILE: &str = "fit.json";
const BRAKE_MIN: usize = 20;
const BRAKE_UP_PCT: usize = 15;
const FIT_UP_PCT: usize = 25;
const BRAKE_DOWN_PCT: usize = 5;
const WEEK_MS: u64 = 7 * 86_400_000;
const WHAT_CHARS: usize = 160;
const SESSION_TAIL: u64 = 4_000_000;

pub fn state(home: &Path) -> PathBuf {
    home.join("headroom")
}

pub fn level(state: &Path) -> u8 {
    level_in(state, FOCUS_FILE)
}

fn level_in(state: &Path, file: &str) -> u8 {
    fs::read_to_string(state.join(file))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v["level"].as_u64())
        .map_or(0, |l| l.min(u64::from(LEVEL_OFF)) as u8)
}

/// The cap for a level, `None` when the brake turned it off.
pub fn cap(level: u8) -> Option<usize> {
    (level < LEVEL_OFF).then(|| FOCUS_CAP << level)
}

/// What the agent wanted from a tool call, as words to rank blocks by.
pub fn intent(tool: &str, input: &Value) -> String {
    let field = |k: &str| input[k].as_str().unwrap_or_default();
    match tool {
        "Bash" => format!("{} {}", field("description"), field("command")),
        "Grep" => format!("{} {}", field("pattern"), field("glob")),
        "WebFetch" => format!("{} {}", field("prompt"), field("url")),
        "WebSearch" => field("query").to_string(),
        _ => field("file_path").to_string(),
    }
}

/// A short label of the call for search hits and the resume list.
pub fn what(tool: &str, input: &Value) -> String {
    let field = |k: &str| input[k].as_str().unwrap_or_default();
    let raw = match tool {
        "Bash" => field("command"),
        "Grep" => field("pattern"),
        "WebFetch" => field("url"),
        "WebSearch" => field("query"),
        _ => field("file_path"),
    };
    let flat = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= WHAT_CHARS {
        return flat;
    }
    let mut cut: String = flat.chars().take(WHAT_CHARS - 3).collect();
    cut.push_str("...");
    cut
}

/// Whether a reload took the whole kept output (a full Read or `more` without a part).
pub fn whole(input: &str) -> bool {
    !["--grep", "--lines", "--search", "\"offset\"", "\"limit\""].iter().any(|p| input.contains(p))
}

/// The cap of the view of a big handwritten file: `None` while `fit-on` is missing or when the brake turned it off.
pub fn fit_cap(state: &Path) -> Option<usize> {
    let level = level_in(state, FIT_FILE);
    (state.join("fit-on").exists() && level < LEVEL_OFF).then(|| FIT_CAP << level)
}

/// Recomputes both brakes from the last week of the log: too many capped texts read again in full raise the level
/// (doubles the cap), few lower it. A file view may miss more often, since most of a file is what it saves.
pub fn brake(state: &Path) {
    let now = unix_ms();
    let text = fs::read_to_string(state.join("log.jsonl")).unwrap_or_default();
    let (mut capped, mut fitted, mut reread) = (HashSet::new(), HashSet::new(), HashSet::new());
    let told = ["\"focus\"", "\"kind\":\"fit\"", "\"whole\":true"];
    for line in text.lines().filter(|l| told.iter().any(|t| l.contains(t))) {
        let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
        if now.saturating_sub(v["t"].as_u64().unwrap_or(0)) > WEEK_MS {
            continue;
        }
        let Some(r) = v["ref"].as_str() else { continue };
        match v["act"].as_str() {
            Some("cut") if v["kind"] == "fit" => fitted.insert(r.to_string()),
            Some("cut" | "big") if v.get("focus").is_some() => capped.insert(r.to_string()),
            Some("reload") if v["whole"] == json!(true) => reread.insert(r.to_string()),
            _ => false,
        };
    }
    let _ = fs::create_dir_all(state);
    for (file, cut, up) in [(FOCUS_FILE, &capped, BRAKE_UP_PCT), (FIT_FILE, &fitted, FIT_UP_PCT)] {
        let (n, back) = (cut.len(), cut.intersection(&reread).count());
        let old = level_in(state, file);
        let pct = (back * 100).checked_div(n).unwrap_or(0);
        let new = if n >= BRAKE_MIN && pct > up {
            (old + 1).min(LEVEL_OFF)
        } else if n >= BRAKE_MIN && pct < BRAKE_DOWN_PCT {
            old.saturating_sub(1)
        } else {
            old
        };
        let body = json!({"level": new, "capped": n, "reread": back, "pct": pct, "t": now});
        let _ = fs::write(state.join(file), body.to_string());
    }
}

/// A line of the log about an output that was kept: shortened, or saved by Claude Code and capped.
pub fn is_kept(line: &str) -> bool {
    line.contains("\"ref\"") && ["\"act\":\"cut\"", "\"act\":\"big\""].iter().any(|act| line.contains(act))
}

/// The newest kept outputs of a session that are still on disk, newest first.
pub fn session_refs(state: &Path, sid: &str, max: usize) -> Vec<Value> {
    if sid.is_empty() {
        return Vec::new();
    }
    let mut seen = HashSet::new();
    let mut rows: Vec<Value> = tail(&state.join("log.jsonl"), SESSION_TAIL)
        .lines()
        .rev()
        .filter(|l| l.contains(sid) && is_kept(l))
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|v| v["sid"].as_str() == Some(sid))
        .filter(|v| v["ref"].as_str().is_some_and(|r| seen.insert(r.to_string())))
        .filter(|v| state.join("out").join(format!("{}.txt", v["ref"].as_str().unwrap_or_default())).is_file())
        .take(max)
        .collect();
    rows.reverse();
    rows
}

/// Lines for the resume after a compaction; empty when the session kept nothing.
pub fn resume_lines(state: &Path, sid: &str, max: usize) -> Vec<String> {
    let rows = session_refs(state, sid, max);
    if rows.is_empty() {
        return Vec::new();
    }
    let mut out = vec![
        "Kept outputs of this session (full text on disk; wisply more <ref> --grep \"word\" reads a part, \
         wisply more --search \"words\" searches all):"
            .to_string(),
    ];
    for v in rows {
        let what = v["what"].as_str().filter(|w| !w.is_empty()).unwrap_or("-");
        out.push(format!(
            "  {} {}: {} ({} chars)",
            v["ref"].as_str().unwrap_or_default(),
            v["tool"].as_str().unwrap_or("?"),
            what,
            wisply_squeeze::commas(v["in"].as_u64().unwrap_or(0) as usize)
        ));
    }
    out
}

fn tail(file: &Path, max: u64) -> String {
    let Ok(mut f) = fs::File::open(file) else { return String::new() };
    let len = f.metadata().map_or(0, |m| m.len());
    if len > max && f.seek(SeekFrom::Start(len - max)).is_err() {
        return String::new();
    }
    let mut raw = Vec::new();
    let _ = f.read_to_end(&mut raw);
    let text = String::from_utf8_lossy(&raw).into_owned();
    if len > max { text.split_once('\n').map_or(String::new(), |(_, rest)| rest.to_string()) } else { text }
}

/// Keeps a text outside the hook (a page from `wisply read`) so `more` and the search find it.
/// Returns its ref.
pub fn keep_text(
    home: &Path,
    text: &str,
    tool: &str,
    what: &str,
    cwd: &str,
    sid: &str,
    shown: usize,
) -> Option<String> {
    let state = state(home);
    let out = state.join("out");
    let name = format!("hr-{:010x}", crate::hook::quick(&[tool, what, text]) >> 24);
    fs::create_dir_all(&out).ok()?;
    fs::write(out.join(format!("{name}.txt")), text).ok()?;
    let chars = text.chars().count();
    let entry = json!({
        "t": unix_ms(), "sid": sid, "tool": tool, "act": "cut", "kind": "web", "in": chars,
        "out": shown.min(chars), "ref": name, "cwd": cwd, "what": what,
    });
    let mut f = OpenOptions::new().create(true).append(true).open(state.join("log.jsonl")).ok()?;
    f.write_all(format!("{entry}\n").as_bytes()).ok()?;
    Some(name)
}

pub fn unix_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-kept-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("out")).unwrap();
        dir
    }

    #[test]
    fn levels_double_the_cap_until_off() {
        assert_eq!(cap(0), Some(FOCUS_CAP));
        assert_eq!(cap(2), Some(FOCUS_CAP * 4));
        assert_eq!(cap(3), None);
        assert_eq!(level(Path::new("/no/such/dir")), 0);
    }

    #[test]
    fn brake_rises_with_full_rereads_and_falls_without() {
        let dir = scratch("brake");
        let now = unix_ms();
        let mut rows: Vec<String> = (0..20)
            .map(|i| {
                let act = if i % 2 == 0 { "cut" } else { "big" };
                json!({"t": now, "act": act, "focus": 1, "ref": format!("hr-{i:010}")}).to_string()
            })
            .collect();
        rows.extend(
            (0..4).map(|i| json!({"t": now, "act": "reload", "whole": true, "ref": format!("hr-{i:010}")}).to_string()),
        );
        rows.push(json!({"t": now, "act": "reload", "whole": false, "ref": "hr-0000000009"}).to_string());
        fs::write(dir.join("log.jsonl"), rows.join("\n")).unwrap();
        brake(&dir);
        assert_eq!(level(&dir), 1, "4 of 20 = 20 % raises");
        fs::write(dir.join("log.jsonl"), rows[..20].join("\n")).unwrap();
        brake(&dir);
        assert_eq!(level(&dir), 0, "no reread lowers again");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_file_view_has_its_own_brake_that_ends_in_off() {
        let dir = scratch("fit");
        let now = unix_ms();
        let log = |t: u64, back: usize| {
            let cut = |i| json!({"t": t, "act": "cut", "kind": "fit", "ref": format!("hr-{i:010}")}).to_string();
            let read = |i| json!({"t": t, "act": "reload", "whole": true, "ref": format!("hr-{i:010}")}).to_string();
            let rows: Vec<String> = (0..20).map(cut).chain((0..back).map(read)).collect();
            fs::write(dir.join("log.jsonl"), rows.join("\n")).unwrap();
            brake(&dir);
        };
        assert_eq!(fit_cap(&dir), None, "off until it is switched on");
        fs::write(dir.join("fit-on"), "").unwrap();
        log(now, 5);
        assert_eq!(fit_cap(&dir), Some(FIT_CAP), "5 of 20 = 25 % is still fine");
        log(now - WEEK_MS - 60_000, 20);
        assert_eq!(fit_cap(&dir), Some(FIT_CAP), "older than a week does not count");
        for cap in [Some(FIT_CAP * 2), Some(FIT_CAP * 4), None, None] {
            log(now, 6);
            assert_eq!(fit_cap(&dir), cap, "6 of 20 = 30 % raises");
        }
        assert_eq!(level(&dir), 0, "the cap of other outputs has its own level");
        log(now, 0);
        assert_eq!(fit_cap(&dir), Some(FIT_CAP * 4), "no reread turns it on again");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn resume_lists_the_session_outputs_still_on_disk() {
        let dir = scratch("resume");
        let rows = [
            json!({"t": 1, "sid": "s1", "tool": "Bash", "act": "cut", "in": 24000, "ref": "hr-aaaaaaaaaa", "what": "cargo test"}),
            json!({"t": 2, "sid": "s2", "tool": "Bash", "act": "cut", "in": 9000, "ref": "hr-bbbbbbbbbb"}),
            json!({"t": 3, "sid": "s1", "tool": "Grep", "act": "cut", "in": 5000, "ref": "hr-cccccccccc", "what": "fn main"}),
            json!({"t": 4, "sid": "s1", "tool": "Bash", "act": "cut", "in": 5000, "ref": "hr-dddddddddd"}),
        ];
        let text: Vec<String> = rows.iter().map(Value::to_string).collect();
        fs::write(dir.join("log.jsonl"), text.join("\n")).unwrap();
        for r in ["hr-aaaaaaaaaa", "hr-bbbbbbbbbb", "hr-cccccccccc"] {
            fs::write(dir.join("out").join(format!("{r}.txt")), "x").unwrap();
        }
        let lines = resume_lines(&dir, "s1", 8);
        assert_eq!(lines.len(), 3, "{lines:?}");
        assert_eq!(lines[1], "  hr-aaaaaaaaaa Bash: cargo test (24,000 chars)");
        assert_eq!(lines[2], "  hr-cccccccccc Grep: fn main (5,000 chars)");
        assert!(resume_lines(&dir, "nobody", 8).is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn intent_and_label_come_from_the_tool_input() {
        let bash = json!({"command": "cargo   test -p shop", "description": "Run shop tests"});
        assert_eq!(intent("Bash", &bash), "Run shop tests cargo   test -p shop");
        assert_eq!(what("Bash", &bash), "cargo test -p shop");
        assert_eq!(what("Bash", &json!({"command": "x".repeat(400)})).chars().count(), WHAT_CHARS);
        assert!(whole("wisply more hr-0123456789") && !whole("wisply more hr-0123456789 --grep x"));
        assert!(!whole(r#"{"file_path":"a","offset":10}"#));
    }
}
