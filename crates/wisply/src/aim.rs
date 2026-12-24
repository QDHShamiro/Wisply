//! What the agent is after when it opens a file: the words of the call, of what it said last and of the user's last
//! message. The parts of a big file are ranked by them.

use serde_json::Value;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use wisply_squeeze::terms;

const TAIL: u64 = 400_000;
const SAID: usize = 600;
const ASKED: usize = 1500;
const WORDS_MAX: usize = 60;

/// A helper has a transcript of its own beside the one of its chat.
pub(crate) fn transcript(event: &Value) -> Option<PathBuf> {
    let chat = PathBuf::from(event["transcript_path"].as_str().filter(|p| !p.is_empty())?);
    let Some(agent) = event["agent_id"].as_str().filter(|a| !a.is_empty()) else { return Some(chat) };
    let own = chat.with_extension("").join("subagents").join(format!("agent-{agent}.jsonl"));
    own.is_file().then_some(own)
}

pub(crate) fn tail(path: &Path) -> Option<String> {
    let mut file = File::open(path).ok()?;
    let from = file.metadata().ok()?.len().saturating_sub(TAIL);
    file.seek(SeekFrom::Start(from)).ok()?;
    let mut raw = Vec::new();
    file.take(TAIL).read_to_end(&mut raw).ok()?;
    Some(String::from_utf8_lossy(&raw).into_owned())
}

/// The text of a message; a note a program put into the chat starts with a tag and says nothing about the task.
fn text(message: &Value) -> Option<String> {
    let content = &message["message"]["content"];
    let block = || content.as_array()?.iter().rev().find(|b| b["type"] == "text")?["text"].as_str();
    let text = content.as_str().or_else(block)?.trim();
    (!text.is_empty() && !text.starts_with('<')).then(|| text.to_string())
}

/// What the agent said last and what the user asked last, as far as the end of the transcript has them.
fn talk(tail: &str) -> (Option<String>, Option<String>) {
    let (mut said, mut asked) = (None, None);
    for line in tail.lines().rev() {
        let agent = said.is_none() && line.contains(r#""type":"assistant""#) && line.contains(r#""type":"text""#);
        let user = asked.is_none()
            && line.contains(r#""type":"user""#)
            && ![r#""type":"tool_result""#, r#""isMeta":true"#].iter().any(|skip| line.contains(skip));
        if !agent && !user {
            continue;
        }
        let Ok(message) = serde_json::from_str::<Value>(line) else { continue };
        match message["type"].as_str() {
            Some("assistant") if agent => said = text(&message),
            Some("user") if user => asked = text(&message),
            _ => {}
        }
        if said.is_some() && asked.is_some() {
            break;
        }
    }
    (said, asked)
}

/// The words, best source first. `None` when the chat says nothing: then nobody knows which part of the file matters.
pub fn words(event: &Value) -> Option<Vec<String>> {
    let (said, asked) = talk(&tail(&transcript(event)?)?);
    if said.is_none() && asked.is_none() {
        return None;
    }
    let input = |key: &str| event["tool_input"][key].as_str().unwrap_or_default();
    let said = said.unwrap_or_default();
    let last = said.char_indices().rev().nth(SAID - 1).map_or(said.as_str(), |(at, _)| &said[at..]);
    let asked: String = asked.unwrap_or_default().chars().take(ASKED).collect();
    let all = [input("description"), input("command"), input("file_path"), last, &asked].join(" ");
    let mut words = terms(&all);
    words.truncate(WORDS_MAX);
    Some(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::fs;

    fn chat(tag: &str, lines: &[Value]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-aim-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s1.jsonl");
        fs::write(&file, lines.iter().map(|l| format!("{l}\n")).collect::<String>()).unwrap();
        file
    }

    fn said(who: &str, text: &str) -> Value {
        json!({"type": who, "message": {"role": who, "content": [{"type": "text", "text": text}]}})
    }

    #[test]
    fn the_last_request_and_the_last_words_count() {
        let result = json!({"type": "user", "message": {"content": [{"type": "tool_result", "content": "noise"}]}});
        let file = chat(
            "talk",
            &[
                said("user", "old question about lamps"),
                said("user", "why does the checkout lose coupons"),
                said("assistant", "Looking at the discount code"),
                result,
                said("user", "<task-notification>build done</task-notification>"),
            ],
        );
        let event = json!({"transcript_path": file, "tool_input": {"file_path": "src/cart.rs"}});
        let words = words(&event).unwrap();
        for w in ["cart", "discount", "checkout", "coupons"] {
            assert!(words.iter().any(|x| x == w), "{w} in {words:?}");
        }
        for w in ["lamps", "noise", "notification"] {
            assert!(!words.iter().any(|x| x == w), "{w} in {words:?}");
        }
    }

    #[test]
    fn a_helper_is_judged_by_its_own_task() {
        let file = chat("helper", &[said("user", "paint the lamps")]);
        let mut event = json!({"transcript_path": file, "agent_id": "a7", "tool_input": {}});
        assert_eq!(words(&event), None, "the task of the chat is not the one of the helper");
        let own = file.with_extension("").join("subagents");
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("agent-a7.jsonl"), said("user", "count the coupons").to_string()).unwrap();
        assert_eq!(words(&event).unwrap(), ["count", "coupons"]);
        event["transcript_path"] = json!("");
        assert_eq!(words(&event), None);
    }
}
