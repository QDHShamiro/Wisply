//! Claude Code in a terminal of the user. This process waits beside it, and when an order comes, it starts Claude again
//! with the same talk and another account.

use std::env;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::codemode::shell::kill_tree;
use crate::daemon::agents::seat::{self, Choice, Order, RESUME_TEXT};
use crate::daemon::claude::{claude_exe, clean};
use crate::{client, credits, here, typein};

const LOOK: Duration = Duration::from_millis(50);
/// An order is looked for only every so many looks.
const ORDER_EVERY: u32 = 6;
/// And for words to type every so many.
const WORDS_EVERY: u32 = 2;
/// How long Claude may take to end by itself.
#[cfg(unix)]
const LEAVES: Duration = Duration::from_secs(3);
/// A Claude that ends this soon after a change did not take the talk.
const TOO_SOON: Duration = Duration::from_secs(3);
/// How long Claude waits for the daemon to say the account. It usually takes a few milliseconds.
const SAYS: Duration = Duration::from_millis(700);
/// Keeps Claude from asking whose talk this is: the user has chosen the account.
pub const SAME_USER: (&str, &str) = ("CLAUDE_CODE_DISABLE_ACCOUNT_DIALOG", "1");
const MAIN: &str = "claude";
/// What Claude turned on in the terminal: colors, the other screen, mouse, focus, pasting, keys, a frame it had begun.
const RESET: &str = "\x1b[?2026l\x1b[0m\x1b[?1049l\x1b[?1000l\x1b[?1002l\x1b[?1003l\x1b[?1006l\x1b[?1004l\x1b[?2004l\x1b[<u\x1b[>4m\x1b[?25h\r\n";

/// What a start takes back from before.
const OLD_TALK: &[&str] = &["-c", "--continue", "-r", "--resume", "--from-pr"];
/// Flags that stay after a change, by what comes behind them.
const BARE: &[&str] = &[
    "--ax-screen-reader",
    "--bare",
    "--chrome",
    "--debug",
    "-d",
    "--disable-slash-commands",
    "--exclude-dynamic-system-prompt-sections",
    "--ide",
    "--mcp-debug",
    "--no-chrome",
    "--safe-mode",
    "--strict-mcp-config",
    "--verbose",
];
const ONE: &[&str] = &[
    "--agent",
    "--agents",
    "--append-system-prompt",
    "--append-system-prompt-file",
    "--autocompact",
    "--debug-file",
    "--fallback-model",
    "--name",
    "-n",
    "--plugin-dir",
    "--plugin-url",
    "--remote-control-session-name-prefix",
    "--setting-sources",
    "--settings",
    "--system-prompt",
    "--system-prompt-file",
    "--teammate-mode",
];
const MAYBE: &[&str] = &["--remote-control", "--rc"];
const MANY: &[&str] = &[
    "--add-dir",
    "--allowed-tools",
    "--allowedTools",
    "--betas",
    "--channels",
    "--dangerously-load-development-channels",
    "--disallowed-tools",
    "--disallowedTools",
    "--mcp-config",
    "--tools",
];
const SKIP: &str = "--dangerously-skip-permissions";
const MAY_SKIP: &str = "--allow-dangerously-skip-permissions";
const BYPASS: &str = "bypassPermissions";

/// What a start is made of.
#[derive(Default)]
struct Start {
    exe: PathBuf,
    args: Vec<String>,
    dir: Option<PathBuf>,
    /// The account the user asked for, as they call it.
    account: String,
    /// The credit of the API counts for the main login.
    credits: bool,
    /// The talk may have begun with another account.
    moved: bool,
}

/// Takes the flags that are for Wisply out of `wisply claude …`. Behind plain `claude` that is only the account, all
/// others are for Claude Code.
fn own(args: &[String], plain: bool) -> Start {
    let (mut start, mut args) = (Start::default(), args.iter().cloned());
    while let Some(a) = args.next() {
        let (key, value) = a.split_once('=').map_or((a.as_str(), None), |(k, v)| (k, Some(v.to_string())));
        match key {
            "--" => {
                start.args.push(a);
                start.args.extend(args);
                break;
            }
            "--account" => start.account = value.or_else(|| args.next()).unwrap_or_default(),
            "--dir" if !plain => start.dir = value.or_else(|| args.next()).filter(|d| !d.is_empty()).map(PathBuf::from),
            "--yes" | "--no-remote" if !plain => {}
            _ => start.args.push(a),
        }
    }
    start
}

/// If a talk from before goes on.
fn resumes(args: &[String]) -> bool {
    args.iter().any(|a| OLD_TALK.contains(&a.split('=').next().unwrap_or(a)))
}

