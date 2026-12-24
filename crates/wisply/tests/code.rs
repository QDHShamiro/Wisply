use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

const EXE: &str = env!("CARGO_BIN_EXE_wisply-full");

struct Home(PathBuf);

impl Home {
    fn run(&self, args: &[&str]) -> (i32, String) {
        self.run_in(&std::env::current_dir().unwrap(), args)
    }

    fn run_in(&self, dir: &Path, args: &[&str]) -> (i32, String) {
        let out = Command::new(EXE)
            .args(args)
            .current_dir(dir)
            .env("WISPLY_HOME", &self.0)
            .env(if cfg!(windows) { "USERPROFILE" } else { "HOME" }, &self.0)
            .env("CLAUDE_CODE_SESSION_ID", "it-code")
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
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn the_code_map_finds_definitions_callers_outlines_and_bodies() {
    let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
    let path = base.join(format!("ltd-code-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    let project = path.join("demo");
    fs::create_dir_all(project.join("src")).unwrap();
    fs::write(path.join("v3"), "").unwrap();
    fs::write(project.join("Cargo.toml"), "[package]\nname = \"demo\"\n").unwrap();
    fs::write(project.join("src").join("main.rs"), "fn main() {\n    helper();\n}\n\nfn helper() {}\n").unwrap();
    let home = Home(path);
    let at = project.display().to_string();
    let (code, out) = home.run(&["code", "--project", &at]);
    assert!(
        code == 0
            && out.contains("1 rust files (6 lines), 1 toml files (3 lines)")
            && out.contains("entry points: src/main.rs:1"),
        "{out}"
    );
    let (code, out) = home.run(&["code", "helper", "--project", &at]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.starts_with("defined:\n  src/main.rs:5 function helper\ncalled from (1):\n  src/main.rs:2 in main"),
        "{out}"
    );
    let (_, out) = home.run(&["code", "outline", "main.rs", "--project", &at]);
    assert_eq!(out, "src/main.rs (6 lines, rust):\n  1-3 fn main()\n  5-5 fn helper() {}");
    let (_, out) = home.run(&["code", "body", "main", "--project", &at]);
    assert_eq!(out, "src/main.rs:1-3\nfn main() {\n    helper();\n}");
    let (_, out) = home.run(&["code", "path", "main", "helper", "--project", &at]);
    assert!(
        out.starts_with("main reaches helper in 1 call (matched by name):\n  src/main.rs:2 main calls helper"),
        "{out}"
    );
    let (_, out) = home.run(&["code", "nothing_here", "--project", &at]);
    assert!(out.starts_with("nothing named \"nothing_here\" in demo"), "{out}");
    fs::write(project.join("src").join("late.rs"), "fn just_written() {}\n").unwrap();
    let (_, out) = home.run(&["code", "just_written", "--project", &at]);
    assert!(out.starts_with("defined:\n  src/late.rs:1 function just_written"), "right after the edit: {out}");
    let outside = home.0.clone();
    let (code, out) = home.run_in(&outside, &["code", "helper"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("so the last used one: ") && out.contains("src/main.rs:5 function helper"), "{out}");
    let (code, out) = home.run_in(&outside, &["code", "helper", "--project", &outside.display().to_string()]);
    assert_ne!(code, 0, "{out}");
}

#[test]
fn bench_stack_measures_each_job_without_other_tools() {
    let base = if cfg!(windows) { std::env::temp_dir() } else { PathBuf::from("/tmp") };
    let path = base.join(format!("ltd-stack-{}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    fs::write(path.join("v3"), "").unwrap();
    fs::write(path.join("config.json"), r#"{"browser":"brave"}"#).unwrap();
    let home = Home(path);
    let (code, out) = home.run(&["bench", "stack", "--alone"]);
    assert_eq!(code, 0, "{out}");
    for part in [
        "long log: a cargo test run, 530 lines, 2 of 320 tests fail, 9 facts the answer must keep",
        "test run: skipped (it starts cargo, and --alone starts no other tool)",
        "find code by name: where is strip_ansi defined and called",
        "find code by meaning: \"remove colour escape codes from terminal output\"",
        "memory: \"how do we deploy to production\", in 201 saved notes",
        "look at a page: skipped (needs the browser, wisply setup)",
        "research: skipped (live web, add --net)",
    ] {
        assert!(out.contains(part), "{part} is missing in:\n{out}");
    }
    let own: Vec<&str> = out.lines().filter(|l| l.starts_with("  wisply ")).collect();
    let whole = |l: &&str| {
        let share = l.rsplit_once("  ").map_or("", |(_, s)| s);
        share.split_once('/').is_some_and(|(have, of)| of == format!("{have} facts"))
    };
    assert!(own.len() == 4 && own.iter().all(whole), "{out}");
    assert!(!out.contains("  rtk ") && !out.contains("  graphify "), "{out}");
    let (code, table) = home.run(&["bench", "stack", "--alone", "--md"]);
    assert!(code == 0 && table.starts_with("| Job | By hand | Wisply | Single-purpose tool | Result |"), "{table}");
    assert_eq!(table.lines().count(), 6, "{table}");
}
