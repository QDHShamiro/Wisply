use std::env;
use std::fs::{self, File};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::Value;
use wisply_core::{Call, Fail, local_parts};

use super::ctx::{Ctx, now};
use super::media::tools::which;
use super::{Daemon, Out, Pending};

const TIMEOUT: Duration = Duration::from_secs(90);
const LOG_LINES: usize = 30;
const LIST_DAYS: f64 = 7.0;
const OUT_S: Duration = Duration::from_secs(30);
/// How long Claude Code may take to end by itself once nothing more comes.
const LEAVES: Duration = Duration::from_secs(5);
const NAME_CHARS: usize = 40;
const SHOWN_NAME: usize = 60;
const ERR_TAIL: usize = 200;
const BG_POLL: Duration = Duration::from_millis(300);
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const NEW_GROUP: u32 = 0x0000_0200;
const SESSION_ENV: &[&str] = &[
    "CLAUDECODE",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_CODE_ENTRYPOINT",
    "CLAUDE_EFFORT",
    "CLAUDE_PID",
];
const NEEDS: &str = "claude --version (needs 2.1.300+)";

static BACKGROUNDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"backgrounded\W+([0-9a-f]{6,})").expect("bg"));
static ANSI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-9;?]*[ -/]*[@-~]|\x1b\][^\x07]*\x07").expect("ansi"));
static UNSAFE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\w #.-]").expect("name"));
#[cfg(windows)]
static READY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)shift\s*\+\s*tab|for shortcuts|bypass permissions|auto mode|accept edits").expect("ready")
});
#[cfg(windows)]
static KEY_ASK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)custom api key|use this api key").expect("key"));
#[cfg(windows)]
static TRUST: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)trust (the|this) (files|folder)|vertraust").expect("trust"));

fn on_path(file: &str) -> Option<PathBuf> {
    env::split_paths(&env::var_os("PATH")?).map(|dir| dir.join(file)).find(|p| p.is_file())
}

fn shim() -> PathBuf {
    on_path("claude.cmd")
        .or_else(|| which("claude"))
        .unwrap_or_else(|| PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join("npm").join("claude.cmd"))
}

pub(crate) fn claude_exe() -> PathBuf {
    if !cfg!(windows) {
        return which("claude").unwrap_or_else(|| PathBuf::from("claude"));
    }
    if let Some(found) = which("claude") {
        return found;
    }
    let shim = shim();
    let native =
        shim.with_file_name("node_modules").join("@anthropic-ai").join("claude-code").join("bin").join("claude.exe");
    if native.is_file() { native } else { shim }
}

/// This environment for a program that is a session of its own, not a part of the one that started the daemon.
#[cfg(windows)]
pub(super) fn session_env() -> impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)> {
    env::vars_os().filter(|(k, _)| !SESSION_ENV.iter().any(|s| k.eq_ignore_ascii_case(s)))
}

pub(super) fn started_id(out: &str) -> Option<String> {
    BACKGROUNDED.captures(out).map(|m| m[1].to_string())
}

pub(crate) fn clean(cmd: &mut Command) -> &mut Command {
    for k in SESSION_ENV {
        cmd.env_remove(k);
    }
    super::parting::drop_old(cmd);
    cmd
}

#[cfg(windows)]
fn quiet(cmd: &mut Command, extra: u32) {
    use std::os::windows::process::CommandExt;
    cmd.creation_flags(NO_WINDOW | extra);
}

/// Without a window, and not stopped together with the daemon.
pub(super) fn alone(cmd: &mut Command) {
    #[cfg(windows)]
    quiet(cmd, NEW_GROUP);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(cmd, 0);
}

pub(super) fn claude_out(args: &[&str]) -> Result<String, Fail> {
    claude_in(args, None)
}

