//! `wisply job _run <id>`, the detached runner: waits for an idle PC when the job is heavy, tries a learned
//! tool, then the helper (one stronger retry), compares the repo, runs the pass check, works out what the
//! job saved, learns the job and tells the user.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use serde_json::Value;

use super::answer::{self, Answer};
use super::guard;
use super::helper::{self, Flags, Run};
use super::learn;
use super::store::{self, Job, Try};
use crate::codemode::shell;

const IDLE_NEEDED: u64 = 600;
const BACK_BELOW: u64 = 30;
const WAIT_POLL: u64 = 30;
const WAIT_MAX: u64 = 24 * 3600;
const BEAT_EVERY: u64 = 10;
const GAME_EVERY: u64 = 5;
const BUSY_MAX: u32 = 3;
const CHECK_LIMIT: Duration = Duration::from_secs(15 * 60);
const TAIL_LINES: usize = 6;
const LIST_MAX: usize = 5;

pub(super) type Snap = (String, BTreeMap<String, (u64, u128)>);

pub(super) enum Outcome {
    Final,
    Busy,
}

pub fn run(home: &Path, id: &str) -> ExitCode {
    let Some(mut job) = store::load(home, id) else { return ExitCode::FAILURE };
    if job.is_final() {
        return ExitCode::SUCCESS;
    }
    job.pid = std::process::id();
    job.started = store::now();
    let heavy = job.when == "idle";
    let flags = Flags::default();
    let armed = Arc::new(AtomicBool::new(false));
    watch(home, id, &flags, &armed);
    if heavy {
        lower_priority();
    }
    let mut busy = 0;
    loop {
        if heavy {
            set_state(home, &mut job, "idle-wait");
            match wait_idle(&flags) {
                Ok(waited) => job.waited_s += waited,
                Err((state, why)) => return finish(home, &mut job, state, why),
            }
        }
        set_state(home, &mut job, "running");
        armed.store(heavy, Ordering::Relaxed);
        let outcome = work(home, &mut job, &flags);
        armed.store(false, Ordering::Relaxed);
        if let Outcome::Final = outcome {
            return ExitCode::SUCCESS;
        }
        busy += 1;
        if busy >= BUSY_MAX {
            let why = format!("the PC got busy {BUSY_MAX} times; run again later or with --now");
            return finish(home, &mut job, "failed", why);
        }
        flags.busy.store(false, Ordering::Relaxed);
        flags.halt.store(false, Ordering::Relaxed);
    }
}

fn set_state(home: &Path, job: &mut Job, state: &str) {
    job.state = state.to_string();
    let _ = store::save(home, job);
    store::status(home);
}

/// Heartbeat, stop file and, while a heavy job works, whether the user came back or started a game.
fn watch(home: &Path, id: &str, flags: &Flags, armed: &Arc<AtomicBool>) {
    let (home, id, flags, armed) = (home.to_path_buf(), id.to_string(), flags.clone(), Arc::clone(armed));
    thread::spawn(move || {
        let mut tick = 0u64;
        loop {
            if tick.is_multiple_of(BEAT_EVERY) {
                store::beat(&home, &id);
                store::status(&home);
            }
            if store::stop_asked(&home, &id) {
                flags.stop.store(true, Ordering::Relaxed);
                flags.halt.store(true, Ordering::Relaxed);
            }
            if armed.load(Ordering::Relaxed) {
                let back = crate::call::idle::secs().is_some_and(|s| s < BACK_BELOW);
                let game = tick.is_multiple_of(GAME_EVERY) && !crate::daemon::game::running().is_empty();
                if back || game {
                    flags.busy.store(true, Ordering::Relaxed);
                    flags.halt.store(true, Ordering::Relaxed);
                }
            }
            tick += 1;
            thread::sleep(Duration::from_secs(1));
        }
    });
}

