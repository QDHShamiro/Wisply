//! Spark: a click, hover or type whose words match no control on the page looks for the control that is there for the
//! same thing: first in the list of purposes (`purpose.rs`, no model, at once), then with Wisply's search model
//! ("herunterladen" -> link "Download"). Spark acts only when one control clearly means it and neither the words nor
//! the control send, delete, pay or post; otherwise the miss names the few that come closest. A click never waits for
//! the model longer than two seconds.
//!
//! Spark learns: when the caller then picks one of those by its ref, or Spark's own pick works, the words and
//! the control are kept per site (`spark-learned.tsv` in Wisply's home). The next miss with the same words on that
//! site acts on the control at once, without the model. The same rules hold: nothing that sends, deletes, pays or
//! posts is learned or acted on.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Condvar, LazyLock, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::Fail;

use super::super::Daemon;
use super::super::config::RISK_WORDS;
use super::super::ctx::Ctx;
use super::super::memory::embed;
use super::{call, obj, purpose, text_of};

const BUDGET: Duration = Duration::from_millis(2000);
// The page's controls are embedded in the background with these limits and kept, so a miss that runs out of time
// (a cold model, a long page) makes the next miss on the page quick.
const FILL_WAIT: Duration = Duration::from_secs(10);
const FILL_BUDGET: Duration = Duration::from_secs(20);
// Spark acts when the closest control leads the second by GAP and scores FLOOR. Chosen on 1,148 wordings in English and
// German for 48 pages the model was not trained on, counted on 1,578 more for 67 other pages, each against the first 96
// controls and together with the list of purposes: 343 right, 4 wrong, and 7 clicks where the meant control had been
// taken off the page. The list alone 269, 4 and 6; the model for notes in its place, with its own limits, 320, 6 and
// 12. With GAP 0.1 and FLOOR 0.7 it was 469 right, but 15 wrong and 29.
const GAP: f32 = 0.24;
const FLOOR: f32 = 0.75;
const MOST: usize = 96;
// The controls a miss names: those within SPAN of the best score, FEW to OFFER. A shared purpose lifts the score by
// SAME, one among other words by AMONG. On the 67 pages the meant control is among them for 97 of 100 wordings, with 10
// names on average. On 100 other wordings for unknown pages Haiku picked as well from a longer list as from the whole
// page (94 right both times).
const OFFER: usize = 24;
const FEW: usize = 3;
const SPAN: f32 = 0.3;
const SAME: f32 = 0.5;
const AMONG: f32 = 0.1;
// Two controls with the purpose asked for: the closer one by meaning needs this lead.
const TWINS: f32 = 0.1;
// A name in the offer is cut here; the ref is what counts.
const CLIP: usize = 40;
const KEPT: usize = 4000;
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
// A click means one of these only when it asks for the search: "newsletter" is the link, not the field for the address.
const FIELDS: &[&str] = &["textbox", "spinbutton", "textarea"];

static CONTROL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*((?:f\d+\.)?e\d+) ([a-z][\w-]*) "((?:[^"\\]|\\.)*)""#).expect("control"));
static SEEN: LazyLock<Mutex<HashMap<String, Vec<f32>>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static FILLING: Mutex<bool> = Mutex::new(false);
static LEARNED: LazyLock<Mutex<Option<Learned>>> = LazyLock::new(|| Mutex::new(None));
static OFFERED: LazyLock<Mutex<HashMap<String, Offer>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
// A pick of one of the controls Spark named counts as the answer this long after the miss.
const PICK_WINDOW: Duration = Duration::from_secs(180);
// Learned words kept in all; the oldest go first.
const LEARN_MOST: usize = 2000;
const LEARN_FILE: &str = "spark-learned.tsv";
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

    // For the list of a miss: most controls are links, so only the others say what they are.
    fn short(&self) -> String {
        let role = if self.role == "link" { String::new() } else { format!(" {}", self.role) };
        match self.name.char_indices().nth(CLIP) {
            Some((cut, _)) => format!("{}{role} \"{}…\"", self.at, self.name[..cut].trim_end()),
            None => format!("{}{role} \"{}\"", self.at, self.name),
        }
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
    best - next >= GAP && *best >= FLOOR && !careful(said) && !careful(&c.name)
}

