//! `wisply test` end to end: recorded in a browser that only answers, played twice, and checked again by the hook
//! after a change. The browser here is a small shop with one button; `broken` makes the button fail.

use std::fs;
use std::io::Write;
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");
const HOOK: &str = env!("CARGO_BIN_EXE_wisply");

struct Home(PathBuf);

impl Home {
    fn new() -> Home {
        let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
        let path = base.join(format!("ltw-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join("shop").join(".git")).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        fs::write(path.join("config.json"), r#"{"browser":"brave"}"#).unwrap();
        Home(path)
    }

    fn shop(&self) -> PathBuf {
        self.0.join("shop")
    }

    fn command(&self, exe: &str, args: &[&str]) -> Command {
        let mut run = Command::new(exe);
        run.args(args)
            .current_dir(self.shop())
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CODE_SESSION_ID", "wt-1")
            .env("WISPLY_TEST_PATIENT", "1")
            .env_remove("MSYSTEM");
        run
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = self.command(EXE, args).stdin(Stdio::null()).output().unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    }

    fn hook(&self, event: &Value) -> String {
        let mut child =
            self.command(HOOK, &["hook", "post"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        child.stdin.take().unwrap().write_all(event.to_string().as_bytes()).unwrap();
        String::from_utf8_lossy(&child.wait_with_output().unwrap().stdout).trim_end().to_string()
    }

    /// A change in the project, then the end of the reply.
    fn change(&self) -> String {
        let cwd = self.shop().to_string_lossy().into_owned();
        self.hook(&json!({"session_id": "wt-1", "hook_event_name": "PostToolUse", "tool_name": "Bash", "cwd": cwd,
                          "tool_input": {"command": "sed -i s/a/b/ app.js"}, "tool_response": {"stdout": ""}}));
        self.hook(&json!({"session_id": "wt-1", "hook_event_name": "Stop", "cwd": cwd}))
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

/// What `snap.js` would say about these lines.
fn look(code: &str, lines: &[&str]) -> String {
    let first = code.lines().next().unwrap_or("");
    let list = first.trim_start_matches("const want = ").trim_end_matches(';');
    let want: Vec<String> = serde_json::from_str(list).unwrap_or_default();
    let missing: Vec<usize> = (0..want.len()).filter(|i| !lines.contains(&want[*i].as_str())).collect();
    json!({"wt": 1, "path": "/", "host": "127.0.0.1", "busy": false, "lines": lines, "failed": [],
           "missing": missing, "changed": []})
    .to_string()
}

fn shop(link: wisply_proto::Link, url: String, broken: Arc<AtomicBool>) {
    let mut lines = vec!["Sign in"];
    while let Ok(raw) = link.recv() {
        let msg: Value = serde_json::from_slice(&raw).unwrap();
        let Some(id) = msg["id"].as_u64().filter(|id| *id != 0) else { continue };
        let page = json!({"tab": "t1", "url": url});
        let mut reply = match msg["cmd"].as_str().unwrap_or("") {
            "open" => {
                assert_eq!(msg["args"]["uncached"], true, "a test must never look at a kept page: {msg}");
                lines = vec!["Sign in"];
                json!({"ok": true, "created": true, "where": page, "out": format!("opened t1 {url}")})
            }
            "click" => {
                let bad = broken.load(Ordering::Relaxed);
                lines = if bad { vec!["Sign in", "Something went wrong"] } else { vec!["Welcome back, Ada"] };
                json!({"ok": true, "where": page, "out": "clicked"})
            }
            "js" => json!({"ok": true, "where": page, "out": look(msg["args"]["code"].as_str().unwrap_or(""), &lines)}),
            "record-stop" => json!({"ok": true, "steps": [
                {"t": 1.0, "cmd": "open", "args": [url], "flags": {}},
                {"t": 2.0, "cmd": "click", "args": ["Sign in"], "flags": {}}]}),
            "cleanup" => json!({"ok": true, "closed": 1, "shut": ["t1"]}),
            _ => json!({"ok": true, "where": page, "out": "t1"}),
        };
        reply["id"] = json!(id);
        if link.send(reply.to_string().as_bytes()).is_err() {
            return;
        }
    }
}

#[test]
fn a_recorded_page_is_checked_after_every_change() {
    let home = Home::new();
    assert_eq!(home.run(&["ping"]).1, "pong");
    let Some(token) = wisply_proto::key_token(&home.0) else { panic!("no key") };
    let Ok(link) = wisply_proto::Link::connect(&home.0) else { panic!("no daemon") };
    let version = wisply_core::ext_version(env!("CARGO_PKG_VERSION"));
    let hello = json!({"type": "hello", "token": token, "brand": "Brave", "browserVersion": "1.80", "ext": version,
                       "focused": true, "epoch": 1});
    link.send(hello.to_string().as_bytes()).unwrap();
    link.recv().unwrap();
    let server = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", server.local_addr().unwrap());
    let broken = Arc::new(AtomicBool::new(false));
    let (at, state) = (url.clone(), Arc::clone(&broken));
    let browser = thread::spawn(move || shop(link, at, state));

    let (code, far) = home.run(&["test", "start", "pay", "https://example.com"]);
    assert!(code == 1 && far.contains("example.com is not a page on this computer"), "{far}");
    let (code, none) = home.run(&["test"]);
    assert!(code == 0 && none.starts_with("no web tests for "), "{none}");
    let (code, started) = home.run(&["test", "start", "login", &url]);
    assert!(code == 0 && started.starts_with("recording the test login"), "{started}");
    let (code, kept) = home.run(&["test", "stop"]);
    assert!(code == 0 && kept.starts_with("kept test login (2 steps, "), "{kept}");
    assert!(kept.contains("-> \"Sign in\"") && kept.contains("-> \"Welcome back, Ada\""), "{kept}");
    let (code, fine) = home.run(&["test", "run"]);
    assert!(code == 0 && fine.starts_with("ok login ("), "{fine}");

    let quiet = home.hook(&json!({"session_id": "wt-1", "hook_event_name": "Stop"}));
    assert!(!quiet.contains("wisply test"), "nothing changed: {quiet}");
    let good = home.change();
    if good.contains("not run while") {
        eprintln!("skipped: {good}");
        return;
    }
    assert!(good.contains("systemMessage") && good.contains("ok login ("), "{good}");
    broken.store(true, Ordering::Relaxed);
    let (code, bad) = home.run(&["test", "run", "login"]);
    assert!(code == 1 && bad.starts_with("BROKEN login at step 2/2 (click \"Sign in\""), "{bad}");
    assert!(bad.contains("missing: \"Welcome back, Ada\"") && bad.contains("\"Something went wrong\""), "{bad}");
    let sent_back = home.change();
    assert!(sent_back.contains("\"decision\":\"block\"") && sent_back.contains("Welcome back, Ada"), "{sent_back}");
    let same = home.change();
    assert!(!same.contains("\"decision\"") && same.contains("still broken"), "{same}");
    let (code, new) = home.run(&["test", "accept", "login"]);
    assert!(code == 0 && new.contains("-> \"Something went wrong\""), "{new}");
    drop(server);
    let off = home.change();
    assert!(off.contains("the server is not running") && !off.contains("\"decision\""), "{off}");
    assert_eq!(home.run(&["test", "rm", "login"]), (0, "removed test login".into()));
    assert_eq!(home.run(&["stop"]).1, "wisply daemon stopped");
    browser.join().unwrap();
}
