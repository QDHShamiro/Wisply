//! A one-time nudge in Claude's chat: after the second wait-and-poll command or the third build in a
//! session, the PostToolUse hook says once that `wisply job` can do this in the background. Built into
//! both binaries, so it reads `job_hint` from config.json itself.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

const POLL_AT: u32 = 2;
const BUILD_AT: u32 = 3;
const KEEP: Duration = Duration::from_secs(7 * 86_400);
const SID_MAX: usize = 80;
const POLLS: [&str; 7] = ["sleep ", "gh pr checks", "gh run view", "gh run list", "gh run watch", "until ", "while "];
const BUILDS: [&str; 13] = [
    "cargo build",
    "cargo test",
    "cargo clippy",
    "cargo nextest",
    "npm run build",
    "npm test",
    "pnpm build",
    "mvn ",
    "gradle",
    "pytest",
    "go test",
    "dotnet build",
    "dotnet test",
];
const HINT: &str = "Wisply tip: waits and builds like this can run in the background with a cheap helper and come \
                    back as one short report, which keeps their output out of this chat: wisply job \"<task>\" \
                    --check \"<command>\" (run it in the background; wisply job help). Keep the thinking here.";

/// `p` for a command that waits or polls, `b` for a build or test run.
pub fn kind(command: &str) -> Option<char> {
    let low = command.to_lowercase();
    if low.starts_with("sleep") || POLLS.iter().any(|p| low.contains(p)) {
        Some('p')
    } else if BUILDS.iter().any(|b| low.contains(b)) {
        Some('b')
    } else {
        None
    }
}

fn enabled(home: &Path) -> bool {
    let cfg = fs::read_to_string(home.join("config.json")).ok();
    let cfg: Option<Value> = cfg.and_then(|text| serde_json::from_str(&text).ok());
    cfg.and_then(|c| c.get("job_hint").and_then(Value::as_bool)).unwrap_or(true)
}

/// Counts as `p=1 b=2`; `shown` once the tip was given in this session.
pub fn step(state: &str, kind: char) -> (String, bool) {
    if state.trim() == "shown" {
        return ("shown".into(), false);
    }
    let count = |key: &str| {
        state
            .split_whitespace()
            .find_map(|part| part.strip_prefix(key))
            .and_then(|n| n.parse::<u32>().ok())
            .unwrap_or(0)
    };
    let (mut polls, mut builds) = (count("p="), count("b="));
    if kind == 'p' {
        polls += 1;
    } else {
        builds += 1;
    }
    if polls >= POLL_AT || builds >= BUILD_AT {
        ("shown".into(), true)
    } else {
        (format!("p={polls} b={builds}"), false)
    }
}

fn tidy(dir: &Path) {
    let now = SystemTime::now();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if old.is_some_and(|age| age > KEEP) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// The tip to add to this PostToolUse reply, at most once per session.
pub fn hint(home: &Path, event: &Value) -> Option<String> {
    if std::env::var_os("WISPLY_JOB").is_some() || event["tool_name"] != "Bash" {
        return None;
    }
    let command = event["tool_input"]["command"].as_str()?;
    if command.contains("wisply job") {
        return None;
    }
    let kind = kind(command)?;
    let sid: String = event["session_id"]
        .as_str()?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(SID_MAX)
        .collect();
    if sid.is_empty() || !enabled(home) {
        return None;
    }
    let dir = home.join("jobs").join("hint");
    let path = dir.join(&sid);
    let before = fs::read_to_string(&path).ok();
    let (state, show) = step(before.as_deref().unwrap_or_default(), kind);
    if fs::create_dir_all(&dir).is_err() || fs::write(&path, state).is_err() {
        return None;
    }
    if before.is_none() {
        tidy(&dir);
    }
    show.then(|| HINT.to_string())
}

/// Adds the tip to the hook's reply as `additionalContext`, or makes a reply that only carries it.
pub fn reply(reply: Option<String>, hint: Option<String>) -> Option<String> {
    let Some(hint) = hint else { return reply };
    let mut value: Value = match reply.as_deref() {
        None => json!({}),
        Some(text) => match serde_json::from_str::<Value>(text) {
            Ok(value) if value.is_object() => value,
            _ => return reply,
        },
    };
    let spec = &mut value["hookSpecificOutput"];
    if !spec.is_object() {
        *spec = json!({});
    }
    spec["hookEventName"] = json!("PostToolUse");
    let context = match spec["additionalContext"].as_str() {
        Some(old) if !old.is_empty() => format!("{old}\n\n{hint}"),
        _ => hint,
    };
    spec["additionalContext"] = json!(context);
    Some(value.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polls_hint_at_the_second_and_builds_at_the_third_then_never_again() {
        assert_eq!(kind("sleep 30 && gh pr checks 5"), Some('p'));
        assert_eq!(kind("rtk cargo test -p wisply"), Some('b'));
        assert_eq!(kind("git status"), None);
        let (one, shown) = step("", 'p');
        assert_eq!((one.as_str(), shown), ("p=1 b=0", false));
        assert_eq!(step(&one, 'p'), ("shown".into(), true));
        let (b2, _) = step(&step("", 'b').0, 'b');
        assert_eq!(step(&b2, 'b'), ("shown".into(), true));
        assert_eq!(step("shown", 'p'), ("shown".into(), false));
    }

    #[test]
    fn the_tip_joins_an_existing_reply_or_makes_its_own() {
        assert_eq!(reply(Some("x".into()), None).as_deref(), Some("x"));
        let alone: Value = serde_json::from_str(&reply(None, Some("tip".into())).unwrap()).unwrap();
        assert_eq!(alone["hookSpecificOutput"]["hookEventName"], "PostToolUse");
        assert_eq!(alone["hookSpecificOutput"]["additionalContext"], "tip");
        let old = json!({"hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": "a", "updatedToolOutput": "o"}});
        let merged: Value = serde_json::from_str(&reply(Some(old.to_string()), Some("tip".into())).unwrap()).unwrap();
        assert_eq!(merged["hookSpecificOutput"]["additionalContext"], "a\n\ntip");
        assert_eq!(merged["hookSpecificOutput"]["updatedToolOutput"], "o");
        assert_eq!(reply(Some("plain text".into()), Some("tip".into())).as_deref(), Some("plain text"));
    }
}
