//! The cache of a Claude Code helper lives five minutes, and that of a chat too when it is set so. A command waited on
//! for longer makes the next request pay the whole context again, so its time limit ends before that: Claude Code then
//! moves the command to the background, where it runs on, and the model is back while its context is still cached.
use std::env;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

const CAP_MS: u64 = 240_000;
const PLAIN_MS: u64 = 120_000;
const SWITCH: &str = "helper_wait";
const HOUR: &str = "1h";
const TTL: &str = "subagentPromptCacheTtl";
/// Where auto mode lets a hook change a call without a second look.
const SEEN_IN: [&str; 2] = ["cli", "claude-vscode"];

type Env<'a> = &'a dyn Fn(&str) -> Option<String>;

fn on(env: Env, key: &str) -> bool {
    env(key).is_some_and(|v| !matches!(v.trim().to_lowercase().as_str(), "" | "0" | "false" | "no" | "off"))
}

fn helper(event: &Value) -> bool {
    event["agent_id"].as_str().is_some_and(|id| !id.is_empty())
}

/// The whole input of the call with the shorter limit, for a helper or a chat in a window that would wait too long.
fn shorter(event: &Value, env: Env) -> Option<Value> {
    if event["hook_event_name"] != "PreToolUse" || event["tool_name"] != "Bash" {
        return None;
    }
    let input = event["tool_input"].as_object()?;
    let set = |key: &str| input.get(key).and_then(Value::as_bool) == Some(true);
    if set("run_in_background") || set("dangerouslyDisableSandbox") || on(env, "CLAUDE_CODE_DISABLE_BACKGROUND_TASKS") {
        return None;
    }
    let usual = || env("BASH_DEFAULT_TIMEOUT_MS").and_then(|v| v.trim().parse().ok()).unwrap_or(PLAIN_MS);
    if input.get("timeout").and_then(Value::as_u64).unwrap_or_else(usual) <= CAP_MS {
        return None;
    }
    let window = || env("CLAUDE_CODE_ENTRYPOINT").is_some_and(|e| SEEN_IN.contains(&e.as_str()));
    if (event["permission_mode"] == "auto" || !helper(event)) && !window() {
        return None;
    }
    let mut input = input.clone();
    input.insert("timeout".to_string(), json!(CAP_MS));
    Some(Value::Object(input))
}

fn hour_cache(env: Env, claude: &Path) -> bool {
    if on(env, "FORCE_PROMPT_CACHING_5M") {
        return false;
    }
    if let Some(ttl) = env("CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL").filter(|t| !t.is_empty()) {
        return ttl == HOUR;
    }
    let settings = || serde_json::from_slice::<Value>(&fs::read(claude.join("settings.json")).ok()?).ok();
    on(env, "ENABLE_PROMPT_CACHING_1H") || settings().is_some_and(|s| s[TTL] == HOUR)
}