pub(super) fn claude_in(args: &[&str], dir: Option<&Path>) -> Result<String, Fail> {
    let failed = |e: String| Fail::new(format!("claude {} failed: {e}", args[0]));
    let mut cmd = Command::new(claude_exe());
    clean(&mut cmd).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = dir.filter(|d| d.is_dir()) {
        cmd.current_dir(dir);
    }
    #[cfg(windows)]
    quiet(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| failed(e.to_string()))?;
    let drain = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut p) = pipe {
                let _ = p.read_to_end(&mut buf);
            }
            buf
        })
    };
    let outs = drain(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let errs = drain(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let t0 = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait().map_err(|e| failed(e.to_string()))? {
            break s;
        }
        if t0.elapsed() > OUT_S {
            let _ = child.kill();
            return Err(failed(format!("timed out after {} s", OUT_S.as_secs())));
        }
        thread::sleep(Duration::from_millis(50));
    };
    let text = String::from_utf8_lossy(&outs.join().unwrap_or_default()).to_string();
    let stderr = errs.join().unwrap_or_default();
    if !status.success() && text.trim().is_empty() {
        let err = String::from_utf8_lossy(&stderr).split_whitespace().collect::<Vec<_>>().join(" ");
        let tail: String = err.chars().rev().take(ERR_TAIL).collect::<Vec<_>>().into_iter().rev().collect();
        return Err(Fail::hint(
            format!("claude {} failed: {tail}", args[0]),
            "wisply claude list shows the session ids",
        ));
    }
    Ok(text)
}

/// Starts Claude Code with JSON lines on both ends, sends one line and returns the first answer that `wanted` takes.
pub(super) fn claude_answer(
    args: &[&str],
    dir: &Path,
    env: &[(String, String)],
    line: &str,
    wait: Duration,
    wanted: impl Fn(&Value) -> bool,
) -> Result<Value, Fail> {
    let failed = |e: String| Fail::new(format!("claude failed: {e}"));
    let mut cmd = Command::new(claude_exe());
    clean(&mut cmd)
        .args(args)
        .envs(env.iter().cloned())
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(windows)]
    quiet(&mut cmd, 0);
    let mut child = cmd.spawn().map_err(|e| failed(e.to_string()))?;
    let mut input = child.stdin.take();
    let output = child.stdout.take();
    let (tell, told) = std::sync::mpsc::channel();
    thread::spawn(move || {
        for line in output.into_iter().flat_map(|o| BufReader::new(o).lines()).map_while(Result::ok) {
            if tell.send(line).is_err() {
                break;
            }
        }
    });
    let sent = input.as_mut().map_or(Ok(()), |i| writeln!(i, "{line}"));
    let until = Instant::now() + wait;
    let mut found = sent.err().map(|e| Err(failed(e.to_string())));
    while found.is_none() {
        found = match told.recv_timeout(until.saturating_duration_since(Instant::now())) {
            Ok(line) => serde_json::from_str(&line).ok().filter(&wanted).map(Ok),
            Err(_) => Some(Err(failed("no answer".into()))),
        };
    }
    drop(input);
    let until = Instant::now() + LEAVES;
    while child.try_wait().is_ok_and(|s| s.is_none()) && Instant::now() < until {
        thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    let _ = child.wait();
    found.unwrap_or_else(|| Err(failed("no answer".into())))
}

fn stamp(ms: f64) -> String {
    let [_, mo, d, h, mi, _] = local_parts(ms / 1000.0);
    format!("{mo:02}-{d:02} {h:02}:{mi:02}")
}

pub fn list_text(rows: &[Value], all: bool, at: f64) -> String {
    let since = (at - LIST_DAYS * 86_400.0) * 1000.0;
    let started = |r: &Value| r["startedAt"].as_f64().unwrap_or(0.0);
    let bg: Vec<&Value> = rows.iter().filter(|r| r["kind"] == "background").collect();
    let mut shown: Vec<&Value> =
        bg.iter().copied().filter(|r| all || (r["state"] != "stopped" && started(r) >= since)).collect();
    let hidden = bg.len() - shown.len();
    let more = if hidden > 0 {
        format!("\n({hidden} stopped or older than {LIST_DAYS} days: wisply claude list --all)")
    } else {
        String::new()
    };
    if shown.is_empty() {
        return format!("no background Claude sessions running{more}");
    }
    shown.sort_by(|a, b| started(b).total_cmp(&started(a)));
    let s = |r: &Value, k: &str| r[k].as_str().map_or_else(|| r[k].to_string(), String::from);
    let lines: Vec<String> = shown
        .iter()
        .map(|r| {
            let waiting =
                r["waitingFor"].as_str().filter(|w| !w.is_empty()).map_or(String::new(), |w| format!(" ({w})"));
            let name: String = r["name"].as_str().unwrap_or("").chars().take(SHOWN_NAME).collect();
            format!(
                "{} {}{waiting} \"{name}\" {}, started {}",
                s(r, "id"),
                s(r, "state"),
                s(r, "cwd"),
                stamp(started(r))
            )
        })
        .collect();
    lines.join("\n") + &more
}

