//! The same eight small tasks for Haiku, once with Wisply and once without, started by hand in the window. It costs
//! plan usage, so it says how full the plan is and does not start on a nearly full one.

mod tasks;

use std::env;
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::super::Daemon;
use super::maps;
use super::smart::epoch;
use crate::codemode::shell;
use crate::job::helper::{self, Seen};
use crate::setup::place;
use crate::statusline::limits;
use tasks::{TASKS, Task};

const FILE: &str = "smart-compare.json";
const DIR: &str = "compare";
const RUNS_MAX: usize = 12;
const MODEL: &str = "haiku";
const TOOLS: &str = "Bash,Read,Glob,Grep,Edit";
const BUDGET: &str = "0.30";
const TIME_MAX: Duration = Duration::from_secs(180);
const POLL: Duration = Duration::from_millis(200);
const DRAIN: Duration = Duration::from_secs(5);
/// The plan never goes over the first number; a comparison needs about the second one.
const PLAN_MAX: f64 = 97.0;
const NEEDS: f64 = 2.0;
/// `wisply scout` would ask a helper of its own, whose tokens are not in this count.
const WITH: &str = "What the request names is looked up before you start and comes with it. When that is enough, \
                    answer without a tool. When it shows every place to change, make the change and check it in one \
                    shell command. Numbers from a data file: one script, never read the file. Other searches in code: \
                    Grep for a name or word, wisply code \"<what it does>\" in the shell for a meaning. Long output: \
                    <command> 2>&1 | wisply squeeze. Several steps go in one call.";
const USAGE: &str = "board compare | board compare start | board compare stop";
/// The user's own rules may name Wisply, and then the side without it would not be without it.
const NO_RULES: [&str; 2] = ["CLAUDE_CODE_DISABLE_CLAUDE_MDS", "CLAUDE_CODE_DISABLE_AUTO_MEMORY"];
/// After these tools Wisply cuts long outputs and huge files.
const CUTS: &str = "Bash|Grep|Glob|Read|Edit";
const SIDES: [(&str, &str); 2] = [("with", "one"), ("without", "two")];

#[derive(Default)]
struct State {
    running: bool,
    stop: bool,
    done: usize,
    why: String,
}

static STATE: Mutex<State> = Mutex::new(State { running: false, stop: false, done: 0, why: String::new() });

fn state() -> MutexGuard<'static, State> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Why the plan has no room for a comparison, or for the rest of one.
fn full(home: &Path, needs: f64) -> Option<String> {
    let used = limits::usage(home, epoch())?.pct;
    (used + needs > PLAN_MAX)
        .then(|| format!("{used:.0} % of the plan is used, and it never goes over {PLAN_MAX:.0} %"))
}

/// What an installed Wisply does by itself, as settings for Claude Code: it cuts long outputs, looks up what a
/// request names, and does not let a change go out without its test. Its notes stay out, they know things the other
/// side does not. Claude Code starts the program itself, a shell in between takes three times as long.
fn hooks(client: &Path) -> String {
    let client = client.to_string_lossy().replace('\\', "/");
    let hook = |event: &str| json!({"type": "command", "command": client, "args": ["hook", event], "timeout": 5});
    json!({"hooks": {
        "PostToolUse": [{"matcher": CUTS, "hooks": [hook("post")]}],
        "UserPromptSubmit": [{"hooks": [hook("places")]}],
        "Stop": [{"hooks": [hook("post")]}],
    }})
    .to_string()
}

/// In a project somebody works in, the code map is there before the request.
fn map(home: &Path, dir: &Path) {
    let asked = maps::ask(home, dir, true);
    while asked.ready().is_none() {
        thread::sleep(POLL);
    }
}