/// Whether the last cache write of this transcript was for an hour. Quotes inside a message are escaped there, so the
/// bare names only match the numbers of a request.
fn hour_written(tail: &str) -> Option<bool> {
    let number = |line: &str, key: &str| -> u64 {
        let Some((_, rest)) = line.split_once(key) else { return 0 };
        rest.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0)
    };
    tail.lines().rev().find_map(|line| {
        let hour = number(line, r#""ephemeral_1h_input_tokens":"#);
        (hour + number(line, r#""ephemeral_5m_input_tokens":"#) > 0).then_some(hour > 0)
    })
}

/// A chat keeps its cache for an hour unless its own transcript says otherwise.
fn long_lived(event: &Value, env: Env) -> bool {
    if helper(event) {
        return hour_cache(env, &crate::hookform::claude_dir());
    }
    let tail = event["transcript_path"].as_str().and_then(|path| crate::aim::tail(Path::new(path)));
    tail.and_then(|text| hour_written(&text)).unwrap_or(true)
}

/// The answer of the other hooks, with the shorter limit in it when this call needs one.
pub fn with(root: &Path, event: &Value, answer: Option<String>) -> Option<String> {
    let env = |key: &str| env::var(key).ok();
    let Some(input) = shorter(event, &env) else { return answer };
    if crate::progress::switched(&root.join("config.json"), SWITCH) == Some(false) || long_lived(event, &env) {
        return answer;
    }
    merged(answer, input)
}

fn merged(answer: Option<String>, input: Value) -> Option<String> {
    let mut out = match answer.as_deref().map(serde_json::from_str::<Value>) {
        None => json!({"hookSpecificOutput": {"hookEventName": "PreToolUse"}}),
        Some(Ok(v)) if v["hookSpecificOutput"].is_object() => v,
        Some(_) => return answer,
    };
    if out["hookSpecificOutput"].get("permissionDecision").is_some() {
        return answer;
    }
    out["hookSpecificOutput"]["updatedInput"] = input;
    Some(out.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(input: Value) -> Value {
        json!({"hook_event_name": "PreToolUse", "tool_name": "Bash", "agent_id": "a1", "tool_input": input})
    }

    fn vars(list: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key| list.iter().find(|(k, _)| *k == key).map(|(_, v)| (*v).to_string())
    }

    #[test]
    fn a_helper_comes_back_before_its_cache_is_gone() {
        let none = vars(&[]);
        let long = json!({"command": "cargo test", "description": "Test", "timeout": 600_000});
        let want = json!({"command": "cargo test", "description": "Test", "timeout": 240_000});
        assert_eq!(shorter(&call(long.clone()), &none), Some(want));
        for short in [json!({"command": "ls"}), json!({"command": "ls", "timeout": 240_000})] {
            assert_eq!(shorter(&call(short), &none), None);
        }
        let slow = vars(&[("BASH_DEFAULT_TIMEOUT_MS", "300000")]);
        assert_eq!(shorter(&call(json!({"command": "ls"})), &slow).unwrap()["timeout"], 240_000);
        let mut chat = call(long.clone());
        chat.as_object_mut().unwrap().remove("agent_id");
        assert_eq!(shorter(&chat, &none), None);
        assert_eq!(shorter(&chat, &vars(&[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")])), None);
        assert!(shorter(&chat, &vars(&[("CLAUDE_CODE_ENTRYPOINT", "cli")])).is_some());
        for flag in ["run_in_background", "dangerouslyDisableSandbox"] {
            let mut other = long.clone();
            other[flag] = json!(true);
            assert_eq!(shorter(&call(other), &none), None, "{flag}");
        }
        let killed = vars(&[("CLAUDE_CODE_DISABLE_BACKGROUND_TASKS", "1")]);
        assert_eq!(shorter(&call(long), &killed), None);
    }

    #[test]
    fn auto_mode_only_where_it_accepts_a_changed_call() {
        let mut event = call(json!({"command": "cargo test", "timeout": 600_000}));
        event["permission_mode"] = json!("auto");
        assert!(shorter(&event, &vars(&[("CLAUDE_CODE_ENTRYPOINT", "cli")])).is_some());
        assert!(shorter(&event, &vars(&[("CLAUDE_CODE_ENTRYPOINT", "sdk-cli")])).is_none());
        assert!(shorter(&event, &vars(&[])).is_none());
    }

    #[test]
    fn a_cache_of_one_hour_needs_no_shorter_wait() {
        let dir = env::temp_dir().join(format!("wisply-waits-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(!hour_cache(&vars(&[]), &dir));
        assert!(hour_cache(&vars(&[("ENABLE_PROMPT_CACHING_1H", "1")]), &dir));
        assert!(hour_cache(&vars(&[("CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL", "1h")]), &dir));
        fs::write(dir.join("settings.json"), r#"{"subagentPromptCacheTtl": "1h"}"#).unwrap();
        assert!(hour_cache(&vars(&[]), &dir));
        assert!(!hour_cache(&vars(&[("CLAUDE_CODE_SUBAGENT_PROMPT_CACHE_TTL", "5m")]), &dir));
        assert!(!hour_cache(&vars(&[("FORCE_PROMPT_CACHING_5M", "1")]), &dir));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_chat_is_only_shortened_when_its_own_cache_is_short() {
        let row = |five: u64, hour: u64| {
            let split = json!({"ephemeral_1h_input_tokens": hour, "ephemeral_5m_input_tokens": five});
            json!({"type": "assistant", "message": {"usage": {"cache_creation": split}}}).to_string()
        };
        let quoted = json!({"type": "user", "message": {"content": row(0, 7)}}).to_string();
        assert_eq!(hour_written(&[row(0, 5), row(9, 0), row(0, 0), quoted].join("\n")), Some(false));
        assert_eq!(hour_written(&[row(9, 0), row(0, 5)].join("\n")), Some(true));
        assert_eq!(hour_written(&row(0, 0)), None);
        let file = env::temp_dir().join(format!("wisply-waits-chat-{}.jsonl", std::process::id()));
        fs::write(&file, row(9, 0)).unwrap();
        let mut event = json!({"transcript_path": file.to_string_lossy()});
        assert!(!long_lived(&event, &vars(&[])));
        event["transcript_path"] = json!("nowhere.jsonl");
        assert!(long_lived(&event, &vars(&[])));
        fs::remove_file(&file).unwrap();
    }

    #[test]
    fn other_hook_answers_stay() {
        let input = json!({"command": "x", "timeout": 240_000});
        let out = |answer: Option<&str>| merged(answer.map(String::from), input.clone()).unwrap();
        let alone: Value = serde_json::from_str(&out(None)).unwrap();
        assert_eq!(
            alone,
            json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "updatedInput": input.clone()}})
        );
        let hint = r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","additionalContext":"seen"}}"#;
        let both: Value = serde_json::from_str(&out(Some(hint))).unwrap();
        assert_eq!(both["hookSpecificOutput"]["additionalContext"], "seen");
        assert_eq!(both["hookSpecificOutput"]["updatedInput"], input);
        let no = r#"{"hookSpecificOutput":{"hookEventName":"PreToolUse","permissionDecision":"deny"}}"#;
        assert_eq!(out(Some(no)), no);
        assert_eq!(out(Some("plain words")), "plain words");
    }
}