/// The start that goes on with the talk of the order: the flags of before without those that would begin another one.
/// Model and mode come back with the talk, except for the one without questions.
fn again(old: &[String], order: &Order) -> Vec<String> {
    let (mut new, mut i) = (Vec::new(), 0);
    let word = |i: usize| old.get(i).filter(|a| !a.starts_with('-'));
    while let Some(a) = old.get(i).filter(|a| *a != "--") {
        let (key, joined) = a.split_once('=').map_or((a.as_str(), false), |(k, _)| (k, true));
        let has = |list: &[&str]| list.contains(&key);
        i += 1;
        let values = match () {
            () if joined || has(BARE) => 0,
            () if has(ONE) => usize::from(i < old.len()),
            () if has(MAYBE) => usize::from(word(i).is_some()),
            () if has(MANY) => (i..).take_while(|i| word(*i).is_some()).count(),
            () => {
                if key == SKIP || key == MAY_SKIP {
                    new.push(MAY_SKIP.to_string());
                }
                continue;
            }
        };
        if !joined || has(ONE) || has(MAYBE) || has(MANY) || has(BARE) {
            new.push(a.clone());
        }
        new.extend(old[i..i + values].iter().cloned());
        i += values;
    }
    let mut add = |words: &[&str]| new.extend(words.iter().map(|w| (*w).to_string()));
    if order.mode == BYPASS {
        add(&["--permission-mode", BYPASS]);
    }
    if !order.effort.is_empty() {
        add(&["--effort", &order.effort]);
    }
    // Last, so that no flag with many values takes the message.
    add(&["--resume", &order.sid]);
    if order.go_on {
        add(&[RESUME_TEXT]);
    }
    new
}

/// How the terminal was before Claude.
#[cfg(windows)]
struct Modes([Option<u32>; 2]);

#[cfg(windows)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetStdHandle(which: u32) -> *mut std::ffi::c_void;
    fn GetConsoleMode(handle: *mut std::ffi::c_void, mode: *mut u32) -> i32;
    fn SetConsoleMode(handle: *mut std::ffi::c_void, mode: u32) -> i32;
    fn FlushConsoleInputBuffer(handle: *mut std::ffi::c_void) -> i32;
}

/// Input and output of this console.
#[cfg(windows)]
const HANDLES: [u32; 2] = [-10i32 as u32, -11i32 as u32];

#[cfg(windows)]
impl Modes {
    fn now() -> Modes {
        Modes(HANDLES.map(|which| {
            let mut mode = 0;
            (unsafe { GetConsoleMode(GetStdHandle(which), &raw mut mode) } != 0).then_some(mode)
        }))
    }

    fn back(&self) {
        for (which, mode) in HANDLES.iter().zip(self.0) {
            if let Some(mode) = mode {
                unsafe { SetConsoleMode(GetStdHandle(*which), mode) };
            }
        }
        unsafe { FlushConsoleInputBuffer(GetStdHandle(HANDLES[0])) };
    }
}

#[cfg(unix)]
struct Modes(String);

#[cfg(unix)]
impl Modes {
    fn now() -> Modes {
        let out = Command::new("stty").arg("-g").stdin(std::process::Stdio::inherit()).output();
        Modes(out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default())
    }

    fn back(&self) {
        if !self.0.is_empty() {
            let _ = Command::new("stty").arg(&self.0).status();
        }
    }
}

/// Ends Claude with all it started, and gives the terminal back as it was.
fn end(child: &mut Child, modes: &Modes) {
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn kill(pid: i32, signal: i32) -> i32;
        }
        const ASK: i32 = 15;
        if let Ok(pid) = i32::try_from(child.id()) {
            unsafe { kill(pid, ASK) };
        }
        let t0 = Instant::now();
        while t0.elapsed() < LEAVES && matches!(child.try_wait(), Ok(None)) {
            thread::sleep(LOOK);
        }
    }
    if matches!(child.try_wait(), Ok(None)) {
        kill_tree(child.id());
    }
    let _ = child.wait();
    let mut out = io::stdout();
    let _ = out.write_all(RESET.as_bytes());
    let _ = out.flush();
    modes.back();
}

enum Over {
    Ended(i32),
    Order(Order),
}

fn wait(home: &Path, child: &mut Child, seated: bool) -> io::Result<Over> {
    let mut looks = 0u32;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Over::Ended(status.code().unwrap_or(1)));
        }
        looks = looks.wrapping_add(1);
        if seated
            && looks.is_multiple_of(WORDS_EVERY)
            && let Some(words) = seat::words(home, child.id())
        {
            seat::heard(home, typein::keys(&words.text, words.enter).is_ok());
        }
        if seated
            && looks.is_multiple_of(ORDER_EVERY)
            && let Some(order) = seat::order(home, child.id())
        {
            return Ok(Over::Order(order));
        }
        thread::sleep(LOOK);
    }
}

