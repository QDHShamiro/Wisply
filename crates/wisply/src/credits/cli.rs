//! The `wisply credits` command line: key, switches, limits and the status text.

use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use wisply_proto::home;

use super::kinds::{self, KINDS, Kind};
use super::{Account, Route, Settings, claude_home, codex, iso, now_secs, read_key, route_for, tail, used};

const USAGE: &str = "wisply credits [status | on [provider] | off [provider] | key [provider] [--clipboard] | key [provider] rm | budget [provider] <usd> | spent [provider] <usd> | price <provider> <in> <out> | plan <usd>]  (provider: claude, openai, gemini, groq, openrouter)";
const STDIN_MAX: u64 = 4096;
const CLIPBOARD_TRIES: u32 = 120;
const CLIPBOARD_PAUSE: Duration = Duration::from_millis(1500);
#[cfg(windows)]
const NO_WINDOW: u32 = 0x0800_0000;
const WEEKS_PER_MONTH: f64 = 4.345;

#[cfg(windows)]
fn clipboard_command() -> (&'static str, &'static [&'static str]) {
    ("powershell", &["-NoProfile", "-Command", "Get-Clipboard -Raw"])
}

#[cfg(target_os = "macos")]
fn clipboard_command() -> (&'static str, &'static [&'static str]) {
    ("pbpaste", &[])
}

#[cfg(not(any(windows, target_os = "macos")))]
fn clipboard_command() -> (&'static str, &'static [&'static str]) {
    ("xclip", &["-selection", "clipboard", "-o"])
}

/// The daemon has no window of its own: without this one would flash up.
fn hidden(exe: &str) -> Command {
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(exe);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut cmd, NO_WINDOW);
    cmd
}

fn clipboard() -> Result<String, String> {
    let (exe, args) = clipboard_command();
    let out = hidden(exe)
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|_| format!("could not read the clipboard ({exe} is missing)"))?;
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Reads the clipboard until it holds a key of this provider, so the command can be started first and the key copied
/// afterwards. Gives back what the clipboard held last when no key shows up, for the usual error text.
pub(super) fn wait_for_key(
    kind: &Kind,
    mut read: impl FnMut() -> Result<String, String>,
    tries: u32,
    pause: Duration,
) -> Result<String, String> {
    let mut last = String::new();
    for round in 0..tries {
        last = read()?;
        if kind.valid(&last).is_ok() {
            return Ok(last);
        }
        if round == 0 {
            eprintln!("waiting for the {} key: copy it in the provider's console now (up to 3 minutes)", kind.label);
        }
        thread::sleep(pause);
    }
    Ok(last)
}

fn clear_clipboard() {
    if cfg!(windows) {
        let _ = hidden("powershell")
            .args(["-NoProfile", "-Command", "Set-Clipboard -Value ' '"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

fn piped() -> Option<String> {
    if io::stdin().is_terminal() {
        return None;
    }
    let mut buf = String::new();
    io::stdin().lock().take(STDIN_MAX).read_to_string(&mut buf).ok()?;
    Some(buf.trim().to_string())
}

fn store_key(home: &Path, kind: &Kind, key: &str) -> Result<(), String> {
    let _ = fs::create_dir_all(home);
    let path = home.join(kind.key_file());
    #[cfg(unix)]
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .mode(0o600)
            .open(&path)
            .map_err(|e| format!("could not save the key: {e}"))?;
        f.write_all(key.as_bytes()).map_err(|e| format!("could not save the key: {e}"))
    }
    #[cfg(not(unix))]
    {
        fs::write(&path, key).map_err(|e| format!("could not save the key: {e}"))
    }
}

/// For the button in the window: the key the user has just copied. It goes from the clipboard into its file and
/// nowhere else.
pub(super) fn key_from_clipboard(home: &Path) -> Result<(), String> {
    let (kind, key) = (kinds::claude(), clipboard()?);
    kind.valid(&key).map_err(|e| format!("No key in the clipboard: {e}. Copy it in the Claude Console first."))?;
    store_key(home, kind, &key)?;
    clear_clipboard();
    Ok(())
}

/// The provider a command names (`openai`, `codex`, ...), or Claude when it names none, and the words after it.
fn pick(rest: &[String]) -> (&'static Kind, &[String]) {
    match rest.first().and_then(|w| kinds::find(w)) {
        Some(kind) => (kind, &rest[1..]),
        None => (kinds::claude(), rest),
    }
}

fn set_key(home: &Path, rest: &[String]) -> Result<String, String> {
    let (kind, rest) = pick(rest);
    if rest.first().is_some_and(|a| a == "rm") {
        let mut s = Settings::load(home);
        let had = home.join(kind.key_file()).is_file();
        let _ = fs::remove_file(home.join(kind.key_file()));
        if kind.id == "openai" {
            codex::logout(home);
        }
        s.edit(kind).on = false;
        s.save(home)?;
        return Ok(if had {
            format!("{} key removed, its credit is off", kind.label)
        } else {
            format!("no {} key was stored, its credit is off", kind.label)
        });
    }
    let by_clipboard = rest.iter().any(|a| a == "--clipboard");
    let raw = if by_clipboard {
        wait_for_key(kind, clipboard, CLIPBOARD_TRIES, CLIPBOARD_PAUSE)?
    } else {
        piped().ok_or_else(|| {
            format!(
                "the key is read from the clipboard or from stdin, never from the command line -> try: wisply credits key {} --clipboard (copy the key first)",
                kind.id
            )
        })?
    };
    kind.valid(&raw).map_err(|e| {
        format!(
            "{e} -> try: copy the whole key from the provider's console, then wisply credits key {} --clipboard",
            kind.id
        )
    })?;
    store_key(home, kind, &raw)?;
    if by_clipboard {
        clear_clipboard();
    }
    let mut text = format!("{} key stored (ends in {})", kind.label, tail(&raw));
    if kind.id == "openai" {
        match codex::login(home, &raw) {
            Ok(()) => text.push_str(", Codex will use it from its own home (your ChatGPT login stays)"),
            Err(e) => text.push_str(&format!(", but Codex does not have it yet: {e}")),
        }
    }
    text.push_str(&format!("; next: wisply credits budget {} <usd>, then wisply credits on {}", kind.id, kind.id));
    Ok(text)
}

fn number(word: Option<&String>, what: &str, example: &str) -> Result<f64, String> {
    word.and_then(|w| w.trim_start_matches('$').replace(',', ".").parse::<f64>().ok())
        .filter(|n| n.is_finite() && *n >= 0.0)
        .ok_or_else(|| format!("{what} needs a number of dollars -> try: wisply credits {example}"))
}

pub(super) fn plan_line(s: &Settings) -> String {
    let budget = s.account(kinds::claude()).budget;
    if budget <= 0.0 {
        return format!("one weekly plan limit is worth about ${:.0} of API use", s.week);
    }
    format!(
        "${budget:.0} is about {:.1} % of one weekly plan limit and {:.1} % of a month (one week = ${:.0} of API value)",
        budget / s.week * 100.0,
        budget / (s.week * WEEKS_PER_MONTH) * 100.0,
        s.week
    )
}

fn provider_line(kind: &Kind, s: &Settings, home: &Path, claude: &Path, at: i64) -> String {
    let a = s.account(kind);
    let key = read_key(home, kind);
    let mode = match (a.on, &key) {
        (false, _) => "off".to_string(),
        (true, None) => "on, but no key is stored: it runs on your plan".into(),
        (true, Some(_)) => match route_for(kind, home, claude) {
            Route::Spent => "on, but the credit is used up or has no limit: it runs on your plan".into(),
            _ => format!("on: {} use the credit first", kind.runs),
        },
    };
    let cap = a.budget;
    let spent = used(kind, &a, home, claude, at);
    let money = if cap > 0.0 {
        format!(
            "{}: about ${spent:.2} of ${cap:.2} used (estimate), ${:.2} left",
            &iso(at)[..7],
            (cap - spent).max(0.0)
        )
    } else {
        format!("no monthly limit set (wisply credits budget {} <usd>)", kind.id)
    };
    let key = key.as_deref().map_or("no key".to_string(), |k| format!("key ends in {}", tail(k)));
    format!("{}: {mode}; {key}; {money}", kind.label)
}

fn status(home: &Path) -> String {
    let s = Settings::load(home);
    let at = now_secs();
    let claude = claude_home();
    let mut lines: Vec<String> = KINDS.iter().map(|k| provider_line(k, &s, home, &claude, at)).collect();
    lines.push(plan_line(&s));
    lines.push(match crate::statusline::limits::week(home, at) {
        Some(w) => format!(
            "plan: {:.0} % of the weekly Claude limit used{}",
            w.percent,
            if w.resets > 0 { format!(", resets {} UTC", iso(w.resets).replace('T', " ")) } else { String::new() }
        ),
        None => "plan: not known yet, Claude Code tells it with the status line (wisply statusline on)".into(),
    });
    lines.push("the spend is an estimate: Claude from the transcripts of key sessions, Codex from its own home, the AI jobs from their answers. A session that is already running keeps its key until it ends. Set the console's figure with: wisply credits spent [provider] <usd>".into());
    lines.join("\n")
}

fn report(result: Result<String, String>) -> ExitCode {
    match result {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("err: {e}");
            ExitCode::from(1)
        }
    }
}

pub(super) fn switch(home: &Path, rest: &[String], on: bool) -> Result<String, String> {
    let named =
        rest.first().map(|w| kinds::find(w).ok_or(format!("unknown provider '{w}' -> try: {USAGE}"))).transpose()?;
    let mut s = Settings::load(home);
    let mut lines = Vec::new();
    for kind in KINDS.iter().filter(|k| named.is_none_or(|n| n.id == k.id)) {
        if !on {
            s.edit(kind).on = false;
            lines.push(format!("{} credit off: it runs on your plan", kind.label));
            continue;
        }
        let a = s.account(kind);
        let why = if read_key(home, kind).is_none() {
            Some(format!("no {} key is stored -> try: wisply credits key {} --clipboard", kind.label, kind.id))
        } else if a.budget <= 0.0 {
            Some(format!("{} has no monthly limit -> try: wisply credits budget {} 20", kind.label, kind.id))
        } else {
            None
        };
        match (why, named.is_some()) {
            (Some(why), true) => return Err(why),
            (Some(_), false) => {}
            (None, _) => {
                s.edit(kind).on = true;
                lines.push(format!("{} credit on: {} use it first, then your plan", kind.label, kind.runs));
            }
        }
    }
    if lines.is_empty() {
        return Err("no API key is stored -> try: wisply credits key --clipboard".into());
    }
    s.save(home)?;
    if on && named.is_none_or(|n| n.id == "claude") {
        lines.push(plan_line(&s));
    }
    Ok(lines.join("\n"))
}

fn change(
    home: &Path,
    kind: &Kind,
    f: impl FnOnce(&mut Account),
    done: impl FnOnce(&Account) -> String,
) -> Result<String, String> {
    let mut s = Settings::load(home);
    f(s.edit(kind));
    s.save(home)?;
    Ok(done(&s.account(kind)))
}

pub(super) fn budget(home: &Path, rest: &[String]) -> Result<String, String> {
    let (kind, rest) = pick(rest);
    let example = format!("budget {} 200", kind.id);
    let n = number(rest.first(), "budget", &example)?;
    if n <= 0.0 {
        return Err(format!("budget must be more than 0 -> try: wisply credits {example}"));
    }
    change(home, kind, |a| a.budget = n, |a| format!("{} budget ${:.2} a month", kind.label, a.budget))
}

fn plan_value(home: &Path, rest: &[String]) -> Result<String, String> {
    let n = number(rest.first(), "plan", "plan 1300")?;
    if n <= 0.0 {
        return Err("plan must be more than 0 -> try: wisply credits plan 1300".into());
    }
    let mut s = Settings::load(home);
    s.week = n;
    s.save(home).map(|()| plan_line(&s))
}

pub(super) fn spent(home: &Path, rest: &[String]) -> Result<String, String> {
    let (kind, rest) = pick(rest);
    let n = number(rest.first(), "spent", &format!("spent {} 12.50", kind.id))?;
    let set = |a: &mut Account| {
        a.base = n;
        a.base_at = iso(now_secs());
    };
    let said = |a: &Account| {
        format!("counted ${:.2} as used so far this month; what Wisply counts from now on is added", a.base)
    };
    change(home, kind, set, said)
}

fn price(home: &Path, rest: &[String]) -> Result<String, String> {
    let Some(kind) = rest.first().and_then(|w| kinds::find(w)) else {
        return Err("price needs a provider -> try: wisply credits price openai 2 10".into());
    };
    let example = format!("price {} 2 10", kind.id);
    let price_in = number(rest.get(1), "price", &example)?;
    let price_out = number(rest.get(2), "price", &example)?;
    let set = |a: &mut Account| {
        a.price_in = price_in;
        a.price_out = price_out;
    };
    let said =
        |a: &Account| format!("{} price ${:.2} per million tokens in, ${:.2} out", kind.label, a.price_in, a.price_out);
    change(home, kind, set, said)
}

pub fn run(args: &[String]) -> ExitCode {
    let home = home();
    let word = args.first().map(String::as_str).unwrap_or("");
    let rest = &args[args.len().min(1)..];
    report(match word {
        "" | "status" => Ok(status(&home)),
        "on" => switch(&home, rest, true),
        "off" => switch(&home, rest, false),
        "key" => set_key(&home, rest),
        "budget" => budget(&home, rest),
        "plan" => plan_value(&home, rest),
        "spent" => spent(&home, rest),
        "price" => price(&home, rest),
        other => Err(format!("unknown credits command '{other}' -> try: {USAGE}")),
    })
}
