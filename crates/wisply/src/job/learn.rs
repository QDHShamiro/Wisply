//! A job that passed with a REPEAT command becomes a kit tool named `job-*` with a `job.json` beside it. The
//! next job with the same folder, the same check and a similar task runs that tool first, without AI; a
//! learned tool that fails once is removed.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::guard;
use super::store::Job;
use crate::codemode::shell::{self, Kind};
use crate::kit;

const SIDECAR: &str = "job.json";
const SIMILAR: f64 = 0.5;
const LINE_MAX: usize = 400;
const NAME_ROOM: usize = 37;
const STOP: [&str; 16] =
    ["the", "and", "for", "with", "in", "to", "of", "an", "on", "it", "mit", "und", "der", "die", "das", "im"];

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Learned {
    pub check: String,
    pub done: Vec<String>,
    pub words: Vec<String>,
    pub cwd: String,
    pub passes: u32,
    pub from: String,
}

pub fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for w in text.to_lowercase().split(|c: char| !c.is_alphanumeric()) {
        if w.chars().count() >= 2 && !STOP.contains(&w) && !out.iter().any(|o| o == w) {
            out.push(w.to_string());
        }
    }
    out
}

pub fn jaccard(a: &[String], b: &[String]) -> f64 {
    let both = a.iter().filter(|w| b.contains(w)).count();
    let any = a.len() + b.len() - both;
    if any == 0 { 0.0 } else { both as f64 / any as f64 }
}

fn same_line(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

/// The learned tool for this job, if one fits: same folder, same check, a similar task.
pub fn find(home: &Path, job: &Job) -> Option<(String, Learned)> {
    let check = job.check.as_deref()?;
    let mine = words(&job.task);
    let mut best: Option<(f64, String, Learned)> = None;
    for entry in fs::read_dir(kit::root(home)).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some(learned) = name.starts_with("job-").then(|| read(home, &name)).flatten() else { continue };
        if guard::norm(&learned.cwd) != guard::norm(&job.dir) || !same_line(&learned.check, check) {
            continue;
        }
        let score = jaccard(&mine, &learned.words);
        if score >= SIMILAR && best.as_ref().is_none_or(|(s, _, _)| score > *s) {
            best = Some((score, name, learned));
        }
    }
    best.map(|(_, name, learned)| (name, learned))
}

pub fn read(home: &Path, name: &str) -> Option<Learned> {
    serde_json::from_str(&fs::read_to_string(kit::root(home).join(name).join(SIDECAR)).ok()?).ok()
}

pub fn write(home: &Path, name: &str, learned: &Learned) {
    let body = serde_json::to_vec_pretty(learned).unwrap_or_default();
    let _ = wisply_core::save(kit::root(home).join(name).join(SIDECAR), body);
}

/// Removes a learned tool; tools the user made by hand (no `job.json`) are never touched.
pub fn forget(home: &Path, name: &str) -> bool {
    name.starts_with("job-") && read(home, name).is_some() && kit::remove(home, &[name.to_string()]).is_ok()
}

fn ascii(word: &str) -> String {
    let mut out = String::new();
    for c in word.to_lowercase().chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

pub fn slug(task: &str) -> String {
    let mut name = String::from("job");
    for word in task.split_whitespace().map(ascii).filter(|w| !w.is_empty()).take(4) {
        if name.len() + 1 + word.len() > NAME_ROOM {
            break;
        }
        name.push('-');
        name.push_str(&word);
    }
    if name == "job" {
        name.push_str("-task");
    }
    name
}

/// The REPEAT line as it would be saved, or why it is not saved.
pub fn plain(repeat: &str) -> Result<String, String> {
    let line = repeat.trim().trim_matches('`').trim();
    if line.is_empty() || ["none", "no", "-", "n/a"].contains(&line.to_lowercase().as_str()) {
        return Err("no repeat command".into());
    }
    if line.contains('{') || line.contains('\n') || line.chars().count() > LINE_MAX {
        return Err("the repeat command is not a plain one-liner".into());
    }
    if crate::risk::of(line).is_some() || guard::bash(line).is_some() {
        return Err("the repeat command would need a go".into());
    }
    Ok(line.to_string())
}

/// Saves the REPEAT line of a passed job as a kit tool; gives the tool name.
pub fn learn(home: &Path, job: &Job, repeat: &str) -> Result<String, String> {
    let line = plain(repeat)?;
    let check = job.check.clone().ok_or("the job had no check")?;
    let found = shell::find();
    let mut run = vec![found.path.to_string_lossy().into_owned()];
    if found.kind == Kind::Power {
        run.extend(["-NoProfile".to_string(), "-Command".to_string(), line]);
    } else {
        run.extend(["-c".to_string(), line]);
    }
    let base = slug(&job.task);
    let mut pick = None;
    for n in 1..=9 {
        let name = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let taken = kit::root(home).join(&name).join("tool.json").is_file();
        if !taken || read(home, &name).is_some() {
            pick = Some((name, taken));
            break;
        }
    }
    let (name, replace) = pick.ok_or("no free tool name")?;
    let about: String = format!("learned from job {}: {}", job.id, job.task).chars().take(200).collect();
    let mut args = vec![name.clone(), about];
    if replace {
        args.push("--replace".into());
    }
    args.push("--".into());
    args.extend(run);
    kit::add(home, &args).map_err(|f| f.text())?;
    let learned = Learned {
        check,
        done: job.done.clone(),
        words: words(&job.task),
        cwd: job.dir.clone(),
        passes: 1,
        from: job.id.clone(),
    };
    write(home, &name, &learned);
    Ok(name)
}
