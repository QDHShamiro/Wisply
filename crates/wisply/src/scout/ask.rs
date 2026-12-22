//! One run of the cheap helper: `claude -p` on Haiku with only Read, Glob and Grep, or `codex exec` in its
//! read-only sandbox. The question goes in on stdin at once and the code map's hints after it; the event stream
//! is read for the answer and the cost.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::codemode::shell;
use crate::job::helper::{self, Seen};

const BUDGET_USD: &str = "0.3";
const TOOLS: &str = "Read,Glob,Grep";
const POLL: Duration = Duration::from_millis(100);
const DRAIN: Duration = Duration::from_secs(3);
const ERR_BYTES: u64 = 16 * 1024;
const ERR_CHARS: usize = 300;

/// The helper's rules; the answer shape is what `check::verify` reads.
pub const RULES: &str = "You are a code scout. Another AI asked a question about the code in the current folder. \
Find the exact places fast and answer with as little text as possible.

Rules:
- At most 3 search turns, then answer. Turn 1: at least 4 different searches at once as parallel tool calls (Grep \
with several word variants, Glob for file names). Later turns: all useful calls at once, up to 8 (more Greps, Read \
of the most likely line ranges).
- Code map hints, when given, are names that matched the question; check them, they can be wrong or incomplete.
- Read only line ranges (offset and limit), never whole big files.
- Precision over completeness: a wrong place is worse than a missing one. Never guess a line number; report only \
lines you saw.
- Paths relative to the current folder, forward slashes.
- Never change anything; only read.
- The asker gets the code of the first place and its callers. For one function give its whole range.
- When the question asks when, how often, from what limit or on what condition something happens, the first place is \
the one that decides (the check, often in the caller), before the function that does the work. The line with that \
check and the line that sets the limit's value are key lines.
- MISSING is only for a part of the question that has no place in your answer. Function bodies, callers or \
details you did not read are not missing. Most answers end with MISSING: none.

Answer in exactly this format and nothing else:
ANSWER: <1-2 sentences that answer the question>
PLACES:
<path>:<start>-<end>  <what is there, max 12 words>
(max 6 places, most important first)
KEY LINES:
<path>:<line>: <the exact code line>
(max 8 lines)
MISSING: none";

/// How one run ended.
pub struct Got {
    pub by: &'static str,
    pub seen: Seen,
    pub ms: u64,
}

/// The code map hints, as they follow the question.
fn hint_text(hints: &[String]) -> String {
    if hints.is_empty() { String::new() } else { format!("\n\nCode map hints:\n{}", hints.join("\n")) }
}

/// Writes the question at once, so the helper never gives up on its input, and then what comes over the
/// channel. The helper starts to work when the sender is gone.
pub(super) fn feed<W: Write + Send + 'static>(mut pipe: W, question: String) -> mpsc::Sender<String> {
    let (tell, told) = mpsc::channel::<String>();
    thread::spawn(move || {
        for part in std::iter::once(question).chain(told) {
            if pipe.write_all(part.as_bytes()).and_then(|()| pipe.flush()).is_err() {
                return;
            }
        }
    });
    tell
}

fn command(by: &str, exe: &Path, root: &Path) -> Command {
    let mut cmd = Command::new(exe);
    if by == "codex" {
        cmd.args(["exec", "--json", "--skip-git-repo-check", "--ephemeral", "-s", "read-only"])
            .args(["-c", "model_reasoning_effort=\"low\"", "-C"])
            .arg(root)
            .arg("-");
    } else {
        cmd.args(["-p", "--model", "haiku", "--effort", "low", "--output-format", "stream-json", "--verbose"])
            .args(["--setting-sources", "project", "--strict-mcp-config", "--no-session-persistence"])
            .args(["--permission-mode", "dontAsk", "--max-budget-usd", BUDGET_USD])
            .args(["--tools", TOOLS, "--allowedTools", TOOLS, "--system-prompt", RULES]);
    }
    cmd
}

