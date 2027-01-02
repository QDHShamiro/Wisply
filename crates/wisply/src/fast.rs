use std::env;
use std::io::{self, IsTerminal, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wisply_proto::{Conn, Reply, Request};

#[path = "aim.rs"]
mod aim;
#[path = "brief.rs"]
mod brief;
#[path = "filelock.rs"]
mod filelock;
#[path = "goalbrake.rs"]
mod goalbrake;
#[allow(dead_code)] // wisply-full uses the rest
#[path = "mcp/hello.rs"]
mod hello;
#[path = "here.rs"]
mod here;
#[path = "hook.rs"]
mod hook;
#[path = "hookform.rs"]
mod hookform;
#[path = "junk.rs"]
mod junk;
#[allow(dead_code)] // the resume, the status line and `read` use the rest in wisply-full
#[path = "kept.rs"]
mod kept;
#[path = "mcpfront.rs"]
mod mcpfront;
#[path = "more.rs"]
mod more;
#[path = "peek.rs"]
mod peek;
#[path = "permit.rs"]
mod permit;
#[path = "plain.rs"]
mod plain;
#[path = "prewarn.rs"]
mod prewarn;
#[path = "progress.rs"]
mod progress;
#[path = "pyramid.rs"]
mod pyramid;
#[path = "reads.rs"]
mod reads;
#[path = "readstate.rs"]
mod readstate;
#[path = "readview.rs"]
mod readview;
#[path = "rivals.rs"]
mod rivals;
#[path = "startrules.rs"]
mod startrules;
#[path = "testhint.rs"]
mod testhint;
#[path = "waits.rs"]
mod waits;
#[allow(dead_code)] // wisply-full runs the tests, the hook only marks and starts them
mod webmark;

const MARKER: &str = "v3";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const FULL: &str = if cfg!(windows) { "wisply-full.exe" } else { "wisply-full" };
const HOOK_INPUT_WAIT: Duration = Duration::from_millis(1000);
const HOOK_INPUT_MAX: u64 = 64 * 1024;
const LINE_INPUT_MAX: u64 = 256 * 1024;
/// Past this the status line is drawn here instead, so a stuck daemon never leaves it empty.
const LINE_WAIT: Duration = Duration::from_millis(1500);
const BUSY_WAIT: Duration = Duration::from_millis(15);
const BUSY_LIMIT: Duration = Duration::from_secs(12);
const CHILD_POLL: Duration = Duration::from_millis(10);
const HOOK_WORDS: &[&str] = &["hook", "suggest", "done"];
const LOCAL: &[&str] = &[
    "archive",
    "update",
    "setup",
    "install",
    "uninstall",
    "headless",
    "doctor",
    "lean",
    "auto",
    "ui",
    "squeeze",
    "test",
    "mcp",
    "host",
    "statusline",
    "credits",
    "version",
    "--version",
    "daemon",
    "think",
    "voice-session",
    "voice-watch",
    "testapp",
    "claude-start",
    "kit",
    "skill",
    "lint",
    "safe",
    "review",
    "analyze",
    "pupil",
    "call",
    "local",
    "codemode",
    "job",
    "scout",
    "forge",
    "motion",
];

/// Firefox starts the native host as `wisply <host file>.json <add-on id>` (the id is `setup::place::GECKO_ID`).
const GECKO_ID: &str = "wisply@qdhshamiro.dev";

fn runs_in_full(first: &str, raw: &[String]) -> bool {
    let second = raw.get(1).map(String::as_str);
    LOCAL.contains(&first)
        || first.starts_with("chrome-extension://")
        || (first.ends_with(".json") && second == Some(GECKO_ID))
        || raw.iter().any(|a| a == "--env")
        || matches!((first, second), ("memory", Some("bench")) | ("wait", Some("ci" | "until")))
        // The search over kept outputs needs SQLite, which only wisply-full carries.
        || (first == "more" && crate::search_wanted(raw))
}

/// `wisply more --search "words"` (or `-s`): the search over kept outputs.
pub fn search_wanted(raw: &[String]) -> bool {
    raw.iter().any(|a| a == "--search" || a == "-s" || a.starts_with("--search="))
}

/// Both binaries carry the same version, so a bare `wisply version` needs no start of wisply-full.
fn answer_here(raw: &[String]) -> Option<&'static str> {
    matches!(raw, [one] if one == "version" || one == "--version").then_some(VERSION)
}

