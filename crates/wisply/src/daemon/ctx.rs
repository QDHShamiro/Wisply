use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs;
use std::mem;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};

use super::brain::Miss;
use super::memory::learn::{Failed, Offered};
use super::routines::Episode;

pub const SESSION_IDLE_S: f64 = 12.0 * 3600.0;
pub const IDLE_CLOSE_S: f64 = 30.0 * 60.0;
const REPEAT_NOTE_AT: u32 = 3;
const REPEAT_BRAKE_AT: u32 = 5;
const REPEAT_BRAKE_MAX_S: u64 = 30;
const REPEAT_WINDOW: Duration = Duration::from_secs(120);
const FAILS_KEPT: usize = 20;
const SAVE_STEP_S: i64 = 600;
const DESK: [&str; 4] = ["windows", "hwnd", "info", "launched"];
const TIP_AFTER: usize = 3;
const TIP_WINDOW_S: f64 = 120.0;
const CODED_QUIET_S: f64 = 900.0;
/// A command that starts this soon after the last one ended came from the same shell call (`a; b; c`).
const CHAINED_S: f64 = 0.8;

pub fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

#[derive(Default)]
pub struct Fails(Vec<(Vec<String>, String, u32, Instant)>);

impl Fails {
    pub fn forget(&mut self, argv: &[String]) {
        self.0.retain(|(key, ..)| key != argv);
    }

    pub fn repeated(&mut self, argv: &[String], out: String, brake: bool) -> Result<String, (Duration, String)> {
        let now = Instant::now();
        let n = match self.0.iter_mut().find(|(key, ..)| key == argv) {
            Some((_, err, n, at)) => {
                *n = if *err == out && now.duration_since(*at) < REPEAT_WINDOW { *n + 1 } else { 1 };
                err.clone_from(&out);
                *at = now;
                *n
            }
            None => {
                self.0.push((argv.to_vec(), out.clone(), 1, now));
                if self.0.len() > FAILS_KEPT {
                    self.0.remove(0);
                }
                1
            }
        };
        if brake && n >= REPEAT_BRAKE_AT {
            let wait = 1u64.checked_shl(n - REPEAT_BRAKE_AT).unwrap_or(u64::MAX).min(REPEAT_BRAKE_MAX_S);
            let text = format!(
                "{out}\n! STOP: the same command failed {n} times in a row with this error, so Wisply waited {wait} s before answering. Change the command or end the loop"
            );
            return Err((Duration::from_secs(wait), text));
        }
        if n >= REPEAT_NOTE_AT {
            return Ok(format!(
                "{out}\n! the same command failed {n} times in a row with this error: repeating it will not help"
            ));
        }
        Ok(out)
    }
}

#[derive(Default)]
pub struct Side {
    pub tabs: Vec<String>,
    pub owned: BTreeSet<String>,
    urls: Vec<(String, String)>,
}

pub struct Ctx {
    pub sid: String,
    pub group: String,
    pub side: bool,
    pub used: f64,
    pub tabs: Vec<String>,
    pub owned: BTreeSet<String>,
    pub target: Option<(String, String)>,
    pub place: Option<Map<String, Value>>,
    pub last_target: Option<Value>,
    pub closed_url: Option<String>,
    pub closing: f64,
    pub hooked: bool,
    pub desk: Map<String, Value>,
    pub fails: Fails,
    pub secret: Option<String>,
    pub cwd: String,
    /// The project whose code this session asked about last.
    pub project: Option<PathBuf>,
    pub notes: Vec<String>,
    pub cut: usize,
    pub steps: Vec<(String, u64)>,
    pub image: String,
    pub shots: HashMap<String, Vec<u8>>,
    pub told: HashMap<String, f64>,
    pub failed: Option<Failed>,
    pub offered: Option<Offered>,
    pub run_stack: Vec<String>,
    pub ep: Episode,
    pub quiet_steps: usize,
    pub refnames: Vec<(String, Map<String, Value>)>,
    pub brain_miss: Option<Miss>,
    pub retried: Option<Vec<String>>,
    pub singles: Vec<f64>,
    pub last_end: f64,
    pub coded: Option<f64>,
    pub broken_script: Option<(String, f64)>,
    pub last_script: Option<(String, f64, String)>,
    pub tab_urls: Vec<(String, String)>,
    pub failed_cmds: Vec<crate::prewarn::Entry>,
    pub brand: String,
    pub parked: BTreeMap<String, Side>,
}

