use std::env;
use std::io::{self, IsTerminal, Read, Write};
use std::path::Path;
use std::process::ExitCode;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use wisply_proto::{Conn, Link, Reply, Request};

use crate::daemon::MARKER;

const HOOK_INPUT_WAIT: Duration = Duration::from_millis(1000);
const HOOK_INPUT_MAX: u64 = 64 * 1024;
const THINK_INPUT_MAX: u64 = 4 * 1024 * 1024;
const START_WAIT: Duration = Duration::from_secs(12);
/// For a daemon that is busy with the clients before.
const TELL_WAIT: Duration = Duration::from_millis(500);
const VERSION: &str = env!("CARGO_PKG_VERSION");
const CLOSED: &str = "the daemon closed the connection";

fn explained(home: &Path, reply: Reply) -> (i32, String) {
    let out = wisply_proto::older_daemon(home, reply.code, &reply.out, VERSION, wisply_core::built_later)
        .unwrap_or(reply.out);
    (reply.code, out)
}

pub fn run(raw: &[String]) -> ExitCode {
    let args = plain(raw);
    let home = wisply_proto::home();
    let first = args.first().map(String::as_str).unwrap_or("");
    if let Some(code) = without_daemon(&home, first, &args) {
        return code;
    }
    if first == "codemode" {
        return crate::codemode::run(&home, &args[1..]);
    }
    if !home.join(MARKER).is_file() && wisply_proto::is_default_home(&home) {
        println!("err: Wisply is not set up in {} yet -> try: wisply setup", home.display());
        return ExitCode::from(1);
    }
    if first == "headless" {
        return crate::headless::run(&home, &args[1..]);
    }
    if first == "doctor" {
        return crate::daemon::doctor(&home, &args[1..], ask);
    }
    if first == "lean" {
        return crate::daemon::lean(&home, &args[1..]);
    }
    if first == "ui" {
        return open_ui(&home, args.get(1).map_or("", String::as_str));
    }
    if first == "memory" && args.get(1).is_some_and(|a| a == "bench") {
        return crate::daemon::memory_bench(&home, &args[2..]);
    }
    if first == "squeeze" {
        return crate::pipe::squeeze(&home, &args);
    }
    let args = if matches!(first, "" | "-h" | "--help") {
        std::iter::once("help".to_string()).chain(args.into_iter().skip(1)).collect()
    } else {
        args
    };
    send(&home, &args)
}

fn without_daemon(home: &Path, first: &str, args: &[String]) -> Option<ExitCode> {
    if crate::waitfor::wanted(args) {
        return Some(crate::waitfor::run(args));
    }
    let rest = &args[1.min(args.len())..];
    Some(match first {
        "archive" => crate::archive::run(home, rest),
        "more" if crate::search::wanted(rest) => crate::search::run(home, rest),
        "more" => crate::more::run(home, rest),
        "peek" => crate::peek::run(rest),
        "progress" => crate::progress::run(home, rest),
        "kit" => crate::kit::run(home, rest),
        "skill" => crate::skill::run(home, rest),
        "update" => crate::update::run(home, rest),
        "lint" | "safe" => crate::lint::run(home, rest),
        "review" | "analyze" => crate::review::run(home, rest),
        "setup" | "install" | "uninstall" => crate::setup::run(home, args),
        "pupil" => crate::pupil::run(home, rest),
        "call" => crate::call::run(home, rest),
        "local" => crate::local::run(home, rest),
        "job" => crate::job::run(home, rest),
        "scout" => crate::scout::run(home, rest),
        "forge" => crate::forge::run(rest),
        "motion" => crate::motion::run(rest),
        "test" => crate::webtest::run(home, rest),
        _ => return None,
    })
}

fn open_ui(home: &Path, part: &str) -> ExitCode {
    let over = part == "overlay";
    if over && !cfg!(windows) {
        println!("err: the overlay is there on Windows only -> try: wisply ui");
        return ExitCode::from(2);
    }
    let name = if cfg!(windows) { "wisply-ui.exe" } else { "wisply-ui" };
    let ui = env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(name))).filter(|p| p.is_file());
    let Some(ui) = ui else {
        println!("err: {name} is missing next to wisply -> try: reinstall Wisply");
        return ExitCode::from(1);
    };
    if crate::spawn::detached(&ui, if over { &["overlay"] } else { &[] }, home, &home.join("ui.log")) {
        println!("ok ({} opened)", if over { "overlay" } else { "window" });
        ExitCode::SUCCESS
    } else {
        println!("err: could not start {name}");
        ExitCode::from(1)
    }
}

