//! One try of the cheap helper: `claude -p` (guarded by the PreToolUse hook) or `codex exec` (kept in its
//! sandbox), fed on stdin, its event stream written to `log.jsonl` and read for steps, commands, the
//! answer and the cost.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::answer::{self, Answer};
use super::guard;
use super::store::{self, Job, Try};
use crate::codemode::shell;

const POLL: Duration = Duration::from_millis(200);
const DRAIN: Duration = Duration::from_secs(5);
/// Calls past the step limit before the helper is stopped; the guard already refuses them.
const OVERRUN: u32 = 3;
const AUTO_PORT: u64 = 47851;
const SESSION_VARS: [&str; 9] = [
    "CLAUDECODE",
    "CLAUDE_CODE_SESSION_ID",
    "CLAUDE_CODE_CHILD_SESSION",
    "CLAUDE_PID",
    "CLAUDE_CODE_MESSAGING_SOCKET",
    "CLAUDE_CODE_MESSAGING_TOKEN",
    "CLAUDE_CODE_SESSION_ATTENDED",
    "CLAUDE_EFFORT",
    "CLAUDE_CODE_CHILD_NOTES_DIR",
];

/// Claude Code keeps what a helper reads for an hour, and writing that costs 60 % more than for five minutes. A helper
/// asks again within seconds.
pub(crate) const SHORT_CACHE: (&str, &str) = ("FORCE_PROMPT_CACHING_5M", "1");

/// Raised by the runner's watcher: the user asked to stop, or came back while a heavy job ran.
#[derive(Clone, Default)]
pub struct Flags {
    pub stop: Arc<AtomicBool>,
    pub busy: Arc<AtomicBool>,
    /// Set together with either of the two, for waits that take one flag.
    pub halt: Arc<AtomicBool>,
}

/// What the event stream showed.
#[derive(Debug, Default, Clone)]
pub struct Seen {
    pub steps: u32,
    pub ids: Vec<String>,
    pub bash: Vec<String>,
    pub answer: String,
    pub cost: f64,
    pub turns: u32,
    pub input: u64,
    pub written: u64,
    pub read: u64,
    pub output: u64,
    pub error: String,
}

pub struct Run {
    pub tried: Try,
    pub said: Answer,
    pub bash: Vec<String>,
}

/// An app on PATH; on Windows the native `.exe` wins over the npm `.cmd` shim.
pub fn find_exe(name: &str) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = env::var_os("PATH").map(|p| env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        dirs.push(PathBuf::from(home).join(".local").join("bin"));
    }
    if !cfg!(windows) {
        return dirs.iter().map(|d| d.join(name)).find(|p| p.is_file());
    }
    if let Some(exe) = dirs.iter().map(|d| d.join(format!("{name}.exe"))).find(|p| p.is_file()) {
        return Some(exe);
    }
    let shim = dirs.iter().map(|d| d.join(format!("{name}.cmd"))).find(|p| p.is_file())?;
    let native = shim.parent().map(|d| d.join("node_modules/@anthropic-ai/claude-code/bin/claude.exe"));
    Some(native.filter(|p| name == "claude" && p.is_file()).unwrap_or(shim))
}

/// The app that runs the job: `job.with`, or for `auto` claude first, then codex.
pub fn app(with: &str) -> Result<(&'static str, PathBuf), String> {
    let order: &[&'static str] = match with {
        "claude" => &["claude"],
        "codex" => &["codex"],
        _ => &["claude", "codex"],
    };
    order
        .iter()
        .find_map(|name| find_exe(name).map(|path| (*name, path)))
        .ok_or_else(|| format!("{} was not found on PATH", order.join(" or ")))
}

fn extra_dirs(job: &Job) -> Vec<String> {
    let root = guard::norm(&job.dir);
    job.edit.iter().filter(|d| !guard::inside(&guard::norm(d), &root)).cloned().collect()
}

fn claude(home: &Path, job: &Job, exe: &Path, model: &str) -> Result<Command, String> {
    let guard_exe = env::current_exe().map_err(|e| format!("could not find Wisply itself ({e})"))?;
    let hook = format!("\"{}\" job guard {}", guard_exe.to_string_lossy().replace('\\', "/"), job.id);
    let settings = store::dir(home, &job.id).join("settings.json");
    let body = json!({"hooks": {"PreToolUse": [{"matcher": "*", "hooks": [{"type": "command", "command": hook}]}]}});
    wisply_core::save(&settings, body.to_string()).map_err(|e| format!("could not write the helper settings ({e})"))?;
    let tools = if job.edit.is_empty() { "Bash,Read,Glob,Grep" } else { "Bash,Read,Glob,Grep,Edit,Write" };
    let budget = if model == "haiku" { "1.0" } else { "3.0" };
    let mut cmd = Command::new(exe);
    cmd.args(["-p", "--model", model, "--output-format", "stream-json", "--verbose", "--setting-sources", "project"])
        .args(["--strict-mcp-config", "--no-session-persistence", "--permission-mode", "dontAsk"])
        .args(["--max-budget-usd", budget, "--tools", tools, "--allowedTools", tools])
        .arg("--system-prompt")
        .arg(answer::rules(job))
        .arg("--settings")
        .arg(&settings);
    let extra = extra_dirs(job);
    if !extra.is_empty() {
        cmd.arg("--add-dir").args(extra);
    }
    Ok(cmd)
}

