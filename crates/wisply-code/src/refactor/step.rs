//! Writes the files of one change, all or none of them, and takes it back.

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::No;
use crate::index::slug;

/// So many changes can be taken back.
const KEPT: usize = 5;

/// A file before and after; `None`: there is no such file.
#[derive(Debug, Clone, PartialEq)]
pub struct Change {
    pub path: String,
    pub before: Option<String>,
    pub after: Option<String>,
}

fn now(root: &Path, path: &str) -> Option<String> {
    fs::read(root.join(path)).ok().and_then(|raw| String::from_utf8(raw).ok())
}

/// Writes next to the file first, so a full disk never leaves half a file.
fn prepare(target: &Path, text: &str) -> Result<PathBuf, String> {
    if let Some(dir) = target.parent() {
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    let name = target.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let temp = target.with_file_name(format!(".{name}.wisply-new"));
    let done = fs::write(&temp, text).and_then(|()| match fs::metadata(target) {
        Ok(old) => fs::set_permissions(&temp, old.permissions()),
        Err(_) => Ok(()),
    });
    match done {
        Ok(()) => Ok(temp),
        Err(e) => {
            let _ = fs::remove_file(&temp);
            Err(e.to_string())
        }
    }
}

fn put(target: &Path, temp: Option<&PathBuf>) -> Result<(), String> {
    match temp {
        Some(temp) => fs::rename(temp, target).map_err(|e| e.to_string()),
        None if target.exists() => fs::remove_file(target).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}

fn write(root: &Path, changes: &[Change]) -> Result<(), No> {
    if let Some(c) = changes.iter().find(|c| now(root, &c.path) != c.before) {
        return Err(No::new(format!("{} was changed in the meantime, nothing was written", c.path), "run it again"));
    }
    // A link stays a link, its file is changed.
    let target = |c: &Change| fs::canonicalize(root.join(&c.path)).unwrap_or_else(|_| root.join(&c.path));
    let mut temps: Vec<Option<PathBuf>> = Vec::new();
    let clear = |temps: &[Option<PathBuf>]| temps.iter().flatten().for_each(|t| drop(fs::remove_file(t)));
    for c in changes {
        match c.after.as_ref().map(|text| prepare(&target(c), text)).transpose() {
            Ok(temp) => temps.push(temp),
            Err(e) => {
                clear(&temps);
                return Err(No::new(format!("{} cannot be written, nothing was changed: {e}", c.path), ""));
            }
        }
    }
    for (i, c) in changes.iter().enumerate() {
        if let Err(e) = put(&target(c), temps[i].as_ref()) {
            let mut lost = Vec::new();
            for old in &changes[..i] {
                let back = match &old.before {
                    Some(text) => fs::write(target(old), text),
                    None => fs::remove_file(target(old)),
                };
                if back.is_err() {
                    lost.push(old.path.as_str());
                }
            }
            clear(&temps[i..]);
            let state = if lost.is_empty() {
                "nothing was changed".to_string()
            } else {
                format!("these files kept the change: {}", lost.join(", "))
            };
            return Err(No::new(format!("{} cannot be written, {state}: {e}", c.path), ""));
        }
    }
    Ok(())
}

fn shelf(home: &Path, root: &Path) -> PathBuf {
    home.join("code").join("undo").join(slug(root))
}

/// The kept changes of a project by their numbers, the oldest first.
fn kept(dir: &Path) -> Vec<(u64, PathBuf)> {
    let number = |p: &PathBuf| p.file_stem()?.to_str()?.parse().ok();
    let files = fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut all: Vec<(u64, PathBuf)> = files.filter_map(|p| Some((number(&p)?, p))).collect();
    all.sort();
    all
}

/// Writes the changes and keeps what was there before.
pub fn commit(home: &Path, root: &Path, title: &str, changes: &[Change]) -> Result<(), No> {
    write(root, changes)?;
    let dir = shelf(home, root);
    let old = kept(&dir);
    let next = old.last().map_or(1, |(n, _)| n + 1);
    let files: Vec<Value> =
        changes.iter().map(|c| json!({"path": c.path, "before": c.before, "after": c.after})).collect();
    let _ = fs::create_dir_all(&dir);
    let _ = fs::write(dir.join(format!("{next}.json")), json!({"title": title, "files": files}).to_string());
    for (_, path) in old.iter().take((old.len() + 1).saturating_sub(KEPT)) {
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// Takes the last change back, if nobody touched its files since.
pub fn undo(home: &Path, root: &Path) -> Result<String, No> {
    let all = kept(&shelf(home, root));
    let Some((_, path)) = all.last() else {
        return Err(No::new("there is no change to take back in this project", ""));
    };
    let step: Value = fs::read_to_string(path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let text = |v: &Value| v.as_str().map(String::from);
    let changes: Vec<Change> = step["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| Some(Change { path: text(&f["path"])?, before: text(&f["after"]), after: text(&f["before"]) }))
        .collect();
    let touched: Vec<&str> =
        changes.iter().filter(|c| now(root, &c.path) != c.before).map(|c| c.path.as_str()).collect();
    if !touched.is_empty() {
        return Err(No::new(
            format!("changed since then, so nothing was taken back: {}", touched.join(", ")),
            "git diff shows what is there now",
        ));
    }
    write(root, &changes)?;
    let _ = fs::remove_file(path);
    let left = all.len() - 1;
    let more = if left > 0 { format!("; {left} older can be taken back too") } else { String::new() };
    Ok(format!("taken back: {} ({} files{more})", step["title"].as_str().unwrap_or("the last change"), changes.len()))
}