pub fn send(home: &Path, args: &[String]) -> ExitCode {
    let first = args.first().map(String::as_str).unwrap_or("");
    let quiet = args.iter().any(|a| a == "--quiet");
    let event = args.get(1).map(String::as_str).unwrap_or("");
    let silent = matches!(first, "done" | "suggest" | "hook");
    let idle = match first {
        "stop" => Some("wisply daemon not running"),
        "done" if quiet => Some(""),
        "done" => Some("nothing to close"),
        "suggest" => Some(""),
        "hook" if event != "start" => Some(""),
        _ => None,
    };
    let hook = first == "hook" && args.len() == 2;
    let wants_input = (first == "suggest" && args.len() == 1) || (first == "done" && quiet) || hook;
    let started = Instant::now();
    let hook_input =
        if wants_input && !io::stdin().is_terminal() { read_stdin(HOOK_INPUT_MAX).0 } else { String::new() };
    let mut sid = env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    if sid.is_empty() {
        sid = json_str(&hook_input, "session_id");
    }
    let (mut stats, mut secret, mut argv) = (false, None, Vec::with_capacity(args.len() + 1));
    let mut i = 0;
    while i < args.len() {
        let a = &args[i];
        if a == "--stats" {
            stats = true;
        } else if a == "--env" && i + 1 < args.len() {
            match env::var(&args[i + 1]) {
                Ok(v) => secret = Some(v),
                Err(_) => {
                    eprintln!("err: environment variable {} is not set", args[i + 1]);
                    return ExitCode::from(2);
                }
            }
            i += 1;
        } else {
            argv.push(a.clone());
        }
        i += 1;
    }
    if (first == "suggest" || hook) && !hook_input.is_empty() {
        argv.push(hook_input.replace('\0', " "));
        argv.extend((hook && wisply_proto::by_program()).then(|| wisply_proto::BY_PROGRAM.to_string()));
    }
    if wants_stdin(&argv) && !io::stdin().is_terminal() {
        let (text, cut) = read_stdin(THINK_INPUT_MAX);
        if cut {
            eprintln!(
                "wisply: the text on stdin is over {} MB, only the first {} MB were read",
                THINK_INPUT_MAX >> 20,
                THINK_INPUT_MAX >> 20
            );
        }
        if !text.trim().is_empty() {
            argv.push(format!("--input={}", text.replace('\0', " ")));
        }
    }
    let token = match wisply_proto::key_token(home) {
        Some(token) => token,
        None if silent => return ExitCode::SUCCESS,
        None => match first_key(home) {
            Some(token) => token,
            None => {
                eprintln!("wisply: the daemon made no key, see {}", home.join("daemon.log").display());
                return ExitCode::from(1);
            }
        },
    };
    let cwd = env::current_dir().map(|p| p.display().to_string()).unwrap_or_default();
    let req =
        Request { token: &token, cwd: &cwd, sid: &sid, secret: secret.as_deref(), step: in_script(), argv: &argv }
            .encode();
    // A test on a slow computer wants the answer, however long it takes.
    let patient = env::var_os("WISPLY_TEST_PATIENT").is_some();
    let limit = wisply_proto::hook_limit(args).filter(|_| !patient).map(|d| started + d);
    let home_owned = home.to_path_buf();
    let reply = match bounded(move || exchange(&home_owned, &req, idle), idle, limit) {
        Ok(reply) => Reply::decode(&reply),
        // It was ending already and took the command with it.
        Err(why) if first == "stop" && why == CLOSED => {
            Reply { code: 0, image: String::new(), out: idle.unwrap_or_default().to_string() }
        }
        Err(why) => {
            eprintln!("wisply: {why}, see {}", home.join("daemon.log").display());
            return ExitCode::from(1);
        }
    };
    if let Some((argv, rest)) = wisply_proto::handoff(&reply.out) {
        let code = crate::codemode::run(home, &argv[1..]);
        if !rest.trim().is_empty() {
            println!("{}", rest.trim_end());
        }
        return code;
    }
    let (code, mut out) = explained(home, reply);
    if stats {
        out.push_str(&format!("\n[{} ms, ~{} tokens]", started.elapsed().as_millis(), out.len() / 4 + 1));
    }
    if !out.is_empty() {
        let mut so = io::stdout().lock();
        let _ = so.write_all(out.as_bytes());
        let _ = so.write_all(b"\n");
        let _ = so.flush();
    }
    ExitCode::from(u8::try_from(code).unwrap_or(1))
}