// The words and the purposes they name: as a whole, and anywhere in them.
struct Wish<'a> {
    said: &'a str,
    same: purpose::Purposes,
    among: purpose::Purposes,
}

impl<'a> Wish<'a> {
    fn new(said: &'a str) -> Wish<'a> {
        Wish { said, same: purpose::exact(said), among: purpose::inside(said) }
    }

    // The controls that are there for exactly what was asked.
    fn hits<'c>(&self, cmd: &str, list: &'c [Control]) -> Vec<&'c Control> {
        if self.same.is_empty() {
            return Vec::new();
        }
        let there = |c: &&Control| purpose::share(&self.same, &purpose::exact(&c.name)) && !self.only_field(cmd, c);
        list.iter().filter(there).collect()
    }

    // A field to write in, though a click asked for something else than the search.
    fn only_field(&self, cmd: &str, c: &Control) -> bool {
        cmd == "click" && FIELDS.contains(&c.role.as_str()) && !purpose::share(&self.same, &purpose::exact("search"))
    }

    // The one control for it, when there is no other or all of them carry the same name.
    fn only<'c>(&self, hits: &[&'c Control]) -> Option<&'c Control> {
        let first = *hits.first()?;
        let name = purpose::norm(&first.name);
        (hits.iter().all(|c| purpose::norm(&c.name) == name) && self.harmless(first)).then_some(first)
    }

    // The closest of several, when it is clearly closer than the next.
    fn closer<'c>(&self, hits: &[&Control], top: &[(f32, &'c Control)]) -> Option<&'c Control> {
        let mut of = top.iter().filter(|(_, c)| hits.contains(c));
        let (best, c) = of.next()?;
        (best - of.next()?.0 >= TWINS && self.harmless(c)).then_some(*c)
    }

    fn harmless(&self, c: &Control) -> bool {
        !careful(self.said) && !careful(&c.name)
    }

    // Whether the control is there for the opposite, like signing up when logging in was asked for.
    fn opposite(&self, c: &Control) -> bool {
        let whole = |same: purpose::Purposes, text: &str| if same.is_empty() { purpose::inside(text) } else { same };
        let mine = if self.same.is_empty() { &self.among } else { &self.same };
        purpose::clash(mine, &whole(purpose::exact(&c.name), &c.name))
    }

    fn offer<'c>(&self, top: &[(f32, &'c Control)]) -> Vec<&'c Control> {
        let mut scored: Vec<(f32, &Control)> = top
            .iter()
            .map(|&(s, c)| {
                let same = purpose::share(&self.same, &purpose::exact(&c.name));
                let among = purpose::share(&self.among, &purpose::inside(&c.name));
                (s + if same { SAME } else { 0.0 } + if among { AMONG } else { 0.0 }, c)
            })
            .collect();
        scored.sort_by(|a, b| b.0.total_cmp(&a.0));
        let best = scored.first().map_or(0.0, |(s, _)| *s);
        let near = scored.iter().enumerate().take(OFFER).take_while(|(i, (s, _))| *i < FEW || best - s <= SPAN);
        near.map(|(_, (_, c))| *c).collect()
    }
}

// The controls Spark named for a miss, waiting for the caller to pick one by its ref.
struct Offer {
    cmd: String,
    site: String,
    said: String,
    refs: Vec<(String, String)>,
    at: Instant,
}

// Words to control label per site, in the order they were learned (newest last).
#[derive(Default)]
struct Learned {
    rows: Vec<(String, String, String)>,
}

impl Learned {
    fn key(said: &str) -> String {
        said.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
    }

    fn get(&self, site: &str, said: &str) -> Option<&str> {
        let words = Self::key(said);
        self.rows.iter().rev().find(|(s, w, _)| s == site && *w == words).map(|(_, _, l)| l.as_str())
    }