fn wait_idle(flags: &Flags) -> Result<u64, (&'static str, String)> {
    let start = Instant::now();
    loop {
        let waited = start.elapsed().as_secs();
        let Some(idle) = crate::call::idle::secs() else { return Ok(waited) };
        if idle >= IDLE_NEEDED && crate::daemon::game::running().is_empty() {
            return Ok(waited);
        }
        if waited > WAIT_MAX {
            return Err(("failed", "the PC was not idle for 10 minutes within a day; run again with --now".into()));
        }
        for _ in 0..WAIT_POLL {
            if flags.stop.load(Ordering::Relaxed) {
                return Err(("stopped", "stopped on request while waiting for an idle PC".into()));
            }
            thread::sleep(Duration::from_secs(1));
        }
    }
}

fn lower_priority() {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{GetCurrentProcess, IDLE_PRIORITY_CLASS, SetPriorityClass};
        let _ = unsafe { SetPriorityClass(GetCurrentProcess(), IDLE_PRIORITY_CLASS) };
    }
    #[cfg(unix)]
    {
        unsafe extern "C" {
            fn setpriority(which: i32, who: u32, prio: i32) -> i32;
        }
        unsafe {
            setpriority(0, 0, 19);
        }
    }
}

fn work(home: &Path, job: &mut Job, flags: &Flags) -> Outcome {
    if !job.tries.iter().any(|t| t.by.starts_with("kit"))
        && let Some((name, learned)) = learn::find(home, job)
    {
        match kit_try(home, job, &name, learned, flags) {
            Some(outcome) => return outcome,
            None => {
                learn::forget(home, &name);
                add_note(job, format!("the learned tool {name} did not pass and was removed"));
            }
        }
    }
    let (app, exe) = match helper::app(&job.with) {
        Ok(found) => found,
        Err(why) => return done(finish(home, job, "failed", why)),
    };
    loop {
        let earlier: Vec<&Try> = job.tries.iter().filter(|t| !t.by.starts_with("kit")).collect();
        let failed = earlier.iter().filter(|t| t.end != "busy").count();
        // Ember stays Ember on a retry: whoever picked it wants the job to stay on this PC.
        let model = if app == "codex" {
            "codex".to_string()
        } else if failed == 0 || job.model == crate::daemon::EMBER_MODEL {
            job.model.clone()
        } else {
            "sonnet".to_string()
        };
        let retry = earlier.last().map(|t| {
            if t.end == "busy" { "it was paused because the user came back".to_string() } else { t.why.clone() }
        });
        let before = snapshot(&job.dir);
        let run = helper::run(home, job, &model, &exe, retry.as_deref(), flags);
        job.tries.push(run.tried.clone());
        let _ = store::save(home, job);
        let why = match after_try(home, job, &run, before.as_ref(), flags) {
            Ok(outcome) => return outcome,
            Err(why) => why,
        };
        let again = model == "haiku" && failed == 0 && ["answered", "steps", "time"].contains(&run.tried.end.as_str());
        if let Some(last) = job.tries.last_mut() {
            last.why = why.clone();
        }
        if !again {
            return done(finish_with(home, job, "failed", why, &run.said));
        }
    }
}

/// Ends the job after one helper try, or gives back why the try failed when it may be tried again.
pub(super) fn after_try(
    home: &Path,
    job: &mut Job,
    run: &Run,
    before: Option<&Snap>,
    flags: &Flags,
) -> Result<Outcome, String> {
    let end = run.tried.end.as_str();
    match end {
        "busy" => return Ok(Outcome::Busy),
        "stopped" | "error" => {
            let state = if end == "error" { "failed" } else { "stopped" };
            return Ok(done(finish_with(home, job, state, run.tried.why.clone(), &run.said)));
        }
        _ => {}
    }
    // A go the helper names holds the job only while the job's own check fails without it;
    // after a pass the go is a next step for the user and still shows in the report.
    let go = end == "needs-go";
    match judge(home, job, run, before, flags) {
        Ok(()) => {
            if !go && learnable(job) && !denied(home, &job.id) {
                job.learned = learn::learn(home, job, &run.said.repeat).unwrap_or_default();
            }
            Ok(done(finish_with(home, job, "passed", String::new(), &run.said)))
        }
        Err(Halt::Busy) => Ok(Outcome::Busy),
        Err(Halt::Stopped) => Ok(done(finish(home, job, "stopped", "stopped on request".into()))),
        Err(Halt::Fail(_)) if go => Ok(done(finish_with(home, job, "needs-go", run.tried.why.clone(), &run.said))),
        Err(Halt::Fail(why)) => Err(why),
    }
}