pub fn log_tail(raw: &str, sid: &str) -> String {
    let text = ANSI.replace_all(raw, "");
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|x| {
            let t = x.trim();
            let rules = x.chars().filter(|c| *c == '─' || *c == '━').count();
            !t.is_empty() && rules < t.chars().count() / 2
        })
        .collect();
    if lines.is_empty() {
        return format!("no output yet from {sid}");
    }
    lines[lines.len().saturating_sub(LOG_LINES)..].join("\n")
}

pub fn session_name(given: Option<&str>, folder: &Path) -> String {
    let base = given.map_or_else(
        || format!("Claude {}", folder.file_name().map_or_else(|| "home".into(), |n| n.to_string_lossy().to_string())),
        String::from,
    );
    let cut: String = UNSAFE_NAME.replace_all(&base, "").chars().take(NAME_CHARS).collect();
    let cut = cut.trim();
    if cut.is_empty() { "Claude".into() } else { cut.to_string() }
}

/// A new session: folder, tab and Remote Control name, and the task.
struct Start {
    folder: PathBuf,
    name: String,
    prompt: String,
    remote: bool,
}

fn passed(c: &Call, s: &Start, mut args: Vec<String>) -> Vec<String> {
    for f in ["model", "effort"] {
        if let Some(v) = c.val(f).filter(|v| !v.is_empty()) {
            args.extend([format!("--{f}"), v.to_string()]);
        }
    }
    if s.remote {
        args.extend(["--remote-control".to_string(), s.name.clone()]);
    }
    args
}

fn background(d: &Daemon, c: &Call, s: &Start) -> Result<Out, Fail> {
    let (prompt, folder, name) = (s.prompt.as_str(), s.folder.as_path(), s.name.as_str());
    let mut args = passed(c, s, vec!["--bg".into(), "--name".into(), name.into()]);
    if !prompt.is_empty() {
        args.push(prompt.into());
    }
    let out_dir = d.home.join("out");
    let _ = fs::create_dir_all(&out_dir);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let log = out_dir.join(format!("claude-bg-{}-{nanos}.txt", std::process::id()));
    let file = File::create(&log).map_err(|e| Fail::new(format!("could not write {}: {e}", log.display())))?;
    let err = file.try_clone().map_err(|e| Fail::new(e.to_string()))?;
    let mut cmd = Command::new(claude_exe());
    clean(&mut cmd).args(&args).current_dir(folder).stdin(Stdio::null()).stdout(file).stderr(err);
    let credits = crate::credits::apply_background(&mut cmd, &d.home);
    #[cfg(windows)]
    quiet(&mut cmd, NEW_GROUP);
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
    }
    let mut child: Child =
        cmd.spawn().map_err(|e| Fail::hint(format!("could not start claude: {e}"), "claude --version"))?;
    let worktree = if folder.ancestors().any(|p| p.join(".git").exists()) {
        ", edits go to a git worktree under .claude/worktrees"
    } else {
        ""
    };
    let head = format!(
        "started Claude \"{name}\" in the background ({}){}{}, no window{worktree}",
        folder.display(),
        crate::credits::note_background(credits),
        if prompt.is_empty() { "" } else { ", prompt sent" }
    );
    Ok(Out::Wait(Pending::new(TIMEOUT, BG_POLL, move |_, _, last| {
        if !last && child.try_wait().ok().flatten().is_none() {
            return Ok(None);
        }
        let text = String::from_utf8_lossy(&fs::read(&log).unwrap_or_default()).to_string();
        let Some(m) = BACKGROUNDED.captures(&text) else {
            let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
            let tail: String = flat.chars().rev().take(ERR_TAIL).collect::<Vec<_>>().into_iter().rev().collect();
            let said = if tail.is_empty() { String::new() } else { format!(": {tail}") };
            return Err(Fail::hint(format!("claude --bg did not start{said}"), NEEDS));
        };
        let sid = &m[1];
        Ok(Some(format!("{head}: claude attach {sid} | claude logs {sid} | claude stop {sid}")))
    })))
}

