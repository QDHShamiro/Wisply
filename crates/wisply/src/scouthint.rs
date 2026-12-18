//! A nudge in the chat: at the third look-up round trip in a row (Read, Grep, Glob or a read-only shell
//! command like grep, sed or cat), the PostToolUse hook says that `wisply scout` can finish the search in one
//! call. At most three times per session. Calls that end within a moment of each other came from one reply
//! and count once, since one reply with parallel calls is what scout itself does. Built into both binaries,
//! so it reads `scout_hint` from config.json itself. Once the session has called scout (shell or MCP), the
//! tip stays off: reading the places scout named is the right next step, not a missed search.

use std::fs;
use std::path::Path;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

const AT: u32 = 3;
const TIMES: u32 = 3;
const SAME_REPLY_MS: u64 = 1500;
const KEEP: Duration = Duration::from_secs(7 * 86_400);
const SID_MAX: usize = 80;
const LOOK_TOOLS: [&str; 4] = ["Read", "Grep", "Glob", "LS"];
const LOOK_COMMANDS: [&str; 30] = [
    "grep", "rg", "sed", "cat", "head", "tail", "ls", "find", "fd", "wc", "awk", "tree", "nl", "cut", "sort", "uniq",
    "tr", "echo", "printf", "less", "more", "file", "stat", "pwd", "basename", "dirname", "realpath", "jq", "bat",
    "cd",
];
const GIT_LOOKS: [&str; 9] = ["show", "log", "diff", "grep", "blame", "ls-files", "status", "rev-parse", "cat-file"];
const QUIET: [&str; 5] = ["2>/dev/null", "&>/dev/null", ">/dev/null", "2>&1", "2>nul"];
const HINT: &str = "Wisply tip: this is the third look-up in a row. Before the next grep or read, ask the whole \
                    question once: wisply scout \"<your question>\" (a cheap helper searches in parallel and returns \
                    only the file:line places and key lines, checked against the files). Keep going by hand only if \
                    the next step is one exact line you already know.";

/// The program a shell part runs, without `VAR=x` in front, a path, `.exe`, or the `rtk` wrapper.
fn program(part: &str) -> (&str, Vec<&str>) {
    let mut words = part.split_whitespace().skip_while(|w| w.contains('=') && !w.starts_with('-'));
    let mut first = words.next().unwrap_or_default();
    if first == "rtk" {
        first = words.next().unwrap_or_default();
    }
    let name = first.rsplit(['/', '\\']).next().unwrap_or(first);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    (name, words.collect())
}

/// The command with every quoted text as `q`, so `grep "a|b"` stays one part.
fn unquote(command: &str) -> String {
    let mut out = String::with_capacity(command.len());
    let mut quote: Option<char> = None;
    for c in command.chars() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => {
                quote = Some(c);
                out.push('q');
            }
            None => out.push(c),
        }
    }
    out
}

/// A shell command that only reads: every part is a known reading program, nothing is written to a file.
pub fn read_only(command: &str) -> bool {
    let mut text = unquote(command);
    for quiet in QUIET {
        text = text.replace(quiet, " ");
    }
    if text.contains('>') || text.contains("$(") || text.contains('`') || text.trim().is_empty() {
        return false;
    }
    let parts = text.split(['\n', ';', '|', '&']).map(str::trim).filter(|p| !p.is_empty());
    let mut any = false;
    for part in parts {
        let (name, rest) = program(part);
        let ok = match name {
            "git" => rest.iter().find(|w| !w.starts_with('-')).is_some_and(|sub| GIT_LOOKS.contains(sub)),
            "sed" => !rest.iter().any(|w| w.starts_with("-i") || *w == "--in-place"),
            "find" | "fd" => !rest.iter().any(|w| ["-delete", "-exec", "-execdir", "-ok", "-x", "-X"].contains(w)),
            "cd" | "echo" | "printf" | "pwd" => true,
            name => LOOK_COMMANDS.contains(&name),
        };
        if !ok {
            return false;
        }
        any |= !matches!(name, "cd" | "echo" | "printf" | "pwd");
    }
    any
}