pub fn ask(home: &Path, argv: &[&str]) -> Result<(i32, String), String> {
    let token = wisply_proto::key_token(home).or_else(|| first_key(home)).ok_or("the daemon made no key")?;
    let cwd = env::current_dir().map(|p| p.display().to_string()).unwrap_or_default();
    let argv: Vec<String> = argv.iter().map(|a| (*a).to_string()).collect();
    let req = Request { token: &token, cwd: &cwd, sid: "", secret: None, step: false, argv: &argv }.encode();
    Ok(explained(home, Reply::decode(&exchange(home, &req, None)?)))
}

/// Tells a daemon that runs something whose answer nobody needs, and does not wait for it.
pub fn tell(home: &Path, argv: &[&str]) -> bool {
    let Some(token) = wisply_proto::key_token(home) else { return false };
    let argv: Vec<String> = argv.iter().map(|a| (*a).to_string()).collect();
    let req = Request { token: &token, cwd: "", sid: "", secret: None, step: false, argv: &argv }.encode();
    let deadline = Instant::now() + TELL_WAIT;
    loop {
        match Link::connect(home) {
            Ok(link) => return link.send(&req).is_ok(),
            Err(Conn::Busy) if Instant::now() < deadline => thread::sleep(Duration::from_millis(5)),
            Err(_) => return false,
        }
    }
}

/// Started by a script (code mode): what comes back goes to the script.
pub fn in_script() -> bool {
    env::var_os(crate::codemode::IN_SCRIPT).is_some()
}

/// One step of a script.
pub fn ask_as(
    home: &Path,
    argv: &[String],
    sid: &str,
    secret: Option<&str>,
    cwd: &Path,
) -> Result<(i32, String), String> {
    let token = wisply_proto::key_token(home).or_else(|| first_key(home)).ok_or("the daemon made no key")?;
    let cwd = cwd.display().to_string();
    let req = Request { token: &token, cwd: &cwd, sid, secret, step: true, argv }.encode();
    Ok(explained(home, Reply::decode(&exchange(home, &req, None)?)))
}

pub fn start(home: &Path) {
    let Ok(exe) = env::current_exe() else { return };
    crate::spawn::detached(&exe, &["daemon"], home, &home.join("daemon.log"));
}

fn first_key(home: &Path) -> Option<String> {
    start(home);
    let deadline = Instant::now() + START_WAIT;
    while Instant::now() < deadline {
        if let Some(token) = wisply_proto::key_token(home) {
            return Some(token);
        }
        thread::sleep(Duration::from_millis(40));
    }
    None
}

fn exchange(home: &Path, req: &[u8], idle: Option<&str>) -> Result<Vec<u8>, String> {
    let deadline = Instant::now() + START_WAIT;
    let mut spawned = false;
    loop {
        match wisply_proto::exchange_once(home, req) {
            Ok(buf) if !buf.is_empty() => return Ok(buf),
            // A daemon that is just ending still takes the connection: ask again until it is gone.
            Ok(_) if idle.is_some() && Instant::now() < deadline => thread::sleep(Duration::from_millis(40)),
            Ok(_) => return Err(CLOSED.into()),
            Err(e) => {
                let busy = matches!(e, Conn::Busy);
                if !busy && !spawned {
                    if let Some(text) = idle {
                        return Ok(format!("0\0\0{text}").into_bytes());
                    }
                    start(home);
                    spawned = true;
                }
                if Instant::now() > deadline {
                    return Err("the daemon did not start".into());
                }
                thread::sleep(Duration::from_millis(if busy { 15 } else { 40 }));
            }
        }
    }
}

fn bounded<F>(work: F, idle: Option<&str>, limit: Option<Instant>) -> Result<Vec<u8>, String>
where
    F: FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
{
    let Some(at) = limit else { return work() };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(work());
    });
    match rx.recv_timeout(at.saturating_duration_since(Instant::now())) {
        Ok(reply) => reply,
        Err(_) => Ok(format!("0\0\0{}", idle.unwrap_or("")).into_bytes()),
    }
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