/// The start file `wisply claude-start` reads in the new tab: what to run.
#[cfg(windows)]
fn start_file(home: &Path, args: &[String], account: &str, moved: bool) -> Result<PathBuf, Fail> {
    let out_dir = home.join("out");
    let _ = fs::create_dir_all(&out_dir);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_nanos());
    let start = out_dir.join(format!("claude-start-{}-{nanos}.json", std::process::id()));
    let exe = claude_exe().display().to_string();
    let spec = serde_json::json!({"exe": exe, "args": args, "credits": true, "account": account, "moved": moved});
    fs::write(&start, spec.to_string()).map_err(|e| Fail::new(format!("could not write {}: {e}", start.display())))?;
    Ok(start)
}

/// Waits until the tab shows Claude ready (or asking to trust the folder).
#[cfg(windows)]
fn ready(head: String, name: String) -> Out {
    use super::desk::{find_tab, tab_text};
    Out::Wait(Pending::new(TIMEOUT, Duration::from_secs(1), move |_, _, last| {
        let text = find_tab(&name).map(tab_text).unwrap_or_default();
        if TRUST.is_match(&text) {
            return Err(Fail::new(format!(
                "{head}, but Claude asks whether to trust this folder: the user answers in the terminal, then it starts"
            )));
        }
        if KEY_ASK.is_match(&text) {
            return Err(Fail::new(format!(
                "{head}, but Claude asks whether to use the API key (wisply credits): the user answers Yes in the terminal once, then it starts"
            )));
        }
        if READY.is_match(&text) {
            return Ok(Some(head.clone()));
        }
        if last {
            return Err(Fail::new(format!("{head}, but it did not get ready within {} s", TIMEOUT.as_secs())));
        }
        Ok(None)
    }))
}

/// What a terminal window of the user runs.
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) struct Tab<'a> {
    pub dir: &'a Path,
    pub name: &'a str,
    pub args: &'a [String],
    /// The id of the account. Nothing where the command has its own.
    pub account: &'a str,
    /// The talk began with another account.
    pub moved: bool,
}

/// A tab of Windows Terminal that runs the start file, or a window of its own where that is not installed.
#[cfg(windows)]
pub(super) fn window(home: &Path, tab: &Tab) -> Result<(), Fail> {
    use std::os::windows::process::CommandExt;
    const OWN_WINDOW: u32 = 0x0000_0010;
    let Tab { dir, name, args, account, moved } = *tab;
    if !dir.is_dir() {
        return Err(Fail::new(format!("no folder {}", dir.display())));
    }
    let title = session_name(Some(name).filter(|n| !n.is_empty()), dir);
    let start = start_file(home, args, account, moved)?;
    let me = env::current_exe().map_err(|e| Fail::new(e.to_string()))?;
    let run = [me.as_os_str(), "claude-start".as_ref(), start.as_os_str()];
    let tab = which("wt").map(|wt| {
        let mut cmd = Command::new(wt);
        cmd.args(["-w", "0", "new-tab", "--title", &title, "--suppressApplicationTitle", "-d"]).arg(dir).args(run);
        cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        cmd
    });
    let mut cmd = tab.unwrap_or_else(|| {
        let mut cmd = Command::new(run[0]);
        cmd.args(&run[1..]).current_dir(dir).creation_flags(OWN_WINDOW);
        cmd
    });
    clean(&mut cmd).spawn().map(drop).map_err(|e| {
        let _ = fs::remove_file(&start);
        Fail::new(format!("could not open a terminal: {e}"))
    })
}