fn codex(job: &Job, exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    let sandbox = if job.edit.is_empty() { "read-only" } else { "workspace-write" };
    cmd.args(["exec", "--json", "--skip-git-repo-check", "--ephemeral", "-s", sandbox, "-C"]).arg(&job.dir);
    for dir in extra_dirs(job) {
        cmd.arg("--add-dir").arg(dir);
    }
    cmd.arg("-");
    cmd
}

pub(crate) fn clean_env(home: &Path, cmd: &mut Command, id: &str) {
    for var in SESSION_VARS {
        cmd.env_remove(var);
    }
    if let Ok(url) = env::var("ANTHROPIC_BASE_URL") {
        let cfg = crate::daemon::config::load(home);
        let port = cfg.get("auto_port").and_then(Value::as_u64).unwrap_or(AUTO_PORT);
        let low = url.to_lowercase();
        if low.contains(&format!("127.0.0.1:{port}")) || low.contains(&format!("localhost:{port}")) {
            cmd.env_remove("ANTHROPIC_BASE_URL");
        }
    }
    cmd.env("WISPLY_JOB", id).env(SHORT_CACHE.0, SHORT_CACHE.1);
}

fn num(v: &Value) -> u64 {
    v.as_u64().unwrap_or(0)
}

/// Reads one event of either app's stream.
pub fn read_event(seen: &mut Seen, event: &Value) {
    let kind = event["type"].as_str().unwrap_or_default();
    match kind {
        "assistant" => {
            for block in event["message"]["content"].as_array().into_iter().flatten() {
                if block["type"] == "tool_use" {
                    seen.steps += 1;
                    if let Some(line) = block["input"]["command"].as_str() {
                        seen.bash.push(line.to_string());
                    }
                }
            }
        }
        "result" => {
            seen.answer = event["result"].as_str().unwrap_or_default().to_string();
            seen.cost = event["total_cost_usd"].as_f64().unwrap_or(0.0);
            seen.turns = u32::try_from(num(&event["num_turns"])).unwrap_or(u32::MAX);
            let usage = &event["usage"];
            seen.input = num(&usage["input_tokens"]);
            seen.written = num(&usage["cache_creation_input_tokens"]);
            seen.read = num(&usage["cache_read_input_tokens"]);
            seen.output = num(&usage["output_tokens"]);
            if event["is_error"] == true {
                seen.error = event["subtype"].as_str().unwrap_or("error").to_string();
            }
        }
        "item.started" | "item.updated" | "item.completed" => {
            let item = &event["item"];
            let (what, id) = (item["type"].as_str().unwrap_or_default(), item["id"].as_str().unwrap_or_default());
            if what == "agent_message" {
                if kind == "item.completed" {
                    seen.answer = item["text"].as_str().unwrap_or_default().to_string();
                }
            } else if !["reasoning", "todo_list", "error"].contains(&what)
                && !id.is_empty()
                && !seen.ids.iter().any(|i| i == id)
            {
                seen.ids.push(id.to_string());
                seen.steps += 1;
                if let Some(line) = item["command"].as_str() {
                    seen.bash.push(line.to_string());
                }
                for change in item["changes"].as_array().into_iter().flatten() {
                    if let Some(path) = change["path"].as_str() {
                        seen.bash.push(path.to_string());
                    }
                }
            }
        }
        "turn.completed" => {
            let usage = &event["usage"];
            seen.input += num(&usage["input_tokens"]).saturating_sub(num(&usage["cached_input_tokens"]));
            seen.read += num(&usage["cached_input_tokens"]);
            seen.output += num(&usage["output_tokens"]);
            seen.turns += 1;
        }
        "turn.failed" | "error" => {
            let text = event["error"]["message"].as_str().or_else(|| event["message"].as_str()).unwrap_or("error");
            seen.error = text.chars().take(200).collect();
        }
        _ => {}
    }
}

fn last_line(path: &Path) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(200).collect()
}

type Started = (Child, Arc<Mutex<Seen>>, mpsc::Receiver<()>);