/// A shell command that runs `wisply scout`, not one that only names it in quotes like `grep "wisply scout"`.
fn runs_scout(command: &str) -> bool {
    unquote(command).split(['\n', ';', '|', '&']).any(|part| {
        let (name, rest) = program(part.trim());
        matches!(name, "wisply" | "wisply-full") && rest.first() == Some(&"scout")
    })
}

/// What a tool call means for the tip.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Call {
    /// A look-up: Read, Grep, Glob, LS or a read-only shell command.
    Look,
    /// `wisply scout` itself, in a shell or through the wisply MCP tool.
    Scout,
    /// Anything else, which ends the run of look-ups.
    Other,
}

/// What a call is, from the hook's `tool_name` and `tool_input`; `None` for a shell call without a command.
pub fn call(tool: &str, input: &Value) -> Option<Call> {
    if LOOK_TOOLS.contains(&tool) {
        return Some(Call::Look);
    }
    if tool.starts_with("mcp__") && tool.ends_with("__wisply") {
        let cmd = input["cmd"].as_str().unwrap_or_default().trim_start();
        return Some(if cmd.starts_with("scout ") { Call::Scout } else { Call::Other });
    }
    if tool != "Bash" {
        return Some(Call::Other);
    }
    let cmd = input["command"].as_str()?;
    if runs_scout(cmd) {
        return Some(Call::Scout);
    }
    Some(if read_only(cmd) { Call::Look } else { Call::Other })
}

