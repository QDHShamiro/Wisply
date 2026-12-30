pub(crate) mod ai;
pub(crate) mod install;
mod look;
pub(in crate::daemon) mod score;
pub(super) mod ytdlp;

use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::brain;
use super::ctx::now;
use super::media::tools;
use super::memory::chat::api_key;
use super::memory::{OWN_HINT, Search, search_mode};
use install::{Check, TOOLS};

pub type Ask = fn(&Path, &[&str]) -> Result<(i32, String), String>;

const VERSION_WAIT: Duration = Duration::from_secs(10);
const BIG_LOG: u64 = 50_000_000;
const BIG_OUT: u64 = 500_000_000;
const LOG_TAIL: u64 = 262_144;
const STARTED: &str = "wisply daemon started";
const PANIC: &str = " panic in ";
const FAIL_PCT: f64 = 10.0;
const MIN_FAILS: usize = 10;
const SHOWN_CHARS: usize = 100;
const ERROR_CHARS: usize = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Ok,
    Warn,
    Fail,
}

struct Row {
    level: Level,
    name: &'static str,
    text: String,
    fix: String,
}

fn row(level: Level, name: &'static str, text: impl Into<String>, fix: impl Into<String>) -> Row {
    Row { level, name, text: text.into(), fix: fix.into() }
}

fn first_line(exe: &Path, arg: &str) -> Option<String> {
    let ran = tools::run(exe, &[arg.to_string()], VERSION_WAIT).ok()?;
    let text = if ran.out.trim().is_empty() { ran.err } else { ran.out };
    text.lines().next().map(|l| l.trim().chars().take(60).collect())
}

/// `gh auth status` asks GitHub: a slow PC or no internet is not a missing login. `None` = no answer in time.
fn gh_row(ran: Option<(bool, String)>) -> Row {
    match ran {
        Some((true, _)) => row(Level::Ok, "gh", "logged in (GitHub issues, PRs, releases as short lists)", ""),
        Some((false, said)) if said.contains("not logged in") || said.contains("is invalid") => {
            row(Level::Warn, "gh", "not logged in, GitHub falls back to the API (60 calls/h)", "gh auth login")
        }
        _ => {
            row(Level::Ok, "gh", "installed, but its login could not be checked just now (slow PC or no internet)", "")
        }
    }
}

fn version_flag(tool: &str) -> &'static str {
    if tool == "ffmpeg" { "-version" } else { "--version" }
}

/// `status` names what to run only when no browser would start by itself.
fn browser_row(line: &str) -> Row {
    match line.split_once(" -> ") {
        Some((text, fix)) if line.starts_with("none") => {
            let window = fix == "wisply setup" && !text.contains("no screen");
            let then = if window { ", then open your browser" } else { "" };
            row(Level::Warn, "browser", text.to_string(), format!("{fix}{then}"))
        }
        Some((text, _)) => row(Level::Ok, "browser", text.to_string(), ""),
        None => row(Level::Ok, "browser", line.to_string(), ""),
    }
}

/// A connected Firefox: whether its add-on stays or is gone at the next start.
fn addon_row(line: &str) -> Option<Row> {
    let name = line.strip_prefix("browser ")?.split_whitespace().next()?;
    crate::browsers::is_gecko(name)
        .then(|| row(Level::Ok, "addon", format!("{name}: {}", crate::setup::firefox::kind(name)), ""))
}

fn daemon_rows(home: &Path, ask: Ask) -> Vec<Row> {
    match ask(home, &["status"]) {
        Ok((0, out)) => {
            let t0 = Instant::now();
            let ms = ask(home, &["version"]).map_or(0, |_| t0.elapsed().as_millis());
            let head = out.lines().next().unwrap_or("");
            let pid = head.split("daemon pid ").nth(1).and_then(|r| r.split(' ').next()).unwrap_or("?");
            let mut rows = vec![row(Level::Ok, "daemon", format!("pid {pid}, answers in {ms} ms"), "")];
            let browser = out.lines().find(|l| l.starts_with("browser ")).unwrap_or("browser unknown");
            rows.push(browser_row(browser.trim_start_matches("browser ")));
            rows.extend(out.lines().find_map(addon_row));
            rows
        }
        Ok((_, out)) => vec![row(Level::Fail, "daemon", out, format!("see {}", home.join("daemon.log").display()))],
        Err(why) => vec![row(Level::Fail, "daemon", why, "wisply stop, then run any command to start it again")],
    }
}

