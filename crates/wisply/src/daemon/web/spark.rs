//! Spark: a click, hover or type whose words match no control on the page asks Wisply's search model which
//! control means the same ("herunterladen" -> link "Download"). Spark acts only when one control clearly means it
//! and neither the words nor the control send, delete, pay or post; otherwise the miss names the three closest by
//! meaning. A click never waits for the model longer than two seconds.

use std::collections::HashMap;
use std::sync::{Condvar, LazyLock, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::super::Daemon;
use super::super::config::RISK_WORDS;
use super::super::ctx::Ctx;
use super::super::memory::embed;
use super::{call, obj, text_of};

const BUDGET: Duration = Duration::from_millis(2000);
// The page's controls are embedded in the background with these limits and kept, so a miss that runs out of time
// (a cold model, a long page) makes the next miss on the page quick.
const FILL_WAIT: Duration = Duration::from_secs(10);
const FILL_BUDGET: Duration = Duration::from_secs(20);
// Measured on own cases (wording -> control on 15 public pages), the same with a nonsense word, and the same with
// the meant control taken off the page: Spark acts when the closest control leads the second by GAP, scores FLOOR
// and stands LIFT above the mean of the NEAR closest. Against the first 32 controls of the page it acted on 62 of
// 135, against 8 options on 71 of 140, all of them right and on no nonsense word; without the meant control it
// acted on 1 of 135 pages and 4 of 140 sets. The closest three held the meant one in 130 of 135 pages.
const GAP: f32 = 0.06;
const FLOOR: f32 = 0.60;
const LIFT: f32 = 0.20;
const NEAR: usize = 8;
const MOST: usize = 32;
const KEPT: usize = 4000;
const PREFIX: &str =
    "Instruct: Given the words a user says for a link or button, find the one with the same meaning\nQuery: ";
// Spark never guesses on anything that sends, deletes, pays or posts: there it only names the closest controls.
const CAREFUL: &[&str] = &[
    "send",
    "senden",
    "schick",
    "post",
    "publish",
    "veröffentlich",
    "tweet",
    "reply",
    "antwort",
    "share",
    "teilen",
    "delete",
    "lösch",
    "remove",
    "entfern",
    "trash",
    "papierkorb",
    "pay",
    "bezahl",
    "zahlen",
    "buy",
    "kauf",
    "purchase",
    "order",
    "bestell",
    "checkout",
    "kasse",
    "subscri",
    "abonn",
    "kündig",
    "cancel",
    "transfer",
    "überweis",
    "confirm",
    "bestätig",
    "submit",
    "merge",
    "upload",
    "hochlad",
];
const INPUTS: &[&str] = &["textbox", "searchbox", "combobox", "spinbutton", "textarea"];

static CONTROL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*((?:f\d+\.)?e\d+) ([a-z][\w-]*) "((?:[^"\\]|\\.)*)""#).expect("control"));
static SEEN: LazyLock<Mutex<HashMap<String, Vec<f32>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static FILLING: Mutex<bool> = Mutex::new(false);
static DONE: Condvar = Condvar::new();

#[derive(Debug, PartialEq)]
struct Control {
    at: String,
    role: String,
    name: String,
}

impl Control {
    fn label(&self) -> String {
        format!("{} \"{}\"", self.role, self.name)
    }

    fn line(&self) -> String {
        format!("{} {}", self.at, self.label())
    }
}

fn careful(text: &str) -> bool {
    let low = text.to_lowercase();
    CAREFUL.iter().chain(RISK_WORDS).any(|w| low.contains(w))
}

fn fits(cmd: &str, role: &str) -> bool {
    cmd != "type" || INPUTS.contains(&role)
}

fn controls(snap: &str, cmd: &str) -> Vec<Control> {
    let mut seen = Vec::new();
    for m in CONTROL.captures_iter(snap) {
        let c = Control { at: m[1].to_string(), role: m[2].to_string(), name: m[3].replace("\\\"", "\"") };
        if !c.name.trim().is_empty() && fits(cmd, &c.role) && !seen.iter().any(|s: &Control| s.label() == c.label()) {
            seen.push(c);
        }
        if seen.len() == MOST {
            break;
        }
    }
    seen
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

// The controls ranked by meaning, closest first, each with its score.
fn ranked<'a>(said: &[f32], list: &'a [Control], vecs: &HashMap<String, Vec<f32>>) -> Vec<(f32, &'a Control)> {
    let mut out: Vec<(f32, &Control)> =
        list.iter().filter_map(|c| Some((dot(said, vecs.get(&c.label())?), c))).collect();
    out.sort_by(|a, b| b.0.total_cmp(&a.0));
    out
}