#[cfg(windows)]
fn terminal(d: &Daemon, c: &Call, mut s: Start) -> Result<Out, Fail> {
    let wt =
        which("wt").ok_or_else(|| Fail::hint("needs Windows Terminal", "winget install Microsoft.WindowsTerminal"))?;
    if super::desk::find_tab(&s.name).is_some() {
        s.name = format!("{} {}", s.name, now() as u64 % 1000);
    }
    let mut claude_args = passed(c, &s, Vec::new());
    if !s.prompt.is_empty() {
        claude_args.push(s.prompt.clone());
    }
    let start = start_file(&d.home, &claude_args, "", false)?;
    let me = env::current_exe().map_err(|e| Fail::new(e.to_string()))?;
    let args = [
        "-w".into(),
        "0".into(),
        "new-tab".into(),
        "--title".into(),
        s.name.clone(),
        "--suppressApplicationTitle".into(),
        "-d".into(),
        s.folder.display().to_string(),
        me.display().to_string(),
        "claude-start".into(),
        start.display().to_string(),
    ];
    let mut cmd = Command::new(wt);
    clean(&mut cmd).args(&args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Err(e) = cmd.spawn() {
        let _ = fs::remove_file(&start);
        return Err(Fail::hint(format!("could not start Windows Terminal: {e}"), "wt --version"));
    }
    let remote = if s.remote { ", remote control on (claude.ai/code or the Claude app)" } else { "" };
    let sent = if s.prompt.is_empty() {
        String::new()
    } else {
        format!(", prompt passed ({} chars)", s.prompt.chars().count())
    };
    let head = format!(
        "started Claude \"{}\" in a new Windows Terminal tab ({}){remote}{}{sent}",
        s.name,
        s.folder.display(),
        crate::credits::note(crate::credits::route(&d.home))
    );
    Ok(ready(head, s.name))
}

#[cfg(not(windows))]
fn terminal(_: &Daemon, _: &Call, _: Start) -> Result<Out, Fail> {
    Err(super::route::later("claude in a terminal window on this system (use --bg)"))
}

fn launch(d: &Daemon, c: &Call, s: Start) -> Result<Out, Fail> {
    if c.on("bg") {
        return background(d, c, &s);
    }
    terminal(d, c, s)
}

fn user_home() -> Option<PathBuf> {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let yes = c.on("yes");
    let first = c.pos.first().map(|p| p.to_lowercase());
    if !yes && first.as_deref() == Some("list") && c.pos.len() == 1 {
        let rows: Value = serde_json::from_str(claude_out(&["agents", "--json", "--all"])?.trim())
            .map_err(|_| Fail::hint("claude agents gave no list", NEEDS))?;
        return Ok(Out::Text(list_text(rows.as_array().map_or(&[][..], Vec::as_slice), c.on("all"), now())));
    }
    if !yes && first.as_deref() == Some("logs") {
        let [_, sid] = c.pos.as_slice() else {
            return Err(Fail::hint("which session?", "wisply claude list shows the ids, then wisply claude logs <id>"));
        };
        return Ok(Out::Text(log_tail(&claude_out(&["logs", sid])?, sid)));
    }
    let prompt = c.pos.join(" ").trim().to_string();
    if !prompt.is_empty() && !yes {
        return Err(Fail::hint(
            "a Claude session with a prompt starts working on its own: only when the user asked for it",
            "wisply claude \"the task\" --yes",
        ));
    }
    let folder = c
        .val("dir")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| (!ctx.cwd.is_empty()).then(|| PathBuf::from(&ctx.cwd)))
        .or_else(user_home)
        .unwrap_or_default();
    if !folder.is_dir() {
        return Err(Fail::new(format!("no folder {}", folder.display())));
    }
    let name = session_name(c.val("name").filter(|v| !v.is_empty()), &folder);
    let remote = !c.on("no-remote");
    launch(d, c, Start { folder, name, prompt, remote })
}

/// The name of this PC's Remote Control session: `--name`, else `rc_name`, else "Claude <computer name>".
pub fn rc_name(given: &str, computer: Option<&str>) -> String {
    let base = match (given.trim(), computer.map(str::trim).filter(|c| !c.is_empty())) {
        ("", Some(pc)) => format!("Claude {pc}"),
        ("", None) => "Claude".to_string(),
        (name, _) => name.to_string(),
    };
    session_name(Some(&base), Path::new(""))
}

