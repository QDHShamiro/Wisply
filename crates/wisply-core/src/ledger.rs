//! Day totals per command that outlive log rotation.
//!
//! `log.jsonl` is capped at a few MB and rotated into `log.old.jsonl`, which the next rotation
//! overwrites. Before a file is dropped its rows are folded here, so `wisply tokens all` can still
//! count every day. One entry per day and command: `[ok, fail, n_ok, n_fail, cut]` (n in chars).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

pub const FILE: &str = "tokens-days.json";
/// Rows of a log file that is being folded. Left over after a crash, it is folded on next use.
pub const FOLDING: &str = "log.fold.jsonl";
/// The window's own calls (wisply_proto::WINDOW_SID) are not model tokens.
const WINDOW_SID: &str = "wisply-ui";
/// Answers with the data of a page, up to 20 MB: only the window and the phone read that, never a model.
const PAGES: &str = "board";

pub type Day = BTreeMap<String, [i64; 5]>;

#[derive(Default, Debug, PartialEq)]
pub struct Ledger {
    pub days: BTreeMap<String, Day>,
    /// Days rebuilt from Claude transcripts instead of the log (estimates).
    pub est: Vec<String>,
}

fn int(v: Option<&Value>) -> i64 {
    v.and_then(|v| v.as_i64().or_else(|| v.as_f64().map(|f| f as i64))).unwrap_or(0)
}

fn truthy(v: Option<&Value>) -> bool {
    match v {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

/// Adds one log row. Test rows and window calls are skipped.
pub fn add_row(days: &mut BTreeMap<String, Day>, r: &Value) {
    let (Some(cmd), Some(t)) = (r["cmd"].as_str(), r["t"].as_str()) else { return };
    if cmd.is_empty() || t.len() < 10 || truthy(r.get("x")) || r["sid"] == WINDOW_SID || cmd == PAGES {
        return;
    }
    let ok = r.get("ok").is_none_or(|v| truthy(Some(v)));
    let e = days.entry(t[..10].to_string()).or_default().entry(cmd.to_string()).or_default();
    let n = int(r.get("n"));
    if ok {
        e[0] += 1;
        e[2] += n;
    } else {
        e[1] += 1;
        e[3] += n;
    }
    e[4] += int(r.get("c"));
}

pub fn fold_text(days: &mut BTreeMap<String, Day>, text: &str) {
    for line in text.lines() {
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            add_row(days, &v);
        }
    }
}

pub fn load(home: &Path) -> Ledger {
    let Ok(raw) = fs::read_to_string(home.join(FILE)) else { return Ledger::default() };
    let Ok(v) = serde_json::from_str::<Value>(&raw) else { return Ledger::default() };
    let mut l = Ledger::default();
    if let Some(days) = v["days"].as_object() {
        for (day, cmds) in days {
            let d = l.days.entry(day.clone()).or_default();
            for (cmd, a) in cmds.as_object().into_iter().flatten().filter(|(cmd, _)| *cmd != PAGES) {
                let mut e = [0i64; 5];
                for (i, x) in a.as_array().into_iter().flatten().take(5).enumerate() {
                    e[i] = x.as_i64().unwrap_or(0);
                }
                d.insert(cmd.clone(), e);
            }
        }
    }
    l.est = v["est"].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(String::from)).collect();
    l
}

pub fn save(home: &Path, l: &Ledger) -> std::io::Result<()> {
    let v = json!({"days": l.days, "est": l.est});
    let tmp = home.join(format!("{FILE}.tmp"));
    fs::write(&tmp, v.to_string())?;
    fs::rename(&tmp, home.join(FILE))
}

/// Folds `log.fold.jsonl` (if any) into the ledger and removes it.
pub fn fold_pending(home: &Path) {
    let path = home.join(FOLDING);
    let Ok(text) = fs::read_to_string(&path) else { return };
    let mut l = load(home);
    fold_text(&mut l.days, &text);
    if save(home, &l).is_ok() {
        let _ = fs::remove_file(&path);
    }
}

/// Called right before `log.jsonl` becomes `log.old.jsonl`: the old file would be lost, so it is
/// moved aside, then folded. A crash in between leaves `log.fold.jsonl`, never a double count.
pub fn rotate(home: &Path) {
    fold_pending(home);
    let old = home.join("log.old.jsonl");
    if old.exists() && fs::rename(&old, home.join(FOLDING)).is_ok() {
        fold_pending(home);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> std::path::PathBuf {
        let h = std::env::temp_dir().join(format!("wisply-ledger-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&h);
        fs::create_dir_all(&h).unwrap();
        h
    }

    #[test]
    fn rotation_keeps_every_day_and_never_counts_twice() {
        let h = home("rot");
        let a = r#"{"t": "2026-11-01 10:00:00", "cmd": "open", "ok": true, "n": 400}
{"t": "2026-11-01 10:00:01", "cmd": "click", "ok": false, "n": 8, "c": 40}
{"t": "2026-11-01 10:00:02", "cmd": "snap", "ok": true, "n": 4, "x": 1}
{"t": "2026-11-01 10:00:03", "cmd": "todo", "ok": true, "n": 4, "sid": "wisply-ui"}"#;
        fs::write(h.join("log.old.jsonl"), a).unwrap();
        rotate(&h);
        assert!(!h.join("log.old.jsonl").exists() && !h.join(FOLDING).exists());
        let l = load(&h);
        assert_eq!(l.days["2026-11-01"]["open"], [1, 0, 400, 0, 0]);
        assert_eq!(l.days["2026-11-01"]["click"], [0, 1, 0, 8, 40]);
        assert_eq!(l.days["2026-11-01"].len(), 2);
        fs::write(h.join("log.old.jsonl"), r#"{"t": "2026-11-01 11:00:00", "cmd": "open", "ok": true, "n": 4}"#)
            .unwrap();
        rotate(&h);
        rotate(&h);
        assert_eq!(load(&h).days["2026-11-01"]["open"], [2, 0, 404, 0, 0]);
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_crash_while_folding_is_finished_later() {
        let h = home("crash");
        fs::write(h.join(FOLDING), r#"{"t": "2026-11-02 10:00:00", "cmd": "tab", "ok": true, "n": 40}"#).unwrap();
        fold_pending(&h);
        assert_eq!(load(&h).days["2026-11-02"]["tab"], [1, 0, 40, 0, 0]);
        assert!(!h.join(FOLDING).exists());
        fs::remove_dir_all(&h).unwrap();
    }
}