// Acts on the closest control only when it clearly means the words and is safe to guess.
fn sure(said: &str, top: &[(f32, &Control)]) -> bool {
    let [(best, c), (next, _), ..] = top else { return false };
    let near = &top[..top.len().min(NEAR)];
    let mean = near.iter().map(|(s, _)| s).sum::<f32>() / near.len() as f32;
    best - next >= GAP && *best >= FLOOR && best - mean >= LIFT && !careful(said) && !careful(&c.name)
}

pub fn missed(fail: &Fail) -> bool {
    fail.msg.contains("nothing matches \"")
}

// The wording's vector and one per control label.
type Vectors = (Vec<f32>, HashMap<String, Vec<f32>>);

// Waits until no other miss embeds, at most `left`: a second miss right after the first reuses its labels instead
// of sending the same ones again.
fn turn(left: Duration) -> bool {
    let end = Instant::now() + left;
    let mut busy = FILLING.lock().unwrap_or_else(PoisonError::into_inner);
    while *busy {
        let Some(wait) = end.checked_duration_since(Instant::now()) else { return false };
        busy = DONE.wait_timeout(busy, wait).unwrap_or_else(PoisonError::into_inner).0;
    }
    *busy = true;
    true
}

fn done() {
    *FILLING.lock().unwrap_or_else(PoisonError::into_inner) = false;
    DONE.notify_all();
}

fn vectors(d: &Daemon, said: &str, list: &[Control], end: Instant) -> Option<Vectors> {
    if !turn(end.checked_duration_since(Instant::now())?) {
        return None;
    }
    let mut known: HashMap<String, Vec<f32>> = HashMap::new();
    let mut fresh: Vec<String> = Vec::new();
    {
        let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        for c in list {
            match seen.get(&c.label()) {
                Some(v) => {
                    known.insert(c.label(), v.clone());
                }
                None => fresh.push(c.label()),
            }
        }
    }
    let home = d.home.clone();
    let mut texts = vec![format!("{PREFIX}{said}")];
    texts.extend(fresh.iter().cloned());
    let (tx, rx) = mpsc::channel();
    let fill = move || {
        let front = embed::front();
        let got = embed::embed_own(&home, &texts, FILL_BUDGET, FILL_WAIT);
        drop(front);
        if let Ok(vecs) = &got {
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            if seen.len() + fresh.len() > KEPT {
                seen.clear();
            }
            seen.extend(fresh.into_iter().zip(vecs.iter().skip(1).cloned()));
        }
        done();
        let _ = tx.send(got);
    };
    if std::thread::Builder::new().name("spark-fill".into()).spawn(fill).is_err() {
        done();
        return None;
    }
    let mut got = rx.recv_timeout(end.checked_duration_since(Instant::now())?).ok()?.ok()?.into_iter();
    let query = got.next()?;
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    for c in list {
        if let Some(v) = seen.get(&c.label()) {
            known.entry(c.label()).or_insert_with(|| v.clone());
        }
    }
    Some((query, known))
}

