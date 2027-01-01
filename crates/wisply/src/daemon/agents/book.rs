//! What Wisply knows of the sessions on the direct way, kept in `direct.json`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_core::Fail;

use super::board::{now, safe_id};
use super::transcript::path_of;

const FILE: &str = "direct.json";
pub const NAME_MAX: usize = 60;
/// A session without a talk is forgotten after a day.
const EMPTY_S: i64 = 24 * 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Known {
    pub sid: String,
    pub dir: String,
    pub name: String,
    pub model: String,
    pub effort: String,
    pub mode: String,
    pub ultra: bool,
    /// When it began, in seconds.
    pub started: i64,
    /// Its last process.
    pub pid: u32,
    /// The talk it branched off, until it has one of its own.
    pub from: String,
    /// More flags its process starts with, from before it came here.
    pub more: Vec<String>,
    /// Whose session it is: "" for Claude, else the id from the table in `ais`.
    pub ai: String,
    /// With which login, "" for the main one.
    pub account: String,
    /// It began with another login than the one it has now.
    pub moved: bool,
    /// The id of the talk at the other program.
    pub talk: String,
    /// When its last process began, to know it again behind its number.
    pub born: u64,
    /// The context in tokens, as the other program tells it.
    pub used: i64,
    /// Something was said in it.
    pub talked: bool,
}

type Book = BTreeMap<String, Known>;

static BOOK: Mutex<Option<Book>> = Mutex::new(None);

fn file() -> PathBuf {
    wisply_proto::home().join("agents").join(FILE)
}

/// Reads or changes what is known; a change is written down at once.
pub fn book<T>(run: impl FnOnce(&mut Book) -> T) -> T {
    let mut guard = BOOK.lock().unwrap_or_else(PoisonError::into_inner);
    let known = guard.get_or_insert_with(|| {
        let text = fs::read_to_string(file()).unwrap_or_default();
        let mut known: Book = serde_json::from_str(&text).unwrap_or_default();
        let old = |k: &Known| now() - k.started > EMPTY_S;
        let kept = |k: &Known| (!k.ai.is_empty() && k.talked) || !old(k) || path_of(&k.sid).is_some();
        known.retain(|id, k| safe_id(id) && kept(k));
        known
    });
    let before = known.clone();
    let out = run(known);
    if *known != before {
        let text = serde_json::to_string_pretty(known).unwrap_or_default();
        let _ = fs::create_dir_all(file().parent().unwrap_or(Path::new(".")));
        let _ = wisply_core::save(file(), text);
    }
    out
}

pub fn change(id: &str, edit: impl FnOnce(&mut Known)) {
    book(|b| {
        if let Some(k) = b.get_mut(id) {
            edit(k);
        }
    });
}

pub fn known(id: &str) -> Option<Known> {
    book(|b| b.get(id).cloned())
}

pub fn get(id: &str) -> Result<Known, Fail> {
    known(id).ok_or_else(|| Fail::new(format!("no session '{id}'")))
}

pub fn has(id: &str) -> bool {
    book(|b| b.contains_key(id))
}

pub fn id_of(sid: &str) -> Option<String> {
    book(|b| b.iter().find(|(_, k)| k.sid == sid).map(|(id, _)| id.clone()))
}

/// If this session has nothing of its own yet, since it is a branch without a message.
pub fn branch(sid: &str) -> bool {
    book(|b| b.values().any(|k| k.sid == sid && !k.from.is_empty()))
}

/// Takes over what a session says about itself. True when something the window shows is new.
pub fn learn(id: &str, news: &Value) -> bool {
    let new = |key: &str, old: &str| news[key].as_str().filter(|v| !v.is_empty() && *v != old).map(String::from);
    book(|b| {
        let Some(k) = b.get_mut(id) else { return false };
        let (sid, mode) = (new("sid", &k.sid).filter(|s| safe_id(s)), new("mode", &k.mode));
        let changed = sid.is_some() || mode.is_some();
        k.mode = mode.unwrap_or_else(|| k.mode.clone());
        k.sid = sid.unwrap_or_else(|| k.sid.clone());
        if news["sid"].is_string() {
            k.from.clear();
        }
        changed
    })
}

pub fn label(name: &str, max: usize) -> String {
    let clean: String = name.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

pub fn add(k: Known) -> String {
    let id = k.sid[..8].to_string();
    book(|b| b.insert(id.clone(), k));
    id
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_one_clean_line() {
        assert_eq!(label(" a\nb\t c ", 4), "a b ");
    }

    #[test]
    fn a_book_from_before_other_ais_is_one_of_claude() {
        let old = r#"{"aa11":{"sid":"s1","dir":"d","name":"n","model":"haiku","effort":"","mode":"plan","ultra":false,
            "started":5,"pid":7,"from":"","more":[]}}"#;
        let book: Book = serde_json::from_str(old).unwrap();
        let k = &book["aa11"];
        assert_eq!((k.sid.as_str(), k.mode.as_str(), k.pid), ("s1", "plan", 7));
        assert!(k.ai.is_empty() && k.talk.is_empty() && !k.talked && (k.born, k.used) == (0, 0));
    }
}