fn main() -> ExitCode {
    let typed = plain::me();
    let raw: Vec<String> = env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned()).collect();
    if typed.is_none()
        && let Some(text) = answer_here(&raw)
    {
        println!("{text}");
        return ExitCode::SUCCESS;
    }
    wisply_proto::pin_home();
    here::leave_path(typed.as_deref());
    if let Some(me) = typed {
        return plain::run(beside(&me));
    }
    let first = raw.first().map(String::as_str).unwrap_or("");
    if let Some(root) = env::var_os("CLAUDE_PLUGIN_ROOT").map(PathBuf::from) {
        if raw.is_empty() {
            // A Claude Code that does not know `args` starts the bare program: it gets the shell lines back.
            settle_hooks(&root);
            return ExitCode::SUCCESS;
        }
        if HOOK_WORDS.contains(&first)
            && let Some(exe) = other_client()
        {
            return hand_over(&exe, &raw);
        }
        if raw == ["hook", "start"] {
            settle_hooks(&root);
        }
    }
    if here::claude(&raw) {
        here::hold();
        return full(&raw, None, None);
    }
    let local = runs_in_full(first, &raw);
    if first == "hook" && raw.get(1).is_some_and(|a| a == "post") {
        hook::post();
        return ExitCode::SUCCESS;
    }
    let home = wisply_proto::home();
    if first == "hook" && raw.get(1).is_some_and(|a| a == "permission") {
        return permit::run(&home);
    }
    if first == "statusline" && raw.len() == 1 && !io::stdin().is_terminal() {
        return status_line(&home, &raw);
    }
    if raw == ["mcp", "--plugin"]
        && let Ok(exe) = full_path()
    {
        return mcpfront::run(&exe);
    }
    if local {
        return full(&raw, None, None);
    }
    let args: Vec<String> = match msys_root() {
        Some(root) => raw.iter().map(|a| unmangle(a, &root)).collect(),
        None => raw.clone(),
    };
    if first == "more" {
        return more::run(&home, &args[1..]);
    }
    if first == "peek" {
        return peek::run(&args[1..]);
    }
    if first == "progress" {
        return progress::run(&home, &args[1..]);
    }
    if !home.join(MARKER).is_file() {
        return full(&raw, None, None);
    }
    let args = if matches!(first, "" | "-h" | "--help") {
        std::iter::once("help".to_string()).chain(args.into_iter().skip(1)).collect()
    } else {
        args
    };
    send(&home, &raw, &args)
}

fn same_file(a: &Path, b: &Path) -> bool {
    matches!((a.canonicalize(), b.canonicalize()), (Ok(a), Ok(b)) if a == b)
}

/// The hooks may name this client directly, so the choice the shell line made with
/// `WISPLY_HOME` and `WISPLY_CLIENT` is made here.
fn other_client() -> Option<PathBuf> {
    let (home, name) = (env::var_os("WISPLY_HOME"), env::var_os("WISPLY_CLIENT"));
    if home.is_none() && name.is_none() {
        return None;
    }
    let me = env::current_exe().ok()?;
    let home = home.map_or_else(wisply_proto::default_home, PathBuf::from);
    let exe = home.join("bin").join(name.as_deref().or(me.file_name())?);
    (exe.is_file() && !same_file(&exe, &me)).then_some(exe)
}