/// States of a background session that is over: it no longer holds its name.
const ENDED: [&str; 9] = ["stopped", "failed", "crashed", "killed", "exited", "done", "ended", "completed", "error"];

/// Is a background session with this name still running?
pub fn running(rows: &[Value], name: &str) -> bool {
    rows.iter().any(|r| {
        let state = r["state"].as_str().unwrap_or("").to_ascii_lowercase();
        r["kind"] == "background" && !ENDED.contains(&state.as_str()) && r["name"].as_str() == Some(name)
    })
}

fn open_already(name: &str) -> Option<&'static str> {
    #[cfg(windows)]
    {
        if super::desk::find_tab(name).is_some() {
            return Some("in a Windows Terminal tab");
        }
    }
    let rows: Value = serde_json::from_str(claude_out(&["agents", "--json", "--all"]).ok()?.trim()).ok()?;
    running(rows.as_array()?, name).then_some("in the background")
}

/// `wisply rc`: opens this PC's Remote Control session in the home folder (or `--dir`), once. When it is open already
/// it says so instead of starting a second one.
pub fn rc(d: &Daemon, c: &Call) -> Result<Out, Fail> {
    if c.on("here") || c.val("here").is_some() {
        return Ok(Out::Text("Claude Code's own command does that: type /remote-control in this chat".into()));
    }
    if !c.pos.is_empty() {
        return Err(Fail::hint(
            "wisply rc only opens the Remote Control session, it takes no task",
            "wisply claude \"the task\" --yes",
        ));
    }
    let folder = c.val("dir").filter(|v| !v.is_empty()).map(PathBuf::from).or_else(user_home).unwrap_or_default();
    if !folder.is_dir() {
        return Err(Fail::new(format!("no folder {}", folder.display())));
    }
    let cfg = super::config::load(&d.home);
    let given =
        c.val("name").filter(|v| !v.is_empty()).map_or_else(|| super::config::text(&cfg, "rc_name"), String::from);
    let computer = env::var(if cfg!(windows) { "COMPUTERNAME" } else { "HOSTNAME" }).ok();
    let name = rc_name(&given, computer.as_deref());
    if let Some(place) = open_already(&name) {
        return Ok(Out::Text(format!(
            "Remote Control \"{name}\" is open already ({place}): claude.ai/code or the Claude app shows it"
        )));
    }
    launch(d, c, Start { folder, name, prompt: String::new(), remote: true })
}

#[cfg(windows)]
const RUN_VALUE: &str = "Wisply Remote Control";

/// The sign-in line: the hidden `wisply-task` runs `wisply rc` for this home.
#[cfg(any(windows, test))]
pub fn run_line(task: &Path, home: &Path) -> String {
    format!("\"{}\" \"{}\" \"rc\"", task.display(), home.display())
}

/// `rc_start`: `wisply rc` at every sign-in (a Run entry that starts the hidden `wisply-task`), or no more.
#[cfg(windows)]
pub fn autostart(home: &Path, on: bool) -> String {
    let line = if on {
        let task = match env::current_exe() {
            Ok(exe) => exe.with_file_name("wisply-task.exe"),
            Err(e) => return format!("cannot find wisply itself ({e}), sign-in entry unchanged"),
        };
        if !task.is_file() {
            return format!("{} is missing, so nothing opens at sign-in (wisply setup installs it)", task.display());
        }
        Some(run_line(&task, home))
    } else {
        None
    };
    match crate::setup::run_entry(RUN_VALUE, line.as_deref()) {
        Ok(()) if on => "Remote Control opens at every sign-in now (`wisply rc` in Windows Terminal)".into(),
        Ok(()) => "Remote Control no longer opens at sign-in".into(),
        Err(e) => format!("could not change the sign-in entry: {e}"),
    }
}

