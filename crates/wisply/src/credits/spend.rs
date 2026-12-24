//! What the sessions that ran on the API key cost, read from the Claude Code transcripts.
//!
//! Claude Code writes `{"type":"api-request-route", "credential": ...}` into every transcript: `login` is the
//! subscription, anything else is a key. Only those sessions count against the monthly API credit.

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_core::{entry_meta, stamp_of, stamp_secs};

/// A transcript names its credential near the top, so the rest of a subscription session is never read.
const HEAD: u64 = 256 * 1024;
/// what earlier counts found out about each transcript, so only new and grown ones are opened
const SEEN: &str = "credits-seen.json";
const MILLION: f64 = 1_000_000.0;
const CACHE_WRITE: f64 = 1.25;
const CACHE_READ: f64 = 0.1;
/// $ per million tokens (input, output), measured on 2026-12-13 from the `total_cost_usd` of one real call per model
/// (Fable rounded up from about 7.3 / 37). A model nobody priced here costs as much as the dearest one, so the budget
/// ends early instead of late.
const HAIKU: (f64, f64) = (0.1, 0.5);
const SONNET: (f64, f64) = (2.0, 10.0);
const OPUS: (f64, f64) = (4.0, 20.0);
const FABLE: (f64, f64) = (8.0, 40.0);
const UNKNOWN: (f64, f64) = (15.0, 75.0);
const NOT_A_KEY: [&str; 3] = ["login", "unrecorded", ""];

#[derive(Default, Debug, PartialEq)]
pub struct Spend {
    pub usd: f64,
    pub sessions: usize,
}

pub fn price(model: &str) -> (f64, f64) {
    let model = model.to_lowercase();
    if model.contains("haiku") {
        HAIKU
    } else if model.contains("sonnet") {
        SONNET
    } else if model.contains("opus") {
        OPUS
    } else if model.contains("fable") {
        FABLE
    } else {
        UNKNOWN
    }
}

/// Dollars for one answer's `usage` block.
pub fn cost(model: &str, usage: &Value) -> f64 {
    let (input, output) = price(model);
    let n = |k: &str| usage[k].as_f64().unwrap_or(0.0);
    (n("input_tokens") * input
        + n("cache_creation_input_tokens") * input * CACHE_WRITE
        + n("cache_read_input_tokens") * input * CACHE_READ
        + n("output_tokens") * output)
        / MILLION
}

/// The credential a transcript's session ran on, from its first `api-request-route` line.
pub fn credential(head: &str) -> Option<String> {
    head.lines().filter(|l| l.contains(r#""type":"api-request-route""#)).find_map(|l| {
        let rest = l.split_once(r#""credential":""#)?.1;
        Some(rest.split('"').next()?.to_string())
    })
}

pub fn is_key(credential: &str) -> bool {
    !NOT_A_KEY.contains(&credential)
}

/// Every transcript below `dir` with when it changed and how big it is.
fn files(dir: &Path, out: &mut Vec<(PathBuf, (u64, u64))>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let path = e.path();
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            files(&path, out);
        } else if path.extension().is_some_and(|x| x == "jsonl")
            && let Some(stamp) = entry_meta(&e).as_ref().and_then(stamp_of)
        {
            out.push((path, stamp));
        }
    }
}

fn head_of(path: &Path) -> String {
    let mut buf = Vec::new();
    if let Ok(f) = File::open(path) {
        let _ = f.take(HEAD).read_to_end(&mut buf);
    }
    String::from_utf8_lossy(&buf).to_string()
}

