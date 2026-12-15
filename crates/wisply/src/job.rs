//! `wisply job`: hands a routine job (build and test, wait for CI, collect data, a repeated chore) to a
//! cheap helper in the background and gives back only the result and the proof. A learned kit tool runs
//! first, then the helper (Haiku with one Sonnet retry for a job with a check command, Sonnet for one without,
//! or Codex); Wisply runs the pass check itself.

mod answer;
mod guard;
mod helper;
mod learn;
mod runner;
mod shellwords;
pub(crate) mod store;
#[cfg(test)]
mod tests;
mod view;

use std::env;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use wisply_core::Fail;

use store::{Caller, Job};

const STEPS: (u32, u32, u32) = (1, 12, 30);
const TIMEOUT: (u64, u64, u64) = (30, 900, 4 * 3600);
const POLL: Duration = Duration::from_millis(500);
const TRANSCRIPT_TAIL: u64 = 512 * 1024;
pub(crate) const TASK_SHOWN: usize = 70;

/// A start request as typed.
#[derive(Debug, Default, PartialEq)]
pub struct Ask {
    pub task: String,
    pub check: Option<String>,
    pub done: Vec<String>,
    pub edit: Vec<String>,
    pub with: Option<String>,
    pub model: Option<String>,
    pub when: Option<String>,
    pub bg: bool,
    pub steps: u32,
    pub timeout_s: u64,
    pub dir: Option<String>,
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let first = args.first().map_or("list", String::as_str);
    let id = args.get(1).is_some_and(|a| store::is_id(a));
    match (first, args.len()) {
        (_, 0) | ("list", 1) => view::list(home),
        ("stats", 1) => view::stats(home),
        ("show", 2) if id => view::show(home, &args[1]),
        ("wait", _) if id => wait(home, &args[1], &args[2..]),
        ("stop", 2) if id => stop(home, &args[1]),
        ("guard", 2) => guard::run(home, &args[1]),
        ("_run", 2) => runner::run(home, &args[1]),
        _ => start(home, args),
    }
}

pub(crate) fn usage(why: &str) -> ExitCode {
    eprintln!("{}", Fail::hint(why, "wisply job help").text());
    ExitCode::from(2)
}

/// `15m`, `90s`, `1h`, `900` as seconds.
pub fn duration(text: &str) -> Option<u64> {
    let t = text.trim().to_lowercase();
    let (num, unit) = match t.chars().last()? {
        's' => (&t[..t.len() - 1], 1.0),
        'm' => (&t[..t.len() - 1], 60.0),
        'h' => (&t[..t.len() - 1], 3600.0),
        _ => (t.as_str(), 1.0),
    };
    let value = num.trim().parse::<f64>().ok().filter(|v| v.is_finite() && *v > 0.0)?;
    Some((value * unit).round() as u64)
}

fn option(ask: &mut Ask, name: &str, value: String) -> Result<(), String> {
    let low = value.trim().to_lowercase();
    match name {
        "--check" => ask.check = Some(value.trim().to_string()).filter(|c| !c.is_empty()),
        "--done" => ask.done = value.split('|').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
        "--edit" => ask.edit = value.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect(),
        "--dir" => ask.dir = Some(value),
        "--with" if ["claude", "codex", "auto"].contains(&low.as_str()) => ask.with = Some(low),
        "--with" => return Err("--with is claude, codex or auto".into()),
        "--model" if low.contains("opus") || low.contains("fable") => {
            return Err("job helpers run on haiku, sonnet or ember; bigger models stay in the main session".into());
        }
        "--model" if ["haiku", "sonnet", "ember"].contains(&low.as_str()) => ask.model = Some(low),
        "--model" => return Err("--model is haiku, sonnet or ember (the model on this PC)".into()),
        "--steps" => {
            ask.steps = low.parse().ok().filter(|n| (STEPS.0..=STEPS.2).contains(n)).ok_or("--steps is 1 to 30")?;
        }
        "--timeout" => {
            ask.timeout_s = duration(&low)
                .filter(|s| (TIMEOUT.0..=TIMEOUT.2).contains(s))
                .ok_or("--timeout is 30s to 4h, e.g. 15m")?;
        }
        _ => return Err(format!("unknown option {name}")),
    }
    Ok(())
}