#[cfg(not(windows))]
pub fn autostart(_: &Path, on: bool) -> String {
    if on {
        "rc_start works on Windows for now: add `wisply rc --bg` to the login items of this system".into()
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn background_sessions_are_listed_newest_first() {
        let at = 1.9e9;
        let ms = |s: f64| s * 1000.0;
        let rows = vec![
            json!({"id": "aaa111", "kind": "background", "state": "running", "name": "old", "cwd": "E:/a", "startedAt": ms(at - 3600.0)}),
            json!({"id": "bbb222", "kind": "background", "state": "idle", "waitingFor": "input", "name": "new", "cwd": "E:/b", "startedAt": ms(at - 60.0)}),
            json!({"id": "ccc333", "kind": "background", "state": "stopped", "name": "done", "cwd": "E:/c", "startedAt": ms(at - 60.0)}),
            json!({"id": "ddd444", "kind": "interactive", "state": "running", "startedAt": ms(at)}),
        ];
        let text = list_text(&rows, false, at);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("bbb222 idle (input) \"new\" E:/b, started "), "{text}");
        assert!(lines[1].starts_with("aaa111 running \"old\" E:/a, started "), "{text}");
        assert_eq!(lines[2], "(1 stopped or older than 7 days: wisply claude list --all)");
        assert_eq!(list_text(&rows, true, at).lines().count(), 3);
        assert_eq!(list_text(&[], false, at), "no background Claude sessions running");
    }

    #[test]
    fn logs_drop_colors_and_rules_and_names_are_safe() {
        let raw = "\x1b[1mHello\x1b[0m\n────────────\n\n  done  \n\x1b]0;title\x07xyz\nx";
        assert_eq!(log_tail(raw, "abc"), "Hello\n  done\nxyz");
        assert_eq!(log_tail("\n──\n", "abc"), "no output yet from abc");
        assert_eq!(session_name(Some("My <Task>: v2!"), Path::new("E:/x")), "My Task v2");
        assert_eq!(session_name(None, Path::new("E:/Wisply-v3")), "Claude Wisply-v3");
        assert_eq!(session_name(Some("<>"), Path::new("E:/x")), "Claude");
    }

    fn call(flags: &[(&str, &str)]) -> Call {
        let flag = |v: &str| if v.is_empty() { wisply_core::Flag::On } else { wisply_core::Flag::Val(v.into()) };
        let flags = flags.iter().map(|(k, v)| ((*k).to_string(), flag(v))).collect();
        Call { name: "claude".into(), pos: Vec::new(), flags }
    }

    #[test]
    fn model_effort_and_remote_control_reach_claude() {
        let start =
            |remote| Start { folder: PathBuf::from("E:/x"), name: "Shamiro PC".into(), prompt: String::new(), remote };
        let c = call(&[("model", "opus"), ("effort", "high")]);
        assert_eq!(
            passed(&c, &start(true), vec!["--bg".into()]),
            ["--bg", "--model", "opus", "--effort", "high", "--remote-control", "Shamiro PC"]
        );
        assert!(passed(&call(&[]), &start(false), Vec::new()).is_empty());
    }

    #[test]
    fn the_rc_session_has_one_stable_name_and_is_found_when_running() {
        assert_eq!(rc_name("Shamiro PC", Some("DESKTOP-1")), "Shamiro PC");
        assert_eq!(rc_name("  ", Some("DESKTOP-1")), "Claude DESKTOP-1");
        assert_eq!(rc_name("", None), "Claude");
        assert_eq!(rc_name("<PC>: 1", Some(" ")), "PC 1");
        let rows = [
            json!({"kind": "background", "state": "stopped", "name": "Shamiro PC"}),
            json!({"kind": "background", "state": "Failed", "name": "Shamiro PC"}),
            json!({"kind": "background", "state": "running", "name": "Other"}),
            json!({"kind": "background", "state": "idle", "name": "Third"}),
        ];
        assert!(!running(&rows, "Shamiro PC") && running(&rows, "Other") && running(&rows, "Third"));
        assert_eq!(
            run_line(Path::new(r"C:\U\.wisply\bin\wisply-task.exe"), Path::new(r"C:\U\.wisply")),
            r#""C:\U\.wisply\bin\wisply-task.exe" "C:\U\.wisply" "rc""#
        );
    }
}
