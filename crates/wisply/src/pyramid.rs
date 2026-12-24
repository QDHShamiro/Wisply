//! The prompt pyramid in Claude Code: a new build task gets a goal, research, an interview and the
//! user's examples before the first edit, and a check after the last edit. Runs inside `hook post`
//! without the daemon: one small state file per session.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[path = "pyramid/words.rs"]
pub mod words;

const FOLDER: &str = "pyramid";
const KEEP_FOR: Duration = Duration::from_secs(3 * 86_400);
const TASK_FOR: u64 = 3 * 3600;
const SHOW_DONE: u64 = 300;
const TASK_CHARS: usize = 300;
const FILES: usize = 8;

const ARMED: &str = "Wisply prompt pyramid: this is a new build task, so file edits stay locked until you researched it and the user answered.
1 Goal: one line on what the result must achieve (not how) and a pass/fail check (test, command or yes/no list).
2 Research: read the code it touches; `wisply pyramid \"<goal>\"` shows notes, known answers and examples in one call; a library: `wisply docs <library> \"<question>\"`; a new topic: `wisply research \"<question>\"`.
3 Interview: ask what you cannot predict with AskUserQuestion (up to 4 questions, recommended answer first); known answers and what the code shows are decided, not asked.
4 Examples: build to the user's examples; if none fit, ask for one.
Only if goal and check were already agreed with the user earlier in this conversation: `wisply pyramid ok \"<goal> | <check>\"`.";

const STEPS: &str = "Do the pyramid first: 1 goal + pass/fail check, 2 research (Read, Grep, `wisply pyramid \"<goal>\"`), 3 interview with AskUserQuestion (up to 4 questions, recommended answer first), 4 examples (`wisply example`). Only if goal and check were already agreed with the user in this conversation: `wisply pyramid ok \"<goal> | <check>\"`.";

/// What the pyramid of one session knows so far. Steps count the noted tool calls, so an edit and
/// a check in the same second still come in the right order.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    pub task: String,
    pub armed: u64,
    pub researched: bool,
    pub agreed: bool,
    pub goal: String,
    pub check: String,
    pub edits: u64,
    pub step: u64,
    pub edit_at: u64,
    pub check_at: u64,
    pub blocked_at: u64,
    pub done: u64,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Research,
    Interview,
    Build,
    Checked,
}

impl State {
    /// A task armed less than three hours ago and not finished yet.
    pub fn running(&self, now: u64) -> bool {
        self.armed > 0 && self.done == 0 && now.saturating_sub(self.armed) < TASK_FOR
    }

    pub fn phase(&self) -> Phase {
        if !self.researched {
            Phase::Research
        } else if !self.agreed {
            Phase::Interview
        } else if self.checked() {
            Phase::Checked
        } else {
            Phase::Build
        }
    }

    fn checked(&self) -> bool {
        self.edits > 0 && self.check_at > self.edit_at
    }

    fn agree(&mut self, goal: &str, check: &str) {
        self.agreed = true;
        if !goal.is_empty() {
            self.goal = one_line(goal, TASK_CHARS);
        }
        if !check.is_empty() {
            self.check = one_line(check, TASK_CHARS);
        }
    }

    fn edited(&mut self, path: &str) {
        self.step += 1;
        self.edits += 1;
        self.edit_at = self.step;
        let path = path.replace('\\', "/");
        self.files.retain(|f| *f != path);
        self.files.push(path);
        let extra = self.files.len().saturating_sub(FILES);
        self.files.drain(..extra);
    }

    fn tested(&mut self) {
        self.step += 1;
        self.check_at = self.step;
        self.researched = true;
    }

    fn save(&self, file: &Path) {
        if let Ok(text) = serde_json::to_string(self) {
            let _ = wisply_core::save(file, text);
        }
    }
}

/// What `hook post` prints for the pyramid: context for the prompt, or a deny or block that wins.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    Context(String),
    Deny(String),
    Block(String),
}

impl Out {
    pub fn wins(&self) -> bool {
        !matches!(self, Out::Context(_))
    }

