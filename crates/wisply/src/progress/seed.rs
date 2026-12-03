use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::eta::{self, Past};
use super::turn::{first_word, size_of};

const RUN_MAX: u64 = 2 * 3600;
const LINE_MAX: usize = 4 << 20;
const SKIPPED: [&str; 2] = ["<local-command", "<task-notification"];

pub fn claude_dir() -> Option<PathBuf> {
    let set = env::var_os("CLAUDE_CONFIG_DIR").filter(|v| !v.is_empty()).map(PathBuf::from);
    set.or_else(|| {
        let home = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME"))?;
        Some(PathBuf::from(home).join(".claude"))
    })
}

fn stamp(text: &str) -> Option<u64> {
    let number = |from: usize, to: usize| text.get(from..to)?.parse::<u64>().ok();
    let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
    let (hour, minute, second) = (number(11, 13)?, number(14, 16)?, number(17, 19)?);
    if year < 1970 || !(1..=12).contains(&month) || day == 0 {
        return None;
    }
    let year = if month <= 2 { year - 1 } else { year };
    let of_era = year % 400;
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * shifted + 2) / 5 + day - 1;
    let days = year / 400 * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    Some(days.checked_sub(719_468)? * 86_400 + hour * 3600 + minute * 60 + second)
}

fn prompt_of(row: &Value) -> Option<String> {
    let own = ["isMeta", "isSidechain", "isCompactSummary"].iter().all(|flag| row[flag] != true);
    if row["type"] != "user" || !own {
        return None;
    }
    let content = &row["message"]["content"];
    let text = match content {
        Value::String(text) => text.clone(),
        Value::Array(blocks) => {
            if blocks.iter().any(|b| b["type"] == "tool_result") {
                return None;
            }
            blocks.iter().find_map(|b| b["text"].as_str())?.to_string()
        }
        _ => return None,
    };
    if SKIPPED.iter().any(|s| text.starts_with(s)) {
        return None;
    }
    let command = text.split_once("<command-name>").and_then(|(_, rest)| rest.split_once("</command-name>"));
    Some(command.map_or(text.clone(), |(name, _)| name.to_string()))
}

struct Open {
    from: u64,
    to: u64,
    word: String,
    size: u8,
}

impl Open {
    fn past(&self) -> Option<(u64, Past)> {
        let secs = self.to.checked_sub(self.from)?;
        let past = Past { kind: eta::TURN.into(), word: self.word.clone(), size: self.size, secs };
        (secs > 0 && secs < RUN_MAX).then_some((self.from, past))
    }
}

fn turns_of(file: &Path, found: &mut Vec<(u64, Past)>) {
    let Ok(handle) = File::open(file) else { return };
    let mut open: Option<Open> = None;
    for line in BufReader::new(handle).split(b'\n').map_while(Result::ok) {
        if line.len() > LINE_MAX {
            continue;
        }
        let Ok(row) = serde_json::from_slice::<Value>(&line) else { continue };
        let Some(at) = row["timestamp"].as_str().and_then(stamp) else { continue };
        if let Some(prompt) = prompt_of(&row) {
            found.extend(open.as_ref().and_then(Open::past));
            open = Some(Open { from: at, to: at, word: first_word(&prompt), size: size_of(&prompt) });
        } else if row["type"] == "assistant"
            && row["isSidechain"] != true
            && let Some(turn) = open.as_mut()
        {
            turn.to = at;
        }
    }
    found.extend(open.as_ref().and_then(Open::past));
}

pub fn run(progress: &Path, claude: &Path) -> usize {
    let mut found = Vec::new();
    let projects = fs::read_dir(claude.join("projects")).into_iter().flatten().flatten();
    for project in projects {
        for entry in fs::read_dir(project.path()).into_iter().flatten().flatten() {
            let file = entry.path();
            if file.extension().is_some_and(|e| e == "jsonl") {
                turns_of(&file, &mut found);
            }
        }
    }
    found.sort_by_key(|(at, past)| (*at, past.secs));
    found.dedup_by_key(|(at, past)| (*at, past.secs));
    let keep = found.len().saturating_sub(eta::HISTORY_KEEP * 2 / 3);
    let mut text: String = found[keep..].iter().map(|(_, past)| past.line() + "\n").collect();
    let folder = eta::dir(progress);
    let history = folder.join(eta::HISTORY);
    if found.is_empty() {
        return 0;
    }
    let live = fs::read_to_string(&history).unwrap_or_default();
    for helper in live.lines().filter(|line| line.starts_with("agent:")) {
        text.push_str(helper);
        text.push('\n');
    }
    let _ = fs::create_dir_all(&folder);
    if fs::write(history, text).is_err() {
        return 0;
    }
    found.len() - keep
}