impl Ctx {
    fn new(sid: &str, group: String, side: bool) -> Ctx {
        Ctx {
            sid: sid.to_string(),
            group,
            side,
            used: now(),
            tabs: Vec::new(),
            owned: BTreeSet::new(),
            target: None,
            place: None,
            last_target: None,
            closed_url: None,
            closing: 0.0,
            hooked: false,
            desk: Map::new(),
            fails: Fails::default(),
            secret: None,
            cwd: String::new(),
            project: None,
            notes: Vec::new(),
            cut: 0,
            steps: Vec::new(),
            image: String::new(),
            shots: HashMap::new(),
            told: HashMap::new(),
            failed: None,
            offered: None,
            run_stack: Vec::new(),
            ep: Episode::default(),
            quiet_steps: 0,
            refnames: Vec::new(),
            brain_miss: None,
            retried: None,
            singles: Vec::new(),
            last_end: 0.0,
            coded: None,
            broken_script: None,
            last_script: None,
            tab_urls: Vec::new(),
            failed_cmds: Vec::new(),
            brand: String::new(),
            parked: BTreeMap::new(),
        }
    }

    pub fn scratch(sid: &str, group: &str) -> Ctx {
        Ctx::new(sid, group.to_string(), false)
    }

    pub fn begin(&mut self, secret: Option<String>, cwd: String) {
        self.secret = secret;
        self.cwd = cwd;
        self.notes.clear();
        self.cut = 0;
        self.steps.clear();
        self.image.clear();
    }

    pub fn note(&mut self, text: &str) {
        let line = format!("! {text}");
        if !self.notes.contains(&line) {
            self.notes.push(line);
        }
    }

    pub fn code_mode_at(&mut self, at: f64) {
        self.coded = Some(at);
        self.singles.clear();
    }

    /// Several commands in one shell call count as one step: only separate calls earn the tip, and whoever just
    /// joined some does not need it for a while.
    pub fn tip_due(&mut self, start: f64, at: f64) -> bool {
        let chained = start - self.last_end < CHAINED_S;
        self.last_end = at;
        if chained {
            self.code_mode_at(at);
        }
        if self.side || self.coded.is_some_and(|c| at - c <= CODED_QUIET_S) {
            return false;
        }
        self.singles.retain(|t| at - t <= TIP_WINDOW_S);
        self.singles.push(at);
        if self.singles.len() < TIP_AFTER {
            return false;
        }
        self.singles.clear();
        true
    }

    pub fn settle(&mut self, brand: &str) {
        if self.brand == brand {
            return;
        }
        if !self.brand.is_empty() {
            let here = Side {
                tabs: mem::take(&mut self.tabs),
                owned: mem::take(&mut self.owned),
                urls: mem::take(&mut self.tab_urls),
            };
            if !here.tabs.is_empty() || !here.owned.is_empty() {
                self.parked.insert(self.brand.clone(), here);
            }
            let there = self.parked.remove(brand).unwrap_or_default();
            (self.tabs, self.owned, self.tab_urls) = (there.tabs, there.owned, there.urls);
        }
        self.brand = brand.to_string();
    }

    fn here(&self, brand: &str) -> bool {
        self.brand.is_empty() || self.brand == brand
    }

    pub fn owned_in(&self, brand: &str) -> BTreeSet<String> {
        if self.here(brand) {
            return self.owned.clone();
        }
        self.parked.get(brand).map(|side| side.owned.clone()).unwrap_or_default()
    }

    pub fn any_owned(&self) -> bool {
        !self.owned.is_empty() || self.parked.values().any(|side| !side.owned.is_empty())
    }