    pub fn render(&self) -> String {
        match self {
            Out::Context(text) => text.clone(),
            Out::Deny(reason) => json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": reason}})
            .to_string(),
            Out::Block(reason) => json!({"decision": "block", "reason": reason}).to_string(),
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn folder(root: &Path) -> PathBuf {
    root.join(FOLDER)
}

fn state_file(root: &Path, sid: &str) -> PathBuf {
    folder(root).join(format!("s-{:016x}.json", crate::hook::fnv(&[sid])))
}

/// The pyramid of a session, if one was ever armed in it.
pub fn open(root: &Path, sid: &str) -> Option<State> {
    let raw = fs::read(state_file(root, sid)).ok()?;
    serde_json::from_slice(&raw).ok()
}

fn tidy(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for e in entries.flatten() {
        let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|t| now.duration_since(t).ok());
        if old.is_some_and(|age| age > KEEP_FOR) {
            let _ = fs::remove_file(e.path());
        }
    }
}

fn one_line(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(max).collect()
}

/// Off by `wisply config pyramid off` or `WISPLY_PYRAMID=off`.
fn enabled(root: &Path) -> bool {
    if env::var("WISPLY_PYRAMID").is_ok_and(|v| v.trim().eq_ignore_ascii_case("off")) {
        return false;
    }
    let Ok(raw) = fs::read(root.join("config.json")) else { return true };
    let Ok(cfg) = serde_json::from_slice::<Value>(&raw) else { return true };
    match &cfg["pyramid"] {
        Value::Bool(on) => *on,
        Value::String(s) => !matches!(s.trim().to_lowercase().as_str(), "off" | "no" | "false" | "0"),
        Value::Number(n) => n.as_u64() != Some(0),
        _ => true,
    }
}

/// Someone reads along: `claude -p`, the SDK and background agents run with nobody to answer.
/// `WISPLY_PYRAMID=gate` arms it anyway, for tests.
fn attended() -> bool {
    match env::var("WISPLY_PYRAMID").map(|v| v.trim().to_lowercase()).as_deref() {
        Ok("off") => return false,
        Ok("gate") => return true,
        _ => {}
    }
    match env::var("CLAUDE_CODE_SESSION_ATTENDED") {
        Ok(v) => v.trim() == "1" || v.trim().eq_ignore_ascii_case("true"),
        Err(_) => env::var("CLAUDE_CODE_ENTRYPOINT").is_ok_and(|e| !e.is_empty() && !e.starts_with("sdk")),
    }
}

/// The pyramid's answer to a hook event other than PostToolUse.
pub fn event(root: &Path, event: &Value) -> Option<Out> {
    let sid = event["session_id"].as_str().filter(|s| !s.is_empty())?;
    let time = now();
    match event["hook_event_name"].as_str()? {
        "UserPromptSubmit" => {
            prompt(root, sid, event["prompt"].as_str().unwrap_or_default(), time, || enabled(root) && attended())
        }
        "PreToolUse" => gate(root, sid, event, time, || enabled(root)),
        "Stop" => stop(root, sid, event, time, || enabled(root)),
        _ => None,
    }
}

/// Arms the pyramid for a new build task; while one runs, the next typed prompt is the user's answer.
fn prompt(root: &Path, sid: &str, text: &str, now: u64, armable: impl FnOnce() -> bool) -> Option<Out> {
    if !words::typed(text) {
        return None;
    }
    let file = state_file(root, sid);
    let mut st = open(root, sid).unwrap_or_default();
    if st.running(now) {
        if !st.agreed {
            st.agreed = true;
            st.save(&file);
        }
        return None;
    }
    if !words::build_task(text) || words::skipped(text) || !armable() {
        return None;
    }
    State { task: one_line(text, TASK_CHARS), armed: now, ..State::default() }.save(&file);
    tidy(&folder(root));
    Some(Out::Context(ARMED.to_string()))
}

fn missing(st: &State) -> &'static str {
    match (st.researched, st.agreed) {
        (false, false) => "you looked at the code or docs (step 2) and the user answered your questions (step 3)",
        (false, true) => "you looked at the code or docs (step 2)",
        _ => "the user answered your questions (step 3)",
    }
}

/// Denies edits and writing Bash commands until the task is researched and agreed.
fn gate(root: &Path, sid: &str, event: &Value, now: u64, on: impl FnOnce() -> bool) -> Option<Out> {
    let mut st = open(root, sid)?;
    if !st.running(now) {
        return None;
    }
    let input = &event["tool_input"];
    let tool = event["tool_name"].as_str()?;
    let command = input["command"].as_str().unwrap_or_default();
    // `wisply pyramid ok "<goal> | <check>"; sed -i ...`: the agreement comes with the edit.
    st.agreed |= tool == "Bash" && words::agreed_in(command).is_some();
    // These tools change only a file that was read before, maybe ahead of this task.
    let read = matches!(tool, "Edit" | "MultiEdit" | "NotebookEdit");
    if st.agreed && (st.researched || read) {
        return None;
    }
    let writes = match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => words::edited_path(input).is_none_or(|p| !words::aside(p)),
        "Bash" => words::bash_writes(command),
        _ => false,
    };
    (writes && on()).then(|| {
        Out::Deny(format!(
            "Wisply prompt pyramid: edits are locked for this new build task until {}. {STEPS}",
            missing(&st)
        ))
    })
}