fn hand_over(exe: &Path, raw: &[String]) -> ExitCode {
    let code = Command::new(exe).args(raw).status().ok().and_then(|s| s.code());
    ExitCode::from(code.and_then(|c| u8::try_from(c).ok()).unwrap_or(1))
}

fn settle_hooks(root: &Path) {
    if !hookform::knows_args(&env::var("AI_AGENT").unwrap_or_default()) {
        if hookform::restore(root) {
            let _ = std::fs::write(root.join("hooks").join(hookform::KEEP_SHELL), "");
        }
        return;
    }
    let (Some(bin), Ok(me)) = (env::var_os("WISPLY_BIN").map(PathBuf::from), env::current_exe()) else { return };
    if let (Some(dir), Some(name)) = (me.parent(), me.file_name())
        && same_file(dir, &bin)
    {
        hookform::direct(&hookform::claude_dir(), root, &bin.join(name));
    }
}

/// The full program for a `claude` in its own folder: in `bin` next to it, or in the one of the home.
fn beside(me: &Path) -> Option<PathBuf> {
    let near = me.parent().and_then(Path::parent).map(Path::to_path_buf);
    near.into_iter().chain([wisply_proto::home()]).map(|home| home.join("bin").join(FULL)).find(|p| p.is_file())
}

fn full_path() -> Result<PathBuf, String> {
    let me = env::current_exe().map_err(|e| format!("cannot find itself ({e})"))?;
    let full = me.with_file_name(FULL);
    if full == me || !full.is_file() {
        return Err(format!(
            "{FULL} is missing next to {} -> try: wisply setup (run from the downloaded Wisply folder)",
            me.display()
        ));
    }
    Ok(full)
}

fn full(raw: &[String], input: Option<&str>, limit: Option<Instant>) -> ExitCode {
    if limit.is_some_and(|at| Instant::now() >= at) {
        return ExitCode::SUCCESS;
    }
    let exe = match full_path() {
        Ok(exe) => exe,
        Err(why) => {
            eprintln!("err: {why}");
            return ExitCode::from(127);
        }
    };
    let mut cmd = Command::new(exe);
    cmd.args(raw);
    if input.is_some() {
        cmd.stdin(Stdio::piped());
    }
    let Ok(mut child) = cmd.spawn() else {
        eprintln!("err: cannot start {FULL} -> try: wisply setup");
        return ExitCode::from(127);
    };
    if let (Some(text), Some(mut stdin)) = (input, child.stdin.take()) {
        let _ = stdin.write_all(text.as_bytes());
    }
    let status = match limit {
        None => child.wait().ok(),
        Some(at) => loop {
            match child.try_wait() {
                Ok(Some(status)) => break Some(status),
                Ok(None) if Instant::now() < at => thread::sleep(CHILD_POLL),
                Ok(None) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return ExitCode::SUCCESS;
                }
                Err(_) => break None,
            }
        },
    };
    match status {
        Some(s) => ExitCode::from(s.code().and_then(|c| u8::try_from(c).ok()).unwrap_or(1)),
        None => ExitCode::from(1),
    }
}

fn idle_text(args: &[String]) -> Option<&'static str> {
    let quiet = args.iter().any(|a| a == "--quiet");
    let event = args.get(1).map(String::as_str).unwrap_or("");
    match args.first().map(String::as_str).unwrap_or("") {
        "stop" => Some("wisply daemon not running"),
        "done" if quiet => Some(""),
        "done" => Some("nothing to close"),
        "suggest" => Some(""),
        "hook" if event != "start" => Some(""),
        _ => None,
    }
}

fn show(home: &Path, buf: &[u8], stats: bool, started: Instant) -> ExitCode {
    let mut out = Reply::decode(buf);
    if let Some(text) = wisply_proto::older_daemon(home, out.code, &out.out, VERSION, wisply_core::built_later) {
        out.out = text;
    }
    if stats {
        out.out.push_str(&format!("\n[{} ms, ~{} tokens]", started.elapsed().as_millis(), out.out.len() / 4 + 1));
    }
    if !out.out.is_empty() {
        let mut so = io::stdout().lock();
        let _ = so.write_all(out.out.as_bytes());
        let _ = so.write_all(b"\n");
        let _ = so.flush();
    }
    ExitCode::from(u8::try_from(out.code).unwrap_or(1))
}