pub fn parse(args: &[String]) -> Result<Ask, String> {
    let mut ask = Ask { steps: STEPS.1, timeout_s: TIMEOUT.1, ..Ask::default() };
    let mut words: Vec<String> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let arg = &args[i];
        i += 1;
        if arg == "--" {
            words.extend(args[i..].iter().cloned());
            break;
        }
        if !arg.starts_with("--") {
            words.push(arg.clone());
            continue;
        }
        let (name, inline) = arg.split_once('=').map_or((arg.as_str(), None), |(n, v)| (n, Some(v.to_string())));
        if ["--now", "--idle", "--bg"].contains(&name) {
            if inline.is_some() {
                return Err(format!("{name} takes no value"));
            }
            match name {
                "--bg" => ask.bg = true,
                other => ask.when = Some(other.trim_start_matches('-').to_string()),
            }
            continue;
        }
        let value = match inline {
            Some(value) => value,
            None => {
                i += 1;
                args.get(i - 1).cloned().ok_or(format!("{name} needs a value"))?
            }
        };
        option(&mut ask, name, value)?;
    }
    ask.task = words.join(" ").trim().to_string();
    if ask.task.is_empty() {
        return Err("say what the job is: wisply job \"<task>\" --check \"<command>\"".into());
    }
    if ask.check.is_none() && ask.done.is_empty() {
        return Err("a job needs a pass check: --check \"<command>\" or --done \"a|b\"".into());
    }
    Ok(ask)
}

fn folder(base: &Path, raw: &str) -> Result<PathBuf, String> {
    let path = Path::new(raw);
    let full = std::path::absolute(if path.is_absolute() { path.to_path_buf() } else { base.join(path) })
        .map_err(|e| format!("cannot read the folder {raw} ({e})"))?;
    if full.is_dir() { Ok(full) } else { Err(format!("the folder {raw} does not exist")) }
}

fn edit_dirs(home: &Path, dir: &Path, list: &[String]) -> Result<Vec<String>, String> {
    let own = guard::norm(&home.to_string_lossy());
    list.iter()
        .map(|raw| {
            let full = folder(dir, raw)?;
            let text = guard::norm(&full.to_string_lossy());
            if text == "/" || !text.trim_start_matches('/').contains('/') {
                return Err(format!(
                    "--edit {raw} is a whole drive or top folder; name the folders the job may change"
                ));
            }
            if guard::inside(&text, &own) || guard::inside(&own, &text) {
                return Err(format!("--edit {raw} would include Wisply's own folder"));
            }
            Ok(full.to_string_lossy().into_owned())
        })
        .collect()
}

fn home_dir() -> Option<PathBuf> {
    env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")).map(PathBuf::from)
}

/// The calling Claude session's context size and model, from the end of its transcript.
fn caller() -> Caller {
    let sid = env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    let mut found = Caller { sid: sid.clone(), context: 0, model: "sonnet".into() };
    if sid.is_empty() || !sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
        return found;
    }
    let base = env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| home_dir().map(|h| h.join(".claude")));
    let Some(projects) = base.map(|b| b.join("projects")) else { return found };
    let file = fs::read_dir(projects)
        .into_iter()
        .flatten()
        .flatten()
        .map(|d| d.path().join(format!("{sid}.jsonl")))
        .find(|p| p.is_file());
    if let Some((context, model)) = file.and_then(|f| last_usage(&f)) {
        found.context = context;
        found.model = model;
    }
    found
}

fn last_usage(path: &Path) -> Option<(u64, String)> {
    let mut file = File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TRANSCRIPT_TAIL))).ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw);
    text.lines().rev().filter(|l| l.contains("\"usage\"")).find_map(|line| {
        let event: Value = serde_json::from_str(line).ok()?;
        let usage = &event["message"]["usage"];
        let read = |k: &str| usage[k].as_u64().unwrap_or(0);
        let context = read("input_tokens") + read("cache_creation_input_tokens") + read("cache_read_input_tokens");
        let model = event["message"]["model"].as_str().unwrap_or("sonnet").to_string();
        (event["type"] == "assistant" && context > 0).then_some((context, model))
    })
}

