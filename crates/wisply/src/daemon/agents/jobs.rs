//! `wisply job` runs on the agents board: one row per job that is still going or ended within a day.
//! Stop works through the job's stop file; a job takes no replies.

use std::fs;
use std::path::Path;

use wisply_core::Fail;

use super::model::{Row, Status, last_folder};
use super::secret::scrub;
use crate::job::store::{self, Job};

/// The board's session id for job rows, so stop, show and say know where a row came from.
pub const SID: &str = "job";
const RECENT_S: u64 = 86_400;
const TASK_SHOWN: usize = 60;
const LINE_MAX: usize = 200;
const TAIL_MAX: usize = 20;

fn status(job: &Job) -> Status {
    match job.state.as_str() {
        "needs-go" => Status::Waiting,
        "passed" | "stopped" => Status::Done,
        "failed" | "lost" => Status::Error,
        _ => Status::Running,
    }
}

fn steps(home: &Path, id: &str) -> u64 {
    fs::metadata(store::dir(home, id).join("steps")).map_or(0, |m| m.len())
}

fn last_line(home: &Path, job: &Job) -> String {
    let said = job.answer.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let line = match job.state.as_str() {
        "idle-wait" => "waits for an idle PC".to_string(),
        "running" => match steps(home, &job.id) {
            0 => "running".to_string(),
            n => format!("running, {n} steps"),
        },
        _ if !job.why.is_empty() => job.why.clone(),
        _ if !said.is_empty() => said.to_string(),
        state => state.to_string(),
    };
    scrub(&line, LINE_MAX)
}

fn row(home: &Path, job: &Job) -> Row {
    let since = [job.ended, job.started, job.created].into_iter().find(|t| *t > 0).unwrap_or(0);
    let task: String = job.task.chars().take(TASK_SHOWN).collect();
    Row {
        id: job.id.clone(),
        sid: SID.into(),
        ai: String::new(),
        account: String::new(),
        name: format!("job: {task}"),
        dir: job.dir.clone(),
        dir_short: last_folder(&job.dir),
        background: true,
        status: status(job),
        since: i64::try_from(since).unwrap_or(0),
        last_line: last_line(home, job),
        tokens: i64::try_from(job.tries.iter().map(|t| t.tokens).sum::<u64>()).unwrap_or(i64::MAX),
        cost: job.helper_usd,
        context: 0,
        model: job.tries.last().map_or_else(|| job.model.clone(), |t| t.by.clone()),
        effort: String::new(),
        ultracode: false,
        reset_at: None,
    }
}

pub fn is_job(row: &Row) -> bool {
    row.sid == SID
}

/// Jobs that are still going, and those that ended within the last day.
pub fn rows(home: &Path) -> Vec<Row> {
    let now = store::now();
    store::all(home)
        .into_iter()
        .map(|job| store::settle(home, job))
        .filter(|job| !job.is_final() || now.saturating_sub(job.ended) < RECENT_S)
        .map(|job| row(home, &job))
        .collect()
}

pub fn stop(home: &Path, id: &str) -> Result<(), Fail> {
    let job = store::load(home, id).ok_or_else(|| Fail::hint(format!("no job '{id}'"), "wisply job list"))?;
    if job.is_final() {
        return Err(Fail::new(format!("job {id} already ended ({})", job.state)));
    }
    fs::write(store::stop_file(home, id), b"stop").map_err(|e| Fail::new(format!("could not stop job {id} ({e})")))
}

/// What the board shows for a job: its state, the helper's answer, why it ended and the end of the check.
pub fn tail(home: &Path, id: &str) -> Vec<String> {
    let Some(job) = store::load(home, id) else { return Vec::new() };
    let mut out = vec![format!("{}: {}", job.state, job.task)];
    if !job.is_final() && steps(home, id) > 0 {
        out.push(format!("{} tool steps so far", steps(home, id)));
    }
    out.extend(job.answer.lines().map(str::to_string));
    if !job.why.is_empty() {
        out.push(format!("why: {}", job.why));
    }
    out.extend(job.check_tail.lines().map(str::to_string));
    out.iter().map(|l| scrub(l, LINE_MAX)).filter(|l| !l.trim().is_empty()).take(TAIL_MAX).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_states_map_to_board_states() {
        let job = |state: &str| Job { state: state.into(), ..Job::default() };
        assert_eq!(status(&job("idle-wait")), Status::Running);
        assert_eq!(status(&job("needs-go")), Status::Waiting);
        assert_eq!(status(&job("passed")), Status::Done);
        assert_eq!(status(&job("lost")), Status::Error);
    }

    #[test]
    fn rows_skip_old_jobs_and_stop_refuses_ended_ones() {
        let home = std::env::temp_dir().join(format!("wisply-board-jobs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let old = Job { id: "j1".into(), state: "passed".into(), ended: 1, task: "old".into(), ..Job::default() };
        let new =
            Job { id: "j2".into(), state: "failed".into(), ended: store::now(), why: "x".into(), ..Job::default() };
        for job in [&old, &new] {
            fs::create_dir_all(store::dir(&home, &job.id)).unwrap();
            store::save(&home, job).unwrap();
        }
        let rows = rows(&home);
        assert_eq!(rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["j2"]);
        assert!(is_job(&rows[0]) && rows[0].status == Status::Error && rows[0].last_line == "x");
        assert!(stop(&home, "j2").unwrap_err().text().contains("already ended"));
        assert!(stop(&home, "j9").is_err());
        fs::remove_dir_all(&home).unwrap();
    }
}
