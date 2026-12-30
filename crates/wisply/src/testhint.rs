//! When the AI reads or changes a file it hears which test belongs to it, and once more at the end when that test did
//! not run since the last change. In six small tasks, three times each, Haiku alone was right 11 of 18 times, told at
//! the first read 18 of 18 times in the time it needs alone. Told only after the edit it was right less often and needed
//! a third longer. With the text of the test it used up to 16 % fewer tokens, but cost a fifth more and was not faster.
//! Nothing is run here, that is up to the AI and the permissions it has.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::pyramid::words::{aside, checks, edited_path};

const FOLDER: &str = "testhint";
const SWITCH: &str = "test_hint";
const EDITS: [&str; 3] = ["Edit", "Write", "MultiEdit"];
const KEEP_FOR: Duration = Duration::from_secs(3 * 86_400);
/// The AI is sent back this often in a session, then it is up to the user.
const ASKS: usize = 3;
/// A project ends at one of these. Without them only the nearest folders are looked at.
const ENDS: [&str; 8] =
    [".git", "Cargo.toml", "package.json", "pyproject.toml", "go.mod", "pom.xml", "build.gradle", "build.gradle.kts"];
const LEVELS: usize = 10;
const LEVELS_LOOSE: usize = 3;
const FOLDERS: [&str; 4] = ["tests", "test", "spec", "__tests__"];
const ENTRIES: usize = 2000;
const BEFORE: [&str; 2] = ["test_", "test-"];
const AFTER: [&str; 10] = [".test", ".spec", "_test", "-test", "_tests", "_spec", "-spec", "Tests", "Test", "Spec"];
/// Files that may test each other's language.
const KINDS: [&[&str]; 9] = [
    &["py"],
    &["ts", "tsx", "js", "jsx", "mjs", "cjs", "mts", "cts", "vue", "svelte"],
    &["rs"],
    &["go"],
    &["java", "kt", "groovy"],
    &["rb"],
    &["php"],
    &["cs"],
    &["c", "cc", "cpp", "h", "hpp"],
];
/// Too common for a match by the name alone.
const COMMON: [&str; 6] = ["mod", "lib", "main", "index", "__init__", "conftest"];
/// What a command says that runs tests, next to the ones that only build or lint.
const RUNS: [&str; 8] = ["test", "jest", "spec", "verify", "check.", "gradle", "mvn", "make"];

#[derive(Serialize, Deserialize, Default, PartialEq, Clone)]
#[serde(default)]
struct Memo {
    told: Vec<String>,
    /// Tests that did not run since their file changed.
    open: Vec<String>,
    asked: usize,
    /// Asked since the last edit.
    answered: bool,
}

fn memo_file(home: &Path, sid: &str) -> PathBuf {
    home.join(FOLDER).join(format!("{:016x}.json", crate::hook::fnv(&[sid])))
}