/// Holds the end of the turn once when files changed after the last check.
fn stop(root: &Path, sid: &str, event: &Value, now: u64, on: impl FnOnce() -> bool) -> Option<Out> {
    let mut st = open(root, sid)?;
    if !st.running(now) || !st.agreed || st.edits == 0 {
        return None;
    }
    let file = state_file(root, sid);
    if st.checked() || st.blocked_at == st.edit_at {
        st.done = now;
        st.save(&file);
        return None;
    }
    let asking = event["last_assistant_message"].as_str().is_some_and(|m| m.trim_end().ends_with('?'));
    if event["stop_hook_active"].as_bool() == Some(true) || asking || !on() {
        return None;
    }
    st.blocked_at = st.edit_at;
    st.save(&file);
    let check = if st.check.is_empty() { "the check".to_string() } else { format!("the agreed check ({})", st.check) };
    Some(Out::Block(format!(
        "Wisply prompt pyramid: files changed after the last check. Before you finish, run {check}, or the test, build or command that proves the goal; for a manual check, list yes/no points. Then report pass or fail in one line."
    )))
}

/// Notes what a finished tool call did for the pyramid of its session.
pub fn note(root: &Path, event: &Value) {
    let Some(sid) = event["session_id"].as_str().filter(|s| !s.is_empty()) else { return };
    let Some(mut st) = open(root, sid) else { return };
    if !st.running(now()) {
        return;
    }
    let before = st.clone();
    let input = &event["tool_input"];
    match event["tool_name"].as_str().unwrap_or_default() {
        "Read" | "Grep" | "Glob" | "LS" | "WebSearch" | "WebFetch" | "NotebookRead" | "Agent" | "Task" => {
            st.researched = true;
        }
        "AskUserQuestion" => st.agreed |= words::answered(&event["tool_response"]),
        "ExitPlanMode" => st.agreed = true,
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            if let Some(path) = words::edited_path(input).filter(|p| !words::aside(p)) {
                st.edited(path);
            }
        }
        "Bash" => {
            let command = input["command"].as_str().unwrap_or_default();
            if let Some((goal, check)) = words::agreed_in(command) {
                agree(root, sid, &goal, &check);
                return;
            }
            if words::checks(command, &[&st.check, words::check_in(&st.task)]) {
                st.tested();
            } else if words::looks(command) {
                st.researched = true;
            }
        }
        tool => st.researched |= tool.starts_with("mcp__") && tool.contains("wisply"),
    }
    if st != before {
        st.save(&state_file(root, sid));
    }
}

/// `wisply pyramid ok`: goal and check are agreed for the running task of the session.
pub fn agree(root: &Path, sid: &str, goal: &str, check: &str) -> bool {
    let Some(mut st) = open(root, sid).filter(|st| st.running(now())) else { return false };
    st.agree(goal, check);
    st.save(&state_file(root, sid));
    true
}

pub fn label(phase: Phase, german: bool, ascii: bool) -> &'static str {
    match phase {
        Phase::Research if german => "Recherche",
        Phase::Research => "research",
        Phase::Interview if german => "Interview",
        Phase::Interview => "interview",
        Phase::Build if german => "Bauen",
        Phase::Build => "build",
        Phase::Checked if ascii && german => "geprueft ok",
        Phase::Checked if ascii => "checked ok",
        Phase::Checked if german => "geprüft \u{2713}",
        Phase::Checked => "checked \u{2713}",
    }
}

/// The status line step of the session's pyramid, shown while it runs and briefly once checked.
pub fn step(root: &Path, sid: Option<&str>, now: u64, german: bool, ascii: bool) -> Option<(String, Phase)> {
    let st = open(root, sid.filter(|s| !s.is_empty())?)?;
    let recent = st.done > 0 && now.saturating_sub(st.done) < SHOW_DONE && st.checked();
    if !st.running(now) && !recent {
        return None;
    }
    let mark = if ascii { "^" } else { "\u{25b2}" };
    let phase = st.phase();
    Some((format!("{mark} {}", label(phase, german, ascii)), phase))
}

#[cfg(test)]
#[path = "pyramid/tests.rs"]
mod tests;
