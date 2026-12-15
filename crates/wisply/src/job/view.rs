//! What `wisply job` prints: the end report, one job, the list and the totals.

use std::path::Path;
use std::process::ExitCode;

use serde_json::Value;

use super::store::{self, Job};
use super::{TASK_SHOWN, answer, short, span, usage};

const LIST_DAYS: u64 = 7;
const LIST_MAX: usize = 15;

fn head(job: &Job) -> String {
    let by: Vec<&str> = job.tries.iter().map(|t| t.by.as_str()).collect();
    let mut by = by.join(" → ");
    if by.is_empty() {
        by = "no try".into();
    }
    let last = job.tries.last();
    let mut parts = vec![by];
    if let Some(t) = last.filter(|t| t.steps > 0) {
        parts.push(format!("{} steps", t.steps));
    }
    if job.ended > 0 {
        parts.push(span(job.ended.saturating_sub(job.created.max(job.started)).saturating_sub(job.waited_s)));
    }
    if job.waited_s >= 60 {
        parts.push(format!("waited {} for an idle PC", span(job.waited_s)));
    }
    if let Some(check) = &job.check {
        let ok = if job.check_tail.is_empty() && job.state != "passed" {
            "not run"
        } else if job.state == "passed" {
            "ok"
        } else {
            "see below"
        };
        parts.push(format!("check: {} {ok}", short(check, 40)));
    }
    format!("job {} {} ({})", job.id, job.state, parts.join(", "))
}

/// Dollars for a report; a helper that cost a fraction of a cent does not read as free.
pub(super) fn usd(amount: f64) -> String {
    if amount > 0.0 && amount < 0.01 { "<$0.01".into() } else { format!("${amount:.2}") }
}

fn money(job: &Job) -> Option<String> {
    if job.state != "passed" {
        return (job.helper_usd > 0.0).then(|| format!("helper cost: {}", usd(job.helper_usd)));
    }
    let turns = job.tries.last().map_or(0, |t| t.turns);
    let context = if job.caller.context == 0 { answer::CONTEXT_GUESS } else { job.caller.context };
    let what = format!(
        "{turns} turns at {}k context, {}k tokens kept out of your chat",
        context / 1000,
        job.kept_out.div_ceil(1000)
    );
    Some(if job.saved_usd >= 0.0 {
        format!("saved: ~${:.2} of main-session cost ({what}); helper {}", job.saved_usd, usd(job.helper_usd))
    } else {
        format!("saved: nothing, the helper cost ${:.2} more than it saved ({what})", -job.saved_usd)
    })
}

/// The few lines the caller reads: what happened, the proof, the money, where the log is.
pub(super) fn report(home: &Path, job: &Job) -> String {
    let mut lines = vec![head(job)];
    // A needs-go job ends with its full NEEDS-GO text below; the answer has a cut copy of it.
    let go = job.state == "needs-go";
    lines.extend(job.answer.lines().filter(|l| !(go && l.starts_with("NEEDS-GO:"))).map(String::from));
    if job.state != "passed" && !job.check_tail.is_empty() {
        lines.push("check output (end):".into());
        lines.extend(
            job.check_tail.lines().rev().take(4).collect::<Vec<_>>().into_iter().rev().map(|l| format!("  {l}")),
        );
    }
    if !job.note.is_empty() {
        lines.push(format!("note: {}", job.note));
    }
    if !job.learned.is_empty() {
        lines.push(format!("learned: kit tool {} (the next similar job runs it without AI)", job.learned));
    }
    lines.extend(money(job));
    lines.push(format!("log: {}", store::dir(home, &job.id).display()));
    if job.state != "passed" {
        let why = if job.why.is_empty() { "see the log" } else { job.why.as_str() };
        lines.push(format!("{}: {why}", if go { "NEEDS-GO" } else { "back to you" }));
    }
    lines.join("\n") + "\n"
}

pub(super) fn show(home: &Path, id: &str) -> ExitCode {
    let Some(job) = store::load(home, id).map(|j| store::settle(home, j)) else {
        return usage(&format!("there is no job {id}"));
    };
    if job.is_final() {
        print!("{}", report(home, &job));
    } else {
        println!(
            "job {id} {} for {}: {}",
            job.state,
            span(store::now().saturating_sub(job.created)),
            short(&job.task, TASK_SHOWN)
        );
    }
    println!("task: {}", short(&job.task, 200));
    for (n, t) in job.tries.iter().enumerate() {
        let why = if t.why.is_empty() { String::new() } else { format!(": {}", short(&t.why, 120)) };
        println!("try {}: {} {} ({} steps, {}, ${:.3}){why}", n + 1, t.by, t.end, t.steps, span(t.secs), t.cost);
    }
    let dir = store::dir(home, id);
    let files: Vec<&str> = ["log.jsonl", "check.txt", "kit.txt", "guard.log", "helper.err"]
        .into_iter()
        .filter(|f| dir.join(f).is_file())
        .collect();
    println!("files in {}: {}", dir.display(), files.join(", "));
    ExitCode::SUCCESS
}

pub(super) fn list(home: &Path) -> ExitCode {
    let now = store::now();
    let jobs: Vec<Job> = store::all(home)
        .into_iter()
        .filter(|j| !j.is_final() || now.saturating_sub(j.ended) < LIST_DAYS * 86_400)
        .take(LIST_MAX)
        .collect();
    if jobs.is_empty() {
        println!("no jobs this week; start one: wisply job \"<task>\" --check \"<command>\"");
        return ExitCode::SUCCESS;
    }
    for job in &jobs {
        let when = if job.is_final() { format!("{} ago", span(now.saturating_sub(job.ended))) } else { "now".into() };
        let money = if job.state == "passed" && job.saved_usd > 0.0 {
            format!("  saved ${:.2}", job.saved_usd)
        } else {
            String::new()
        };
        println!("{} {:<9} {:>9}  {}{money}", job.id, job.state, when, short(&job.task, 60));
    }
    ExitCode::SUCCESS
}

pub(super) fn stats(home: &Path) -> ExitCode {
    let rows = store::ledger(home);
    if rows.is_empty() {
        println!("no finished jobs yet");
        return ExitCode::SUCCESS;
    }
    let count = |state: &str| rows.iter().filter(|r| r["state"] == state).count();
    let sum = |key: &str| rows.iter().map(|r| r[key].as_f64().unwrap_or(0.0)).sum::<f64>();
    let kit = rows.iter().filter(|r| r["by"].as_str().is_some_and(|b| b.starts_with("kit"))).count();
    let today = wisply_core::local_now().chars().take(10).collect::<String>();
    let todays: Vec<&Value> = rows.iter().filter(|r| r["day"] == today.as_str()).collect();
    println!(
        "jobs: {} ({} passed, {} failed, {} need a go, {} stopped), {kit} by learned tools",
        rows.len(),
        count("passed"),
        count("failed") + count("lost"),
        count("needs-go"),
        count("stopped")
    );
    println!(
        "saved: ~${:.2} of main-session cost, helpers ${:.2}; {}k tokens kept out of chats",
        sum("saved_usd").max(0.0),
        sum("helper_usd"),
        (sum("kept_out") / 1000.0).round()
    );
    let saved_today: f64 = todays.iter().map(|r| r["saved_usd"].as_f64().unwrap_or(0.0)).sum();
    println!("today: {} jobs, saved ~${:.2}", todays.len(), saved_today.max(0.0));
    ExitCode::SUCCESS
}