fn add_note(job: &mut Job, text: String) {
    job.note = if job.note.is_empty() { text } else { format!("{}; {text}", job.note) };
}

/// Only a job that read and ran things, and changed no files, may come back as a learned tool:
/// replaying an edit would claim a fix that was never made.
pub(super) fn learnable(job: &Job) -> bool {
    job.check.is_some() && job.edit.is_empty()
}

/// The last `n` non-empty lines of a tool's output, on one line.
pub(super) fn tail_line(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    let start = lines.len().saturating_sub(n);
    lines[start..].iter().map(|l| l.chars().take(200).collect::<String>()).collect::<Vec<_>>().join(" | ")
}

fn done(_: ExitCode) -> Outcome {
    Outcome::Final
}

enum Halt {
    Busy,
    Stopped,
    Fail(String),
}

fn halted(flags: &Flags) -> Option<Halt> {
    if flags.stop.load(Ordering::Relaxed) {
        Some(Halt::Stopped)
    } else if flags.busy.load(Ordering::Relaxed) {
        Some(Halt::Busy)
    } else {
        None
    }
}

/// Runs a learned tool and the check; `None` when it did not pass.
fn kit_try(home: &Path, job: &mut Job, name: &str, mut learned: learn::Learned, flags: &Flags) -> Option<Outcome> {
    let (argv, dir) = crate::kit::plan(home, &[name.to_string()]).ok()?;
    let started = Instant::now();
    let mut cmd = Command::new(argv.first()?);
    cmd.args(&argv[1..]).env("WISPLY_KIT", &dir).env("WISPLY_JOB", &job.id).current_dir(&job.dir);
    let until = Instant::now() + Duration::from_secs(job.timeout_s);
    let out = shell::wait_for(cmd, None, until, &flags.halt);
    if let Some(halt) = halted(flags) {
        return Some(match halt {
            Halt::Busy => Outcome::Busy,
            _ => done(finish(home, job, "stopped", "stopped on request".into())),
        });
    }
    let text = out.map(|o| format!("{}{}", o.stdout, o.stderr)).unwrap_or_else(|e| e);
    let _ = fs::write(store::dir(home, &job.id).join("kit.txt"), &text);
    let check = job.check.clone()?;
    let passed = match run_check(home, job, &check, flags) {
        Ok(true) => true,
        Ok(false) => false,
        Err(Halt::Busy) => return Some(Outcome::Busy),
        Err(_) => return Some(done(finish(home, job, "stopped", "stopped on request".into()))),
    };
    let tried = Try {
        by: format!("kit:{name}"),
        steps: 1,
        secs: started.elapsed().as_secs(),
        kept_out: (text.chars().count() / 4) as u64,
        turns: 1,
        end: if passed { "passed".into() } else { "failed".into() },
        answer: format!("ran the learned tool {name}"),
        ..Try::default()
    };
    job.tries.push(tried);
    if !passed {
        return None;
    }
    learned.passes += 1;
    learn::write(home, name, &learned);
    job.answer = format!("RESULT: ran the learned tool {name} (passed {} times so far)", learned.passes);
    let proof = tail_line(&text, 3);
    if !proof.is_empty() {
        job.answer.push_str(&format!("\nPROOF: {proof}"));
    }
    Some(done(finish(home, job, "passed", String::new())))
}