/// Gives a missed click, hover or type a second try by meaning. `again` runs the command on the picked ref.
pub fn retry(
    d: &Daemon,
    ctx: &mut Ctx,
    cmd: &str,
    args: &Map<String, Value>,
    tried: Result<String, Fail>,
    again: impl FnOnce(&mut Ctx, Map<String, Value>) -> Result<String, Fail>,
) -> Result<String, Fail> {
    let fail = match tried {
        Err(fail) if missed(&fail) => fail,
        other => return other,
    };
    let Some(said) = args.get("text").and_then(Value::as_str).map(str::to_string) else { return Err(fail) };
    let t0 = Instant::now();
    // A forced snap of the whole page: "all" keeps it apart from the snap the caller saw, so the caller's next snap
    // still shows the page instead of "unchanged since last snap".
    let Ok(msg) = call(d, ctx, "snap", obj(json!({"all": true, "force": true})), 5.0) else { return Err(fail) };
    let list = controls(text_of(&msg, "out"), cmd);
    if list.len() < 2 {
        return Err(fail);
    }
    let Some((query, vecs)) = vectors(d, &said, &list, t0 + BUDGET) else { return Err(fail) };
    let top = ranked(&query, &list, &vecs);
    if top.len() < 2 {
        return Err(fail);
    }
    if !sure(&said, &top) {
        let closest: Vec<String> = top.iter().take(3).map(|(_, c)| c.line()).collect();
        let hint = if careful(&said) || careful(&top[0].1.name) {
            "the ref of the right one (Spark does not guess where something is sent, deleted, paid or posted)"
        } else {
            "the ref of the right one"
        };
        return Err(Fail::hint(
            format!("nothing matches \"{said}\", closest by meaning: {}", closest.join(" | ")),
            hint,
        ));
    }
    let picked = top[0].1;
    let mut on = args.clone();
    for key in ["text", "first", "role"] {
        on.remove(key);
    }
    on.insert("ref".into(), json!(picked.at));
    let out = again(ctx, on)?;
    let note = format!("spark: \"{said}\" = {} (no such words on the page, picked by meaning)", picked.line());
    Ok(match out.split_once('\n') {
        Some((head, rest)) => format!("{head}\n{note}\n{rest}"),
        None => format!("{out}\n{note}"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SNAP: &str = "Page: PHP\n  e1 link \"download page\"\n  e2 button \"Senden\" [disabled]\nsome text\n  f2.e7 link \"Download\"\n  e9 textbox \"Suche\"\n  e10 link \"Download\"\n  e11 img\n";

    #[test]
    fn controls_come_from_snap_lines_once_per_label() {
        let list = controls(SNAP, "click");
        let lines: Vec<String> = list.iter().map(Control::line).collect();
        assert_eq!(
            lines,
            ["e1 link \"download page\"", "e2 button \"Senden\"", "f2.e7 link \"Download\"", "e9 textbox \"Suche\""]
        );
        let inputs = controls(SNAP, "type");
        assert_eq!(inputs.iter().map(|c| c.at.as_str()).collect::<Vec<_>>(), ["e9"]);
    }

    #[test]
    fn spark_acts_only_on_a_clear_and_harmless_winner() {
        let c = |at: &str, name: &str| Control { at: at.into(), role: "button".into(), name: name.into() };
        let (a, b, x, y) = (c("e1", "Download"), c("e2", "Senden"), c("e3", "Home"), c("e4", "Help"));
        assert!(sure("herunterladen", &[(0.85, &a), (0.55, &x), (0.45, &y), (0.40, &b)]));
        assert!(sure("herunterladen", &[(0.80, &a), (0.73, &x), (0.45, &y), (0.40, &b)]), "a lead of 0.07 is enough");
        assert!(!sure("herunterladen", &[(0.85, &a), (0.80, &x), (0.45, &y), (0.40, &b)]), "too close to call");
        assert!(!sure("qqqzzz", &[(0.58, &a), (0.30, &x), (0.25, &y), (0.20, &b)]), "too weak for any control");
        assert!(!sure("hallo", &[(0.70, &a), (0.61, &x), (0.60, &y), (0.58, &b)]), "no control stands out");
        assert!(!sure("abschicken", &[(0.85, &b), (0.50, &a), (0.40, &x), (0.40, &y)]), "a send button is no guess");
        assert!(!sure("nachricht senden", &[(0.85, &a), (0.50, &b), (0.40, &x)]), "send words are never guessed");
        assert!(!sure("konto schließen", &[(0.85, &x), (0.50, &a), (0.40, &y)]), "the shared risk words count too");
        assert!(!sure("x", &[(0.9, &a)]));
    }

    #[test]
    fn closest_first_by_meaning() {
        let list = controls(SNAP, "click");
        let mut vecs = HashMap::new();
        for (c, v) in list.iter().zip([[1.0, 0.0], [0.0, 1.0], [0.8, 0.6], [0.6, 0.8]]) {
            vecs.insert(c.label(), v.to_vec());
        }
        let top = ranked(&[1.0, 0.0], &list, &vecs);
        assert_eq!(top.iter().map(|(_, c)| c.at.as_str()).collect::<Vec<_>>(), ["e1", "f2.e7", "e9", "e2"]);
    }

    #[test]
    fn only_misses_get_a_second_try() {
        assert!(missed(&Fail::hint("nothing matches \"Mum\", closest: e4 link \"Mom\"", "the ref")));
        assert!(!missed(&Fail::new("browser did not answer")));
    }
}
