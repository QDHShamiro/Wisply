//! `wisply setup --questions` and `--answers` in a home of their own: what is asked, what an answer changes, and that
//! nothing the user wrote is lost.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{Value, json};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");
const OWN: &str = "# My rules\r\n\r\n- Tabs, never spaces  \r\n- Ask Mia about invoices\r\n";
const SETTINGS: &str = r#"{"model":"opus","permissions":{"deny":["Read(.env)"]},"z":[1,2]}"#;

/// A user with Claude Code and Codex; Wisply's own folder is not there yet.
struct User(PathBuf);

impl User {
    fn new(tag: &str) -> User {
        let dir = std::env::temp_dir().join(format!("wsa-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for part in ["claude", "codex", "project"] {
            fs::create_dir_all(dir.join(part)).unwrap();
        }
        fs::write(dir.join("claude/CLAUDE.md"), OWN).unwrap();
        fs::write(dir.join("claude/settings.json"), SETTINGS).unwrap();
        fs::write(dir.join(".gitconfig"), "[user]\n\tname = Max Muster\n").unwrap();
        User(dir)
    }

    fn run_with(&self, args: &[&str], more: &[(&str, &str)]) -> (i32, String) {
        let out = Command::new(EXE)
            .args(args)
            .current_dir(self.0.join("project"))
            .env("WISPLY_HOME", self.0.join("w"))
            .env("WISPLY_SOURCE", concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CODEX_HOME", self.0.join("codex"))
            .env("CLAUDE_CODE_SESSION_ID", "it-answers")
            .env_remove("CLAUDE_CODE_ENTRYPOINT")
            .env_remove("MSYSTEM")
            .envs(more.iter().copied())
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        (out.status.code().unwrap_or(-1), text.trim_end().to_string())
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        self.run_with(args, &[])
    }

    fn ids(&self, args: &[&str]) -> Vec<String> {
        let (code, out) = self.run(args);
        assert_eq!(code, 0, "{out}");
        let all: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
        let windows = all["windows"].as_array().unwrap();
        assert!(windows.iter().all(|w| (1..=4).contains(&w.as_array().unwrap().len())), "{out}");
        windows.iter().flat_map(|w| w.as_array().unwrap()).map(|q| q["id"].as_str().unwrap().to_string()).collect()
    }

    fn text(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).unwrap_or_default()
    }

    fn settings(&self) -> Value {
        serde_json::from_str(&self.text("claude/settings.json")).unwrap()
    }
}

impl Drop for User {
    fn drop(&mut self) {
        let _ = self.run(&["stop"]);
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn questions_change_nothing_and_answers_do_all_of_it() {
    let user = User::new("all");
    let asked = user.ids(&["setup", "--questions"]);
    assert!(!user.0.join("w").exists(), "asking writes nothing");
    assert!(asked.len() <= 16 && asked.len() >= 11, "{asked:?}");
    assert_eq!(asked[..4], ["name", "language", "style", "level"]);
    assert!(!asked.iter().any(|id| ["saving", "doubles", "tidy"].contains(&id.as_str())), "{asked:?}");

    let (code, out) = user.run(&["setup", "--manual", "--answers", "name=Max", "rights=bypassPermissions"]);
    assert!(code == 2 && out.contains("rights is one of auto, edits, ask"), "{out}");
    assert!(!user.0.join("w").exists() && user.text("claude/CLAUDE.md") == OWN, "a wrong answer stops all of it");

    let answers = [
        "setup",
        "--manual",
        "--answers",
        "name=Max",
        "language=German",
        "style=short",
        "level=new",
        "work=code,my band",
        "ask_first=delete,pay",
        "check=prove",
        "rights=auto",
        "models=split",
        "statusline=on",
        "update=notify",
    ];
    let (code, out) = user.run(&answers);
    assert!(code == 0 && out.contains("as you answered:") && !out.contains("not done"), "{out}");
    let md = user.text("claude/CLAUDE.md");
    assert!(md.starts_with(OWN), "{md}");
    for line in
        ["- Call me Max.", "- Answer in German.", "programs and websites; my band.", "delete files or spend money."]
    {
        assert!(md.contains(line), "{line}: {md}");
    }
    assert!(user.text("codex/AGENTS.md").contains("- Call me Max."), "Codex gets it too");
    let set = user.settings();
    assert_eq!((&set["permissions"]["defaultMode"], &set["z"]), (&json!("auto"), &json!([1, 2])));
    assert_eq!((&set["permissions"]["deny"][0], &set["model"]), (&json!("Read(.env)"), &json!("sonnet")));
    assert!(set["statusLine"]["command"].as_str().unwrap().ends_with(" statusline"), "{set}");
    assert!(user.text("w/config.json").contains("notify") && user.0.join("claude/agents/Explore.md").is_file());

    let left = user.ids(&["setup", "--questions"]);
    assert!(left.iter().all(|id| ["phone", "search"].contains(&id.as_str())), "{left:?}");
    // How many there are depends on the computer: what cannot work here is never asked.
    let all = user.ids(&["setup", "--questions", "all"]);
    assert!(asked.iter().all(|id| all.contains(id)), "{asked:?} {all:?}");

    let before = (user.text("claude/CLAUDE.md"), user.text("claude/settings.json"), user.text("w/setup/answers.json"));
    let (code, out) = user.run(&answers);
    assert!(code == 0 && !out.contains("copied the"), "a second run changes nothing: {out}");
    let after = (user.text("claude/CLAUDE.md"), user.text("claude/settings.json"), user.text("w/setup/answers.json"));
    assert_eq!(before, after);

    let (_, out) = user.run(&["setup", "--manual", "--answers", "name=Mia"]);
    let md = user.text("claude/CLAUDE.md");
    assert!(
        md.contains("Call me Mia.") && !md.contains("Call me Max.") && md.contains("- Answer in German."),
        "{out}{md}"
    );

    for _ in 0..2 {
        let (code, out) = user.run(&["setup", "--undo"]);
        assert_eq!(code, 0, "{out}");
    }
    assert_eq!(user.text("claude/CLAUDE.md"), OWN);
    assert_eq!(user.settings(), serde_json::from_str::<Value>(SETTINGS).unwrap());
    assert!(!user.0.join("codex/AGENTS.md").exists() && !user.0.join("claude/agents/Explore.md").exists());
    assert!(!user.0.join("w/setup/answers.json").exists());
}

#[test]
fn a_long_file_and_doubles_are_asked_about_and_a_no_is_kept() {
    let user = User::new("tidy");
    fs::write(user.0.join("claude/CLAUDE.md"), "- a rule that is written down in many words\n".repeat(400)).unwrap();
    let plugins = r#"{"enabledPlugins":{"playwright@official":true}}"#;
    fs::write(user.0.join("claude/settings.json"), plugins).unwrap();
    let asked = user.ids(&["setup", "--questions"]);
    assert!(asked.contains(&"tidy".to_string()) && asked.contains(&"doubles".to_string()), "{asked:?}");
    let (code, out) = user.run(&["setup", "--manual", "--answers", "tidy=yes", "doubles=playwright@official"]);
    assert!(
        code == 0 && out.contains("next, for the AI: tidy") && out.contains("off from the next session on"),
        "{out}"
    );
    assert_eq!(user.settings()["enabledPlugins"]["playwright@official"], false);
    assert!(user.ids(&["setup", "--questions"]).contains(&"tidy".to_string()), "a yes is asked again while it is long");
    let (code, out) = user.run(&["setup", "--manual", "--answers", "tidy=no"]);
    assert!(code == 0 && !out.contains("next, for the AI"), "{out}");
    assert!(!user.ids(&["setup", "--questions"]).contains(&"tidy".to_string()));
    assert!(!user.text("claude/CLAUDE.md").contains("About me"), "no answer about the user, no part about them");
}

#[test]
fn the_first_session_offers_the_questions_once() {
    let user = User::new("offer");
    let (code, out) = user.run(&["setup", "--manual"]);
    assert_eq!(code, 0, "{out}");
    let start = |sid: &str, source: &str, more: &[(&str, &str)]| {
        let event = json!({"session_id": sid, "source": source, "cwd": user.0.join("project")}).to_string();
        let mut args = vec!["hook", "start", event.as_str()];
        args.extend(more.iter().map(|_| "by-program"));
        user.run(&args).1
    };
    assert!(!start("s0", "startup", &[]).contains("setup --questions"), "only a full setup owes it");
    fs::create_dir_all(user.0.join("w/setup")).unwrap();
    fs::write(user.0.join("w/setup/ask"), "").unwrap();
    assert!(!start("s1", "startup", &[("x", "")]).contains("setup --questions"), "nobody there to answer");
    assert!(!start("s2", "resume", &[]).contains("setup --questions"));
    assert!(start("s3", "startup", &[]).contains("setup --questions"));
    assert!(!start("s4", "startup", &[]).contains("setup --questions"), "once");
}
