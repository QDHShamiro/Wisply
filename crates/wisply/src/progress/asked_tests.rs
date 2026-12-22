use std::env;
use std::fs;
use std::path::PathBuf;

use serde_json::{Value, json};
use wisply_core::stamp_secs;

use super::{QUIET, Tongue, live, status};

const STAMPED: &str = "2026-12-22T07:36:04.296Z";

fn at() -> u64 {
    u64::try_from(stamp_secs(&STAMPED[..19]).unwrap()).unwrap()
}

fn row(kind: &str, message: Value) -> Value {
    json!({"type": kind, "isSidechain": false, "timestamp": STAMPED, "entrypoint": "cli", "message": message})
}

fn said(stop: Value) -> Value {
    row("assistant", json!({"stop_reason": stop, "content": [{"type": "text", "text": "ok"}]}))
}

fn wrote(name: &str, rows: &[Value]) -> PathBuf {
    let file = env::temp_dir().join(format!("wisply-asked-{name}-{}.jsonl", std::process::id()));
    let lines: Vec<String> = rows.iter().map(Value::to_string).collect();
    fs::write(&file, lines.join("\n") + "\n").unwrap();
    file
}

#[test]
fn short_questions_about_the_running_work_are_known() {
    for german in [
        "wie lange noch?",
        "Wie lange dauert das noch ca?",
        "wo bist du grade",
        "wie weit bist du jetzt?",
        "bist du fertig",
        "wann bist du fertig?",
        "wie lagne noch",
        "warum dauert das so lange",
        "stand?",
        "was machst du grade",
    ] {
        assert_eq!(status(german), Some(Tongue::German), "{german}");
    }
    for english in ["how long?", "how much longer", "are you done yet?", "what's taking so long", "how far are you"] {
        assert_eq!(status(english), Some(Tongue::English), "{english}");
    }
    assert_eq!(status("status?"), Some(Tongue::Open));
    assert_eq!(status("eta"), Some(Tongue::Open));
}

#[test]
fn everything_with_a_topic_of_its_own_goes_to_the_model() {
    for other in [
        "",
        "?",
        "ok",
        "weiter",
        "und jetzt?",
        "wie lange dauert der build",
        "wie lange noch, und mach danach den test",
        "warum ist das so",
        "status of the pull request",
        "/status",
        "wie lange noch bis 5 uhr",
        "how are you",
        "how does this take the lock",
        "stop",
        "wo ist das",
        "mach das jetzt fertig",
        "wie lange wie lange wie lange wie lange wie lange wie lange wie lange wie lange",
    ] {
        assert_eq!(status(other), None, "{other}");
    }
}

#[test]
fn a_turn_is_live_while_a_tool_runs() {
    let tool = said(json!("tool_use"));
    let result = row("user", json!({"content": [{"type": "tool_result", "content": "x"}]}));
    let asked = row("user", json!({"content": "wie lange noch?"}));
    let mut side = said(json!("end_turn"));
    side["isSidechain"] = json!(true);
    for (name, rows) in [
        ("tool", vec![tool.clone()]),
        ("result", vec![tool.clone(), result]),
        ("asked", vec![tool.clone(), asked]),
        ("side", vec![tool.clone(), side, json!({"type": "last-prompt"})]),
        ("streaming", vec![said(Value::Null)]),
    ] {
        let file = wrote(name, &rows);
        assert!(live(&file, "wie lange noch?", at() + 60), "{name}");
        assert!(!live(&file, "wie lange noch?", at() + QUIET + 1), "{name}");
        let _ = fs::remove_file(file);
    }
}

#[test]
fn an_ended_or_stopped_turn_is_not_live() {
    let tool = said(json!("tool_use"));
    let stopped = json!({"content": [{"type": "text", "text": "[Request interrupted by user for tool use]"}]});
    let mut app = tool.clone();
    app["entrypoint"] = json!("claude-desktop");
    for (name, rows) in [
        ("ended", vec![tool.clone(), said(json!("end_turn"))]),
        ("stopped", vec![tool, row("user", stopped)]),
        ("app", vec![app]),
        ("empty", vec![]),
    ] {
        let file = wrote(name, &rows);
        assert!(!live(&file, "status?", at() + 60), "{name}");
        let _ = fs::remove_file(file);
    }
    assert!(!live(&env::temp_dir().join("wisply-asked-missing.jsonl"), "status?", at()));
}