fn send(home: &Path, raw: &[String], args: &[String]) -> ExitCode {
    let first = args.first().map(String::as_str).unwrap_or("");
    let quiet = args.iter().any(|a| a == "--quiet");
    let silent = matches!(first, "done" | "suggest" | "hook");
    let idle = idle_text(args);
    let hook = first == "hook" && args.len() == 2;
    let wants_input = (first == "suggest" && args.len() == 1) || (first == "done" && quiet) || hook;
    let started = Instant::now();
    let limit = wisply_proto::hook_limit(args).map(|d| started + d);
    let hook_input = if wants_input && !io::stdin().is_terminal() { read_stdin(HOOK_INPUT_MAX) } else { String::new() };
    let mut sid = env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    if sid.is_empty() {
        sid = json_str(&hook_input, "session_id");
    }
    let stats = args.iter().any(|a| a == "--stats");
    let mut argv: Vec<String> = args.iter().filter(|a| *a != "--stats").cloned().collect();
    if (first == "suggest" || hook) && !hook_input.is_empty() {
        argv.push(hook_input.replace('\0', " "));
        argv.extend((hook && wisply_proto::by_program()).then(|| wisply_proto::BY_PROGRAM.to_string()));
    }
    let pass = (!hook_input.is_empty()).then_some(hook_input.as_str());
    let Some(token) = wisply_proto::key_token(home) else {
        return if silent { ExitCode::SUCCESS } else { full(raw, pass, limit) };
    };
    let cwd = env::current_dir().map(|p| p.display().to_string()).unwrap_or_default();
    let step = env::var_os(wisply_proto::IN_SCRIPT).is_some();
    let req = Request { token: &token, cwd: &cwd, sid: &sid, secret: None, step, argv: &argv }.encode();
    let home_owned = home.to_path_buf();
    let idle_owned = idle.map(str::to_string);
    let busy_until = limit.map_or(started + BUSY_LIMIT, |at| at.min(started + BUSY_LIMIT));
    let work = move || ask_daemon(&home_owned, &req, idle_owned.as_deref(), busy_until);
    let got = match limit {
        Some(at) => within(work, at).unwrap_or_else(|| Got::Reply(format!("0\0\0{}", idle.unwrap_or("")).into_bytes())),
        None => work(),
    };
    let buf = match got {
        Got::Reply(buf) => buf,
        // The command may have done its work already: sent again, a click or a message would happen twice.
        Got::Gone if idle.is_none() && !silent => {
            eprintln!("wisply: the daemon closed the connection, see {}", home.join("daemon.log").display());
            return ExitCode::from(1);
        }
        Got::Gone | Got::Full => return full(raw, pass, limit),
    };
    if let Some((argv, rest)) = wisply_proto::handoff(&Reply::decode(&buf).out) {
        let code = full(&argv, None, None);
        if !rest.trim().is_empty() {
            println!("{}", rest.trim_end());
        }
        return code;
    }
    show(home, &buf, stats, started)
}

/// Claude Code asks for its status line every few seconds in every session. The running daemon draws it, which spares
/// a start of wisply-full each time; without an answer from it wisply-full draws as before.
fn status_line(home: &Path, raw: &[String]) -> ExitCode {
    let input = read_stdin(LINE_INPUT_MAX);
    match drawn_by_daemon(home, &input) {
        Some(line) => {
            let mut out = io::stdout().lock();
            let _ = out.write_all(line.as_bytes());
            let _ = out.flush();
            ExitCode::SUCCESS
        }
        None => full(raw, Some(&input), None),
    }
}

