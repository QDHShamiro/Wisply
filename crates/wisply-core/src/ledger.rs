//! Day totals per command that outlive log rotation.
//!
//! `log.jsonl` is capped at a few MB and rotated into `log.old.jsonl`, which the next rotation
//! overwrites. Before a file is dropped its rows are folded here, so `wisply tokens all` can still
//! count every day. One entry per day and command: `[ok, fail, n_ok, n_fail, cut, steps]` (n in chars). `steps` are
//! the good runs whose answer a script read: they count as runs, but the AI never saw their text.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::log::STEP;
use crate::stamp_secs;

pub const FILE: &str = "tokens-days.json";
/// Rows of a log file that is being folded. Left over after a crash, it is folded on next use.
pub const FOLDING: &str = "log.fold.jsonl";
/// The window's own calls (wisply_proto::WINDOW_SID) are not model tokens.
const WINDOW_SID: &str = "wisply-ui";
/// Answers with the data of a page, up to 20 MB: only the window and the phone read that, never a model.
const PAGES: &str = "board";

/// Its rows write how long the whole script took.
const SCRIPT: &str = "codemode";
/// 2: the steps of scripts are counted apart.
const VERSION: u64 = 2;

pub type Day = BTreeMap<String, [i64; 6]>;

#[derive(Default, Debug, PartialEq)]
pub struct Ledger {
    pub days: BTreeMap<String, Day>,
    /// Days rebuilt from Claude transcripts instead of the log (estimates).
    pub est: Vec<String>,
    /// Days counted before a row said who read it: what scripts read is in there, or was told apart by its time.
    pub rough: BTreeSet<String>,
}

impl Ledger {
    /// The numbers of this day are about right, not exact.
    pub fn about(&self, day: &str) -> bool {
        self.rough.contains(day) || self.est.iter().any(|d| d == day)
    }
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
    add(days, r, truthy(r.get(STEP)));
}

fn add(days: &mut BTreeMap<String, Day>, r: &Value, step: bool) {
    let (Some(cmd), Some(t)) = (r["cmd"].as_str(), r["t"].as_str()) else { return };
    if cmd.is_empty() || t.len() < 10 || truthy(r.get("x")) || r["sid"] == WINDOW_SID || cmd == PAGES {
        return;
    }
    let ok = r.get("ok").is_none_or(|v| truthy(Some(v)));
    let e = days.entry(t[..10].to_string()).or_default().entry(cmd.to_string()).or_default();
    e[usize::from(!ok)] += 1;
    if step {
        e[5] += i64::from(ok);
        return;
    }
    e[2 + usize::from(!ok)] += int(r.get("n"));
    e[4] += int(r.get("c"));
}

/// When the scripts of each session ran whose steps carry no mark yet: (from, to) in seconds.
fn old_scripts(text: &str, rough: &mut BTreeSet<String>) -> HashMap<String, Vec<(i64, i64)>> {
    let mut out: HashMap<String, Vec<(i64, i64)>> = HashMap::new();
    for line in text.lines().filter(|l| l.contains(SCRIPT)) {
        let Ok(r) = serde_json::from_str::<Value>(line) else { continue };
        let Some(end) = r["t"].as_str().and_then(stamp_secs).filter(|_| r["cmd"] == SCRIPT && r.get(STEP).is_none())
        else {
            continue;
        };
        rough.insert(r["t"].as_str().unwrap_or("")[..10].to_string());
        let sid = r["sid"].as_str().unwrap_or("").to_string();
        out.entry(sid).or_default().push((end - int(r.get("ms")).div_euclid(1000) - 1, end));
    }
    out
}

/// Adds the rows of a log file. Older rows do not say that a script read them: one that ended while a script of the
/// same session ran is taken for its step.
pub fn fold_text(l: &mut Ledger, text: &str) {
    let scripts = old_scripts(text, &mut l.rough);
    for line in text.lines() {
        let Ok(r) = serde_json::from_str::<Value>(line) else { continue };
        let within = || {
            let (Some(ran), Some(at)) =
                (scripts.get(r["sid"].as_str().unwrap_or("")), r["t"].as_str().and_then(stamp_secs))
            else {
                return false;
            };
            r["cmd"] != SCRIPT && ran.iter().any(|(from, to)| (*from..=*to).contains(&at))
        };
        let step = r.get(STEP).map_or_else(within, |mark| truthy(Some(mark)));
        add(&mut l.days, &r, step);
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
                let mut e = [0i64; 6];
                for (i, x) in a.as_array().into_iter().flatten().take(6).enumerate() {
                    e[i] = x.as_i64().unwrap_or(0);
                }
                d.insert(cmd.clone(), e);
            }
        }
    }
    let list = |key: &str| v[key].as_array().into_iter().flatten().filter_map(|d| d.as_str().map(String::from));
    l.est = list("est").collect();
    l.rough = if v["v"] == VERSION {
        list("rough").collect()
    } else {
        l.days.keys().filter(|day| !l.est.contains(day)).cloned().collect()
    };
    l
}