fn start(home: &Path, job: &Job, by: &str, exe: &Path, retry: Option<&str>) -> Result<Started, String> {
    let jobdir = store::dir(home, &job.id);
    let (mut cmd, input) = if by == "codex" {
        (codex(job, exe), format!("{}\n\n{}", answer::rules(job), answer::task(job, retry)))
    } else {
        (claude(home, job, exe, by)?, answer::task(job, retry))
    };
    clean_env(home, &mut cmd, &job.id);
    let err = File::create(jobdir.join("helper.err")).map(Stdio::from).unwrap_or_else(|_| Stdio::null());
    cmd.current_dir(&job.dir).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(err);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    crate::v2::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("could not start {} ({e})", exe.display()))?;
    if let Some(mut pipe) = child.stdin.take() {
        thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
    }
    let seen = Arc::new(Mutex::new(Seen::default()));
    let (sent, drained) = mpsc::channel::<()>();
    if let Some(out) = child.stdout.take() {
        let (seen, path) = (Arc::clone(&seen), jobdir.join("log.jsonl"));
        thread::spawn(move || {
            let mut log = OpenOptions::new().create(true).append(true).open(path).ok();
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if let Some(file) = log.as_mut() {
                    let _ = writeln!(file, "{line}");
                }
                if let (Ok(event), Ok(mut seen)) = (serde_json::from_str::<Value>(&line), seen.lock()) {
                    read_event(&mut seen, &event);
                }
            }
            let _ = sent.send(());
        });
    }
    Ok((child, seen, drained))
}

fn wait(child: &mut Child, job: &Job, started: Instant, seen: &Mutex<Seen>, flags: &Flags) -> &'static str {
    let deadline = started + Duration::from_secs(job.timeout_s);
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return "answered",
            Err(_) => return "error",
            Ok(None) => {}
        }
        if flags.stop.load(Ordering::Relaxed) {
            return "stopped";
        }
        if flags.busy.load(Ordering::Relaxed) {
            return "busy";
        }
        if Instant::now() >= deadline {
            return "time";
        }
        if seen.lock().map_or(0, |s| s.steps) > job.steps + OVERRUN {
            return "steps";
        }
        thread::sleep(POLL);
    }
}

fn ending(job: &Job, end: &str, code: i32, seen: &Seen, said: &Answer, err: &Path) -> (&'static str, String) {
    match end {
        "answered" if seen.answer.trim().is_empty() => {
            let last = if seen.error.is_empty() { last_line(err) } else { seen.error.clone() };
            ("error", format!("the helper ended without an answer (exit {code}): {last}"))
        }
        "answered" if !answer::none(&said.needs_go) => ("needs-go", said.needs_go.clone()),
        "answered" => ("answered", String::new()),
        "time" => ("time", format!("the helper ran out of time ({} min)", job.timeout_s / 60)),
        "steps" => ("steps", format!("the helper went past its {} steps", job.steps)),
        "stopped" => ("stopped", "stopped on request".into()),
        "busy" => ("busy", "the PC got busy".into()),
        _ => ("error", "could not wait for the helper".into()),
    }
}

/// Runs one try and waits for it; never takes longer than the job's time limit.
pub fn run(home: &Path, job: &Job, by: &str, exe: &Path, retry: Option<&str>, flags: &Flags) -> Run {
    let started = Instant::now();
    let jobdir = store::dir(home, &job.id);
    let _ = fs::remove_file(jobdir.join("steps"));
    let (mut child, seen, drained) = match start(home, job, by, exe, retry) {
        Ok(parts) => parts,
        Err(why) => {
            let tried = Try { by: by.to_string(), end: "error".into(), why, ..Try::default() };
            return Run { tried, said: Answer::default(), bash: Vec::new() };
        }
    };
    let end = wait(&mut child, job, started, &seen, flags);
    if end != "answered" {
        shell::kill_tree(child.id());
    }
    let code = child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
    let _ = drained.recv_timeout(DRAIN);
    let seen = seen.lock().map(|s| s.clone()).unwrap_or_default();
    let said = answer::parse(&seen.answer);
    let (end, why) = ending(job, end, code, &seen, &said, &jobdir.join("helper.err"));
    let tried = Try {
        by: by.to_string(),
        steps: seen.steps,
        secs: started.elapsed().as_secs(),
        cost: seen.cost,
        tokens: seen.input + seen.written + seen.read + seen.output,
        kept_out: answer::kept_out(seen.input, seen.written, seen.output),
        turns: if by == "codex" { seen.turns.max(seen.steps + 1) } else { seen.turns.max(1) },
        end: end.into(),
        why,
        answer: said.result.clone(),
    };
    Run { tried, said, bash: seen.bash }
}
