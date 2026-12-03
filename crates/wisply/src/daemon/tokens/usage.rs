//! Models, advisor calls and your own turn time from Claude Code transcripts, cached per file.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_core::stamp_secs;

const CACHE: &str = "savers-usage.json";
/// Raise when `parse` changes, so old cache entries are read again.
const FORMAT: u32 = 1;
const TURN_MAX: usize = 120;

/// [requests, input, cache write, cache read, output]
pub type Count = [i64; 5];
/// day -> model -> counts
pub type Models = BTreeMap<String, BTreeMap<String, Count>>;

#[derive(Default, Serialize, Deserialize)]
struct File {
    size: u64,
    mtime: u64,
    main: Models,
    advisor: Models,
    /// whole seconds between a tool result and the next answer -> how often
    turns: BTreeMap<usize, i64>,
}

#[derive(Default)]
pub struct Usage {
    pub main: Models,
    pub advisor: Models,
    pub(super) turns: BTreeMap<usize, i64>,
}

impl Usage {
    /// The middle time one model turn took on this PC.
    pub fn turn_seconds(&self) -> Option<i64> {
        let half = self.turns.values().sum::<i64>() / 2;
        let mut seen = 0;
        self.turns.iter().find_map(|(s, n)| {
            seen += n;
            (seen > half).then_some(*s as i64)
        })
    }
}

fn add(into: &mut Models, day: &str, model: &str, c: Count) {
    let slot = into.entry(day.to_string()).or_default().entry(model.to_string()).or_default();
    for (a, b) in slot.iter_mut().zip(c) {
        *a += b;
    }
}

fn counts(u: &Value) -> Count {
    let n = |k: &str| u[k].as_i64().unwrap_or(0);
    [1, n("input_tokens"), n("cache_creation_input_tokens"), n("cache_read_input_tokens"), n("output_tokens")]
}

fn stamp(line: &str) -> Option<f64> {
    let rest = line.split_once(r#""timestamp":""#)?.1;
    let t = rest.get(..19)?.replace('T', " ");
    stamp_secs(&t).map(|s| s as f64)
}

fn parse(text: &str) -> File {
    let mut f = File::default();
    let mut seen: HashSet<String> = HashSet::new();
    let mut asked: Option<f64> = None;
    for line in text.lines() {
        if line.contains(r#""type":"tool_result""#) {
            asked = stamp(line);
            continue;
        }
        if !line.contains(r#""usage""#) || !line.contains(r#""type":"assistant""#) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let msg = &row["message"];
        let (Some(model), Some(day)) = (msg["model"].as_str(), row["timestamp"].as_str().and_then(|t| t.get(..10)))
        else {
            continue;
        };
        if model.starts_with('<') || !seen.insert(msg["id"].as_str().unwrap_or(line).to_string()) {
            continue;
        }
        if let (Some(from), Some(to)) = (asked.take(), stamp(line)) {
            let s = (to - from).round();
            if (0.0..=TURN_MAX as f64).contains(&s) {
                *f.turns.entry(s as usize).or_default() += 1;
            }
        }
        add(&mut f.main, day, model, counts(&msg["usage"]));
        for step in msg["usage"]["iterations"].as_array().into_iter().flatten() {
            if step["type"] == "advisor_message" {
                add(&mut f.advisor, day, step["model"].as_str().unwrap_or("advisor"), counts(step));
            }
        }
    }
    f
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            files(&path, out);
        } else if path.extension().is_some_and(|x| x == "jsonl") {
            out.push(path);
        }
    }
}

/// Reads every transcript changed since `since` (a date, "" = all); unchanged files come from the cache.
pub fn load(home: &Path, claude: &Path, since: &str) -> Usage {
    let from = stamp_secs(&format!("{since} 00:00:00")).map_or(0, |s| s as u64);
    let mut cache: HashMap<String, File> = fs::read(home.join(CACHE))
        .ok()
        .and_then(|raw| serde_json::from_slice::<(u32, _)>(&raw).ok())
        .filter(|(format, _)| *format == FORMAT)
        .map(|(_, files)| files)
        .unwrap_or_default();
    let mut paths = Vec::new();
    files(&claude.join("projects"), &mut paths);
    let before = cache.len();
    let there: HashSet<String> = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    cache.retain(|path, _| there.contains(path));
    let (mut out, mut changed) = (Usage::default(), cache.len() != before);
    for path in paths {
        let Ok(meta) = path.metadata() else { continue };
        let mtime = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
        if mtime < from {
            continue;
        }
        let key = path.to_string_lossy().into_owned();
        if cache.get(&key).is_none_or(|f| f.size != meta.len() || f.mtime != mtime) {
            let Ok(raw) = fs::read(&path) else { continue };
            let parsed = File { size: meta.len(), mtime, ..parse(&String::from_utf8_lossy(&raw)) };
            cache.insert(key.clone(), parsed);
            changed = true;
        }
        let f = &cache[&key];
        for (into, from_file) in [(&mut out.main, &f.main), (&mut out.advisor, &f.advisor)] {
            for (day, models) in from_file.iter().filter(|(d, _)| d.as_str() >= since) {
                for (model, c) in models {
                    add(into, day, model, *c);
                }
            }
        }
        for (s, n) in &f.turns {
            *out.turns.entry(*s).or_default() += n;
        }
    }
    if changed && let Ok(raw) = serde_json::to_vec(&(FORMAT, &cache)) {
        let _ = fs::write(home.join(CACHE), raw);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn models_advisor_and_turn_time_come_out_of_a_transcript() {
        let answer = r#"{"type":"assistant","timestamp":"2026-12-03T10:00:09.000Z","message":{"id":"m1","model":"claude-sonnet-5-5","usage":{"input_tokens":2,"cache_creation_input_tokens":10,"cache_read_input_tokens":100,"output_tokens":7,"iterations":[{"type":"advisor_message","model":"claude-opus-5-5","input_tokens":50,"output_tokens":5},{"type":"message","input_tokens":2}]}}}"#;
        let asked = r#"{"type":"user","timestamp":"2026-12-03T10:00:05.000Z","message":{"content":[{"type":"tool_result","content":"ok"}]}}"#;
        let f = parse(&[asked, answer, answer].join("\n"));
        assert_eq!(f.main["2026-12-03"]["claude-sonnet-5-5"], [1, 2, 10, 100, 7]);
        assert_eq!(f.advisor["2026-12-03"]["claude-opus-5-5"], [1, 50, 0, 0, 5]);
        assert_eq!(f.turns.get(&4), Some(&1));
        let u = Usage { turns: f.turns, ..Usage::default() };
        assert_eq!(u.turn_seconds(), Some(4));
        assert_eq!(Usage::default().turn_seconds(), None);
    }
}