/// The helper model: `--model`, else the `job_model` setting, where `auto` is Haiku for a job that a check
/// command proves and Sonnet for one that finds or collects facts (blind test 15.12.2026: Haiku was as good as
/// Opus on 4 of 10 such jobs, Sonnet on 10 of 10).
fn model_for(asked: Option<String>, setting: &str, checked: bool) -> String {
    match (asked, setting) {
        (Some(model), _) => model,
        (None, "haiku" | "sonnet" | "ember") => setting.to_string(),
        (None, _) => if checked { "haiku" } else { "sonnet" }.to_string(),
    }
}

/// Ember answers through Claude Code and the Weiche: Codex cannot reach it, and it has to be set up and on.
fn ember_with(model: &str, with: String, ember_on: bool) -> Result<String, String> {
    if model != crate::daemon::EMBER_MODEL {
        return Ok(with);
    }
    if !ember_on {
        return Err("--model ember needs Ember on: wisply ember setup (or wisply ember on)".into());
    }
    match with.as_str() {
        "codex" => Err("Ember runs through Claude Code, not Codex: drop --with codex".into()),
        _ => Ok("claude".into()),
    }
}

fn setting(cfg: &serde_json::Map<String, Value>, key: &str, default: &str) -> String {
    cfg.get(key).and_then(Value::as_str).unwrap_or(default).to_string()
}

fn start(home: &Path, args: &[String]) -> ExitCode {
    if env::var_os("WISPLY_JOB").is_some() {
        return usage("a job cannot start another job");
    }
    match plan(home, args) {
        Ok((job, bg)) => launch(home, job, bg),
        Err(code) => code,
    }
}

fn is_heavy(cfg: &serde_json::Map<String, Value>, ask: &Ask) -> bool {
    match ask.when.as_deref() {
        Some("now") => false,
        Some(_) => true,
        None => match setting(cfg, "job_idle", "auto").as_str() {
            "always" => true,
            "off" => false,
            _ => answer::looks_heavy(&format!("{}\n{}", ask.check.as_deref().unwrap_or_default(), ask.task)),
        },
    }
}

/// The job as it will be saved, or the exit code of why not.
fn plan(home: &Path, args: &[String]) -> Result<(Job, bool), ExitCode> {
    let mut ask = parse(args).map_err(|why| usage(&why))?;
    // A weak model may write the goal as a sentence into --check; run as a command it would always fail.
    let mut note = String::new();
    if let Some(check) = ask.check.take_if(|c| answer::prose(c, |w| helper::find_exe(w).is_some())) {
        note = format!("--check \"{check}\" is a sentence, not a command, so the helper answers it as a --done item");
        eprintln!("note: {note}");
        ask.done.push(check);
    }
    let here = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let dir = folder(&here, ask.dir.as_deref().unwrap_or(".")).map_err(|why| usage(&why))?;
    let edit = edit_dirs(home, &dir, &ask.edit).map_err(|why| usage(&why))?;
    let cfg = crate::daemon::config::load(home);
    let model = model_for(ask.model.take(), &setting(&cfg, "job_model", "auto"), ask.check.is_some());
    let with = ask.with.clone().unwrap_or_else(|| setting(&cfg, "job_with", "auto"));
    let with = ember_with(&model, with, crate::daemon::config::on(&cfg, "ember")).map_err(|why| usage(&why))?;
    if let Err(why) = helper::app(&with) {
        eprintln!("{}", Fail::hint(why, "install Claude Code or Codex, or pick one with --with").text());
        return Err(ExitCode::FAILURE);
    }
    let heavy = is_heavy(&cfg, &ask);
    let (id, _) = store::new_id(home).map_err(|e| {
        eprintln!("{}", Fail::new(format!("cannot make the job folder ({e})")).text());
        ExitCode::FAILURE
    })?;
    let job = Job {
        id,
        task: ask.task,
        check: ask.check,
        done: ask.done,
        edit,
        with,
        model,
        when: if heavy { "idle" } else { "now" }.into(),
        steps: ask.steps,
        timeout_s: ask.timeout_s,
        dir: dir.to_string_lossy().into_owned(),
        caller: caller(),
        state: "queued".into(),
        created: store::now(),
        note,
        ..Job::default()
    };
    Ok((job, ask.bg))
}