/// Outside changes, then the check, then the `--done` items.
fn judge(home: &Path, job: &mut Job, run: &Run, before: Option<&Snap>, flags: &Flags) -> Result<(), Halt> {
    if let (Some(before), Some(after)) = (before, snapshot(&job.dir)) {
        let (named, other) = outside(home, job, &changed(before, &after), run);
        if !named.is_empty() {
            return Err(Halt::Fail(format!("the helper changed files outside the allowed folders: {}", list(&named))));
        }
        if !other.is_empty() {
            add_note(job, format!("files changed outside the job's folders while it ran: {}", list(&other)));
        }
    }
    if let Some(check) = job.check.clone()
        && !run_check(home, job, &check, flags)?
    {
        let last = job.check_tail.lines().last().unwrap_or_default().to_string();
        return Err(Halt::Fail(format!("the check failed: {last}")));
    }
    let no: Vec<String> = answer::done(&job.done, &run.said.done)
        .into_iter()
        .filter(|(_, yes, _)| !yes)
        .map(|(item, _, note)| if note.is_empty() { item } else { format!("{item} ({note})") })
        .collect();
    if no.is_empty() { Ok(()) } else { Err(Halt::Fail(format!("not done: {}", no.join("; ")))) }
}

fn run_check(home: &Path, job: &mut Job, line: &str, flags: &Flags) -> Result<bool, Halt> {
    let found = shell::find();
    let mut cmd = shell::command(&found, line);
    cmd.current_dir(&job.dir).env("WISPLY_JOB", &job.id);
    let out = shell::wait_for(cmd, None, Instant::now() + CHECK_LIMIT, &flags.halt);
    if let Some(halt) = halted(flags) {
        return Err(halt);
    }
    let (code, text) = match out {
        Ok(o) => (o.code, format!("{}{}", o.stdout, o.stderr)),
        Err(e) => (1, e),
    };
    let _ = fs::write(store::dir(home, &job.id).join("check.txt"), &text);
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let tail: Vec<String> =
        lines[lines.len().saturating_sub(TAIL_LINES)..].iter().map(|l| l.chars().take(200).collect()).collect();
    job.check_tail = tail.join("\n");
    Ok(code == 0)
}