pub fn save(home: &Path, l: &Ledger) -> std::io::Result<()> {
    let v = json!({"v": VERSION, "days": l.days, "est": l.est, "rough": l.rough});
    let tmp = home.join(format!("{FILE}.tmp"));
    fs::write(&tmp, v.to_string())?;
    fs::rename(&tmp, home.join(FILE))
}

/// Folds `log.fold.jsonl` (if any) into the ledger and removes it.
pub fn fold_pending(home: &Path) {
    let path = home.join(FOLDING);
    let Ok(text) = fs::read_to_string(&path) else { return };
    let mut l = load(home);
    fold_text(&mut l, &text);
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
        assert_eq!(l.days["2026-11-01"]["open"], [1, 0, 400, 0, 0, 0]);
        assert_eq!(l.days["2026-11-01"]["click"], [0, 1, 0, 8, 40, 0]);
        assert_eq!(l.days["2026-11-01"].len(), 2);
        fs::write(h.join("log.old.jsonl"), r#"{"t": "2026-11-01 11:00:00", "cmd": "open", "ok": true, "n": 4}"#)
            .unwrap();
        rotate(&h);
        rotate(&h);
        assert_eq!(load(&h).days["2026-11-01"]["open"], [2, 0, 404, 0, 0, 0]);
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn what_a_script_read_is_a_run_but_not_text_for_the_ai() {
        let mut l = Ledger::default();
        let marked = r#"{"t": "2026-12-28 10:00:01", "cmd": "open", "ok": true, "n": 4000, "c": 9, "sid": "a", "in": 1}
{"t": "2026-12-28 10:00:02", "cmd": "open", "ok": true, "n": 40, "sid": "a"}
{"t": "2026-12-28 10:00:03", "cmd": "codemode", "ok": true, "ms": 5000, "n": 8, "c": 70, "sid": "a", "in": 0}"#;
        fold_text(&mut l, marked);
        assert_eq!(l.days["2026-12-28"]["open"], [2, 0, 40, 0, 0, 1]);
        assert_eq!(l.days["2026-12-28"]["codemode"], [1, 0, 8, 0, 70, 0]);
        assert!(!l.about("2026-12-28"));
    }

    #[test]
    fn older_steps_are_known_by_the_time_of_their_script() {
        let mut l = Ledger::default();
        let old = r#"{"t": "2026-12-27 10:00:00", "cmd": "js", "ok": true, "n": 10, "sid": "a"}
{"t": "2026-12-27 10:00:08", "cmd": "js", "ok": true, "n": 4000, "sid": "a"}
{"t": "2026-12-27 10:00:08", "cmd": "js", "ok": true, "n": 100, "sid": "b"}
{"t": "2026-12-27 10:00:09", "cmd": "codemode", "ok": true, "ms": 3000, "n": 8, "sid": "a"}
{"t": "2026-12-27 10:00:20", "cmd": "js", "ok": false, "n": 7, "sid": "a"}"#;
        fold_text(&mut l, old);
        assert_eq!(l.days["2026-12-27"]["js"], [3, 1, 110, 7, 0, 1]);
        assert!(l.about("2026-12-27"));
    }

    #[test]
    fn days_from_before_the_mark_are_only_about_right() {
        let h = home("rough");
        fs::write(
            h.join(FILE),
            r#"{"days": {"2026-11-01": {"open": [1, 0, 4, 0, 0]}, "2026-11-02": {}}, "est": ["2026-11-02"]}"#,
        )
        .unwrap();
        let l = load(&h);
        assert_eq!(l.days["2026-11-01"]["open"], [1, 0, 4, 0, 0, 0]);
        assert_eq!(l.rough, BTreeSet::from(["2026-11-01".to_string()]));
        assert!(l.about("2026-11-01") && l.about("2026-11-02") && !l.about("2026-11-03"));
        save(&h, &l).unwrap();
        assert_eq!(load(&h), l);
        fs::remove_dir_all(&h).unwrap();
    }

    #[test]
    fn a_crash_while_folding_is_finished_later() {
        let h = home("crash");
        fs::write(h.join(FOLDING), r#"{"t": "2026-11-02 10:00:00", "cmd": "tab", "ok": true, "n": 40}"#).unwrap();
        fold_pending(&h);
        assert_eq!(load(&h).days["2026-11-02"]["tab"], [1, 0, 40, 0, 0, 0]);
        assert!(!h.join(FOLDING).exists());
        fs::remove_dir_all(&h).unwrap();
    }
}