fn drawn_by_daemon(home: &Path, input: &str) -> Option<String> {
    let token = wisply_proto::key_token(home)?;
    let columns = env::var("COLUMNS").unwrap_or_default().replace('\0', " ");
    let argv = ["statusline".to_string(), input.replace('\0', " "), columns];
    let req = Request { token: &token, cwd: "", sid: "", secret: None, step: false, argv: &argv }.encode();
    let (home, at) = (home.to_path_buf(), Instant::now() + LINE_WAIT);
    let Some(Got::Reply(buf)) = within(move || ask_daemon(&home, &req, None, at), at) else { return None };
    let reply = Reply::decode(&buf);
    (reply.code == 0).then_some(reply.out)
}

enum Got {
    Reply(Vec<u8>),
    /// The daemon took the command and ended before it answered.
    Gone,
    Full,
}

fn ask_daemon(home: &Path, req: &[u8], idle: Option<&str>, deadline: Instant) -> Got {
    loop {
        match wisply_proto::exchange_once(home, req) {
            Ok(buf) if !buf.is_empty() => return Got::Reply(buf),
            Ok(_) => return Got::Gone,
            Err(Conn::Busy) if Instant::now() < deadline => thread::sleep(BUSY_WAIT),
            Err(Conn::Busy) => return Got::Full,
            Err(Conn::Missing) => {
                return idle.map_or(Got::Full, |text| Got::Reply(format!("0\0\0{text}").into_bytes()));
            }
        }
    }
}

fn within<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static, at: Instant) -> Option<T> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    rx.recv_timeout(at.saturating_duration_since(Instant::now())).ok()
}

fn msys_root() -> Option<String> {
    let var = |name: &str| env::var(name).ok();
    git_root(var("MSYSTEM").and_then(|_| var("EXEPATH")), var("SHLVL").and_then(|_| var("PATH")))
}

/// Where Git Bash lives. Started by an AI app it sets no `EXEPATH`; then its `/usr/bin` in the PATH tells.
fn git_root(exe: Option<String>, path: Option<String>) -> Option<String> {
    let plain = |p: &str| p.replace('\\', "/").trim_end_matches('/').to_string();
    if let Some(root) = exe.map(|e| plain(&e)).filter(|e| !e.is_empty()) {
        let short = root.strip_suffix("/usr/bin").or_else(|| root.strip_suffix("/bin"));
        return Some(short.unwrap_or(&root).to_string());
    }
    path?.split(';').map(plain).find_map(|p| p.strip_suffix("/usr/bin").filter(|r| r.contains(':')).map(String::from))
}

fn strip_root(value: &str, prefix: &str) -> Option<String> {
    let head = value.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix).then(|| format!("/{}", &value[prefix.len()..]))
}

fn unmangle(arg: &str, root: &str) -> String {
    if arg.eq_ignore_ascii_case(root) {
        return "/".to_string();
    }
    let prefix = format!("{root}/");
    if let Some(v) = strip_root(arg, &prefix) {
        return v;
    }
    if arg.contains("://")
        && let Some(i) = arg.to_ascii_lowercase().find(&prefix.to_ascii_lowercase())
    {
        return format!("{}/{}", &arg[..i], &arg[i + prefix.len()..]);
    }
    if let Some(i) = arg.find('=') {
        let (key, value) = arg.split_at(i + 1);
        if let Some(v) = strip_root(value, &prefix) {
            return format!("{key}{v}");
        }
    }
    arg.to_string()
}

fn json_str(text: &str, key: &str) -> String {
    let pat = format!("\"{key}\"");
    let Some(at) = text.find(&pat) else { return String::new() };
    let rest = text[at + pat.len()..].trim_start();
    let Some(rest) = rest.strip_prefix(':') else { return String::new() };
    let Some(rest) = rest.trim_start().strip_prefix('"') else { return String::new() };
    rest.split('"').next().unwrap_or("").to_string()
}