/// Starts the detached runner, then waits for the end unless `--bg`.
fn launch(home: &Path, mut job: Job, bg: bool) -> ExitCode {
    if let Err(e) = store::save(home, &job) {
        eprintln!("error: could not save job {} ({e})", job.id);
        return ExitCode::FAILURE;
    }
    let id = job.id.clone();
    let exe = env::current_exe().unwrap_or_else(|_| PathBuf::from("wisply-full"));
    let log = store::dir(home, &id).join("stderr");
    if crate::spawn::detached_pid(&exe, &["job", "_run", &id], Path::new(&job.dir), &log).is_none() {
        job.state = "failed".into();
        job.why = "could not start the background runner".into();
        job.ended = store::now();
        let _ = store::save(home, &job);
        print!("{}", view::report(home, &job));
        return ExitCode::FAILURE;
    }
    store::status(home);
    let idle = if job.when == "idle" { "; heavy, so it waits for an idle PC (--now runs it at once)" } else { "" };
    println!("job {id} started: {}{idle}", short(&job.task, TASK_SHOWN));
    if bg {
        println!("result: wisply job wait {id}   (a notice comes when it ends)");
        return ExitCode::SUCCESS;
    }
    wait_end(home, &id, None)
}

pub(crate) fn short(text: &str, max: usize) -> String {
    let one = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= max { one } else { format!("{}…", one.chars().take(max - 1).collect::<String>()) }
}

pub fn span(secs: u64) -> String {
    match secs {
        s if s < 60 => format!("{s}s"),
        s if s < 3600 => format!("{}m{:02}s", s / 60, s % 60),
        s => format!("{}h{:02}m", s / 3600, (s % 3600) / 60),
    }
}

fn exit_for(job: &Job) -> ExitCode {
    if job.state == "passed" { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

fn wait_end(home: &Path, id: &str, limit: Option<u64>) -> ExitCode {
    let started = Instant::now();
    loop {
        let Some(job) = store::load(home, id) else { return usage(&format!("there is no job {id}")) };
        let job = store::settle(home, job);
        if job.is_final() {
            print!("{}", view::report(home, &job));
            return exit_for(&job);
        }
        if limit.is_some_and(|l| started.elapsed().as_secs() >= l) {
            println!(
                "job {id} is still {} after {}; wait again: wisply job wait {id}",
                job.state,
                span(started.elapsed().as_secs())
            );
            return ExitCode::from(3);
        }
        thread::sleep(POLL);
    }
}

fn wait(home: &Path, id: &str, rest: &[String]) -> ExitCode {
    let limit = match rest {
        [] => None,
        [flag, value] if flag == "--timeout" => match duration(value) {
            Some(secs) => Some(secs),
            None => return usage("--timeout is a time like 90s, 10m or 1h"),
        },
        _ => return usage("wisply job wait <id> [--timeout 10m]"),
    };
    wait_end(home, id, limit)
}

fn stop(home: &Path, id: &str) -> ExitCode {
    let Some(job) = store::load(home, id).map(|j| store::settle(home, j)) else {
        return usage(&format!("there is no job {id}"));
    };
    if job.is_final() {
        println!("job {id} already ended ({})", job.state);
        return ExitCode::SUCCESS;
    }
    if let Err(e) = fs::write(store::stop_file(home, id), b"stop") {
        eprintln!("{}", Fail::new(format!("cannot ask job {id} to stop ({e})")).text());
        return ExitCode::FAILURE;
    }
    let started = Instant::now();
    while started.elapsed() < Duration::from_secs(10) {
        if store::load(home, id).is_some_and(|j| j.is_final()) {
            println!("job {id} stopped");
            return ExitCode::SUCCESS;
        }
        thread::sleep(POLL);
    }
    println!("asked job {id} to stop; it ends within a few seconds");
    ExitCode::SUCCESS
}