fn count(state: &str, key: &str) -> u64 {
    state.split_whitespace().find_map(|part| part.strip_prefix(key)).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// State `n=2 s=1 t=<ms>`: look-ups in this run, tips shown, when the last look-up ended. Returns the new
/// state and whether to show the tip now. A scout call uses up the tips of the session.
pub fn step(state: &str, call: Call, now_ms: u64) -> (String, bool) {
    let (mut run, mut shown, last) = (count(state, "n="), count(state, "s="), count(state, "t="));
    match call {
        Call::Scout => return (format!("n=0 s={TIMES} t={last}"), false),
        Call::Other if run == 0 => return (state.to_string(), false),
        Call::Other => return (format!("n=0 s={shown} t={last}"), false),
        Call::Look => {}
    }
    let same_reply = last > 0 && now_ms.saturating_sub(last) < SAME_REPLY_MS;
    let mut show = false;
    if !same_reply {
        run += 1;
        if run == u64::from(AT) && shown < u64::from(TIMES) {
            shown += 1;
            show = true;
        }
    }
    (format!("n={run} s={shown} t={now_ms}"), show)
}

fn enabled(home: &Path) -> bool {
    let cfg = fs::read_to_string(home.join("config.json")).ok();
    let cfg: Option<Value> = cfg.and_then(|text| serde_json::from_str(&text).ok());
    cfg.and_then(|c| c.get("scout_hint").and_then(Value::as_bool)).unwrap_or(true)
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

/// The tip to add to this PostToolUse reply; the state file is written only when it changes.
pub fn hint(home: &Path, event: &Value) -> Option<String> {
    if std::env::var_os("WISPLY_JOB").is_some() || std::env::var_os("WISPLY_SCOUT").is_some() {
        return None;
    }
    let what = call(event["tool_name"].as_str()?, &event["tool_input"])?;
    let sid: String = event["session_id"]
        .as_str()?
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(SID_MAX)
        .collect();
    if sid.is_empty() {
        return None;
    }
    let dir = home.join("scout").join("hint");
    let path = dir.join(&sid);
    let before = fs::read_to_string(&path).ok();
    if (what == Call::Other && before.is_none()) || !enabled(home) {
        return None;
    }
    let now_ms = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let (state, show) = step(before.as_deref().unwrap_or_default(), what, u64::try_from(now_ms).unwrap_or(0));
    if before.as_deref() != Some(state.as_str())
        && (fs::create_dir_all(&dir).is_err() || fs::write(&path, &state).is_err())
    {
        return None;
    }
    if before.is_none() {
        tidy(&dir);
    }
    show.then(|| HINT.to_string())
}

/// Both tips in one text, either one alone, or none.
pub fn join(a: Option<String>, b: Option<String>) -> Option<String> {
    match (a, b) {
        (Some(a), Some(b)) => Some(format!("{a}\n\n{b}")),
        (a, b) => a.or(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reading_commands_count_and_writing_ones_do_not() {
        assert!(read_only("grep -rn foo src | head -20"));
        assert!(read_only("cd /e/x && sed -n 1,40p a.rs; echo ===; cat b.rs 2>/dev/null"));
        assert!(read_only("git show HEAD:src/a.rs | rtk grep fn"));
        assert!(read_only("C:/tools/rg.exe -n x"));
        assert!(read_only("grep -nE \"a|b; c>d\" src/x.rs | sed -n '1,9p'"));
        assert!(!read_only("echo hi"));
        assert!(!read_only("sed -i s/a/b/ f.rs"));
        assert!(!read_only("cat a > b"));
        assert!(!read_only("cargo test"));
        assert!(!read_only("git commit -m x"));
        assert!(!read_only("find . -name x -delete"));
        assert!(!read_only("grep $(cat list) f"));
        let bash = |command: &str| json!({ "command": command });
        assert_eq!(call("Grep", &json!({})), Some(Call::Look));
        assert_eq!(call("Edit", &json!({})), Some(Call::Other));
        assert_eq!(call("Bash", &json!({})), None);
        assert_eq!(call("Bash", &bash("grep -n x a.rs")), Some(Call::Look));
        assert_eq!(call("Bash", &bash("cargo test")), Some(Call::Other));
        assert_eq!(call("Bash", &bash("wisply scout \"where is x\"")), Some(Call::Scout));
        assert_eq!(
            call("Bash", &bash("cd /e/x && ~/.wisply/bin/wisply.exe scout \"how\" | tail -9")),
            Some(Call::Scout)
        );
        assert_eq!(call("Bash", &bash("grep -rn \"wisply scout\" README.md")), Some(Call::Look));
        let mcp = |cmd: &str| json!({ "cmd": cmd });
        assert_eq!(call("mcp__plugin_wisply_wisply__wisply", &mcp("scout \"where is x\"")), Some(Call::Scout));
        assert_eq!(call("mcp__wisply__wisply", &mcp("recall scout")), Some(Call::Other));
        assert_eq!(call("mcp__other__tool", &mcp("scout x")), Some(Call::Other));
    }

    #[test]
    fn the_tip_comes_at_the_third_reply_of_look_ups_and_at_most_three_times() {
        let (one, a) = step("", Call::Look, 10_000);
        let (same, b) = step(&one, Call::Look, 10_500);
        let (two, c) = step(&same, Call::Look, 13_000);
        let (three, d) = step(&two, Call::Look, 16_000);
        assert_eq!((a, b, c, d), (false, false, false, true));
        assert!(three.starts_with("n=3 s=1"));
        let (four, e) = step(&three, Call::Look, 19_000);
        assert!(!e);
        let (reset, f) = step(&four, Call::Other, 20_000);
        assert_eq!((reset.as_str(), f), ("n=0 s=1 t=19000", false));
        assert_eq!(step(&reset, Call::Other, 21_000).0, reset);
        let mut state = "n=0 s=3 t=1".to_string();
        for at in [10_000, 20_000, 30_000] {
            let (next, shown) = step(&state, Call::Look, at);
            assert!(!shown);
            state = next;
        }
    }

    #[test]
    fn reading_the_places_scout_named_brings_no_tip() {
        let (one, _) = step("", Call::Look, 10_000);
        let (two, _) = step(&one, Call::Look, 13_000);
        let (scouted, a) = step(&two, Call::Scout, 16_000);
        assert!(!a && scouted.starts_with("n=0 s=3"), "{scouted}");
        let mut state = scouted;
        for at in [30_000, 33_000, 36_000, 39_000] {
            let (next, shown) = step(&state, Call::Look, at);
            assert!(!shown, "{next}");
            state = next;
        }
        assert_eq!(step("", Call::Scout, 1).0, "n=0 s=3 t=0", "scout first also ends the tips");
    }

    #[test]
    fn both_tips_join() {
        assert_eq!(join(Some("a".into()), Some("b".into())).as_deref(), Some("a\n\nb"));
        assert_eq!(join(None, Some("b".into())).as_deref(), Some("b"));
        assert_eq!(join(None, None), None);
    }
}