    pub fn parked_with(&self, tab: &str) -> Option<String> {
        if self.tabs.iter().any(|t| t == tab) {
            return None;
        }
        self.parked.iter().find(|(_, side)| side.tabs.iter().any(|t| t == tab)).map(|(brand, _)| brand.clone())
    }

    pub fn side_of(&self, tab: &str) -> Option<String> {
        if self.tabs.iter().any(|t| t == tab) {
            return Some(self.brand.clone()).filter(|brand| !brand.is_empty());
        }
        self.parked_with(tab)
    }

    pub fn seen(&self) -> BTreeMap<String, Vec<String>> {
        let mut all: BTreeMap<String, Vec<String>> =
            self.parked.iter().map(|(brand, side)| (brand.clone(), side.tabs.clone())).collect();
        all.insert(self.brand.clone(), self.tabs.clone());
        all
    }

    pub fn shut(&mut self, brand: &str, gone: &BTreeSet<String>) {
        if self.here(brand) {
            self.tabs.retain(|t| !gone.contains(t));
        } else if let Some(side) = self.parked.get_mut(brand) {
            side.tabs.retain(|t| !gone.contains(t));
        }
    }

    pub fn disown(&mut self) {
        self.owned.clear();
        for side in self.parked.values_mut() {
            side.owned.clear();
        }
        self.parked.retain(|_, side| !side.tabs.is_empty());
    }

    pub fn idle_close_at(&self) -> Option<f64> {
        let open = self.any_owned() || self.launched_apps();
        (open && !self.hooked && !self.sid.is_empty() && self.closing <= 0.0).then_some(self.used + IDLE_CLOSE_S)
    }

    pub fn launched_apps(&self) -> bool {
        self.desk.get("launched").and_then(Value::as_object).is_some_and(|m| !m.is_empty())
    }

    pub fn kind(&self) -> Option<&str> {
        self.target.as_ref().map(|(kind, _)| kind.as_str())
    }

    pub fn url(&self) -> String {
        self.place.as_ref().and_then(|w| w.get("url")).and_then(Value::as_str).unwrap_or("").to_string()
    }

    fn row(&self) -> Value {
        let mut row = json!({"group": self.group, "tabs": self.tabs, "owned": self.owned, "used": self.used as i64,
                             "target": self.target.as_ref().map(|(kind, name)| json!([kind, name]))});
        for key in DESK {
            let empty = if key == "hwnd" { Value::Null } else { json!({}) };
            row[key] = self.desk.get(key).cloned().unwrap_or(empty);
        }
        row["closing"] = json!(self.closing as i64);
        row["hooked"] = json!(self.hooked);
        row["brand"] = json!(self.brand);
        let parked =
            self.parked.iter().map(|(brand, side)| (brand.clone(), json!({"tabs": side.tabs, "owned": side.owned})));
        row["parked"] = Value::Object(parked.collect());
        row
    }
}

#[derive(Default)]
pub struct Contexts {
    map: HashMap<String, Ctx>,
    side: bool,
    saved: String,
    resets: u64,
}

impl Contexts {
    pub fn side() -> Contexts {
        Contexts { side: true, ..Contexts::default() }
    }

    pub fn get(&mut self, sid: &str) -> &mut Ctx {
        let t = now();
        self.map.retain(|key, c| key.is_empty() || t - c.used <= SESSION_IDLE_S);
        let group = if self.map.contains_key(sid) { String::new() } else { self.free_group(sid) };
        let side = self.side;
        let ctx = self.map.entry(sid.to_string()).or_insert_with(|| Ctx::new(sid, group, side));
        ctx.used = t;
        ctx
    }

    pub fn find(&mut self, sid: &str) -> Option<&mut Ctx> {
        self.map.get_mut(sid)
    }

    fn free_group(&self, sid: &str) -> String {
        if sid.is_empty() {
            return "Wisply".into();
        }
        let taken: HashSet<&str> = self.map.values().map(|c| c.group.as_str()).collect();
        let n = (1..).find(|n| !taken.contains(format!("Wisply #{n}").as_str())).unwrap_or(1);
        format!("Wisply #{n}")
    }

    pub fn note_resets(&mut self, resets: u64) {
        self.reset_but(resets, None);
    }

