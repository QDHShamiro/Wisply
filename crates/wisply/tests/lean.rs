use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");
const SESSIONS: usize = 10;
const LISTING: &str =
    "- used: runs the daily job\n- idle: a long description that no session of the last weeks needed\n";

struct Home(PathBuf);

impl Home {
    fn new(tag: &str) -> Self {
        let path = std::env::temp_dir().join(format!("wisply-it-lean-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(path.join(".claude").join("projects").join("C--work")).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        Home(path)
    }

    fn settings(&self) -> PathBuf {
        self.0.join(".claude").join("settings.json")
    }

    fn session(&self, n: usize) {
        let listing = json!({"type": "attachment", "attachment":
            {"type": "skill_listing", "content": LISTING, "names": ["used", "idle"]}});
        let command = json!({"type": "user", "message":
            {"role": "user", "content": "<command-name>/used</command-name>"}});
        let usage = json!({"input_tokens": 10, "cache_read_input_tokens": 0, "cache_creation_input_tokens": 20_000,
            "output_tokens": 100});
        let answer = json!({"type": "assistant", "timestamp": "2026-01-01T08:00:00.000Z", "message":
            {"id": format!("msg-{n}"), "model": "claude-sonnet-5-5", "usage": usage}});
        let lines = [listing, command, answer].map(|line| line.to_string()).join("\n");
        fs::write(self.0.join(".claude").join("projects").join("C--work").join(format!("s{n}.jsonl")), lines).unwrap();
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(EXE)
            .args(args)
            .current_dir(&self.0)
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join(".claude"))
            .env_remove("MSYSTEM")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&text).trim_end().to_string())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn lean_reads_first_and_apply_and_undo_touch_only_their_key() {
    let home = Home::new("apply");
    (0..SESSIONS).for_each(|n| home.session(n));
    fs::write(home.settings(), "{\"env\":{\"KEEP\":\"1\"}}").unwrap();
    let before: Value = serde_json::from_str(&fs::read_to_string(home.settings()).unwrap()).unwrap();

    let (code, out) = home.run(&["lean"]);
    assert!(code == 0 && out.starts_with("lean: 14 days, 10 sessions, 10 requests"), "{code} {out}");
    assert!(out.contains("\nskills\n  2 listed, about "), "{out}");
    assert!(out.contains("\n  1 idle for 14 days with a description: idle\n"), "{out}");
    assert!(out.contains("\n  -> wisply lean apply skills   (settings to change: 1)"), "{out}");
    assert!(out.contains("\ngroups with a setting to change: skills, memory, cache\n"), "{out}");
    assert_eq!(serde_json::from_str::<Value>(&fs::read_to_string(home.settings()).unwrap()).unwrap(), before);

    let (_, out) = home.run(&["doctor", "ai", "claude"]);
    assert!(out.contains("1 idle for 14 days with a description: idle"), "{out}");
    assert!(out.contains("wisply lean apply skills (back: wisply lean undo skills)"), "{out}");
    assert!(out.contains("requests above 200k context: 0.0 %, above 400k: 0.0 %"), "{out}");

    let (code, out) = home.run(&["lean", "spent"]);
    assert_eq!((code, out.as_str()), (0, "lean spent: no Claude Code request in the last 14 days"));

    let (code, out) = home.run(&["lean", "apply", "skills"]);
    assert!(code == 0 && out.starts_with("set skillOverrides.idle = \"name-only\" ("), "{code} {out}");
    let now: Value = serde_json::from_str(&fs::read_to_string(home.settings()).unwrap()).unwrap();
    assert_eq!(now, json!({"env": {"KEEP": "1"}, "skillOverrides": {"idle": "name-only"}}));
    let (_, out) = home.run(&["lean"]);
    assert!(!out.contains("lean apply skills") && out.contains("\napplied by lean: skills 1\n"), "{out}");
    assert!(out.contains("\ngroups with a setting to change: memory, cache\n"), "{out}");
    let (code, out) = home.run(&["lean", "report"]);
    assert!(code == 0 && out.starts_with("lean report: too early, 0 sessions since lean was applied"), "{code} {out}");

    let (code, out) = home.run(&["lean", "apply", "memory"]);
    assert!(code == 0 && out.starts_with("set autoMemoryEnabled = false ("), "{code} {out}");
    let (_, out) = home.run(&["lean"]);
    assert!(out.contains("\ngroups with a setting to change: cache\n"), "{out}");
    let (code, out) = home.run(&["lean", "undo", "memory"]);
    assert!(code == 0 && out == "removed autoMemoryEnabled", "{code} {out}");

    let (code, out) = home.run(&["lean", "undo"]);
    assert!(code == 0 && out == "removed skillOverrides.idle", "{code} {out}");
    assert_eq!(serde_json::from_str::<Value>(&fs::read_to_string(home.settings()).unwrap()).unwrap(), before);
    assert_eq!(home.run(&["lean", "undo"]), (0, "nothing to undo".to_string()));
}

#[test]
fn lean_says_what_is_wrong_and_checks_the_texts() {
    let home = Home::new("check");
    let (code, out) = home.run(&["lean"]);
    assert!(code == 0 && out.starts_with("lean: no Claude Code session in the last 14 days under "), "{code} {out}");
    for bad in [&["lean", "apply"][..], &["lean", "apply", "everything"], &["lean", "shrink"], &["lean", "spent", "99"]]
    {
        let (code, out) = home.run(bad);
        assert!(code == 2 && out.contains("\nusage: wisply lean [status] | apply <"), "{bad:?} {code} {out}");
    }
    assert_eq!(home.run(&["lean", "report"]).1.split(',').next(), Some("lean report: nothing applied yet"));
    let (code, out) = home.run(&["lean", "check"]);
    assert!(code == 0 && out.ends_with("lean check: pass"), "{code} {out}");
    fs::write(home.0.join(".claude").join("CLAUDE.md"), "rule ".repeat(2_000)).unwrap();
    let (code, out) = home.run(&["lean", "check"]);
    assert!(code == 1 && out.starts_with("FAIL CLAUDE.md (user): 2.5k tokens in every session (limit 2.0k)"), "{out}");
    let (code, out) = home.run(&["lean", "--help"]);
    assert!(
        code == 0
            && out.starts_with(
                "lean | lean apply <skills|connectors|tools|helpers|memory|effort|compact|cache|texts|all>"
            ),
        "{out}"
    );
}

#[test]
fn the_score_asks_before_it_changes_something_and_every_step_can_be_taken_back() {
    let home = Home::new("score");
    (0..SESSIONS).for_each(|n| home.session(n));
    fs::write(home.settings(), "{\"env\":{\"KEEP\":\"1\"}}").unwrap();
    let settings = || serde_json::from_str::<Value>(&fs::read_to_string(home.settings()).unwrap()).unwrap();
    let before = settings();
    let points = |out: &str| -> u32 {
        let line = out.lines().find_map(|l| l.strip_prefix("setup: ")).unwrap_or_else(|| panic!("{out}"));
        line.split(' ').next().unwrap().parse().unwrap()
    };

    let first_look = home.run(&["doctor"]).1;
    assert!(first_look.contains("-> fix: wisply doctor score (0 to 100 points"), "{first_look}");
    let (code, out) = home.run(&["doctor", "score"]);
    assert!(code == 0 && out.contains("open [idle] Not used for 14 days, but sent along"), "{code} {out}");
    assert!(out.contains("with every request: 1 skill, Claude Code's own memory, which is empty\n"), "{out}");
    assert!(out.contains("open [lean:cache] ") && out.contains("-> wisply doctor score yes lean:cache "), "{out}");
    assert!(!out.contains("[app:") && !out.contains("[plugin]"), "not for a second home: {out}");
    assert_eq!(settings(), before, "looking changes nothing");
    let first = points(&out);
    assert!(home.run(&["doctor"]).1.contains(&format!("{first} of 100 points, ")));

    let (code, out) = home.run(&["doctor", "score", "yes", "idle", "lean:cache"]);
    assert!(code == 0 && out.contains("done Took out of every request: 1 skill, "), "{code} {out}");
    assert_eq!(settings()["skillOverrides"], json!({"idle": "name-only"}));
    assert_eq!(settings()["autoMemoryEnabled"], json!(false));
    let second = points(&out);
    assert!(second > first, "{first} then {second}: {out}");

    let (code, out) = home.run(&["doctor", "score", "undo", "idle"]);
    assert!(
        code == 0 && out.starts_with("done took back: ") && out.contains("removed skillOverrides.idle"),
        "{code} {out}"
    );
    assert!(settings().get("skillOverrides").is_none() && settings().get("autoMemoryEnabled").is_none(), "{out}");
    assert!(!out.contains("open [idle]"), "wanted that way now: {out}");
    let (code, out) = home.run(&["doctor", "score", "undo", "lean:cache"]);
    assert!(code == 0 && points(&out) >= second, "{code} {out}");
    assert_eq!(settings(), before);

    let left: Vec<String> = out
        .lines()
        .filter_map(|l| l.strip_prefix("open [").or_else(|| l.strip_prefix("by hand ["))?.split(']').next())
        .map(str::to_string)
        .collect();
    let mut last = out;
    for key in &left {
        last = home.run(&["doctor", "score", "no", key]).1;
    }
    assert_eq!(last.lines().count(), 1, "{last}");
    assert_eq!(points(&last), 100, "{last}");
    for bad in [&["doctor", "score", "maybe"][..], &["doctor", "score", "no"], &["doctor", "score", "no", "nope"]] {
        assert_eq!(home.run(bad).0, 2, "{bad:?}");
    }
    assert_eq!(home.run(&["doctor", "score", "yes", "nope"]).0, 1);
}
