use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::ingest::{Mode, Source};

const DEPTH: usize = 8;

type Pick = fn(&Path) -> Option<(&'static str, Mode)>;

fn ext(path: &Path) -> &str {
    path.extension().and_then(|e| e.to_str()).unwrap_or("")
}

fn claude(path: &Path) -> Option<(&'static str, Mode)> {
    Some(if ext(path) == "jsonl" { ("chat", Mode::Append) } else { ("file", Mode::Snapshot) })
}

fn codex(path: &Path) -> Option<(&'static str, Mode)> {
    (ext(path) == "jsonl").then_some(("chat", Mode::Append))
}

fn gemini(path: &Path) -> Option<(&'static str, Mode)> {
    let chat = path.parent().and_then(|p| p.file_name()).is_some_and(|d| d == "chats");
    (chat && matches!(ext(path), "json" | "jsonl")).then_some(("chat", Mode::Snapshot))
}

fn run(path: &Path) -> Option<(&'static str, Mode)> {
    (ext(path) == "jsonl").then_some(("run", Mode::Append))
}

fn script(path: &Path) -> Option<(&'static str, Mode)> {
    (ext(path) == "json").then_some(("script", Mode::Snapshot))
}

fn result(_: &Path) -> Option<(&'static str, Mode)> {
    Some(("result", Mode::Snapshot))
}

fn walk(dir: &Path, pick: Pick, depth: usize, out: &mut Vec<(SystemTime, Source)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else { continue };
        let path = entry.path();
        if kind.is_dir() {
            if depth > 0 {
                walk(&path, pick, depth - 1, out);
            }
        } else if kind.is_file()
            && let Some((what, mode)) = pick(&path)
        {
            let when = entry.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
            out.push((when, Source { path, kind: what, mode }));
        }
    }
}

pub fn discover(user: Option<&Path>, wisply: &Path) -> Vec<Source> {
    let mut found = Vec::new();
    let mut places: Vec<(PathBuf, Pick)> = vec![
        (wisply.join("runs"), run),
        (wisply.join("routines"), script),
        (wisply.join("out"), result),
        (wisply.join("headroom").join("out"), result),
    ];
    if let Some(user) = user {
        places.push((user.join(".claude").join("projects"), claude));
        places.push((user.join(".codex").join("sessions"), codex));
        places.push((user.join(".gemini").join("tmp"), gemini));
    }
    for (dir, pick) in places {
        walk(&dir, pick, DEPTH, &mut found);
    }
    found.sort_by_key(|(when, _)| *when);
    found.into_iter().map(|(_, source)| source).collect()
}
