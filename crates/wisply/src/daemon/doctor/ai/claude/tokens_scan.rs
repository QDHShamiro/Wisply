use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

use super::Env;
use super::tokens_cache::Cache;
use crate::daemon::doctor::ai::grade::{Tally, week};

pub const WINDOW_DAYS: u64 = 14;
const DAY: u64 = 86_400;
const MAX_LINE: usize = 3_000_000;
const REQUEST_KEY: &str = "\"requestId\":\"";
const TOOL_USE: &str = "\"type\":\"tool_use\"";
const IS_ERROR: &str = "\"is_error\":true";
const USAGE_KEY: &str = "\"usage\":{";
const USAGE_PARTS: [&str; 4] =
    ["\"input_tokens\":", "\"cache_creation_input_tokens\":", "\"cache_read_input_tokens\":", "\"output_tokens\":"];
pub const LEGACY: [&str; 4] = ["claude-mem", "claude_mem", "context-engine", "graphify"];

#[derive(Default)]
pub struct TokenScan {
    pub legacy_runs: HashMap<String, (usize, usize)>,
    pub tally: Tally,
    pub weeks: [Tally; 2],
}

fn recent(env: &Env, now: u64) -> Vec<(PathBuf, u64)> {
    let mut files = Vec::new();
    for dir in fs::read_dir(env.claude.join("projects")).into_iter().flatten().flatten() {
        for entry in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let path = entry.path();
            if path.extension().is_none_or(|e| e != "jsonl") {
                continue;
            }
            let secs = entry
                .metadata()
                .and_then(|m| m.modified())
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_secs());
            if now.saturating_sub(secs) <= WINDOW_DAYS * DAY {
                files.push((path, secs));
            }
        }
    }
    files
}

fn usage(line: &str) -> u64 {
    let Some(at) = line.find(USAGE_KEY) else { return 0 };
    let rest = &line[at..];
    USAGE_PARTS
        .iter()
        .filter_map(|key| {
            let from = rest.find(key)? + key.len();
            rest[from..].chars().take_while(char::is_ascii_digit).collect::<String>().parse::<u64>().ok()
        })
        .sum()
}

fn failures(line: &str, tally: &mut Tally) {
    let Ok(entry) = serde_json::from_str::<Value>(line) else { return };
    if entry.get("toolDenialKind").and_then(Value::as_str).is_some_and(|k| !k.is_empty()) {
        return;
    }
    let Some(blocks) = entry.pointer("/message/content").and_then(Value::as_array) else { return };
    for block in blocks.iter().filter(|b| b.get("is_error").and_then(Value::as_bool) == Some(true)) {
        let text = match block.get("content") {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(parts)) => {
                parts.iter().filter_map(|p| p.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join("\n")
            }
            _ => String::new(),
        };
        tally.fail(&text);
    }
}

fn legacy_hook(a: &Value, scan: &mut TokenScan) {
    let command = a.get("command").and_then(Value::as_str).unwrap_or("");
    let Some(tag) = LEGACY.iter().find(|t| command.contains(*t)) else { return };
    let out = a.get("stdout").and_then(Value::as_str).unwrap_or("").chars().count();
    let slot = scan.legacy_runs.entry((*tag).to_string()).or_default();
    slot.0 += 1;
    slot.1 += out;
}

fn read_file(path: &PathBuf, scan: &mut TokenScan) {
    let Ok(file) = File::open(path) else { return };
    let mut requests: HashMap<String, u64> = HashMap::new();
    for line in BufReader::new(file).lines().map_while(Result::ok) {
        if line.len() > MAX_LINE {
            continue;
        }
        if line.contains("\"type\":\"assistant\"") {
            scan.tally.calls += line.matches(TOOL_USE).count();
            if let Some(at) = line.find(REQUEST_KEY) {
                let id = &line[at + REQUEST_KEY.len()..];
                let slot = requests.entry(id.split('"').next().unwrap_or("").to_string()).or_default();
                *slot = (*slot).max(usage(&line));
            }
        }
        if line.contains(IS_ERROR) && line.contains("\"type\":\"user\"") {
            failures(&line, &mut scan.tally);
        }
        let hook = line.contains("hook_success") && LEGACY.iter().any(|t| line.contains(t));
        let entry = if hook { serde_json::from_str::<Value>(&line).ok() } else { None };
        if let Some(a) = entry.as_ref().and_then(|e| e.get("attachment")) {
            legacy_hook(a, scan);
        }
    }
    scan.tally.tokens = requests.values().sum();
    scan.tally.sessions = usize::from(!requests.is_empty());
}

pub fn scan(env: &Env) -> TokenScan {
    scan_with(env, Some(&wisply_proto::home()))
}

pub fn scan_with(env: &Env, cache_dir: Option<&Path>) -> TokenScan {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let dated = recent(env, now);
    let files: Vec<PathBuf> = dated.iter().map(|(p, _)| p.clone()).collect();
    let mut cache = Cache::open(cache_dir);
    let mut scan = TokenScan::default();
    for (path, secs) in &dated {
        let one = cache.get(path).unwrap_or_else(|| {
            let mut fresh = TokenScan::default();
            read_file(path, &mut fresh);
            cache.put(path, &fresh);
            fresh
        });
        if let Some(w) = week(now, *secs) {
            scan.weeks[w].add(&one.tally);
        }
        for (tag, (runs, chars)) in one.legacy_runs {
            let slot = scan.legacy_runs.entry(tag).or_default();
            slot.0 += runs;
            slot.1 += chars;
        }
    }
    cache.keep_only(&files);
    cache.save();
    scan
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_counts_calls_errors_and_tokens_once_per_request() {
        let path = std::env::temp_dir().join(format!("wisply-tally-{}.jsonl", std::process::id()));
        let usage = r#""usage":{"input_tokens":10,"cache_creation_input_tokens":100,"cache_read_input_tokens":1000,"cache_creation":{"ephemeral_5m_input_tokens":100},"output_tokens":5}"#;
        let lines = [
            format!(r#"{{"type":"assistant","requestId":"r1","message":{{"content":[{{"type":"tool_use","id":"a","name":"Bash"}}],{usage}}}}}"#),
            format!(r#"{{"type":"assistant","requestId":"r1","message":{{"content":[{{"type":"tool_use","id":"b","name":"Read"}}],{usage}}}}}"#),
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"a","is_error":true,"content":"Exit code 1\nfatal: not a git repository"}]}}"#.to_string(),
            r#"{"type":"user","toolDenialKind":"automode-blocked","message":{"content":[{"type":"tool_result","tool_use_id":"b","is_error":true,"content":"no"}]}}"#.to_string(),
            format!(r#"{{"type":"assistant","requestId":"r2","message":{{"content":[{{"type":"text","text":"done"}}],{usage}}}}}"#),
        ];
        fs::write(&path, lines.join("\n")).unwrap();
        let mut scan = TokenScan::default();
        read_file(&path, &mut scan);
        let t = &scan.tally;
        assert_eq!((t.sessions, t.calls, t.errors, t.tokens), (1, 2, 1, 2230));
        assert_eq!(t.fails["fatal: not a git repository"], 1);
        let _ = fs::remove_file(&path);
    }
}