fn command(exe: &Path, home: &Path, dir: &Path, with: bool) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["-p", "--model", MODEL, "--output-format", "stream-json", "--verbose", "--setting-sources", "project"])
        .args(["--strict-mcp-config", "--no-session-persistence", "--permission-mode", "dontAsk"])
        .args(["--max-budget-usd", BUDGET, "--tools", TOOLS, "--allowedTools", TOOLS]);
    helper::clean_env(&mut cmd, DIR);
    cmd.envs(NO_RULES.map(|name| (name, "1")));
    if with {
        cmd.args(["--append-system-prompt", WITH]);
        let own = env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
        if let Some(client) = own.as_ref().map(|dir| dir.join(place::exe_name("wisply"))).filter(|c| c.is_file()) {
            cmd.arg("--settings").arg(hooks(&client)).env("WISPLY_HOME", home);
        }
        let rest = env::var_os("PATH").unwrap_or_default();
        if let Ok(path) = env::join_paths(own.into_iter().chain(env::split_paths(&rest))) {
            cmd.env("PATH", path);
        }
    }
    cmd.current_dir(dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    crate::hidden::hide(&mut cmd);
    cmd
}

/// Runs one task to its end; the error says why the AI never worked on it.
fn ask(mut cmd: Command, words: &'static str) -> Result<(Seen, Duration), String> {
    let started = Instant::now();
    let mut child = cmd.spawn().map_err(|e| format!("Claude Code did not start ({e})"))?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = pipe.write_all(words.as_bytes());
    }
    let (sent, got) = std::sync::mpsc::channel();
    if let Some(out) = child.stdout.take() {
        thread::spawn(move || {
            let mut seen = Seen::default();
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Ok(event) = serde_json::from_str::<Value>(&line) {
                    helper::read_event(&mut seen, &event);
                }
            }
            let _ = sent.send(seen);
        });
    }
    let ended = loop {
        match child.try_wait() {
            Ok(None) if started.elapsed() < TIME_MAX && !state().stop => thread::sleep(POLL),
            Ok(None) => break false,
            _ => break true,
        }
    };
    if !ended {
        shell::kill_tree(child.id());
        let _ = child.wait();
    }
    let took = started.elapsed();
    let seen = got.recv_timeout(DRAIN).unwrap_or_default();
    if ended && seen.output == 0 {
        let said: String = [&seen.answer, &seen.error].into_iter().find(|t| !t.is_empty()).cloned().unwrap_or_default();
        return Err(format!("Claude Code gave no answer. {}", said.chars().take(200).collect::<String>())
            .trim()
            .into());
    }
    Ok((seen, took))
}

fn row(task: &Task, dir: &Path, seen: &Seen, took: Duration) -> Value {
    json!({
        "task": task.id, "ok": (task.passed)(dir, &seen.answer), "ms": took.as_millis() as u64,
        "tokens": seen.input + seen.written + seen.read + seen.output, "steps": seen.steps, "cost": seen.cost,
    })
}

/// Stops both sides and says why; the first reason stays.
fn give_up(why: String) {
    let mut s = state();
    s.stop = true;
    if s.why.is_empty() {
        s.why = why;
    }
}

fn side(home: &Path, exe: &Path, dir: &Path, with: bool) -> Vec<Value> {
    let mut rows = Vec::new();
    for task in &TASKS {
        if let Some(why) = full(home, 0.0) {
            give_up(why);
        }
        if state().stop {
            break;
        }
        match ask(command(exe, home, dir, with), task.ask) {
            Ok(_) if state().stop => break,
            Ok((seen, took)) => rows.push(row(task, dir, &seen, took)),
            Err(why) => give_up(why),
        }
        state().done += 1;
    }
    rows
}

