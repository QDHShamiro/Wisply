//! The prompt pyramid end to end: a typed build task locks edits through `hook post`, the daemon
//! shows and agrees the task, the end waits once for a check, examples are kept, found and
//! dropped, and the prompt hook names them and keeps praised results.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");
const SID: &str = "it-pyramid";
const EXAMPLE: &str = "Coffee shop landing page with one big photo and a preorder button";

struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> Home {
        let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
        let path = base.join(format!("ltg-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("shop")).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        Home(path)
    }

    fn shop(&self) -> PathBuf {
        self.0.join("shop")
    }

    fn command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(EXE);
        cmd.args(args)
            .current_dir(self.shop())
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CODE_SESSION_ID", SID)
            .env("WISPLY_PYRAMID", "gate")
            .env_remove("MSYSTEM");
        cmd
    }

    /// Exit code and stdout and stderr together.
    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = self.command(args).stdin(Stdio::null()).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        (out.status.code().unwrap_or(-1), text.trim_end().to_string())
    }

    fn say(&self, args: &[&str]) -> String {
        self.run(args).1
    }

    /// A hook call with its event on stdin.
    fn feed(&self, args: &[&str], event: &Value) -> String {
        let mut child = self.command(args).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(event.to_string().as_bytes()).unwrap();
        let out = child.wait_with_output().unwrap();
        String::from_utf8_lossy(&out.stdout).trim_end().to_string()
    }

    fn hook(&self, event: Value) -> String {
        self.feed(&["hook", "post"], &event)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.run(&["stop"]);
        for _ in 0..20 {
            if fs::remove_dir_all(&self.0).is_ok() || !self.0.exists() {
                return;
            }
            thread::sleep(Duration::from_millis(100));
        }
    }
}

fn id_in(text: &str) -> i64 {
    let at = text.find('#').unwrap_or_else(|| panic!("no #id in: {text}"));
    text[at + 1..].chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap()
}

fn event(name: &str, rest: Value) -> Value {
    let mut event = json!({"session_id": SID, "hook_event_name": name});
    event.as_object_mut().unwrap().extend(rest.as_object().unwrap().clone());
    event
}

/// A file of a project outside the temp folder, where edits stay free. The hook only reads the path.
fn project_file() -> PathBuf {
    PathBuf::from(if cfg!(windows) { "C:/shop/index.html" } else { "/srv/shop/index.html" })
}

fn write_at(path: &Path) -> Value {
    json!({"tool_name": "Write", "tool_input": {"file_path": path.to_string_lossy(), "content": "<h1>Coffee</h1>"}})
}

fn decision(json: &str) -> String {
    serde_json::from_str::<Value>(json).map_or_else(
        |_| String::new(),
        |v| {
            let deny = v["hookSpecificOutput"]["permissionDecision"].as_str().unwrap_or_default().to_string();
            let block = v["decision"].as_str().unwrap_or_default().to_string();
            deny + &block
        },
    )
}

#[test]
fn examples_are_kept_found_and_dropped() {
    let home = Home::new("pyramid-examples");
    assert!(home.say(&["example"]).starts_with("no examples yet"));
    let saved = home.say(&["example", "add", EXAMPLE, "clean and short"]);
    assert!(saved.starts_with("example #") && saved.ends_with("undoes it)"), "{saved}");
    let id = id_in(&saved);
    assert_eq!(home.say(&["example", "add", EXAMPLE]), format!("already saved as example #{id}"));
    let listed = home.say(&["example"]);
    assert!(listed.contains(&format!("#{id}")) && listed.contains("Coffee shop landing page"), "{listed}");
    let found = home.say(&["example", "coffee", "landing"]);
    assert!(found.contains(&format!("#{id}")), "{found}");
    assert_eq!(home.say(&["example", "spaceship"]), "no example about \"spaceship\"");
    let goal = home.say(&["pyramid", "ok", "More preorders | a preorder button on every page"]);
    assert!(goal.contains("no build task is locked in this session"), "{goal}");
    let (code, wrong) = home.run(&["example", "rm", &id_in(&goal).to_string()]);
    assert!(code != 0 && wrong.contains("is a decision note, not an example"), "{wrong}");
    assert_eq!(home.say(&["example", "rm", &id.to_string()]), format!("example #{id} removed"));
    assert!(home.say(&["example"]).starts_with("no examples yet"));
}

#[test]
fn a_typed_build_task_is_locked_agreed_checked_and_praised() {
    let home = Home::new("pyramid-flow");
    let example = id_in(&home.say(&["example", "add", EXAMPLE]));
    let page = project_file();

    let armed = home.hook(event("UserPromptSubmit", json!({"prompt": "Create a landing page for my coffee shop"})));
    assert!(armed.contains("Wisply prompt pyramid") && armed.contains("wisply pyramid ok"), "{armed}");
    assert_eq!(decision(&home.hook(event("PreToolUse", write_at(&page)))), "deny");
    let bash = json!({"tool_name": "Bash", "tool_input": {"command": "echo hi > index.html"}});
    assert_eq!(decision(&home.hook(event("PreToolUse", bash))), "deny");
    let state = home.say(&["pyramid"]);
    assert!(state.starts_with("prompt pyramid: research for \"Create a landing page for my coffee shop\""), "{state}");

    let research = home.say(&["pyramid", "coffee shop landing page"]);
    assert!(research.starts_with("prompt pyramid research for \"coffee shop landing page\":"), "{research}");
    assert!(research.contains(&format!("#{example}")), "{research}");
    let agreed = home.say(&["pyramid", "ok", "More preorders | a preorder button on every page | Stripe"]);
    assert!(agreed.contains("edits are open, run the check before you finish"), "{agreed}");
    assert_eq!(decision(&home.hook(event("PreToolUse", write_at(&page)))), "", "the agreement alone opens the edits");
    home.hook(event(
        "PostToolUse",
        json!({"tool_name": "Glob", "tool_input": {"pattern": "*.html"}, "tool_response": {}}),
    ));
    let state = home.say(&["pyramid"]);
    assert!(state.contains("goal: More preorders | check: a preorder button on every page"), "{state}");
    assert!(state.contains("researched yes | user answered yes | files changed 0"), "{state}");

    home.hook(event("PostToolUse", write_at(&page)));
    let stop = event("Stop", json!({"stop_hook_active": false, "last_assistant_message": "Done."}));
    let held = home.hook(stop.clone());
    assert_eq!(decision(&held), "block");
    assert!(held.contains("the agreed check (a preorder button on every page)"), "{held}");
    assert_eq!(decision(&home.hook(stop)), "");
    assert!(home.say(&["pyramid"]).starts_with("no build task is locked in this session"));

    let kept = home.feed(&["suggest"], &json!({"session_id": SID, "prompt": "perfekt, genau so"}));
    assert!(kept.contains("Wisply kept the result the user liked as example #"), "{kept}");
    let next = json!({"session_id": SID, "prompt": "Create a preorder page for my coffee shop"});
    let hint = home.feed(&["suggest"], &next);
    assert!(hint.contains("Wisply known answers of the user") && hint.contains("More preorders"), "{hint}");
    assert!(hint.contains("Wisply examples the user liked") && hint.contains(&format!("#{example}")), "{hint}");
    assert!(!home.feed(&["suggest"], &next).contains(&format!("#{example}")), "a hint is named once per session");
}