fn load(file: &Path) -> Memo {
    fs::read(file).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

fn save(file: &Path, memo: &Memo) {
    if let Ok(text) = serde_json::to_string(memo) {
        let _ = file.parent().map(fs::create_dir_all);
        let _ = wisply_core::save(file, text);
    }
}

fn tidy(dir: &Path) {
    let now = SystemTime::now();
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let changed = e.metadata().and_then(|m| m.modified()).ok();
        if changed.and_then(|t| now.duration_since(t).ok()).is_some_and(|age| age > KEEP_FOR) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn enabled(home: &Path) -> bool {
    wisply_core::settings(home.join("config.json")).unwrap_or_default().get(SWITCH) != Some(&json!(false))
}

fn slashed(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn kind(path: &Path) -> Option<usize> {
    let end = path.extension()?.to_str()?.to_lowercase();
    KINDS.iter().position(|kind| kind.contains(&end.as_str()))
}

/// What a test is named after: `cart` for `test_cart`, `cart.test` and `cartTest`.
fn tested_name(stem: &str) -> Option<&str> {
    let name = BEFORE
        .iter()
        .find_map(|mark| stem.strip_prefix(mark))
        .or_else(|| AFTER.iter().find_map(|mark| stem.strip_suffix(mark)))?;
    (!name.is_empty()).then_some(name)
}

/// In a folder for tests, as far up as the project goes. `top` is where the session runs.
fn in_tests(path: &Path, top: &Path) -> bool {
    for dir in path.ancestors().skip(1).take(LEVELS) {
        if dir == top {
            return false;
        }
        if dir.file_name().is_some_and(|name| FOLDERS.iter().any(|f| name == *f)) {
            return true;
        }
        if ENDS.iter().any(|name| dir.join(name).exists()) {
            return false;
        }
    }
    false
}

/// The folders the test of a file may be in, nearest first.
fn folders(file: &Path) -> Vec<PathBuf> {
    let Some(dir) = file.parent() else { return Vec::new() };
    let mut out = vec![dir.to_path_buf()];
    if let Some(stem) = file.file_stem() {
        out.push(dir.join(stem));
    }
    let text = slashed(dir);
    if let Some((head, tail)) = text.rsplit_once("/src/main/") {
        out.push(PathBuf::from(format!("{head}/src/test/{tail}")));
    }
    let above: Vec<&Path> = dir.ancestors().take(LEVELS).filter(|p| p.parent().is_some()).collect();
    let end = above.iter().position(|p| ENDS.iter().any(|name| p.join(name).exists()));
    for up in &above[..end.map_or(LEVELS_LOOSE.min(above.len()), |i| i + 1)] {
        let inner = dir.strip_prefix(up).unwrap_or(Path::new(""));
        let past_first: PathBuf = inner.iter().skip(1).collect();
        for folder in FOLDERS.map(|name| up.join(name)).into_iter().filter(|f| f.is_dir()) {
            for place in [folder.join(inner), folder.join(&past_first), folder] {
                if !out.contains(&place) {
                    out.push(place);
                }
            }
        }
    }
    out
}

/// The test that belongs to a file. It carries the file's name, next to it or in a folder for tests.
fn test_of(file: &Path, top: &Path) -> Option<PathBuf> {
    let (stem, kind_of) = (file.file_stem()?.to_str()?, kind(file)?);
    let fits = |path: &Path| {
        if path == file {
            return false;
        }
        let Some(name) = path.file_stem().and_then(|s| s.to_str()).filter(|_| kind(path) == Some(kind_of)) else {
            return false;
        };
        if let Some(name) = tested_name(name) {
            return name.eq_ignore_ascii_case(stem);
        }
        let beside = name == "tests" && path.parent().and_then(Path::file_name).is_some_and(|dir| dir == stem);
        beside || (name == stem && !COMMON.contains(&stem) && in_tests(path, top))
    };
    folders(file).into_iter().find_map(|dir| {
        let mut found: Vec<PathBuf> =
            fs::read_dir(dir).ok()?.take(ENTRIES).flatten().map(|e| e.path()).filter(|p| fits(p)).collect();
        found.sort();
        found.into_iter().find(|p| p.is_file())
    })
}

fn is_test(file: &Path, top: &Path) -> bool {
    kind(file).is_some()
        && file
            .file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|stem| tested_name(stem).is_some() || (in_tests(file, top) && !COMMON.contains(&stem)))
}

fn shown(path: &Path, cwd: &Path) -> String {
    slashed(path.strip_prefix(cwd).unwrap_or(path))
}

/// After a read or an edit: the test of the file, the first time it comes up in a session.
pub fn touched(home: &Path, event: &Value) -> Option<String> {
    let sid = event["session_id"].as_str().filter(|s| !s.is_empty())?;
    let tool = event["tool_name"].as_str()?;
    let edit = EDITS.contains(&tool);
    if !edit && tool != "Read" {
        return None;
    }
    let path = edited_path(&event["tool_input"]).filter(|p| !aside(p))?;
    let cwd = Path::new(event["cwd"].as_str().unwrap_or_default());
    let file = cwd.join(path);
    kind(&file)?;
    let own = is_test(&file, cwd);
    if own && !edit {
        return None;
    }
    let test = if own { file } else { test_of(&file, cwd)? };
    if !enabled(home) {
        return None;
    }
    let (at, name) = (memo_file(home, sid), shown(&test, cwd));
    let was = load(&at);
    let mut memo = was.clone();
    if edit {
        memo.answered = false;
        if !memo.open.contains(&name) {
            memo.open.push(name.clone());
        }
    }
    let new = !own && !memo.told.contains(&name);
    if new {
        memo.told.push(name.clone());
    }
    if memo != was {
        if was == Memo::default() {
            tidy(&home.join(FOLDER));
        }
        save(&at, &memo);
    }
    new.then(|| format!("{name} tests this file. Before a change read what it expects, after it run it."))
}

fn runs_tests(event: &Value, open: &[String]) -> bool {
    let input = &event["tool_input"];
    let says = |text: &str| {
        let text = text.to_lowercase();
        RUNS.iter().any(|word| text.contains(word))
    };
    let names = |text: &str| {
        open.iter().any(|test| Path::new(test).file_stem().and_then(|s| s.to_str()).is_some_and(|s| text.contains(s)))
    };
    match event["tool_name"].as_str().unwrap_or_default() {
        "Bash" | "PowerShell" => {
            let command = input["command"].as_str().unwrap_or_default();
            checks(command, &[]) && (says(command) || names(command))
        }
        tool if tool.starts_with("mcp__") => {
            let all = input.to_string();
            says(&all) || names(&all)
        }
        _ => false,
    }
}

/// After any other tool: did it run the tests?
pub fn note(home: &Path, event: &Value) {
    let Some(sid) = event["session_id"].as_str().filter(|s| !s.is_empty()) else { return };
    let at = memo_file(home, sid);
    if !at.is_file() {
        return;
    }
    let mut memo = load(&at);
    if !memo.open.is_empty() && runs_tests(event, &memo.open) {
        memo.open.clear();
        save(&at, &memo);
    }
}

/// At the end of an answer: sends the AI back once when files changed and their tests did not run since.
pub fn stop(home: &Path, event: &Value) -> Option<String> {
    if event["hook_event_name"].as_str() != Some("Stop") || event["stop_hook_active"].as_bool() == Some(true) {
        return None;
    }
    let sid = event["session_id"].as_str().filter(|s| !s.is_empty())?;
    let at = memo_file(home, sid);
    let mut memo = Some(load(&at)).filter(|m| !m.open.is_empty() && !m.answered && m.asked < ASKS)?;
    let asking = event["last_assistant_message"].as_str().is_some_and(|m| m.trim_end().ends_with('?'));
    if asking || !enabled(home) {
        return None;
    }
    memo.asked += 1;
    memo.answered = true;
    save(&at, &memo);
    let tests = memo.open.join(", ");
    let reason = format!(
        "Wisply: files changed and their tests did not run since: {tests}. Run them and fix what fails, then finish. If the user does not want that or they cannot run here, say so in one line."
    );
    Some(json!({"decision": "block", "reason": reason}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, files: &[&str]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-hinted-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for file in files {
            let path = dir.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        dir
    }

    #[test]
    fn a_file_finds_the_test_with_its_name() {
        let dir = place(
            "find",
            &[
                "pyproject.toml",
                "lib/cart.py",
                "tests/test_cart.py",
                "lib/tax.py",
                "tests/test_taxes.py",
                "web/package.json",
                "web/src/ui/menu.tsx",
                "web/src/ui/menu.test.tsx",
                "web/src/api/user.ts",
                "web/test/api/user.mjs",
                "core/Cargo.toml",
                "core/src/shop.rs",
                "core/tests/shop.rs",
                "core/src/mod.rs",
                "core/tests/mod.rs",
                "core/src/deep.rs",
                "core/src/deep/tests.rs",
                "java/pom.xml",
                "java/src/main/java/a/b/Sum.java",
                "java/src/test/java/a/b/SumTest.java",
            ],
        );
        for (file, test) in [
            ("lib/cart.py", Some("tests/test_cart.py")),
            ("lib/tax.py", None),
            ("web/src/ui/menu.tsx", Some("web/src/ui/menu.test.tsx")),
            ("web/src/api/user.ts", Some("web/test/api/user.mjs")),
            ("core/src/shop.rs", Some("core/tests/shop.rs")),
            ("core/src/mod.rs", None),
            ("core/src/deep.rs", Some("core/src/deep/tests.rs")),
            ("java/src/main/java/a/b/Sum.java", Some("java/src/test/java/a/b/SumTest.java")),
            ("pyproject.toml", None),
        ] {
            assert_eq!(test_of(&dir.join(file), &dir).map(|p| shown(&p, &dir)).as_deref(), test, "{file}");
        }
        assert!(is_test(&dir.join("tests/test_cart.py"), &dir) && is_test(&dir.join("web/test/api/user.mjs"), &dir));
        assert!(!is_test(&dir.join("lib/cart.py"), &dir) && !is_test(&dir.join("tests/data.json"), &dir));
        assert!(!is_test(Path::new("/test/shop/lib/cart.py"), Path::new("/test/shop")), "the folder above is no test");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_test_is_named_once_and_asked_for_when_it_never_ran() {
        let dir = place("flow", &["proj/lib/cart.py", "proj/tests/test_cart.py"]);
        let (home, proj) = (dir.join("home"), slashed(&dir.join("proj")));
        let tool = |name: &str, input: Value| json!({"session_id": "s1", "hook_event_name": "PostToolUse", "tool_name": name, "tool_input": input, "cwd": proj});
        let edit = || tool("Edit", json!({"file_path": "lib/cart.py"}));
        let stop_event =
            |last: &str| json!({"session_id": "s1", "hook_event_name": "Stop", "last_assistant_message": last});
        let read = |file: &str| tool("Read", json!({"file_path": file}));
        assert!(touched(&home, &read("tests/test_cart.py")).is_none(), "the test itself was only read");
        assert!(stop(&home, &stop_event("done")).is_none(), "nothing changed");
        assert_eq!(
            touched(&home, &edit()).as_deref(),
            Some("tests/test_cart.py tests this file. Before a change read what it expects, after it run it.")
        );
        assert!(touched(&home, &edit()).is_none() && touched(&home, &read("lib/cart.py")).is_none(), "told once");
        assert!(stop(&home, &stop_event("Which one?")).is_none(), "a question to the user goes out");
        let said = stop(&home, &stop_event("done")).expect("asked");
        assert!(said.contains("\"block\"") && said.contains("tests/test_cart.py"), "{said}");
        assert!(stop(&home, &stop_event("done")).is_none(), "asked once for the same edits");
        touched(&home, &edit());
        note(&home, &tool("Bash", json!({"command": "ls tests"})));
        note(&home, &tool("Bash", json!({"command": "python -m unittest tests.test_cart"})));
        assert!(stop(&home, &stop_event("done")).is_none(), "the test ran");
        touched(&home, &edit());
        note(&home, &tool("Bash", json!({"command": "cargo build"})));
        assert!(stop(&home, &stop_event("done")).is_some(), "a build is not a test");
        let other = |event: Value| {
            let mut event = event;
            event["session_id"] = json!("s2");
            event
        };
        assert!(
            touched(&home, &other(read("lib/cart.py"))).is_some(),
            "a read is early enough to look at the test first"
        );
        assert!(stop(&home, &other(stop_event("done"))).is_none(), "a file that was only read needs no test");
        fs::write(home.join("config.json"), r#"{"test_hint": false}"#).unwrap();
        touched(&home, &edit());
        assert!(stop(&home, &stop_event("done")).is_none(), "switched off");
        let _ = fs::remove_dir_all(&dir);
    }
}
