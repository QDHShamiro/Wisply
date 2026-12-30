//! `wisply tokens import`: rebuilds days the log no longer has from Claude Code transcripts.
//!
//! Every Wisply call an agent made (Bash `wisply <cmd>` or the MCP tool) is in the transcript
//! with its answer, so the day, the command and the answer size can be read back. Those days are
//! marked as estimates; days the log or the ledger already has are never touched.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};
use wisply_core::{ledger, local_day, stamp_secs};

use super::transcript::claude_home;

static BASH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|[\s;&|(])(?:rtk\s+)?wisply(?:\.exe)?\s+([a-z][a-z-]*)").expect("bash"));

fn cmd_of(tool: &str, input: &Value) -> Option<String> {
    let line = if tool == "Bash" {
        let c = input["command"].as_str()?;
        return BASH.captures(c).map(|m| m[1].to_string());
    } else if tool.starts_with("mcp__") && tool.contains("wisply") {
        input["cmd"].as_str().or_else(|| input["code"].as_str().map(|_| "codemode"))?
    } else {
        return None;
    };
    line.split_whitespace().next().map(str::to_lowercase)
}

fn chars(v: &Value) -> i64 {
    match v {
        Value::String(s) => s.chars().count() as i64,
        Value::Array(a) => a.iter().map(|b| b["text"].as_str().map_or(0, |t| t.chars().count() as i64)).sum(),
        _ => 0,
    }
}

/// Log-like rows (`t`, `cmd`, `ok`, `n`) for every Wisply call in one transcript.
pub(super) fn rows(text: &str) -> Vec<Value> {
    let mut open: HashMap<String, (String, String)> = HashMap::new();
    let mut out = Vec::new();
    for line in text.lines() {
        if !line.contains("tool_use") && !line.contains("tool_result") {
            continue;
        }
        let Ok(e) = serde_json::from_str::<Value>(line) else { continue };
        let at = e["timestamp"].as_str().and_then(|t| t.get(..19)).and_then(stamp_secs);
        let t = at.map(local_day).unwrap_or_default();
        for b in e["message"]["content"].as_array().into_iter().flatten() {
            match b["type"].as_str() {
                Some("tool_use") => {
                    if let Some(cmd) = cmd_of(b["name"].as_str().unwrap_or(""), &b["input"]) {
                        open.insert(b["id"].as_str().unwrap_or("").to_string(), (cmd, t.clone()));
                    }
                }
                Some("tool_result") => {
                    let Some((cmd, at)) = b["tool_use_id"].as_str().and_then(|id| open.remove(id)) else { continue };
                    let ok = !b["is_error"].as_bool().unwrap_or(false);
                    out.push(json!({"t": at, "cmd": cmd, "ok": ok, "n": chars(&b["content"])}));
                }
                _ => {}
            }
        }
    }
    out
}

/// Days before `first` that the ledger does not have yet.
pub(super) fn fill(l: &mut ledger::Ledger, found: BTreeMap<String, ledger::Day>, first: &str) -> usize {
    let mut added = 0;
    for (day, cmds) in found {
        if day.as_str() < first && !l.days.contains_key(&day) {
            l.days.insert(day.clone(), cmds);
            l.est.push(day);
            added += 1;
        }
    }
    l.est.sort();
    l.est.dedup();
    added
}

pub fn run(home: &Path) -> String {
    ledger::fold_pending(home);
    let mut logged = ledger::Ledger::default();
    for name in ["log.old.jsonl", "log.jsonl"] {
        if let Ok(raw) = fs::read(home.join(name)) {
            ledger::fold_text(&mut logged, &String::from_utf8_lossy(&raw));
        }
    }
    let Some(first) = logged.days.keys().next().cloned() else {
        return "nothing logged yet, nothing to rebuild".into();
    };
    let mut found = BTreeMap::new();
    let mut files = 0;
    for dir in fs::read_dir(claude_home().join("projects")).into_iter().flatten().flatten() {
        for f in fs::read_dir(dir.path()).into_iter().flatten().flatten() {
            let p = f.path();
            if p.extension().is_none_or(|x| x != "jsonl") {
                continue;
            }
            let Ok(raw) = fs::read(&p) else { continue };
            files += 1;
            for r in rows(&String::from_utf8_lossy(&raw)) {
                ledger::add_row(&mut found, &r);
            }
        }
    }
    let mut l = ledger::load(home);
    let added = fill(&mut l, found, &first);
    if added == 0 {
        return format!("read {files} Claude chats: no Wisply days before {first} that are missing");
    }
    match ledger::save(home, &l) {
        Ok(()) => format!(
            "read {files} Claude chats: rebuilt {added} days before {first} (marked as estimate). See: wisply tokens all"
        ),
        Err(e) => format!("could not save {}: {e}", ledger::FILE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wisply_calls_are_read_back_from_a_transcript() {
        let text = [
            r#"{"timestamp":"2026-11-20T10:00:00Z","message":{"content":[{"type":"tool_use","id":"a","name":"Bash","input":{"command":"cd x && rtk wisply open https://a.b --text"}}]}}"#,
            r#"{"timestamp":"2026-11-20T10:00:01Z","message":{"content":[{"type":"tool_result","tool_use_id":"a","content":"12345678"}]}}"#,
            r#"{"timestamp":"2026-11-20T10:00:02Z","message":{"content":[{"type":"tool_use","id":"b","name":"mcp__plugin_wisply_wisply__wisply","input":{"cmd":"click e3"}}]}}"#,
            r#"{"timestamp":"2026-11-20T10:00:03Z","message":{"content":[{"type":"tool_result","tool_use_id":"b","is_error":true,"content":[{"type":"text","text":"nope"}]}]}}"#,
            r#"{"timestamp":"2026-11-20T10:00:04Z","message":{"content":[{"type":"tool_use","id":"c","name":"Bash","input":{"command":"ls"}}]}}"#,
            r#"{"timestamp":"2026-11-20T10:00:05Z","message":{"content":[{"type":"tool_result","tool_use_id":"c","content":"x"}]}}"#,
        ]
        .join("\n");
        let r = rows(&text);
        assert_eq!(r.len(), 2);
        assert_eq!(
            (r[0]["cmd"].as_str(), r[0]["n"].as_i64(), r[0]["ok"].as_bool()),
            (Some("open"), Some(8), Some(true))
        );
        assert_eq!((r[1]["cmd"].as_str(), r[1]["ok"].as_bool()), (Some("click"), Some(false)));
    }

    #[test]
    fn only_missing_days_before_the_log_are_filled() {
        let mut l = ledger::Ledger::default();
        l.days.insert("2026-11-10".into(), BTreeMap::from([("open".into(), [9, 0, 9, 0, 0, 0])]));
        let one = || BTreeMap::from([("open".to_string(), [1, 0, 4, 0, 0, 0])]);
        let found = BTreeMap::from([
            ("2026-11-09".to_string(), one()),
            ("2026-11-10".to_string(), one()),
            ("2026-11-27".to_string(), one()),
        ]);
        assert_eq!(fill(&mut l, found, "2026-11-27"), 1);
        assert_eq!(l.est, ["2026-11-09"]);
        assert_eq!(l.days["2026-11-10"]["open"][0], 9);
    }
}