/// The dollars of one transcript's answers from `from` (UTC `YYYY-MM-DDTHH:MM:SS`) on, each answer once.
pub fn session(text: &str, from: &str) -> f64 {
    let mut seen: HashSet<String> = HashSet::new();
    let mut usd = 0.0;
    for line in text.lines() {
        if !line.contains(r#""type":"assistant""#) || !line.contains(r#""usage""#) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let at: String = row["timestamp"].as_str().unwrap_or("").chars().take(19).collect();
        let msg = &row["message"];
        let Some(model) = msg["model"].as_str().filter(|m| !m.starts_with('<')) else { continue };
        if at.as_str() < from || !seen.insert(msg["id"].as_str().unwrap_or(line).to_string()) {
            continue;
        }
        usd += cost(model, &msg["usage"]);
    }
    usd
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
struct Known {
    len: u64,
    /// true when a key paid for it
    key: bool,
    /// true when the credential line was found: a session never changes it
    sure: bool,
    /// the dollars since `Seen::from`
    usd: f64,
}

#[derive(Serialize, Deserialize, Default)]
struct Seen {
    from: String,
    files: BTreeMap<String, Known>,
}

fn look(path: &Path, len: u64, from: &str, before: Option<&Known>) -> Known {
    let plan = Known { len, key: false, sure: true, usd: 0.0 };
    if let Some(k) = before.filter(|k| k.len == len || (k.sure && !k.key)) {
        return Known { len, ..k.clone() };
    }
    let key = match before.filter(|k| k.sure) {
        Some(k) => k.key,
        None => match credential(&head_of(path)) {
            Some(c) => is_key(&c),
            None => return Known { sure: len >= HEAD, ..plan },
        },
    };
    if !key {
        return plan;
    }
    match fs::read(path) {
        Ok(raw) => Known { key, usd: session(&String::from_utf8_lossy(&raw), from), ..plan },
        // it could not be read right now: length 0 makes the next count try again
        Err(_) => Known { len: 0, key, usd: before.map_or(0.0, |k| k.usd), ..plan },
    }
}

/// All key sessions under `claude/projects` with answers since `from`. `home` keeps what is known about each
/// transcript, without it a count would open every one of them again.
pub fn since(home: &Path, claude: &Path, from: &str) -> Spend {
    let from_secs = stamp_secs(&from.replace('T', " ")).unwrap_or(0);
    let store = home.join(SEEN);
    let raw = fs::read_to_string(&store).unwrap_or_default();
    let mut old: Seen = serde_json::from_str(&raw).unwrap_or_default();
    if old.from != from {
        // the dollars belong to another start, which credential a session has stays true
        old.files.retain(|_, k| k.sure);
        old.files.values_mut().filter(|k| k.key).for_each(|k| k.len = 0);
    }
    let mut paths = Vec::new();
    files(&claude.join("projects"), &mut paths);
    let mut seen = Seen { from: from.to_string(), files: BTreeMap::new() };
    for (path, (touched, len)) in paths {
        if (touched as i64) < from_secs {
            continue;
        }
        let name = path.to_string_lossy().into_owned();
        let known = look(&path, len, from, old.files.get(&name));
        seen.files.insert(name, known);
    }
    let mut total = Spend::default();
    for k in seen.files.values().filter(|k| k.usd > 0.0) {
        total.usd += k.usd;
        total.sessions += 1;
    }
    if let Ok(text) = serde_json::to_string(&seen)
        && text != raw
    {
        let tmp = store.with_extension(format!("{}.tmp", std::process::id()));
        let _ = fs::write(&tmp, text).and_then(|()| fs::rename(&tmp, &store));
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn answer(id: &str, at: &str, model: &str, input: i64, output: i64) -> String {
        json!({"type": "assistant", "timestamp": at, "message": {"id": id, "model": model,
            "usage": {"input_tokens": input, "output_tokens": output,
                      "cache_creation_input_tokens": 0, "cache_read_input_tokens": 0}}})
        .to_string()
    }

    #[test]
    fn a_million_tokens_cost_the_listed_price() {
        let u = json!({"input_tokens": 1_000_000, "output_tokens": 1_000_000});
        assert!((cost("claude-opus-5-5", &u) - 24.0).abs() < 1e-9);
        assert!((cost("claude-sonnet-5-5", &u) - 12.0).abs() < 1e-9);
        assert!((cost("claude-haiku-5-5", &u) - 0.6).abs() < 1e-9);
        assert!((cost("claude-fable-5-2", &u) - 48.0).abs() < 1e-9);
    }

    #[test]
    fn cache_tokens_are_priced_and_an_unknown_model_costs_the_most() {
        let u = json!({"cache_creation_input_tokens": 1_000_000, "cache_read_input_tokens": 1_000_000});
        assert!((cost("claude-opus-5-5", &u) - (4.0 * 1.25 + 4.0 * 0.1)).abs() < 1e-9);
        assert_eq!(price("claude-future-9"), UNKNOWN);
    }

    #[test]
    fn a_real_haiku_call_costs_what_the_console_billed() {
        // measured: 2 in, 24917 cache write, 211 out = $0.003220325 by Claude Code's own total_cost_usd
        let u = json!({"input_tokens": 2, "cache_creation_input_tokens": 24917, "output_tokens": 211});
        assert!((cost("claude-haiku-5-5", &u) - 0.003220325).abs() < 1e-6, "{}", cost("claude-haiku-5-5", &u));
    }

    #[test]
    fn a_key_session_names_its_credential_key() {
        let head = "{\"type\":\"api-request-route\",\"provider\":\"customEndpoint\",\"credential\":\"key\",\"sessionId\":\"x\"}\n";
        assert_eq!(credential(head).as_deref(), Some("key"));
        assert!(is_key("key"));
    }

    #[test]
    fn the_credential_is_read_from_the_route_line() {
        let head = "{\"type\":\"mode\"}\n{\"type\":\"api-request-route\",\"provider\":\"anthropic\",\"credential\":\"apiKey\",\"sessionId\":\"x\"}\n";
        assert_eq!(credential(head).as_deref(), Some("apiKey"));
        assert_eq!(credential("{\"type\":\"mode\"}"), None);
        assert!(is_key("apiKey") && is_key("env"));
        assert!(!is_key("login") && !is_key("unrecorded") && !is_key(""));
    }

    #[test]
    fn an_answer_counts_once_and_only_after_the_start() {
        let text = [
            answer("m1", "2026-12-13T10:00:00.000Z", "claude-opus-5-5", 1_000_000, 0),
            answer("m1", "2026-12-13T10:00:01.000Z", "claude-opus-5-5", 1_000_000, 0),
            answer("m2", "2026-12-01T10:00:00.000Z", "claude-opus-5-5", 1_000_000, 0),
            "not json".to_string(),
        ]
        .join("\n");
        assert!((session(&text, "2026-12-10T00:00:00") - 4.0).abs() < 1e-9);
        assert!((session(&text, "2026-12-01T00:00:00") - 8.0).abs() < 1e-9);
    }

    #[test]
    fn only_key_sessions_are_summed() {
        let dir = std::env::temp_dir().join(format!("credits-spend-{}", std::process::id()));
        let projects = dir.join("projects").join("p");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&projects).unwrap();
        let route =
            |c: &str| format!("{{\"type\":\"api-request-route\",\"provider\":\"anthropic\",\"credential\":\"{c}\"}}");
        let line = answer("a", "2099-01-01T00:00:00.000Z", "claude-opus-5-5", 1_000_000, 0);
        fs::write(projects.join("key.jsonl"), format!("{}\n{line}\n", route("apiKey"))).unwrap();
        fs::write(projects.join("sub.jsonl"), format!("{}\n{line}\n", route("login"))).unwrap();
        let count = |from: &str| since(&dir, &dir, from);
        let got = count("2026-01-01T00:00:00");
        assert_eq!(got.sessions, 1);
        assert!((got.usd - 4.0).abs() < 1e-9, "{got:?}");
        assert_eq!(count("2026-01-01T00:00:00"), got, "the second count knows both");
        let more = answer("b", "2099-01-02T00:00:00.000Z", "claude-opus-5-5", 1_000_000, 0);
        let grown = fs::read_to_string(projects.join("key.jsonl")).unwrap() + &more + "\n";
        fs::write(projects.join("key.jsonl"), grown).unwrap();
        assert!((count("2026-01-01T00:00:00").usd - 8.0).abs() < 1e-9, "a grown session is read again");
        assert!((count("2099-01-01T12:00:00").usd - 0.0).abs() < 1e-9, "no file was touched after that start");
        fs::remove_file(projects.join("key.jsonl")).unwrap();
        assert_eq!(count("2026-01-01T00:00:00").sessions, 0, "a deleted session leaves the count");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_session_whose_credential_is_not_written_yet_is_looked_at_again() {
        let dir = std::env::temp_dir().join(format!("credits-young-{}", std::process::id()));
        let projects = dir.join("projects").join("p");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&projects).unwrap();
        let file = projects.join("young.jsonl");
        fs::write(&file, "{\"type\":\"mode\"}\n").unwrap();
        assert_eq!(since(&dir, &dir, "2026-01-01T00:00:00").sessions, 0);
        let line = answer("a", "2099-01-01T00:00:00.000Z", "claude-opus-5-5", 1_000_000, 0);
        fs::write(&file, format!("{{\"type\":\"api-request-route\",\"credential\":\"key\"}}\n{line}\n")).unwrap();
        assert_eq!(since(&dir, &dir, "2026-01-01T00:00:00").sessions, 1);
        let _ = fs::remove_dir_all(&dir);
    }
}
