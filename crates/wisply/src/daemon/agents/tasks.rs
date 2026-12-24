use std::collections::HashSet;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use super::model::{Row, last_folder};

const PROJECTS_MAX: usize = 80;
const TEXT_MAX: usize = 4000;
const NAME_MAX: usize = 60;
const ANSWER_MAX: usize = 2000;

pub struct Start {
    pub dir: String,
    pub text: String,
    pub name: String,
    pub model: String,
    pub effort: String,
}

fn key(dir: &str) -> String {
    dir.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn repos_under(root: &Path) -> Vec<String> {
    let Ok(list) = fs::read_dir(root) else { return Vec::new() };
    let mut out: Vec<String> = list
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join(".git").exists())
        .map(|p| p.display().to_string().replace('\\', "/"))
        .collect();
    out.sort_by_key(|p| p.to_lowercase());
    out
}

pub fn projects(rows: &[Row], roots: &[String]) -> Vec<Value> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut recent: Vec<&Row> = rows.iter().filter(|r| !r.dir.is_empty()).collect();
    recent.sort_by_key(|r| -r.since);
    let found = roots.iter().filter(|r| !r.trim().is_empty()).flat_map(|r| repos_under(Path::new(r.trim())));
    let dirs = recent.iter().map(|r| (r.dir.replace('\\', "/"), true)).chain(found.map(|d| (d, false)));
    for (dir, used) in dirs {
        if out.len() >= PROJECTS_MAX || !Path::new(&dir).is_dir() || !seen.insert(key(&dir)) {
            continue;
        }
        out.push(json!({"dir": dir, "name": last_folder(&dir), "recent": used}));
    }
    out
}

pub fn allowed(list: &[Value], dir: &str) -> Option<String> {
    let want = key(dir);
    list.iter().filter_map(|p| p["dir"].as_str()).find(|d| key(d) == want).map(str::to_string)
}

fn field(v: &Value, k: &str, max: usize) -> String {
    let raw = v[k].as_str().unwrap_or("").trim();
    raw.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect()
}

pub fn parse_start(body: &[u8]) -> Option<Start> {
    let v: Value = serde_json::from_slice(body).ok()?;
    let text = field(&v, "text", TEXT_MAX + 1);
    if text.is_empty() || text.chars().count() > TEXT_MAX {
        return None;
    }
    let dir = field(&v, "dir", 400);
    let name = field(&v, "name", NAME_MAX);
    let name = if name.is_empty() { format!("Handy {}", last_folder(&dir)) } else { name };
    Some(Start { dir, text, name, model: field(&v, "model", 40), effort: field(&v, "effort", 20) })
}

/// An answer from the phone. `step` says which of several questions it was meant for.
#[derive(Debug, PartialEq)]
pub struct Answer {
    pub text: String,
    pub note: String,
    pub step: Option<usize>,
}

pub fn parse_answer(body: &[u8]) -> Option<Answer> {
    let mut v: Value = serde_json::from_slice(body).ok()?;
    if let Some(list) = v["answer"].as_array() {
        let picked: Vec<&str> =
            list.iter().filter_map(Value::as_str).map(str::trim).filter(|s| !s.is_empty()).collect();
        v["answer"] = json!(picked.join(", "));
    }
    let (text, note) = (field(&v, "answer", ANSWER_MAX + 1), field(&v, "note", ANSWER_MAX + 1));
    let fits = |s: &str| s.chars().count() <= ANSWER_MAX;
    let step = v["step"].as_u64().map(|s| s as usize);
    (!text.is_empty() && fits(&text) && fits(&note)).then_some(Answer { text, note, step })
}

#[cfg(test)]
mod tests {
    use super::super::api::fake::row;
    use super::super::model::Status;
    use super::*;

    #[test]
    fn projects_come_from_recent_sessions_and_git_folders_without_twins() {
        let root = std::env::temp_dir().join(format!("wisply-projects-{}", std::process::id()));
        let (a, b, plain) = (root.join("alpha"), root.join("beta"), root.join("plain"));
        for d in [&a, &b, &plain] {
            fs::create_dir_all(d).unwrap();
        }
        fs::create_dir_all(a.join(".git")).unwrap();
        fs::create_dir_all(b.join(".git")).unwrap();
        let mut r = row("aa11", Status::Done);
        r.dir = b.display().to_string();
        let list = projects(&[r], &[root.display().to_string()]);
        let names: Vec<&str> = list.iter().map(|p| p["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["beta", "alpha"]);
        assert_eq!(list[0]["recent"], true);
        assert!(allowed(&list, &a.display().to_string().to_uppercase()).is_some());
        assert!(allowed(&list, &plain.display().to_string()).is_none());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn start_and_answer_bodies_are_checked() {
        let s = parse_start(br#"{"dir":"E:/x","text":" fix it "}"#).unwrap();
        assert_eq!((s.text.as_str(), s.name.as_str()), ("fix it", "Handy x"));
        assert!(parse_start(br#"{"dir":"E:/x","text":"  "}"#).is_none());
        assert!(parse_start(format!(r#"{{"dir":"E:/x","text":"{}"}}"#, "a".repeat(TEXT_MAX + 1)).as_bytes()).is_none());
        let said = |text: &str, note: &str, step| Some(Answer { text: text.into(), note: note.into(), step });
        assert_eq!(parse_answer(br#"{"answer":"ja"}"#), said("ja", "", None));
        assert_eq!(
            parse_answer(br#"{"answer":["Blue"," Red ",""],"note":"both","step":1}"#),
            said("Blue, Red", "both", Some(1))
        );
        assert!(parse_answer(format!(r#"{{"answer":"{}"}}"#, "a".repeat(ANSWER_MAX + 1)).as_bytes()).is_none());
        assert!(parse_answer(b"{}").is_none());
    }
}