/// What `f` says, if it says it in time. It goes on by itself otherwise.
fn soon<T: Send + 'static>(most: Duration, f: impl FnOnce() -> T + Send + 'static) -> Option<T> {
    let (say, hear) = mpsc::channel();
    thread::spawn(move || say.send(f()));
    hear.recv_timeout(most).ok()
}

/// Which account the daemon says. Without a daemon, or while it is busy, it is the usual one, unless the user asked for
/// another one: Claude never starts later because of Wisply.
fn choose(home: &Path, want: &str) -> Result<Choice, String> {
    let said = if want.is_empty() {
        let home = home.to_path_buf();
        soon(SAYS, move || client::ask(&home, &["agents", "seat", ""])).unwrap_or_else(|| Err("busy".into()))
    } else {
        client::ask(home, &["agents", "seat", want])
    };
    let usual = || Choice { id: seat::usual(), ..Choice::default() };
    match said {
        Ok((0, out)) => match serde_json::from_str::<Choice>(&out) {
            Ok(choice) if !choice.id.is_empty() => Ok(choice),
            _ if want.is_empty() => Ok(usual()),
            _ => Err("err: this needs the new daemon -> try: wisply stop, then again".into()),
        },
        Ok((_, out)) if !want.is_empty() => Err(out),
        Err(why) if !want.is_empty() => Err(format!("err: {why}")),
        _ => Ok(usual()),
    }
}

fn say(text: &str) {
    eprintln!("wisply: {text}");
}

fn code(n: i32) -> ExitCode {
    ExitCode::from(u8::try_from(n).unwrap_or(1))
}

fn run(home: &Path, start: Start) -> ExitCode {
    let Start { exe, mut args, mut dir, account: want, credits, mut moved } = start;
    let seated = here::talks(&args);
    // What manages Claude Code is for the main login, unless the user names another one.
    let chosen = if seated || !want.is_empty() {
        choose(home, &want)
    } else {
        Ok(Choice { id: MAIN.into(), ..Choice::default() })
    };
    let choice = match chosen {
        Ok(choice) => choice,
        Err(why) => {
            eprintln!("{why}");
            return ExitCode::FAILURE;
        }
    };
    let mut id = choice.id;
    moved |= !choice.instead.is_empty() && resumes(&args);
    here::hold();
    let modes = Modes::now();
    let command = |id: &str| -> Result<(Command, String, String), String> {
        let mut cmd = Command::new(&exe);
        clean(&mut cmd);
        let (name, account) = seat::dress(&mut cmd, id).map_err(|e| e.text())?;
        if credits && account.is_empty() {
            credits::apply_here(&mut cmd);
        }
        Ok((cmd, name, account))
    };
    let mut login = choice.signin && seated;
    let mut first = true;
    loop {
        let (mut cmd, name, account) = match command(&id) {
            Ok(made) => made,
            Err(why) => {
                eprintln!("{why}");
                return ExitCode::FAILURE;
            }
        };
        if login {
            login = false;
            say(&format!("{name} is not signed in yet. Claude Code asks for it now."));
            if !cmd.args(["auth", "login"]).status().is_ok_and(|s| s.success()) {
                say("nobody signed in, so Claude does not start");
                return ExitCode::FAILURE;
            }
            continue;
        }
        if first && !choice.instead.is_empty() {
            say(&format!("{} is at its limit, this session starts with {name}", choice.instead));
        }
        if let Some(dir) = dir.as_deref() {
            cmd.current_dir(dir);
        }
        if moved {
            cmd.env(SAME_USER.0, SAME_USER.1);
        }
        let t0 = Instant::now();
        let mut child = match cmd.args(&args).spawn() {
            Ok(child) => child,
            Err(e) => {
                say(&format!("could not start {}: {e}", exe.display()));
                return ExitCode::FAILURE;
            }
        };
        if seated {
            seat::sit(home, child.id(), &account);
        }
        let over = wait(home, &mut child, seated);
        match over {
            Ok(Over::Order(order)) => {
                end(&mut child, &modes);
                args = again(&args, &order);
                if Path::new(&order.dir).is_dir() {
                    dir = Some(PathBuf::from(&order.dir));
                }
                (id, moved, first) = (order.to, true, false);
                let to = command(&id).map_or_else(|_| id.clone(), |made| made.1);
                say(&format!("the talk goes on with {to}"));
            }
            over => {
                if seated {
                    seat::leave(home);
                }
                let n = match over {
                    Ok(Over::Ended(n)) => n,
                    _ => 1,
                };
                if n != 0 && !first && t0.elapsed() < TOO_SOON {
                    say("Claude ended at once after the change. The talk is still there: wisply claude --resume");
                }
                return code(n);
            }
        }
    }
}