fn last_line(text: &str) -> String {
    text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or_default().chars().take(ERR_CHARS).collect()
}

struct Live {
    child: Child,
    input: Option<mpsc::Sender<String>>,
    seen: Arc<Mutex<Seen>>,
    err: Arc<Mutex<String>>,
    /// One message from each reader once its pipe is closed.
    done: mpsc::Receiver<()>,
}

fn reader<R: Read + Send + 'static>(pipe: Option<R>, sent: mpsc::Sender<()>, work: impl FnOnce(R) + Send + 'static) {
    thread::spawn(move || {
        if let Some(pipe) = pipe {
            work(pipe);
        }
        let _ = sent.send(());
    });
}

fn start(home: &Path, root: &Path, by: &'static str, exe: &Path, question: &str) -> Result<Live, String> {
    let mut cmd = command(by, exe, root);
    helper::clean_env(home, &mut cmd, "scout");
    cmd.env("WISPLY_SCOUT", "1");
    cmd.current_dir(root).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    crate::v2::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| format!("could not start {} ({e})", exe.display()))?;
    let rules = if by == "codex" { format!("{RULES}\n\n") } else { String::new() };
    let input = child.stdin.take().map(|pipe| feed(pipe, format!("{rules}Question: {}", question.trim())));
    let (seen, err) = (Arc::new(Mutex::new(Seen::default())), Arc::new(Mutex::new(String::new())));
    let (sent, done) = mpsc::channel::<()>();
    let to = Arc::clone(&seen);
    reader(child.stdout.take(), sent.clone(), move |out| {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if let (Ok(event), Ok(mut seen)) = (serde_json::from_str::<Value>(&line), to.lock()) {
                helper::read_event(&mut seen, &event);
            }
        }
    });
    let to = Arc::clone(&err);
    reader(child.stderr.take(), sent, move |pipe| {
        let mut text = String::new();
        let _ = pipe.take(ERR_BYTES).read_to_string(&mut text);
        if let Ok(mut e) = to.lock() {
            *e = text;
        }
    });
    Ok(Live { child, input, seen, err, done })
}

fn wait(child: &mut Child, deadline: Instant) -> &'static str {
    loop {
        match child.try_wait() {
            Ok(Some(_)) => return "answered",
            Err(_) => return "error",
            Ok(None) if Instant::now() >= deadline => return "time",
            Ok(None) => thread::sleep(POLL),
        }
    }
}

/// Runs the helper in `root` and waits at most `limit`; an error says why there is no answer. The helper starts
/// up while `hints` asks the code map.
pub fn run(
    home: &Path,
    root: &Path,
    with: &str,
    question: &str,
    hints: impl FnOnce() -> Vec<String>,
    limit: Duration,
) -> Result<Got, String> {
    let (by, exe) = helper::app(with)?;
    let started = Instant::now();
    let mut live = start(home, root, by, &exe, question)?;
    if let Some(input) = live.input.take() {
        let _ = input.send(hint_text(&hints()));
    }
    let end = wait(&mut live.child, started + limit);
    if end != "answered" {
        shell::kill_tree(live.child.id());
    }
    let code = live.child.wait().ok().and_then(|s| s.code()).unwrap_or(1);
    for _ in 0..2 {
        let _ = live.done.recv_timeout(DRAIN);
    }
    let seen = live.seen.lock().map(|s| s.clone()).unwrap_or_default();
    let ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match end {
        "time" => Err(format!("the {by} helper ran out of time ({} s)", limit.as_secs())),
        "error" => Err(format!("could not wait for the {by} helper")),
        _ if seen.answer.trim().is_empty() => {
            let said = live.err.lock().map(|e| last_line(&e)).unwrap_or_default();
            let why = if seen.error.is_empty() { said } else { seen.error.clone() };
            Err(format!("the {by} helper ended without an answer (exit {code}): {why}"))
        }
        _ => Ok(Got { by, seen, ms }),
    }
}
