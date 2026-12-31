//! What the setup check knows from one time to the next, in `setup-check.json`: the last result, what the user wants
//! to stay as it is, and what was repaired.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

const FILE: &str = "setup-check.json";
const DONE_MAX: usize = 30;

#[derive(Debug, Default)]
pub struct Kept {
    pub at: u64,
    /// The last result as the window shows it.
    pub result: Value,
    /// What the user wants to stay as it is; it costs no points.
    pub no: BTreeSet<String>,
    /// AI apps of earlier looks. One without Wisply is left alone until the user says yes: maybe they took it out.
    pub known: BTreeSet<String>,
    /// Open questions the user has been told about.
    pub told: BTreeSet<String>,
    pub done: Vec<Value>,
}

fn words(v: &Value, key: &str) -> BTreeSet<String> {
    let list = v.get(key).and_then(Value::as_array).into_iter().flatten();
    list.filter_map(|w| w.as_str().map(str::to_string)).collect()
}

pub fn load(home: &Path) -> Kept {
    let text = fs::read_to_string(home.join(FILE)).unwrap_or_default();
    let v: Value = serde_json::from_str(&text).unwrap_or_default();
    Kept {
        at: v["at"].as_u64().unwrap_or(0),
        result: v["result"].clone(),
        no: words(&v, "no"),
        known: words(&v, "known"),
        told: words(&v, "told"),
        done: v["done"].as_array().cloned().unwrap_or_default(),
    }
}

/// Reads, changes and writes in one go, so that a run in the window and one in the shell do not lose each other's.
pub fn change(home: &Path, with: impl FnOnce(&mut Kept)) -> Result<Kept, String> {
    let mut kept = load(home);
    with(&mut kept);
    let from = kept.done.len().saturating_sub(DONE_MAX);
    kept.done.drain(..from);
    let all = json!({
        "at": kept.at, "result": kept.result, "no": kept.no, "known": kept.known, "told": kept.told, "done": kept.done,
    });
    wisply_core::save(home.join(FILE), all.to_string()).map_err(|e| format!("cannot write {FILE} ({e})"))?;
    Ok(kept)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_comes_back_and_only_the_last_repairs_stay() {
        let home = std::env::temp_dir().join(format!("wisply-score-store-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        assert_eq!((load(&home).at, load(&home).done.len()), (0, 0));
        for n in 0..DONE_MAX + 5 {
            change(&home, |k| {
                k.at = n as u64;
                k.no.insert("space".into());
                k.known.insert("cursor".into());
                k.result = json!({"points": 90});
                k.done.push(json!({"at": n}));
            })
            .unwrap();
        }
        let kept = load(&home);
        assert_eq!((kept.at, kept.done.len(), &kept.done[0]["at"]), (34, DONE_MAX, &json!(5)));
        assert!(kept.no.contains("space") && kept.known.contains("cursor") && kept.told.is_empty());
        assert_eq!(kept.result["points"], 90);
        fs::write(home.join(FILE), "{oops").unwrap();
        assert_eq!(load(&home).at, 0, "a broken file is a new start");
        fs::remove_dir_all(&home).unwrap();
    }
}