fn read_stdin(max: u64) -> String {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut raw = Vec::new();
        let _ = io::stdin().take(max + 1).read_to_end(&mut raw);
        raw.truncate(usize::try_from(max).unwrap_or(usize::MAX));
        let _ = tx.send(String::from_utf8_lossy(&raw).into_owned());
    });
    rx.recv_timeout(HOOK_INPUT_WAIT).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rewrites_git_bash_paths_like_the_full_client() {
        let root = "C:/Program Files/Git";
        assert_eq!(unmangle("C:/Program Files/Git/QDHShamiro", root), "/QDHShamiro");
        assert_eq!(unmangle("a=C:/Program Files/Git/b", root), "a=/b");
        assert_eq!(unmangle("C:/Users/x", root), "C:/Users/x");
        assert_eq!(unmangle("http://localhost:8123C:/Program Files/Git/app", root), "http://localhost:8123/app");
    }

    #[test]
    fn a_slow_daemon_is_given_up_on_in_time() {
        let at = Instant::now() + Duration::from_millis(100);
        assert_eq!(within(|| thread::sleep(Duration::from_secs(5)), at), None);
        assert!(Instant::now() < at + Duration::from_secs(1));
        assert_eq!(within(|| 7, Instant::now() + Duration::from_secs(1)), Some(7));
    }

    #[test]
    fn a_fallback_past_its_deadline_ends_quietly_without_starting_anything() {
        let gone = Instant::now() - Duration::from_millis(1);
        let at = Instant::now();
        let code = full(&["hook".into(), "end".into()], None, Some(gone));
        assert_eq!(format!("{code:?}"), format!("{:?}", ExitCode::SUCCESS));
        assert!(at.elapsed() < Duration::from_millis(200));
    }

    #[test]
    fn hook_deadlines_stay_under_the_limits_in_hooks_json() {
        let hooks: serde_json::Value = serde_json::from_str(include_str!("../../../hooks/hooks.json")).unwrap();
        let mut seen = 0;
        for entry in hooks["hooks"].as_object().unwrap().values().flat_map(|e| e.as_array().unwrap()) {
            for hook in entry["hooks"].as_array().unwrap() {
                let command = hook["command"].as_str().unwrap();
                let argv: Vec<&str> = command.rsplit("\"$L\" ").next().unwrap().split_whitespace().collect();
                let limit = wisply_proto::hook_limit(&argv).unwrap_or_else(|| panic!("no deadline for {argv:?}"));
                let allowed = Duration::from_secs(hook["timeout"].as_u64().unwrap());
                assert!(limit + Duration::from_secs(2) <= allowed, "{argv:?}: {limit:?} against {allowed:?}");
                seen += 1;
            }
        }
        assert!(seen >= 8, "{seen}");
    }

    #[test]
    fn a_bare_version_is_answered_without_wisply_full() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert_eq!(answer_here(&args(&["version"])), Some(VERSION));
        assert_eq!(answer_here(&args(&["--version"])), Some(VERSION));
        assert_eq!(answer_here(&args(&["version", "--help"])), None);
        assert_eq!(answer_here(&args(&["todo"])), None);
        assert_eq!(answer_here(&[]), None);
    }

    #[test]
    fn the_browser_hosts_run_in_wisply_full() {
        let args = |list: &[&str]| list.iter().map(|a| a.to_string()).collect::<Vec<_>>();
        assert!(runs_in_full("chrome-extension://abc/", &args(&["chrome-extension://abc/"])));
        let fox = args(&[r"C:\Users\me\.wisply\dev.qdhshamiro.wisply.firefox.json", GECKO_ID]);
        assert!(runs_in_full(&fox[0], &fox));
        assert!(!runs_in_full("notes.json", &args(&["notes.json"])));
    }

    #[test]
    fn reads_the_session_from_hook_json() {
        assert_eq!(json_str(r#"{"session_id": "4717b1cc"}"#, "session_id"), "4717b1cc");
        assert_eq!(json_str("{}", "session_id"), "");
    }
}