    pub fn reset_but(&mut self, resets: u64, running: Option<&str>) {
        if resets == self.resets {
            return;
        }
        self.resets = resets;
        for (sid, c) in &mut self.map {
            if running == Some(sid.as_str()) {
                continue;
            }
            if c.closed_url.is_none()
                && let Some(first) = c.tabs.first()
            {
                c.closed_url = c.tab_urls.iter().find(|(t, _)| t == first).map(|(_, url)| url.clone());
            }
            c.tabs.clear();
            c.owned.clear();
            c.parked.clear();
        }
    }

    pub fn next_closing(&self) -> Option<f64> {
        self.map
            .values()
            .flat_map(|c| [Some(c.closing).filter(|t| *t > 0.0), c.idle_close_at()])
            .flatten()
            .min_by(f64::total_cmp)
    }

    pub fn closing_due(&self, t: f64) -> Vec<String> {
        self.map
            .iter()
            .filter(|(_, c)| (c.closing > 0.0 && c.closing <= t) || c.idle_close_at().is_some_and(|at| at <= t))
            .map(|(sid, _)| sid.clone())
            .collect()
    }

    pub fn save(&mut self, home: &Path, epochs: &Map<String, Value>) {
        let mut sids: Vec<&String> = self.map.keys().filter(|s| !s.is_empty()).collect();
        sids.sort();
        let (mut rows, mut sig) = (Map::new(), Map::new());
        for sid in sids {
            let c = &self.map[sid];
            let row = c.row();
            let mut short = row.clone();
            short["used"] = json!(c.used as i64 / SAVE_STEP_S);
            sig.insert(sid.clone(), short);
            rows.insert(sid.clone(), row);
        }
        let sig = json!([sig, epochs]).to_string();
        if sig == self.saved {
            return;
        }
        self.saved = sig;
        let _ = wisply_core::save(home.join("sessions.json"), json!({"epochs": epochs, "sessions": rows}).to_string());
    }