    fn put(&mut self, site: &str, said: &str, label: &str) -> bool {
        let words = Self::key(said);
        if self.get(site, said) == Some(label) {
            return false;
        }
        self.rows.retain(|(s, w, _)| !(s == site && *w == words));
        self.rows.push((site.to_string(), words, label.to_string()));
        if self.rows.len() > LEARN_MOST {
            let cut = self.rows.len() - LEARN_MOST;
            self.rows.drain(..cut);
        }
        true
    }

    fn parse(text: &str) -> Learned {
        let rows = text
            .lines()
            .filter_map(|l| {
                let mut it = l.splitn(3, '\t');
                Some((it.next()?.to_string(), it.next()?.to_string(), it.next()?.to_string()))
            })
            .filter(|(s, w, l)| !s.is_empty() && !w.is_empty() && !l.is_empty())
            .collect();
        Learned { rows }
    }

    fn text(&self) -> String {
        self.rows.iter().map(|(s, w, l)| format!("{s}\t{w}\t{l}\n")).collect()
    }
}

fn learn_file(home: &Path) -> PathBuf {
    home.join(LEARN_FILE)
}

fn clean(text: &str) -> String {
    text.replace(['\t', '\n', '\r'], " ")
}

// Runs `f` on the learned words, read from disk on first use.
fn with_learned<T>(home: &Path, f: impl FnOnce(&mut Learned) -> T) -> T {
    let mut slot = LEARNED.lock().unwrap_or_else(PoisonError::into_inner);
    let learned =
        slot.get_or_insert_with(|| Learned::parse(&std::fs::read_to_string(learn_file(home)).unwrap_or_default()));
    f(learned)
}

fn learn(home: &Path, site: &str, said: &str, label: &str) {
    if site.is_empty() || careful(said) || careful(label) {
        return;
    }
    let (site, said, label) = (clean(site), clean(said), clean(label));
    with_learned(home, |l| {
        if l.put(&site, &said, &label) {
            // Written next to the file and renamed over it, so a crash never leaves half a list.
            let (file, tmp) = (learn_file(home), learn_file(home).with_extension("tmp"));
            if std::fs::write(&tmp, l.text()).is_ok() {
                let _ = std::fs::rename(&tmp, &file);
            }
        }
    });
}

// The site of a snap, from its header line `[t1] title - https://host/path`.
fn site(snap: &str) -> String {
    let head = snap.lines().next().unwrap_or("");
    let Some((_, url)) = head.rsplit_once(" - ") else { return String::new() };
    let rest = url.trim().split_once("://").map_or(url.trim(), |(_, r)| r);
    let host = rest.split(['/', '?', '#', ' ']).next().unwrap_or("");
    if host.contains('.') || host.starts_with("localhost") { host.to_lowercase() } else { String::new() }
}

