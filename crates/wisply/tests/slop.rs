use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::Value;

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");

struct Home {
    path: PathBuf,
}

impl Home {
    fn new(tag: &str) -> Home {
        let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
        let path = base.join(format!("ltd-slop-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("v3"), "").unwrap();
        Home { path }
    }

    fn run(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(EXE)
            .args(args)
            .env("WISPLY_HOME", &self.path)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.path)
            .env("CLAUDE_CODE_SESSION_ID", "it-slop")
            .env_remove("MSYSTEM")
            .stdin(Stdio::null())
            .output()
            .unwrap();
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).trim_end().to_string())
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = self.run(&["stop"]);
        let _ = fs::remove_dir_all(&self.path);
    }
}

const SLOPPY: &str = "In today's fast-paced world, let's delve into the ever-evolving landscape of AI, a true \
                      game-changer. It's not just a tool, it's a revolution.";

#[test]
fn a_draft_shows_its_ai_tells_in_its_own_language_and_a_clean_one_passes() {
    let home = Home::new("text");
    let (code, out) = home.run(&["slop", "--text", SLOPPY]);
    assert_eq!(code, 0, "{out}");
    for id in ["words.delve.en", "words.openers.en", "words.not-just.en", "words.ever-evolving.en"] {
        assert!(out.contains(id), "{id} missing:\n{out}");
    }
    assert!(!out.contains(".de "), "an English draft gets no German rules:\n{out}");
    let (code, _) = home.run(&["slop", "--text", SLOPPY, "--fail-on", "medium"]);
    assert_eq!(code, 1, "--fail-on medium fails on medium findings");
    let (code, out) =
        home.run(&["slop", "--text", "Hi Anna, the build is green, I merged it at 3 pm.", "--as", "mail"]);
    assert!(code == 0 && out.contains("100/100 clean"), "{out}");
    let (code, out) = home.run(&["slop", "--text", "hello there", "--as", "poem"]);
    assert!(code == 1 && out.starts_with("err: --as poem is not known"), "{out}");
}

#[test]
fn a_starter_page_shows_launch_and_look_findings_that_skip_and_json_follow() {
    let home = Home::new("site");
    let site = home.path.join("site");
    fs::create_dir_all(&site).unwrap();
    fs::write(
        site.join("index.html"),
        "<!doctype html><html><head><title>Vite + React</title></head>\
         <body class=\"bg-gradient-to-r from-purple-500 to-indigo-600\"><h1>Unlock the power of seamless productivity</h1>\
         <p>Lorem ipsum dolor sit amet</p><footer>&copy; 2024 Your Company. All rights reserved.</footer></body></html>",
    )
    .unwrap();
    let dir = site.to_string_lossy().to_string();
    let (code, out) = home.run(&["slop", &dir, "--no-deps"]);
    assert_eq!(code, 0, "{out}");
    for id in ["launch.default-title", "launch.lorem", "launch.html-no-lang", "look.purple-gradient"] {
        assert!(out.contains(id), "{id} missing:\n{out}");
    }
    let (_, out) = home.run(&["slop", &dir, "--no-deps", "--skip", "look.purple-gradient"]);
    assert!(!out.contains("look.purple-gradient") && out.contains("launch.lorem"), "{out}");
    let (code, out) = home.run(&["slop", &dir, "--no-deps", "--json"]);
    assert_eq!(code, 0, "{out}");
    let report: Value = serde_json::from_str(&out).unwrap_or_else(|e| panic!("{e}: {out}"));
    let rules: Vec<&str> = report
        .pointer("/findings")
        .and_then(Value::as_array)
        .map_or_else(Vec::new, |hits| hits.iter().filter_map(|h| h.get("rule").and_then(Value::as_str)).collect());
    assert!(rules.contains(&"launch.lorem"), "{out}");
    let (code, out) = home.run(&["slop", "rules", "em-dash"]);
    assert!(code == 0 && out.contains("words.em-dash"), "{out}");
}