fn tool_rows(home: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    for tool in &TOOLS {
        let found = match tool.name {
            "ffmpeg" => tools::ffmpeg(home),
            _ => tools::ytdlp(home).ok(),
        };
        let own = found.as_ref().is_some_and(|p| p.starts_with(home.join("bin")));
        let what = if tool.name == "ffmpeg" { "screen video, sound" } else { "video and sound from links" };
        let broken = if tool.name == "ffmpeg" { None } else { tools::broken_ytdlp() };
        if found.is_none()
            && let Some(bad) = broken
        {
            rows.push(row(
                Level::Warn,
                tool.name,
                format!("{} does not start (its Python is probably gone), {what} fail", bad.display()),
                "wisply doctor --fix (gets Wisply its own copy)",
            ));
            continue;
        }
        match (found, own) {
            (None, _) => rows.push(row(
                Level::Warn,
                tool.name,
                format!("not installed ({what} fall back to slower ways)"),
                "wisply doctor --fix",
            )),
            (Some(_), true) => match install::verify(home, tool) {
                Check::Verified(v) => {
                    rows.push(row(Level::Ok, tool.name, format!("{v} in ~/.wisply/bin, SHA-256 ok"), ""))
                }
                Check::Changed(why) => {
                    rows.push(row(Level::Fail, tool.name, why, "wisply doctor --fix (downloads it again)"))
                }
                Check::Missing => rows.push(row(
                    Level::Warn,
                    tool.name,
                    "in ~/.wisply/bin but not installed by doctor (unknown version)",
                    "wisply doctor --fix",
                )),
            },
            (Some(path), false) => match first_line(&path, version_flag(tool.name)) {
                Some(version) => rows.push(row(Level::Ok, tool.name, format!("{version} ({})", path.display()), "")),
                None => rows.push(row(
                    Level::Warn,
                    tool.name,
                    format!("does not start ({})", path.display()),
                    "wisply doctor --fix (installs a working copy)",
                )),
            },
        }
    }
    match tools::which("gh") {
        Some(gh) => {
            let ran = tools::run(&gh, &["auth".into(), "status".into()], VERSION_WAIT);
            rows.push(gh_row(ran.ok().map(|r| (r.ok, format!("{}\n{}", r.out, r.err)))));
        }
        None => rows.push(row(Level::Ok, "gh", "not installed, GitHub uses the API (60 calls/h)", "")),
    }
    if tools::which("git").is_none() {
        rows.push(row(Level::Warn, "git", "not installed: code impact and secure --history need it", "install git"));
    }
    rows
}

fn key_rows() -> Vec<Row> {
    let gemini = api_key("GEMINI_API_KEY").is_some();
    let speech = ["GROQ_API_KEY", "OPENAI_API_KEY"].iter().any(|k| api_key(k).is_some());
    let mut have = Vec::new();
    if gemini {
        have.push("Gemini");
    }
    if speech {
        have.push("speech to text");
    }
    if have.is_empty() {
        vec![row(
            Level::Warn,
            "keys",
            "no GEMINI_API_KEY or GROQ_API_KEY: watch uses frames, listen only captions",
            "free keys: aistudio.google.com/apikey, console.groq.com/keys",
        )]
    } else {
        vec![row(Level::Ok, "keys", format!("{} set", have.join(" + ")), "")]
    }
}