fn runs(home: &Path) -> Vec<Value> {
    let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

fn keep(home: &Path, run: Value) {
    let mut all = runs(home);
    all.push(run);
    let from = all.len().saturating_sub(RUNS_MAX);
    let _ = wisply_core::save(home.join(FILE), Value::from(all.split_off(from)).to_string());
}

/// Both sides at the same time, so that a busy computer or a slow network hits them alike.
fn run(home: &Path, exe: &Path) -> Result<(), String> {
    let base = home.join(DIR);
    let dirs = SIDES.map(|(_, dir)| base.join(dir));
    for dir in &dirs {
        let _ = fs::remove_dir_all(dir);
        tasks::lay_out(dir).map_err(|e| format!("could not write the sample project ({e})"))?;
    }
    map(home, &dirs[0]);
    let [with, without] = thread::scope(|s| {
        let both = [(&dirs[0], true), (&dirs[1], false)].map(|(dir, with)| s.spawn(move || side(home, exe, dir, with)));
        both.map(|t| t.join().unwrap_or_default())
    });
    if with.len() == TASKS.len() && without.len() == TASKS.len() {
        keep(home, json!({"at": epoch(), "model": MODEL, "with": with, "without": without}));
    }
    let _ = fs::remove_dir_all(&base);
    Ok(())
}

/// Takes the state back to rest, also when the run panics.
struct Ending;

impl Drop for Ending {
    fn drop(&mut self) {
        state().running = false;
    }
}

fn start(home: &Path) -> Result<(), Fail> {
    if let Some(why) = full(home, NEEDS) {
        return Err(Fail::new(why));
    }
    let exe =
        helper::find_exe("claude").ok_or_else(|| Fail::new("the comparison needs Claude Code on this computer"))?;
    {
        let mut s = state();
        if s.running {
            return Ok(());
        }
        *s = State { running: true, ..State::default() };
    }
    let home: PathBuf = home.to_path_buf();
    let work = move || {
        let _ending = Ending;
        if let Err(why) = run(&home, &exe) {
            give_up(why);
        }
    };
    thread::Builder::new().name("compare".into()).spawn(work).map(|_| ()).map_err(|e| {
        state().running = false;
        Fail::new(format!("the comparison did not start ({e})"))
    })
}

pub fn board(d: &Daemon, c: &Call) -> Result<Value, Fail> {
    match c.pos.get(1).map(String::as_str) {
        None => {}
        Some("start") => start(&d.home)?,
        Some("stop") => state().stop = true,
        Some(other) => return Err(Fail::hint(format!("unknown word '{other}'"), USAGE)),
    }
    let plan = limits::usage(&d.home, epoch()).map(|u| json!({"pct": u.pct, "age": u.age}));
    let blocked = full(&d.home, NEEDS);
    let runs = runs(&d.home);
    let s = state();
    Ok(json!({
        "running": s.running, "stopping": s.running && s.stop, "done": s.done, "total": TASKS.len() * SIDES.len(),
        "why": s.why, "plan": plan, "blocked": blocked, "runs": runs,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nearly_full_plan_stops_the_comparison() {
        let home = env::temp_dir().join(format!("wisply-compare-plan-{}", std::process::id()));
        let _ = fs::create_dir_all(&home);
        assert_eq!(full(&home, NEEDS), None, "a plan nobody told about does not block");
        let told = |pct: f64| {
            let limits = json!({"five_hour": {"used_percentage": pct, "resets_at": epoch() + 900}});
            fs::write(home.join("plan-usage.json"), json!({"at": epoch(), "limits": limits}).to_string()).unwrap();
        };
        told(94.0);
        assert_eq!(full(&home, NEEDS), None);
        told(96.0);
        assert!(full(&home, NEEDS).is_some_and(|w| w.starts_with("96 %")));
        assert_eq!(full(&home, 0.0), None);
        told(98.0);
        assert!(full(&home, 0.0).is_some());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn only_the_side_with_wisply_gets_its_hook() {
        let set: Value = serde_json::from_str(&hooks(Path::new("C:\\a b\\wisply.exe"))).unwrap();
        for (event, word) in [("PostToolUse", "post"), ("UserPromptSubmit", "places"), ("Stop", "post")] {
            let hook = &set["hooks"][event][0]["hooks"][0];
            assert_eq!((&hook["command"], &hook["args"]), (&json!("C:/a b/wisply.exe"), &json!(["hook", word])));
        }
        let here = env::temp_dir();
        let without = command(Path::new("claude"), &here, &here, false);
        assert!(!without.get_args().any(|a| a == "--settings" || a == "--append-system-prompt"));
    }

    #[test]
    fn only_the_last_runs_are_kept() {
        let home = env::temp_dir().join(format!("wisply-compare-runs-{}", std::process::id()));
        let _ = fs::create_dir_all(&home);
        for n in 0..RUNS_MAX + 3 {
            keep(&home, json!({"at": n}));
        }
        let all = runs(&home);
        assert_eq!((all.len(), &all[0]["at"]), (RUNS_MAX, &json!(3)));
        let _ = fs::remove_dir_all(&home);
    }
}