/// The words as they were typed, before Git Bash took some of them for paths.
pub fn plain(raw: &[String]) -> Vec<String> {
    match msys_root() {
        Some(root) => raw.iter().map(|a| unmangle(a, &root)).collect(),
        None => raw.to_vec(),
    }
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

fn wants_stdin(argv: &[String]) -> bool {
    let call = wisply_core::parse(argv);
    if call.name == "refactor" {
        let writes = matches!(call.pos.first().map(String::as_str), Some("replace" | "insert"));
        let open = call.pos.len() == 2 || (call.pos.len() == 3 && call.pos[2] == "-");
        return writes && open && !call.flags.contains_key("input");
    }
    let words: Vec<&str> = argv.iter().map(String::as_str).filter(|a| !a.starts_with("--")).collect();
    let has = |flag: &str| argv.iter().any(|a| a == flag || a.starts_with(&format!("{flag}=")));
    if words.first() != Some(&"think") || has("--input") {
        return false;
    }
    if let Some(i) = words.iter().position(|w| matches!(*w, "idea" | "ideas")) {
        return words.get(i + 1) == Some(&"add") && words.len() == i + 2;
    }
    words.contains(&"save") && !has("--file")
}

fn read_stdin(max: u64) -> (String, bool) {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut raw = Vec::new();
        let _ = io::stdin().take(max + 1).read_to_end(&mut raw);
        let cut = raw.len() as u64 > max;
        raw.truncate(usize::try_from(max).unwrap_or(usize::MAX));
        let _ = tx.send((String::from_utf8_lossy(&raw).into_owned(), cut));
    });
    rx.recv_timeout(HOOK_INPUT_WAIT).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undoes_git_bash_path_rewrites() {
        let root = "C:/Program Files/Git";
        let some = |s: &str| Some(s.to_string());
        assert_eq!(git_root(some(r"C:\Program Files\Git\bin"), None).as_deref(), Some(root));
        let path = r"C:\Users\x\bin;C:\Program Files\Git\usr\local\bin;C:\Program Files\Git\usr\bin;C:\Windows";
        assert_eq!(git_root(None, some(path)).as_deref(), Some(root), "an AI app starts bash without EXEPATH");
        assert_eq!(git_root(None, some("/usr/bin;C:/Windows")), None);
        assert_eq!(git_root(None, None), None);
        assert_eq!(unmangle("C:/Program Files/Git/QDHShamiro", root), "/QDHShamiro");
        assert_eq!(unmangle("c:/program files/git", root), "/");
        assert_eq!(unmangle("a=C:/Program Files/Git/b", root), "a=/b");
        assert_eq!(unmangle("C:/Users/x", root), "C:/Users/x");
        assert_eq!(unmangle("http://localhost:8123C:/Program Files/Git/app", root), "http://localhost:8123/app");
        assert_eq!(unmangle("C:/Program Files/Gitx", root), "C:/Program Files/Gitx");
    }

    #[test]
    fn reads_the_session_from_hook_json() {
        let hook = r#"{"session_id": "4717b1cc-c49d", "prompt": "hi \"x\""}"#;
        assert_eq!(json_str(hook, "session_id"), "4717b1cc-c49d");
        assert_eq!(json_str(r#"{"session_id":"abc"}"#, "session_id"), "abc");
        assert_eq!(json_str("{}", "session_id"), "");
        assert_eq!(json_str("", "session_id"), "");
    }

    #[test]
    fn a_busy_daemon_gives_an_empty_reply_in_time() {
        let at = Instant::now();
        let reply = bounded(
            || {
                thread::sleep(Duration::from_secs(5));
                Ok(b"1\0\0late".to_vec())
            },
            Some(""),
            Some(Instant::now() + Duration::from_millis(200)),
        );
        assert!(at.elapsed() < Duration::from_secs(2));
        let reply = Reply::decode(&reply.unwrap());
        assert_eq!((reply.code, reply.out.as_str()), (0, ""));
    }

    #[test]
    fn a_quick_reply_passes_through() {
        let reply = bounded(|| Ok(b"0\0\0hi".to_vec()), Some(""), Some(Instant::now() + Duration::from_secs(3)));
        assert_eq!(Reply::decode(&reply.unwrap()).out, "hi");
        assert_eq!(bounded(|| Err("x".into()), None, None), Err("x".to_string()));
    }
}