    pub fn load(&mut self, home: &Path) -> Map<String, Value> {
        let Ok(text) = fs::read_to_string(home.join("sessions.json")) else { return Map::new() };
        let Ok(Value::Object(data)) = serde_json::from_str::<Value>(&text) else { return Map::new() };
        let t = now();
        let strings = |v: Option<&Value>| -> Vec<String> {
            v.and_then(Value::as_array)
                .map(|a| a.iter().filter_map(Value::as_str).map(String::from).collect())
                .unwrap_or_default()
        };
        for (sid, s) in data.get("sessions").and_then(Value::as_object).into_iter().flatten() {
            let used = s.get("used").and_then(Value::as_f64).unwrap_or(0.0);
            if sid.is_empty() || t - used > SESSION_IDLE_S {
                continue;
            }
            let group = s.get("group").and_then(Value::as_str).filter(|g| !g.is_empty()).unwrap_or("Wisply");
            let mut c = Ctx::new(sid, group.to_string(), self.side);
            c.tabs = strings(s.get("tabs"));
            c.owned = strings(s.get("owned")).into_iter().collect();
            c.used = used;
            c.target = match strings(s.get("target")).as_slice() {
                [kind, name] => Some((kind.clone(), name.clone())),
                _ => None,
            };
            for key in DESK {
                if let Some(v) = s.get(key) {
                    c.desk.insert(key.to_string(), v.clone());
                }
            }
            let closing = s.get("closing").and_then(Value::as_f64).unwrap_or(0.0);
            c.closing = if closing > 0.0 { closing.max(t + 1.0) } else { 0.0 };
            c.hooked = s.get("hooked").and_then(Value::as_bool).unwrap_or(false);
            c.brand = match (s.get("brand").and_then(Value::as_str), &c.target) {
                (Some(brand), _) => brand.to_string(),
                (None, Some((kind, name))) if kind == "web" => name.clone(),
                _ => String::new(),
            };
            for (brand, side) in s.get("parked").and_then(Value::as_object).into_iter().flatten() {
                let side = Side {
                    tabs: strings(side.get("tabs")),
                    owned: strings(side.get("owned")).into_iter().collect(),
                    urls: Vec::new(),
                };
                c.parked.insert(brand.clone(), side);
            }
            self.map.insert(sid.clone(), c);
        }
        data.get("epochs").and_then(Value::as_object).cloned().unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn a_session_without_a_stop_hook_closes_its_tabs_after_it_went_quiet() {
        let mut ctxs = Contexts::default();
        let t = now();
        for sid in ["plain", "hooked", "nothing-open"] {
            let c = ctxs.get(sid);
            c.used = t - IDLE_CLOSE_S - 1.0;
            if sid != "nothing-open" {
                c.owned.insert("t5".into());
            }
        }
        ctxs.find("hooked").unwrap().hooked = true;
        assert_eq!(ctxs.closing_due(t), vec!["plain".to_string()]);
        ctxs.find("plain").unwrap().used = t;
        assert!(ctxs.closing_due(t).is_empty());
        assert_eq!(ctxs.next_closing(), Some(t + IDLE_CLOSE_S));
        ctxs.find("hooked").unwrap().closing = t + 20.0;
        assert_eq!(ctxs.next_closing(), Some(t + 20.0));
    }

    #[test]
    fn a_session_keeps_its_tabs_apart_per_browser() {
        let mut c = Ctx::scratch("s", "Wisply #1");
        c.settle("wisply");
        c.tabs = vec!["t2".into(), "t1".into()];
        c.owned = ["t1".to_string(), "t2".to_string()].into();
        c.settle("brave");
        assert!(c.tabs.is_empty() && c.owned.is_empty() && c.any_owned());
        c.tabs = vec!["t1".into(), "t54".into()];
        c.owned.insert("t54".into());
        assert_eq!(c.parked_with("t2").as_deref(), Some("wisply"));
        assert_eq!(c.parked_with("t1"), None);
        assert_eq!(c.side_of("t1").as_deref(), Some("brave"));
        assert_eq!(c.side_of("t2").as_deref(), Some("wisply"));
        assert_eq!(c.side_of("t9"), None);
        assert_eq!(c.owned_in("wisply").into_iter().collect::<Vec<_>>(), ["t1", "t2"]);
        assert_eq!(c.owned_in("brave").into_iter().collect::<Vec<_>>(), ["t54"]);
        assert!(c.owned_in("chrome").is_empty());
        c.shut("wisply", &["t1".to_string()].into());
        c.settle("wisply");
        assert_eq!(c.tabs, ["t2"]);
        assert_eq!(c.seen()["brave"], ["t1", "t54"]);
        c.disown();
        assert!(!c.any_owned() && c.parked.contains_key("brave"));
    }

    #[test]
    fn a_session_from_before_the_update_keeps_its_tabs_in_the_first_browser() {
        let mut c = Ctx::scratch("s", "Wisply #1");
        c.tabs = vec!["t7".into()];
        c.owned.insert("t7".into());
        assert_eq!(c.owned_in("brave").len(), 1);
        c.settle("brave");
        assert_eq!(c.tabs, ["t7"]);
        assert!(c.parked.is_empty());
    }

    #[test]
    fn repeated_failures_get_a_note_then_a_brake() {
        let mut fails = Fails::default();
        let a = argv(&["click", "e9"]);
        let err = "err: no element e9".to_string();
        assert_eq!(fails.repeated(&a, err.clone(), true).ok().as_deref(), Some(err.as_str()));
        assert_eq!(fails.repeated(&a, err.clone(), true).ok().as_deref(), Some(err.as_str()));
        let third = fails.repeated(&a, err.clone(), true).ok().unwrap();
        assert!(third.ends_with("failed 3 times in a row with this error: repeating it will not help"), "{third}");
        assert!(fails.repeated(&a, err.clone(), true).is_ok());
        let Err((wait, text)) = fails.repeated(&a, err.clone(), true) else { panic!("no brake at 5") };
        assert_eq!(wait, Duration::from_secs(1));
        assert!(text.contains("! STOP: the same command failed 5 times in a row") && text.contains("waited 1 s"));
        let Err((wait, _)) = fails.repeated(&a, err.clone(), true) else { panic!("no brake at 6") };
        assert_eq!(wait, Duration::from_secs(2));
        assert_eq!(fails.repeated(&a, "err: other".into(), true).ok().as_deref(), Some("err: other"));
        assert!(fails.repeated(&a, err.clone(), false).is_ok());
        fails.forget(&a);
        assert!(fails.0.is_empty());
        for i in 0..30 {
            let _ = fails.repeated(&argv(&["x", &i.to_string()]), err.clone(), true);
        }
        assert_eq!(fails.0.len(), FAILS_KEPT);
        assert_eq!(fails.0[0].0, argv(&["x", "10"]));
    }

    #[test]
    fn the_code_mode_tip_comes_once_after_six_quick_calls() {
        let tip = |c: &mut Ctx, at: f64| c.tip_due(at, at);
        let mut ctx = Ctx::scratch("s", "Wisply");
        let tips: Vec<bool> = (0..5).map(|i| tip(&mut ctx, f64::from(i) * 200.0)).collect();
        assert_eq!(tips, vec![false; 5]);
        let quick: Vec<bool> = (0..6).map(|i| tip(&mut ctx, 2000.0 + f64::from(i))).collect();
        assert_eq!(quick, vec![false, false, true, false, false, true]);
        let mut side = Contexts::side();
        assert!(!(0..10).any(|i| tip(side.get("s"), f64::from(i))));
        ctx.code_mode_at(3000.0);
        assert!(!(0..10).any(|i| tip(&mut ctx, 3001.0 + f64::from(i))));
        let late: Vec<bool> = (0..3).map(|i| tip(&mut ctx, 4000.0 + f64::from(i))).collect();
        assert_eq!(late, vec![false, false, true]);
        let chain: Vec<bool> = (0..9).map(|i| ctx.tip_due(5000.0 + f64::from(i), 5000.5 + f64::from(i))).collect();
        assert_eq!(chain, vec![false; 9], "a; b; c in one shell call is one step");
        assert!(!(0..6).any(|i| tip(&mut ctx, 5020.0 + f64::from(i))), "it just joined commands by itself");
        let long_after: Vec<bool> = (0..3).map(|i| tip(&mut ctx, 9000.0 + f64::from(i))).collect();
        assert_eq!(long_after, vec![false, false, true]);
    }

    #[test]
    fn sessions_get_groups_and_survive_a_restart() {
        let home = std::env::temp_dir().join(format!("lt-ctx-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let mut ctxs = Contexts::default();
        assert_eq!(ctxs.get("").group, "Wisply");
        assert_eq!(ctxs.get("a").group, "Wisply #1");
        assert_eq!(ctxs.get("b").group, "Wisply #2");
        let a = ctxs.get("a");
        a.tabs = vec!["t4".into(), "t2".into()];
        a.owned.insert("t4".into());
        a.target = Some(("web".into(), "brave".into()));
        let epochs: Map<String, Value> = [("brave".to_string(), json!(7))].into_iter().collect();
        ctxs.save(&home, &epochs);
        let mut back = Contexts::default();
        assert_eq!(back.load(&home), epochs);
        let a = back.get("a");
        assert_eq!((a.group.as_str(), a.tabs.len(), a.owned.contains("t4")), ("Wisply #1", 2, true));
        assert_eq!(a.target, Some(("web".into(), "brave".into())));
        assert_eq!(back.get("c").group, "Wisply #3");
        back.get("c").tabs.push("t9".into());
        back.reset_but(1, Some("c"));
        assert!(back.get("a").tabs.is_empty());
        assert_eq!(back.get("c").tabs, ["t9"]);
        back.note_resets(2);
        assert!(back.get("c").tabs.is_empty());
        let saved: Value = serde_json::from_str(&fs::read_to_string(home.join("sessions.json")).unwrap()).unwrap();
        assert_eq!(saved["sessions"]["a"]["windows"], json!({}));
        assert!(saved["sessions"].get("").is_none());
        fs::remove_dir_all(&home).unwrap();
    }
}