/// `wisply claude …` in a terminal, or `claude …` itself (`plain.rs`). That one never uses the credits of the API.
pub fn claude(home: &Path, raw: &[String], plain: bool) -> ExitCode {
    let args: Vec<String> = client::plain(raw);
    let mut start = Start { exe: claude_exe(), credits: !plain, ..own(&args[1..], plain) };
    start.moved = !start.account.is_empty() && resumes(&start.args);
    if let Some(dir) = start.dir.as_deref().filter(|d| !d.is_dir()) {
        eprintln!("err: no folder {}", dir.display());
        return ExitCode::FAILURE;
    }
    run(home, start)
}

/// `wisply claude-start <file>`: what a terminal runs that Wisply has opened.
pub fn main(args: &[String]) -> ExitCode {
    let Some(file) = args.get(1) else { return ExitCode::FAILURE };
    let raw = fs::read_to_string(file).unwrap_or_default();
    let _ = fs::remove_file(file);
    let spec: Value = serde_json::from_str(&raw).unwrap_or_default();
    let Some(exe) = spec["exe"].as_str() else {
        eprintln!("wisply: no start file at {file}");
        return ExitCode::FAILURE;
    };
    let words = spec["args"].as_array().into_iter().flatten().filter_map(Value::as_str);
    let start = Start {
        exe: exe.into(),
        args: words.map(String::from).collect(),
        dir: env::current_dir().ok(),
        account: spec["account"].as_str().unwrap_or("").to_string(),
        credits: spec["credits"].as_bool().unwrap_or(false),
        moved: spec["moved"].as_bool().unwrap_or(false),
    };
    run(&wisply_proto::home(), start)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    fn to(mode: &str, go_on: bool) -> Order {
        Order { sid: "s1".into(), effort: "high".into(), mode: mode.into(), go_on, ..Order::default() }
    }

    #[test]
    fn a_busy_daemon_does_not_hold_claude_up() {
        let t0 = Instant::now();
        let slow = soon(Duration::from_millis(30), || {
            thread::sleep(Duration::from_secs(20));
            1
        });
        assert!(slow.is_none() && t0.elapsed() < Duration::from_secs(10));
        assert_eq!(soon(Duration::from_secs(10), || 2), Some(2));
    }

    #[test]
    fn the_flags_of_wisply_do_not_reach_claude() {
        let own = |line: &str| own(&words(line), false);
        let start = own("--account work -c --dir=C:/x --yes --no-remote --model opus");
        assert_eq!((start.account.as_str(), start.dir), ("work", Some(PathBuf::from("C:/x"))));
        assert_eq!(start.args, words("-c --model opus"));
        assert_eq!(own("hi -- --account x").args, words("hi -- --account x"));
        assert_eq!(own("--account=work").account, "work");
        let plain = super::own(&words("--account work --dir x --yes"), true);
        assert_eq!((plain.account.as_str(), plain.args), ("work", words("--dir x --yes")));
        assert!(resumes(&words("--resume=x")) && resumes(&words("hi -c")) && !resumes(&words("hi")));
    }

    #[test]
    fn the_talk_goes_on_without_its_first_message() {
        let old = words("--model opus --add-dir ../a ../b --name shop --permission-mode plan --verbose fix-it");
        assert_eq!(
            again(&old, &to("plan", true)),
            words("--add-dir ../a ../b --name shop --verbose --effort high --resume s1 continue")
        );
        let old = words("-c --session-id x --fork-session -w tree --remote-control PC --settings={} --new=1 -- -x");
        assert_eq!(again(&old, &to("", false)), words("--remote-control PC --settings={} --effort high --resume s1"));
        assert_eq!(
            again(&again(&old, &to("", true)), &to("", false)),
            again(&old, &to("", false)),
            "twice is the same"
        );
    }

    #[test]
    fn no_questions_only_if_it_was_so_in_the_end() {
        let old = words("--dangerously-skip-permissions");
        assert_eq!(again(&old, &to("default", false)), words(&format!("{MAY_SKIP} --effort high --resume s1")));
        let on = words(&format!("{MAY_SKIP} --permission-mode {BYPASS} --effort high --resume s1"));
        assert_eq!(again(&old, &to(BYPASS, false)), on);
        assert_eq!(again(&on, &to(BYPASS, false)), on);
    }
}