// The label of the control the caller picked by ref from Spark's last offer, if it is one of them.
fn picked_from(offer: &Offer, cmd: &str, args: &Map<String, Value>) -> Option<String> {
    let at = args.get("ref").and_then(Value::as_str)?;
    if offer.cmd != cmd || offer.at.elapsed() > PICK_WINDOW {
        return None;
    }
    offer.refs.iter().find(|(r, _)| r == at).map(|(_, label)| label.clone())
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
    // The name alone: with the role in front the right control was the closest less often.
    let mut fresh: Vec<(String, String)> = Vec::new();
    {
        let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        for c in list {
            match seen.get(&c.label()) {
                Some(v) => {
                    known.insert(c.label(), v.clone());
                }
                None => fresh.push((c.label(), c.name.clone())),
            }
        }
    }
    let home = d.home.clone();
    let mut texts = vec![said.to_string()];
    texts.extend(fresh.iter().map(|(_, name)| name.clone()));
    let (tx, rx) = mpsc::channel();
    let fill = move || {
        let front = embed::front();
        let got = embed::names(&home, &texts, FILL_BUDGET, FILL_WAIT);
        drop(front);
        if let Ok(vecs) = &got {
            let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
            if seen.len() + fresh.len() > KEPT {
                seen.clear();
            }
            seen.extend(fresh.into_iter().map(|(label, _)| label).zip(vecs.iter().skip(1).cloned()));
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
        Ok(out) => {
            let offer = OFFERED.lock().unwrap_or_else(PoisonError::into_inner).remove(&ctx.sid);
            if let Some(offer) = offer {
                match picked_from(&offer, cmd, args) {
                    Some(label) => learn(&d.home, &offer.site, &offer.said, &label),
                    None if args.get("ref").is_none() => {
                        OFFERED.lock().unwrap_or_else(PoisonError::into_inner).insert(ctx.sid.clone(), offer);
                    }
                    None => {}
                }
            }
            return Ok(out);
        }
        other => return other,
    };
    let Some(said) = args.get("text").and_then(Value::as_str).map(str::to_string) else { return Err(fail) };
    let t0 = Instant::now();
    // A forced snap of the whole page: "all" keeps it apart from the snap the caller saw, so the caller's next snap
    // still shows the page instead of "unchanged since last snap".
    let Ok(msg) = call(d, ctx, "snap", obj(json!({"all": true, "force": true})), 5.0) else { return Err(fail) };
    let snap = text_of(&msg, "out");
    let site = site(snap);
    let list = controls(snap, cmd);
    if list.is_empty() {
        return Err(fail);
    }
    let known = with_learned(&d.home, |l| l.get(&site, &said).map(str::to_string));
    if let Some(c) = known.and_then(|label| list.iter().find(|c| c.label() == label))
        && !careful(&said)
        && !careful(&c.name)
    {
        let note = format!("spark: \"{said}\" = {} (learned from an earlier pick on this site)", c.line());
        return act(ctx, args, c, note, again);
    }
    let wish = Wish::new(&said);
    let hits = wish.hits(cmd, &list);
    let picked = match wish.only(&hits) {
        Some(c) => c,
        None => {
            if list.len() < 2 {
                return Err(fail);
            }
            let Some((query, vecs)) = vectors(d, &said, &list, t0 + BUDGET) else { return Err(fail) };
            let top = ranked(&query, &list, &vecs);
            if top.len() < 2 {
                return Err(fail);
            }
            let alone = hits.is_empty() && sure(&said, &top);
            let clear = (alone && !wish.opposite(top[0].1) && !wish.only_field(cmd, top[0].1)).then(|| top[0].1);
            match wish.closer(&hits, &top).or(clear) {
                Some(c) => c,
                None => return Err(name_closest(ctx, cmd, site, &wish, &wish.offer(&top))),
            }
        }
    };
    let note = format!("spark: \"{said}\" = {} (no such words on the page, picked by meaning)", picked.line());
    let out = act(ctx, args, picked, note, again)?;
    learn(&d.home, &site, &said, &picked.label());
    Ok(out)
}

// The miss with the controls that come closest, remembered so that the caller's pick is learned.
fn name_closest(ctx: &Ctx, cmd: &str, site: String, wish: &Wish, near: &[&Control]) -> Fail {
    let said = wish.said;
    let lines: Vec<String> = near.iter().map(|c| c.short()).collect();
    let refs = near.iter().map(|c| (c.at.clone(), c.label())).collect();
    let offer = Offer { cmd: cmd.to_string(), site, said: said.to_string(), refs, at: Instant::now() };
    OFFERED.lock().unwrap_or_else(PoisonError::into_inner).insert(ctx.sid.clone(), offer);
    let hint = if near.first().is_some_and(|c| wish.harmless(c)) {
        "its ref; clearly none of them: wisply snap"
    } else {
        "its ref (Spark does not guess where something is sent, deleted, paid or posted)"
    };
    Fail::hint(
        format!("nothing matches \"{said}\". Which one leads there, under another name? {}", lines.join(" | ")),
        hint,
    )
}

// Runs the command on the control's ref and puts Spark's note under the first line of the result.
fn act(
    ctx: &mut Ctx,
    args: &Map<String, Value>,
    picked: &Control,
    note: String,
    again: impl FnOnce(&mut Ctx, Map<String, Value>) -> Result<String, Fail>,
) -> Result<String, Fail> {
    let mut on = args.clone();
    for key in ["text", "first", "role"] {
        on.remove(key);
    }
    on.insert("ref".into(), json!(picked.at));
    let out = again(ctx, on)?;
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
        assert!(sure("herunterladen", &[(0.80, &a), (0.55, &x), (0.35, &y), (0.30, &b)]), "a lead of 0.25 is enough");
        assert!(!sure("herunterladen", &[(0.85, &a), (0.80, &x), (0.45, &y), (0.40, &b)]), "too close to call");
        assert!(!sure("qqqzzz", &[(0.70, &a), (0.10, &x), (0.10, &y), (0.05, &b)]), "too weak for any control");
        assert!(!sure("hallo", &[(0.80, &a), (0.61, &x), (0.35, &y), (0.30, &b)]), "a lead of 0.19 is not");
        assert!(!sure("abschicken", &[(0.85, &b), (0.50, &a), (0.40, &x), (0.40, &y)]), "a send button is no guess");
        assert!(!sure("nachricht senden", &[(0.85, &a), (0.40, &b), (0.30, &x)]), "send words are never guessed");
        assert!(!sure("konto schließen", &[(0.85, &x), (0.40, &a), (0.30, &y)]), "the shared risk words count too");
        assert!(!sure("x", &[(0.9, &a)]));
    }

    fn page(names: &[&str]) -> Vec<Control> {
        let of = |(i, n): (usize, &&str)| Control { at: format!("e{i}"), role: "link".into(), name: n.to_string() };
        names.iter().enumerate().map(of).collect()
    }

    #[test]
    fn the_purpose_finds_the_control_without_a_model() {
        let list = page(&["Home", "Privacy Policy", "Sign up", "Sign in", "Delete account", "Docs", "docs"]);
        let pick = |said: &str| {
            let w = Wish::new(said);
            w.only(&w.hits("click", &list)).map(|c| c.at.clone())
        };
        assert_eq!(pick("Datenschutz").as_deref(), Some("e1"));
        assert_eq!(pick("einloggen").as_deref(), Some("e3"), "never the way to a new account");
        assert_eq!(pick("Dokumentation").as_deref(), Some("e5"), "the same name twice is one thing");
        assert_eq!(pick("konto löschen"), None, "deleting is no guess");
        assert_eq!(pick("the purple gnarf"), None);
        assert!(Wish::new("log in").opposite(&list[2]));
        assert!(!Wish::new("log in").opposite(&list[3]));
    }

    #[test]
    fn of_two_with_the_same_purpose_only_the_clearly_closer_one() {
        let list = page(&["Documentation", "Manual", "Home"]);
        let w = Wish::new("Handbuch");
        let hits = w.hits("click", &list);
        assert_eq!((hits.len(), w.only(&hits)), (2, None));
        let top = |a: f32, b: f32| [(0.9, &list[2]), (a, &list[1]), (b, &list[0])];
        assert_eq!(w.closer(&hits, &top(0.8, 0.6)), Some(&list[1]));
        assert_eq!(w.closer(&hits, &top(0.8, 0.75)), None);
    }

    #[test]
    fn a_miss_names_the_near_ones_and_what_is_there_for_it_first() {
        let names: Vec<String> = (0..30).map(|i| format!("Thing {i}")).chain(["Imprint".to_string()]).collect();
        let list = page(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let flat: Vec<(f32, &Control)> = list.iter().map(|c| (0.4, c)).collect();
        let near = Wish::new("Impressum").offer(&flat);
        assert_eq!(near[0].name, "Imprint");
        assert_eq!(near.len(), FEW, "the rest is far behind");
        assert_eq!(Wish::new("gnarf").offer(&flat).len(), OFFER);
        let long = Control { at: "e1".into(), role: "link".into(), name: "ä".repeat(90) };
        assert_eq!(long.short().chars().filter(|c| *c == 'ä').count(), CLIP);
        assert_eq!(list[30].short(), "e30 \"Imprint\"");
        assert_eq!(Control { at: "e2".into(), role: "button".into(), name: "Go".into() }.short(), "e2 button \"Go\"");
    }

    #[test]
    fn a_click_takes_a_field_only_for_the_search() {
        let field = |name: &str| [Control { at: "e1".into(), role: "textbox".into(), name: name.into() }];
        assert_eq!(Wish::new("Suche").hits("click", &field("Search")).len(), 1);
        assert!(Wish::new("Newsletter").hits("click", &field("Newsletter")).is_empty());
        assert_eq!(Wish::new("Newsletter").hits("type", &field("Newsletter")).len(), 1);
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
    fn the_site_comes_from_the_snap_header() {
        assert_eq!(site("[t3] Downloads - PHP - https://www.php.net/downloads.php\n  e1 link"), "www.php.net");
        assert_eq!(site("[t1] Local - http://localhost:8080/x"), "localhost:8080");
        assert_eq!(
            site("[t2] PHP - php.net/downloads.php (scroll 40%)\n"),
            "php.net",
            "the header drops scheme and www."
        );
        assert_eq!(site("[t2] X - x.com (still loading)"), "x.com");
        assert_eq!(site("Page: PHP\n  e1 link"), "");
    }

    #[test]
    fn learned_words_are_kept_per_site_and_survive_a_restart() {
        let mut l = Learned::default();
        assert!(l.put("php.net", "Herunter  Laden", "link \"Download\""));
        assert!(!l.put("php.net", "herunter laden", "link \"Download\""), "the same pick twice is kept once");
        assert_eq!(l.get("php.net", "HERUNTER laden"), Some("link \"Download\""));
        assert_eq!(l.get("rust-lang.org", "herunter laden"), None, "another site learns on its own");
        l.put("php.net", "herunter laden", "button \"Get PHP\"");
        assert_eq!(l.rows.len(), 1, "a newer pick replaces the old one");
        let back = Learned::parse(&l.text());
        assert_eq!(back.get("php.net", "herunter laden"), Some("button \"Get PHP\""));
        assert!(Learned::parse("broken line\n\t\t\n").rows.is_empty());
        for i in 0..LEARN_MOST + 5 {
            l.put("s.io", &format!("w{i}"), "link \"x\"");
        }
        assert_eq!(l.rows.len(), LEARN_MOST);
        assert_eq!(l.get("php.net", "herunter laden"), None, "the oldest go first");
    }

    #[test]
    fn a_pick_counts_only_from_the_offer_and_in_time() {
        let offer = Offer {
            cmd: "click".into(),
            site: "php.net".into(),
            said: "herunterladen".into(),
            refs: vec![("e1".into(), "link \"Download\"".into()), ("e4".into(), "link \"Docs\"".into())],
            at: Instant::now(),
        };
        let by = |r: &str| obj(json!({"ref": r}));
        assert_eq!(picked_from(&offer, "click", &by("e4")).as_deref(), Some("link \"Docs\""));
        assert_eq!(picked_from(&offer, "click", &by("e9")), None, "a ref Spark did not name teaches nothing");
        assert_eq!(picked_from(&offer, "hover", &by("e1")), None, "another command teaches nothing");
        assert_eq!(picked_from(&offer, "click", &obj(json!({"text": "Download"}))), None);
        let old = Offer { at: Instant::now() - PICK_WINDOW - Duration::from_secs(1), ..offer };
        assert_eq!(picked_from(&old, "click", &by("e1")), None, "too late to count");
    }

    #[test]
    fn send_words_are_never_learned() {
        let home = std::env::temp_dir().join(format!("spark-learn-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&home);
        learn(&home, "mail.example.com", "abschicken", "button \"Senden\"");
        learn(&home, "", "herunterladen", "link \"Download\"");
        assert!(!learn_file(&home).exists(), "neither a send button nor a page without a site is learned");
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn only_misses_get_a_second_try() {
        assert!(missed(&Fail::hint("nothing matches \"Mum\", closest: e4 link \"Mom\"", "the ref")));
        assert!(!missed(&Fail::new("browser did not answer")));
    }
}