fn git(dir: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.arg("-C").arg(dir).args(args).stdin(Stdio::null()).stderr(Stdio::null());
    crate::v2::hide(&mut cmd);
    let out = cmd.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Every path git sees as changed or new, with size and change time.
fn snapshot(dir: &str) -> Option<Snap> {
    let root = git(dir, &["rev-parse", "--show-toplevel"])?.trim().to_string();
    let out = git(&root, &["status", "--porcelain=v1", "-z", "-uall"])?;
    let mut files = BTreeMap::new();
    let mut parts = out.split('\0');
    while let Some(entry) = parts.next() {
        let Some(path) = entry.get(3..).filter(|p| !p.is_empty()) else { continue };
        if entry.starts_with('R') || entry.starts_with('C') {
            parts.next();
        }
        let stamp = fs::metadata(Path::new(&root).join(path)).map_or((u64::MAX, 0), |m| {
            let time = m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
            (m.len(), time)
        });
        files.insert(path.to_string(), stamp);
    }
    Some((root, files))
}

pub fn changed(before: &Snap, after: &Snap) -> Vec<String> {
    let moved = after.1.iter().filter(|(path, stamp)| before.1.get(*path) != Some(stamp)).map(|(p, _)| p.clone());
    let gone = before.1.keys().filter(|p| !after.1.contains_key(*p)).cloned();
    moved.chain(gone).collect()
}

/// Changed paths outside the `--edit` folders: the ones the helper named, and the rest.
fn outside(home: &Path, job: &Job, paths: &[String], run: &Run) -> (Vec<String>, Vec<String>) {
    let Some(root) = snapshot(&job.dir).map(|s| s.0) else { return (Vec::new(), Vec::new()) };
    let own = guard::norm(&home.to_string_lossy());
    let said = format!("{} {}", run.bash.join(" "), run.said.files).to_lowercase();
    let (mut named, mut other) = (Vec::new(), Vec::new());
    for path in paths {
        let full = guard::norm(&format!("{root}/{path}"));
        let allowed = !guard::inside(&full, &own) && job.edit.iter().any(|d| guard::inside(&full, &guard::norm(d)));
        if allowed {
            continue;
        }
        let base = path.rsplit('/').next().unwrap_or(path).to_lowercase();
        if !base.is_empty() && said.contains(&base) { named.push(path.clone()) } else { other.push(path.clone()) }
    }
    (named, other)
}

fn list(paths: &[String]) -> String {
    let more = paths.len().saturating_sub(LIST_MAX);
    let shown = paths.iter().take(LIST_MAX).cloned().collect::<Vec<_>>().join(", ");
    if more == 0 { shown } else { format!("{shown} and {more} more") }
}

fn denied(home: &Path, id: &str) -> bool {
    fs::read_to_string(store::dir(home, id).join("guard.log"))
        .is_ok_and(|log| log.lines().any(|l| l.contains(" deny ")))
}

/// The helper's answer lines worth showing.
pub fn summary(said: &Answer) -> String {
    // RESULT carries the facts a collecting job was for, a list included, so it gets the most room.
    let parts = [
        ("RESULT", &said.result, 1500),
        ("PROOF", &said.proof, 500),
        ("FILES", &said.files, 300),
        ("NEEDS-GO", &said.needs_go, 400),
        ("DONE", &said.done, 400),
    ];
    parts
        .iter()
        .filter(|(key, text, _)| {
            !text.trim().is_empty() && !(["FILES", "NEEDS-GO"].contains(key) && answer::none(text))
        })
        .map(|(key, text, max)| format!("{key}: {}", cut(&lines_up_to(text, 2 * answer::LIST_MAX), *max)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// At most `max` lines of `text`; the rest is counted, not shown.
fn lines_up_to(text: &str, max: usize) -> String {
    let all: Vec<&str> = text.lines().collect();
    if all.len() <= max {
        return text.to_string();
    }
    format!("{}\n  \u{2026} {} more", all[..max].join("\n"), all.len() - max)
}

/// `text` up to `max` characters, ended at a word with an ellipsis when it is longer.
pub(super) fn cut(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let head: String = text.chars().take(max).collect();
    let end = head.rfind(char::is_whitespace).filter(|&i| i > head.len() / 2).unwrap_or(head.len());
    format!("{}\u{2026}", head[..end].trim_end())
}

fn finish_with(home: &Path, job: &mut Job, state: &str, why: String, said: &Answer) -> ExitCode {
    job.answer = summary(said);
    finish(home, job, state, why)
}

/// Ends the job: money, ledger, status line and a notice to the user.
fn finish(home: &Path, job: &mut Job, state: &str, why: String) -> ExitCode {
    job.state = state.to_string();
    job.why = why;
    job.ended = store::now();
    job.helper_usd = job.tries.iter().map(|t| t.cost).sum();
    let last = job.tries.last().cloned().unwrap_or_default();
    job.kept_out = if state == "passed" { last.kept_out } else { 0 };
    job.saved_usd = if state == "passed" {
        let context = if job.caller.context == 0 { answer::CONTEXT_GUESS } else { job.caller.context };
        answer::saved(last.turns, context, &job.caller.model, last.kept_out, job.helper_usd)
    } else {
        -job.helper_usd
    };
    let _ = store::save(home, job);
    store::ledger_add(home, job);
    store::status(home);
    notify(home, job);
    ExitCode::SUCCESS
}

fn notify(home: &Path, job: &Job) {
    let cfg = crate::daemon::config::load(home);
    if cfg.get("job_notify").and_then(Value::as_bool) == Some(false) {
        return;
    }
    let event = if job.state == "needs-go" { "waiting" } else { "done" };
    let title = format!("job {} {}", job.id, job.state);
    let text = if job.state == "passed" { job.answer.lines().next().unwrap_or_default() } else { job.why.as_str() };
    let text: String = text.chars().take(200).collect();
    let _ = crate::client::ask(home, &["notify", "event", event, &title, &text]);
}
