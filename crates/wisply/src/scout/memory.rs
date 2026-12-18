//! Answers kept per project and question in `scout/memory/<project>.json`. One counts only while every file
//! it names has the same size and change time as when it was found, so a changed file always asks again.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Map, Value, json};

/// Questions kept per project; the oldest go first.
const KEEP_MAX: usize = 300;

/// The question as a key: lower case, words without their punctuation.
pub fn key(question: &str) -> String {
    question
        .to_lowercase()
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

fn slug(root: &Path) -> String {
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let low = root.to_string_lossy().replace('\\', "/").to_lowercase();
    let hash = low.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{name}-{:08x}", hash >> 32)
}

fn file(home: &Path, root: &Path) -> PathBuf {
    home.join("scout").join("memory").join(format!("{}.json", slug(root)))
}

/// Size and change time (ms) of a project file.
pub fn stamp(root: &Path, path: &str) -> Option<(u64, u64)> {
    let meta = fs::metadata(root.join(path)).ok()?;
    let ms = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_millis();
    Some((meta.len(), u64::try_from(ms).unwrap_or(u64::MAX)))
}

fn load(home: &Path, root: &Path) -> Map<String, Value> {
    fs::read_to_string(file(home, root)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn fresh(root: &Path, entry: &Value) -> bool {
    let Some(files) = entry["files"].as_object().filter(|f| !f.is_empty()) else { return false };
    files.iter().all(|(path, was)| {
        let was = (was[0].as_u64(), was[1].as_u64());
        stamp(root, path).is_some_and(|(len, ms)| was == (Some(len), Some(ms)))
    })
}

/// The kept reply for this question while all its files are unchanged.
pub fn find(home: &Path, root: &Path, question: &str) -> Option<String> {
    let all = load(home, root);
    let entry = all.get(&key(question))?;
    fresh(root, entry).then(|| entry["text"].as_str().map(str::to_string)).flatten()
}

/// The Wisply note made for this question before, to replace it rather than add a second one.
pub fn note_of(home: &Path, root: &Path, question: &str) -> Option<i64> {
    load(home, root).get(&key(question))?["note"].as_i64()
}

/// Keeps a reply with the stamps of its files; without any file that still exists it keeps nothing.
pub fn keep(home: &Path, root: &Path, question: &str, text: &str, files: &[String], note: Option<i64>, now: f64) {
    let stamps: Map<String, Value> =
        files.iter().filter_map(|p| stamp(root, p).map(|(len, ms)| (p.clone(), json!([len, ms])))).collect();
    if stamps.is_empty() {
        return;
    }
    let mut all = load(home, root);
    all.insert(key(question), json!({"text": text, "files": stamps, "at": now, "note": note}));
    if all.len() > KEEP_MAX {
        let mut ages: Vec<(f64, String)> =
            all.iter().map(|(k, v)| (v["at"].as_f64().unwrap_or(0.0), k.clone())).collect();
        ages.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, old) in ages.into_iter().take(all.len() - KEEP_MAX) {
            all.remove(&old);
        }
    }
    let path = file(home, root);
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = wisply_core::save(&path, Value::Object(all).to_string());
}