fn readable(path: &Path) -> Result<(), String> {
    match fs::read_to_string(path) {
        Ok(text) => serde_json::from_str::<Value>(&text).map(|_| ()).map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

fn size(path: &Path) -> u64 {
    match fs::metadata(path) {
        Ok(m) if m.is_dir() => fs::read_dir(path).into_iter().flatten().flatten().map(|e| size(&e.path())).sum(),
        Ok(m) => m.len(),
        Err(_) => 0,
    }
}

fn mb(n: u64) -> String {
    format!("{:.1} MB", n as f64 / 1e6)
}

fn data_rows(home: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    let settings = ["config.json", "voice/config.json", "call/config.json", "statusline/config.json", "pc/config.json"];
    let data = ["channels.json", "sessions.json", "keys.json", "brain.json", "improve.json"];
    let mut bad: Vec<String> = settings.iter().filter_map(|f| wisply_core::settings(home.join(f)).err()).collect();
    bad.extend(data.iter().filter_map(|f| readable(&home.join(f)).err()));
    let db = home.join("memory").join("memory.db");
    let db_state = if db.is_file() {
        rusqlite::Connection::open_with_flags(&db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .and_then(|c| c.query_row("pragma schema_version", [], |r| r.get::<_, i64>(0)))
            .map(|_| format!("memory.db {}", mb(size(&db) + size(&db.with_extension("db-wal")))))
            .map_err(|e| format!("memory.db: {e}"))
    } else {
        Ok("no memory.db yet".to_string())
    };
    match (bad.is_empty(), db_state) {
        (true, Ok(state)) => rows.push(row(Level::Ok, "data", format!("settings readable, {state}"), "")),
        (_, state) => {
            let mut why = bad;
            if let Err(e) = state {
                why.push(e);
            }
            rows.push(row(
                Level::Fail,
                "data",
                why.join("; "),
                "fix or delete the named file (a copy is in your backup)",
            ));
        }
    }
    let (out, log) = (size(&home.join("out")), size(&home.join("daemon.log")));
    let text = format!("out {}, daemon.log {}", mb(out), mb(log));
    rows.push(if out > BIG_OUT || log > BIG_LOG {
        row(Level::Warn, "disk", text, format!("delete old files in {}", home.join("out").display()))
    } else {
        row(Level::Ok, "disk", text, "")
    });
    let kept = crate::archive::dir(home);
    let db = kept.join(wisply_archive::FILE);
    if let Some(why) = crate::archive::warning(home) {
        rows.push(row(Level::Warn, "archive", why.trim_start_matches("! "), "wisply archive move <folder>"));
    } else if db.is_file() {
        rows.push(row(Level::Ok, "archive", format!("{} in {}", mb(size(&db)), kept.display()), ""));
    }
    rows
}

/// Whether recall finds notes by meaning or only by shared words, and how to get meaning back.
fn recall_row(search: Search) -> Row {
    match search {
        Search::Meaning(how) => row(Level::Ok, "recall", format!("by meaning: {how}"), ""),
        Search::Words(why) => row(
            Level::Warn,
            "recall",
            format!("words only: {why}"),
            format!("{OWN_HINT} (about 140 MB, then recall also finds notes by meaning)"),
        ),
        Search::Paused(game) => row(
            Level::Warn,
            "recall",
            format!("words only while {game} runs: the own model pauses for games"),
            "none needed, it is back after the game (wisply config local_game allow keeps it on)",
        ),
    }
}

fn panics(home: &Path) -> (usize, String) {
    let Ok(mut f) = fs::File::open(home.join("daemon.log")) else { return (0, String::new()) };
    let len = f.metadata().map_or(0, |m| m.len());
    let mut bytes = Vec::new();
    if f.seek(SeekFrom::Start(len.saturating_sub(LOG_TAIL))).and_then(|_| f.read_to_end(&mut bytes)).is_err() {
        return (0, String::new());
    }
    let text = String::from_utf8_lossy(&bytes);
    let text = text.rfind(STARTED).map_or(&text[..], |at| &text[at..]);
    let n = text.matches(PANIC).count();
    let last = text
        .rfind(PANIC)
        .map(|at| text[at + PANIC.len()..].lines().next().unwrap_or("").to_string())
        .and_then(|l| l.split_once(": ").map(|(_, why)| why.to_string()))
        .unwrap_or_default();
    (n, last)
}

fn error_rows(home: &Path) -> Vec<Row> {
    let mut rows = Vec::new();
    let (n, last) = panics(home);
    if n > 0 {
        let last: String = last.chars().take(SHOWN_CHARS).collect();
        rows.push(row(
            Level::Warn,
            "errors",
            format!(
                "{n} error{} inside the daemon since it started, last: {}",
                if n == 1 { "" } else { "s" },
                if last.is_empty() { "?" } else { &last }
            ),
            format!("report it with {}: github.com/QDHShamiro/Wisply/issues", home.join("daemon.log").display()),
        ));
    }
    let s = brain::summary(home, 7, now());
    if s.runs == 0 {
        rows.push(row(Level::Ok, "errors", "no commands in the last 7 days", ""));
        return rows;
    }
    let rate = brain::pct(s.failed, s.runs);
    match s.patterns.first() {
        Some(p) if s.failed >= MIN_FAILS && rate >= FAIL_PCT => {
            let most: String = p.error.chars().take(ERROR_CHARS).collect();
            rows.push(row(
                Level::Warn,
                "errors",
                format!("{rate:.0}% of {} commands failed in 7 days, most often: {most}", s.runs),
                "wisply improve",
            ));
        }
        _ => rows.push(row(Level::Ok, "errors", format!("{} commands in 7 days, {rate:.1}% failed", s.runs), "")),
    }
    rows
}

fn print(rows: &[Row]) -> ExitCode {
    let look = look::Look::now();
    for r in rows {
        println!("{}", look.row(r));
    }
    let count = |level: Level| rows.iter().filter(|r| r.level == level).count();
    let (fails, warns) = (count(Level::Fail), count(Level::Warn));
    let oks = rows.len() - fails - warns;
    let plural = |n: usize, w: &str| if n == 1 { format!("{n} {w}") } else { format!("{n} {w}s") };
    println!("{}, {}, {oks} ok", plural(fails, "problem"), plural(warns, "warning"));
    if fails > 0 { ExitCode::from(1) } else { ExitCode::SUCCESS }
}

fn statusline_rows(home: &Path) -> Vec<Row> {
    use crate::statusline::install::{Health, health};
    let file = crate::setup::claude_env::settings_file();
    let fix = "wisply statusline on";
    vec![match health(home, &file) {
        Health::Fine => row(Level::Ok, "status", "Wisply status line is on in Claude Code", ""),
        Health::Off => row(Level::Ok, "status", "status line is off (wisply statusline on switches it on)", ""),
        Health::Own => row(
            Level::Ok,
            "status",
            "Claude Code uses a status line of your own (wisply statusline on --force replaces it)",
            "",
        ),
        Health::Unset => row(Level::Warn, "status", "status line is enabled but not set in Claude Code settings", fix),
        Health::Missing(exe) => {
            row(Level::Warn, "status", format!("status line points to a missing program: {exe}"), fix)
        }
        Health::Broken(why) => row(Level::Warn, "status", why, "repair the file at that position"),
    }]
}

pub fn run(home: &Path, args: &[String], ask: Ask) -> ExitCode {
    if let Some(first) = args.first().filter(|a| ai::handles(a)) {
        return ai::run(first, &args[1..]);
    }
    if args.first().is_some_and(|a| a == score::WORD) {
        return score::run(home, &args[1..], ask);
    }
    if let Some(bad) = args.iter().find(|a| *a != "--fix") {
        eprintln!("err: doctor takes --fix, ai or score ({bad}) -> try: wisply doctor --fix");
        return ExitCode::from(2);
    }
    println!(
        "wisply doctor {} | {}",
        env!("CARGO_PKG_VERSION"),
        std::env::current_exe().map(|p| p.display().to_string()).unwrap_or_default()
    );
    if !args.is_empty() {
        let system = |p: Option<std::path::PathBuf>| p.filter(|p| !p.starts_with(home.join("bin")));
        for name in ["yt-dlp", "ffmpeg"] {
            let found = if name == "ffmpeg" { tools::ffmpeg(home) } else { tools::ytdlp(home).ok() };
            if let Some(path) = system(found) {
                if first_line(&path, version_flag(name)).is_some() {
                    println!("ok   {name:<7} uses {}, not touched", path.display());
                    continue;
                }
                println!("warn {name:<7} {} does not start, installing a copy of its own", path.display());
            }
            let got = if name == "ffmpeg" { install::ffmpeg(home) } else { ytdlp::fix(home) };
            match got {
                Ok(text) if text.ends_with("is current") => println!("ok   {name:<7} {text}"),
                Ok(text) => println!("fixed {name:<6} {text}"),
                Err(why) => println!("FAIL {name:<7} could not install: {why}"),
            }
        }
    }
    let mut rows = daemon_rows(home, ask);
    rows.extend(tool_rows(home));
    rows.extend(key_rows());
    rows.extend(data_rows(home));
    rows.push(recall_row(search_mode(home)));
    rows.extend(error_rows(home));
    rows.extend(statusline_rows(home));
    rows.push(match score::line(home) {
        Some(line) => row(Level::Ok, "setup", line, ""),
        None => {
            row(Level::Warn, "setup", "not checked as a whole yet", "wisply doctor score (0 to 100 points, only looks)")
        }
    });
    print(&rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_browser_that_starts_by_itself_is_no_warning() {
        let own = browser_row("none open (Wisply's own starts by itself when it is needed)");
        assert_eq!((own.level, own.fix.as_str()), (Level::Ok, ""));
        let closed = browser_row("none connected (extension not loaded or browser closed) -> wisply setup");
        assert_eq!((closed.level, closed.fix.as_str()), (Level::Warn, "wisply setup, then open your browser"));
        assert_eq!(closed.text, "none connected (extension not loaded or browser closed)");
        let asleep = browser_row("none connected (brave is open, the next web command wakes its extension)");
        assert_eq!((asleep.level, asleep.fix.as_str()), (Level::Ok, ""));
        let dark = browser_row("none connected (no screen here, so no window can open) -> wisply headless install");
        assert_eq!((dark.level, dark.fix.as_str()), (Level::Warn, "wisply headless install"));
        assert_eq!(browser_row("brave 1.80 | ext 5.8.0 | in use").level, Level::Ok);
    }

    #[test]
    fn a_slow_gh_is_not_a_missing_login() {
        assert_eq!(gh_row(Some((true, String::new()))).level, Level::Ok);
        for said in [
            "You are not logged in to any GitHub hosts. To log in, run: gh auth login",
            "The token in keyring is invalid.",
        ] {
            let out = gh_row(Some((false, said.into())));
            assert_eq!((out.level, out.fix.as_str()), (Level::Warn, "gh auth login"));
        }
        for ran in [None, Some((false, "X Timeout trying to log in to github.com account".to_string()))] {
            let unknown = gh_row(ran);
            assert_eq!((unknown.level, unknown.fix.as_str()), (Level::Ok, ""));
            assert!(unknown.text.contains("could not be checked"));
        }
    }

    #[test]
    fn recall_on_words_only_warns_with_the_command_that_fixes_it() {
        let words =
            recall_row(Search::Words("Wisply's own model is not loaded, 127.0.0.1:9930 is not reachable".into()));
        assert_eq!(words.level, Level::Warn);
        assert!(words.text.starts_with("words only: "));
        assert!(words.fix.starts_with(OWN_HINT));
        let paused = recall_row(Search::Paused("javaw.exe".into()));
        assert_eq!(paused.level, Level::Warn);
        assert!(paused.text.contains("javaw.exe runs"));
        assert!(!paused.fix.contains(OWN_HINT));
        let meaning = recall_row(Search::Meaning("Wisply's own model, started when recall needs it".into()));
        assert_eq!(meaning.level, Level::Ok);
        assert!(meaning.fix.is_empty());
    }
}
