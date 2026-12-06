use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::{Value, json};
use wisply_core::stamp_secs;

use super::super::{config, price};
use super::ledger;

const SWITCH: &str = "coldcache";
const PAUSE: u64 = 3_600;
const TAILS: [u64; 2] = [1_000_000, 4_000_000];
const WORTH: f64 = 0.5;
const WORTH_TOKENS: u64 = 100_000;
const NEEDLE_MIN: usize = 12;
const NEEDLE_MAX: usize = 80;
const COMMAND_WORDS: usize = 2;
const STAMP: usize = 19;
const MARKER: &str = "cold";
const BACKGROUND: &str = "bg";
const TERMINAL: &str = "cli";
const MACHINE: [&str; 6] = [
    "Stop hook feedback:",
    "[Request interrupted",
    "Another Claude session sent a message:",
    "[Cross-session idle notice]",
    "Goal set:",
    "Your claude.ai usage limit has reset.",
];
const COMPACTED: [&str; 2] = [r#""subtype":"compact_boundary""#, r#""isCompactSummary":true"#];
const CRON_MARKS: [&str; 3] = [r#""name":"CronCreate""#, r#""name":"ScheduleWakeup""#, r#""turnOrigin":"scheduled""#];

/// The last answer of a session as the cache sees it.
struct Last {
    stamp: String,
    model: String,
    tokens: u64,
    hour: bool,
}

fn text<'a>(data: &'a Value, key: &str) -> &'a str {
    data.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Whether a person sent this and expects an answer now: no machine text and no bare command.
fn typed(prompt: &str) -> bool {
    let command = prompt.starts_with('/') && prompt.split_whitespace().count() <= COMMAND_WORDS;
    !prompt.is_empty() && !command && !prompt.starts_with('!') && !MACHINE.iter().any(|m| prompt.starts_with(m))
}

fn tail(path: &Path, bytes: u64) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let from = file.metadata().ok()?.len().saturating_sub(bytes);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    let whole = if from == 0 { 0 } else { raw.iter().position(|b| *b == b'\n').map_or(raw.len(), |at| at + 1) };
    Some(String::from_utf8_lossy(&raw[whole..]).into_owned())
}

fn count(usage: &Value, key: &str) -> u64 {
    usage.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// A reply of the main chain in a terminal session, with what the next request has to read again.
fn reply(row: &Value) -> Option<(Last, u64)> {
    let side = row.get("isSidechain").and_then(Value::as_bool).unwrap_or(false);
    if text(row, "type") != "assistant" || side {
        return None;
    }
    let message = row.get("message")?;
    let usage = message.get("usage")?;
    let read = ["input_tokens", "cache_creation_input_tokens", "cache_read_input_tokens", "output_tokens"];
    let tokens: u64 = read.iter().map(|key| count(usage, key)).sum();
    let written = usage.get("cache_creation").unwrap_or(&Value::Null);
    let hour = count(written, "ephemeral_1h_input_tokens");
    let last = Last {
        stamp: text(row, "timestamp").to_string(),
        model: text(message, "model").to_string(),
        tokens,
        hour: hour > 0,
    };
    (tokens > 0).then(|| (last, hour + count(written, "ephemeral_5m_input_tokens")))
}

/// `Some(None)` means the answer is known: no stop. `None` means the tail was too short to tell.
fn last_reply(tail: &str) -> Option<Option<Last>> {
    let mut found: Option<Last> = None;
    for line in tail.lines().rev() {
        if found.is_none() && COMPACTED.iter().any(|mark| line.contains(mark)) {
            return Some(None);
        }
        if !line.contains(r#""type":"assistant""#) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        let Some((last, written)) = reply(&row) else { continue };
        match &mut found {
            None => {
                if text(&row, "entrypoint") != TERMINAL || text(&row, "sessionKind") == BACKGROUND {
                    return Some(None);
                }
                found = Some(last);
            }
            Some(newest) => newest.hour = newest.hour || last.hour,
        }
        if written > 0 {
            break;
        }
    }
    found.map(Some)
}

/// Whether this prompt may come from a scheduled task, which nobody can send a second time.
fn scheduled(crons: &[String], tail: &str, prompt: &str) -> bool {
    if crons.iter().any(|cron| prompt.starts_with(cron.as_str())) {
        return true;
    }
    let plain = |c: &char| !c.is_control() && !matches!(c, '"' | '\\');
    let needle: String = prompt.chars().take_while(plain).take(NEEDLE_MAX).collect();
    let telling = needle.chars().count() >= NEEDLE_MIN;
    let marked = |line: &&str| CRON_MARKS.iter().any(|mark| line.contains(mark));
    tail.lines().filter(marked).any(|line| !telling || line.contains(&needle))
}

fn ago(secs: u64) -> String {
    let (hours, minutes) = (secs / 3_600, secs % 3_600 / 60);
    if hours >= 48 { format!("{} days", hours / 24) } else { format!("{hours} h {minutes} min") }
}

/// What to say, or nothing when sending costs too little extra to hold a message back.
fn worth(last: &Last, pause: u64) -> Option<String> {
    let size = (last.tokens + 500) / 1_000;
    let cost = match price::input_rate(&last.model) {
        Some(rate) => {
            let (cold, warm) = (price::recache(last.tokens, rate, last.hour), price::warm(last.tokens, rate));
            if cold - warm < WORTH {
                return None;
            }
            format!("at the cache-write price: about ${cold:.2} at API list prices instead of ${warm:.2}")
        }
        None if last.tokens >= WORTH_TOKENS => "at the cache-write price instead of the far cheaper read".to_string(),
        None => return None,
    };
    Some(format!(
        "Wisply: this session's prompt cache went cold (last answer {} ago). Sending now re-reads {size}k tokens {cost}. \
         Cheaper: type /clear and send your message there; Wisply hands over the goal, your answers and the changed files. \
         To send here anyway, send the same message again: Wisply asks only once per pause. Off: wisply config coldcache off",
        ago(pause)
    ))
}

/// The one stop before a typed message that would re-read a large context after the cache expired.
pub(super) fn check(home: &Path, data: &Value, prompt: &str, now: u64) -> Option<String> {
    let (sid, path) = (text(data, "session_id"), Path::new(text(data, "transcript_path")));
    let prompt = prompt.trim();
    if !typed(prompt) || ledger::idle(home, sid, now)? <= PAUSE || !config::on(&config::load(home), SWITCH) {
        return None;
    }
    let told = ledger::load(home, sid)?;
    let mut read = String::new();
    let mut last = None;
    for bytes in TAILS {
        read = tail(path, bytes)?;
        if let Some(found) = last_reply(&read) {
            last = found;
            break;
        }
    }
    let last = last?;
    let at = u64::try_from(stamp_secs(last.stamp.get(..STAMP)?)?).ok()?;
    let pause = now.saturating_sub(at);
    if pause <= PAUSE || scheduled(&told.crons, &read, prompt) {
        return None;
    }
    let reason = worth(&last, pause)?;
    let marker = ledger::named(home, sid, MARKER)?;
    if fs::read_to_string(&marker).is_ok_and(|warned| warned == last.stamp) {
        return None;
    }
    fs::write(&marker, &last.stamp).ok()?;
    Some(json!({"decision": "block", "reason": reason}).to_string())
}

#[cfg(test)]
#[path = "cold_tests.rs"]
mod tests;
