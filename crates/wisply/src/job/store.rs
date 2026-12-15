//! Where a job lives: `home/jobs/<id>/job.json` with its log files, the ledger of finished jobs and the
//! `status.json` the status line and the agents board read.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// A runner that wrote no heartbeat for this long is gone.
pub const LOST_AFTER_S: u64 = 120;
const FINAL: [&str; 5] = ["passed", "failed", "needs-go", "stopped", "lost"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Caller {
    pub sid: String,
    pub context: u64,
    pub model: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Try {
    pub by: String,
    pub steps: u32,
    pub secs: u64,
    pub cost: f64,
    pub tokens: u64,
    pub kept_out: u64,
    pub turns: u32,
    pub end: String,
    pub why: String,
    pub answer: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Job {
    pub id: String,
    pub task: String,
    pub check: Option<String>,
    pub done: Vec<String>,
    pub edit: Vec<String>,
    pub with: String,
    pub model: String,
    pub when: String,
    pub steps: u32,
    pub timeout_s: u64,
    pub dir: String,
    pub caller: Caller,
    pub state: String,
    pub created: u64,
    pub started: u64,
    pub ended: u64,
    pub pid: u32,
    pub tries: Vec<Try>,
    pub why: String,
    pub answer: String,
    pub check_tail: String,
    pub outside: Vec<String>,
    pub note: String,
    pub learned: String,
    pub saved_usd: f64,
    pub helper_usd: f64,
    pub kept_out: u64,
    pub waited_s: u64,
}

impl Job {
    pub fn is_final(&self) -> bool {
        FINAL.contains(&self.state.as_str())
    }
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn root(home: &Path) -> PathBuf {
    home.join("jobs")
}

pub fn dir(home: &Path, id: &str) -> PathBuf {
    root(home).join(id)
}

/// `j7` and the like; anything else is not a job id.
pub fn is_id(text: &str) -> bool {
    text.len() > 1 && text.starts_with('j') && text[1..].bytes().all(|b| b.is_ascii_digit())
}

fn number(id: &str) -> u64 {
    id.get(1..).and_then(|n| n.parse().ok()).unwrap_or(0)
}

/// The next free id; the folder is made here so two starts at once never share one.
pub fn new_id(home: &Path) -> io::Result<(String, PathBuf)> {
    let base = root(home);
    fs::create_dir_all(&base)?;
    let mut next = fs::read_dir(&base)?
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_id(n))
        .map(|n| number(&n))
        .max()
        .unwrap_or(0)
        + 1;
    loop {
        let id = format!("j{next}");
        let path = base.join(&id);
        match fs::create_dir(&path) {
            Ok(()) => return Ok((id, path)),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => next += 1,
            Err(e) => return Err(e),
        }
    }
}

pub fn load(home: &Path, id: &str) -> Option<Job> {
    if !is_id(id) {
        return None;
    }
    let text = fs::read_to_string(dir(home, id).join("job.json")).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save(home: &Path, job: &Job) -> io::Result<()> {
    let body = serde_json::to_vec_pretty(job).unwrap_or_default();
    wisply_core::save(dir(home, &job.id).join("job.json"), body)
}

/// All jobs, newest first; a job whose runner died is marked lost on the way.
pub fn all(home: &Path) -> Vec<Job> {
    let mut ids: Vec<String> = fs::read_dir(root(home))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| is_id(n))
        .collect();
    ids.sort_by_key(|id| std::cmp::Reverse(number(id)));
    ids.iter().filter_map(|id| load(home, id)).map(|job| settle(home, job)).collect()
}

pub fn beat(home: &Path, id: &str) {
    let _ = fs::write(dir(home, id).join("beat"), now().to_string());
}

fn last_beat(home: &Path, job: &Job) -> u64 {
    let beat = fs::read_to_string(dir(home, &job.id).join("beat")).ok().and_then(|t| t.trim().parse().ok());
    beat.unwrap_or(job.created).max(job.created)
}

/// A job that is not over but whose runner stopped beating is lost.
pub fn settle(home: &Path, mut job: Job) -> Job {
    if !job.is_final() && now().saturating_sub(last_beat(home, &job)) > LOST_AFTER_S {
        job.state = "lost".into();
        job.why = "the background runner stopped (PC asleep, restarted or killed)".into();
        job.ended = now();
        let _ = save(home, &job);
        ledger_add(home, &job);
        status(home);
    }
    job
}

pub fn stop_file(home: &Path, id: &str) -> PathBuf {
    dir(home, id).join("stop")
}

pub fn stop_asked(home: &Path, id: &str) -> bool {
    stop_file(home, id).exists()
}

fn today() -> String {
    wisply_core::local_now().chars().take(10).collect()
}

pub fn ledger_add(home: &Path, job: &Job) {
    let by = job.tries.last().map(|t| t.by.clone()).unwrap_or_default();
    let line = json!({
        "id": job.id, "t": now(), "day": today(), "state": job.state, "by": by,
        "saved_usd": job.saved_usd, "helper_usd": job.helper_usd, "kept_out": job.kept_out,
        "secs": job.ended.saturating_sub(job.started), "task": job.task.chars().take(120).collect::<String>(),
    });
    let file = fs::OpenOptions::new().create(true).append(true).open(root(home).join("ledger.jsonl"));
    if let Ok(mut file) = file {
        let _ = writeln!(file, "{line}");
    }
}

pub fn ledger(home: &Path) -> Vec<Value> {
    let text = fs::read_to_string(root(home).join("ledger.jsonl")).unwrap_or_default();
    text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()
}

/// What the status line shows: running and waiting jobs and what jobs saved today.
pub fn status(home: &Path) {
    let jobs: Vec<Job> = fs::read_dir(root(home))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| load(home, &e.file_name().to_string_lossy()))
        .collect();
    let running = jobs.iter().filter(|j| !j.is_final()).count();
    let waiting = jobs.iter().filter(|j| j.state == "needs-go" && now().saturating_sub(j.ended) < 86_400).count();
    let day = today();
    let saved: f64 = ledger(home)
        .iter()
        .filter(|v| v["day"].as_str() == Some(day.as_str()))
        .filter_map(|v| v["saved_usd"].as_f64())
        .filter(|s| *s > 0.0)
        .sum();
    let v = json!({"t": now(), "day": day, "running": running, "waiting": waiting, "saved_today_usd": saved});
    let _ = wisply_core::save(root(home).join("status.json"), v.to_string());
}
