use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::config::{Config, dir};
use crate::log::Log;
use crate::model::{MB, Proc, Sample, short_name};
use crate::plat::Platform;
use crate::score::protected;

const FILE: &str = "mode-state.json";
const RESUME_MARGIN_PCT: f32 = 8.0;
const FOR_RAM: i32 = 0;
/// Paused by the brake: free memory does not wake it.
const FOR_LOAD: i32 = 1;
/// The longest pause. Whoever waits for the program gives up after a while, and a server drops a silent download.
const HOLD_MS: u64 = 60_000;
/// After a pause the program runs at least this long before the next one.
const REST_MS: u64 = 30_000;
const AGAIN: u8 = 3;
const BYTES_PER_MBIT: u64 = 125_000;
/// Moving less than this, a program is not what fills a disk. Low, because small scattered reads fill a hard drive
/// at half a MB per second.
const DISK_CULPRIT: u64 = MB / 4;
/// A download writes about what comes in; less than this share of it and the program is not the one loading.
const NET_CULPRIT_SHARE: u64 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    Off,
    Play,
    Afk,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Manual {
    Play,
    Afk,
}

pub fn decide(game: bool, idle: Option<u64>, afk_secs: u64, manual: Option<Manual>) -> Mode {
    match manual {
        Some(Manual::Afk) => Mode::Afk,
        Some(Manual::Play) => Mode::Play,
        None if !game => Mode::Off,
        None => match idle {
            Some(s) if s >= afk_secs => Mode::Afk,
            _ => Mode::Play,
        },
    }
}

impl Mode {
    pub fn word(self) -> &'static str {
        match self {
            Mode::Off => "off",
            Mode::Play => "playing",
            Mode::Afk => "afk",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Held {
    pid: u32,
    name: String,
    value: i32,
    /// When a pause began. Not saved: the clock starts again with the daemon.
    since: u64,
    again: u8,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    prio: Vec<Held>,
    suspended: Vec<Held>,
    plan: Option<String>,
    trimmed_at: u64,
}

impl State {
    fn empty(&self) -> bool {
        self.prio.is_empty() && self.suspended.is_empty() && self.plan.is_none()
    }

    fn held(list: &[Held]) -> Value {
        Value::Array(list.iter().map(|h| json!({"pid": h.pid, "name": h.name, "value": h.value})).collect())
    }

    fn read(v: &Value, key: &str) -> Vec<Held> {
        let rows = v.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
        rows.iter()
            .filter_map(|r| {
                Some(Held {
                    pid: r.get("pid")?.as_u64()? as u32,
                    name: r.get("name")?.as_str()?.to_string(),
                    value: r.get("value").and_then(Value::as_i64).unwrap_or(0) as i32,
                    since: 0,
                    again: 0,
                })
            })
            .collect()
    }

    fn to_json(&self) -> Value {
        json!({"prio": Self::held(&self.prio), "suspended": Self::held(&self.suspended), "plan": self.plan})
    }

    fn from_json(v: &Value) -> State {
        State {
            prio: Self::read(v, "prio"),
            suspended: Self::read(v, "suspended"),
            plan: v.get("plan").and_then(Value::as_str).map(String::from),
            trimmed_at: 0,
        }
    }
}

pub struct Engine {
    file: PathBuf,
    state: State,
    log: Log,
    moved: HashMap<u32, u64>,
    looked_ms: u64,
    rested: HashMap<u32, u64>,
    disk_since: Option<u64>,
    net_since: Option<u64>,
    /// The power plan was looked at since the game began. Every look starts two programs.
    plan_seen: bool,
}

/// Whether `busy` has lasted `secs`; `since` holds its start.
fn lasting(since: &mut Option<u64>, busy: bool, now_ms: u64, secs: u64) -> bool {
    if !busy {
        *since = None;
        return false;
    }
    now_ms.saturating_sub(*since.get_or_insert(now_ms)) >= secs * 1000
}

fn same(sample: &Sample, h: &Held) -> bool {
    sample.proc(h.pid).is_some_and(|p| p.name.to_lowercase() == h.name)
}

impl Engine {
    pub fn load(home: &Path) -> Engine {
        let folder = dir(home);
        let file = folder.join(FILE);
        let state = fs::read_to_string(&file)
            .ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .map(|v| State::from_json(&v))
            .unwrap_or_default();
        Engine {
            file,
            state,
            log: Log::new(&folder),
            moved: HashMap::new(),
            looked_ms: 0,
            rested: HashMap::new(),
            disk_since: None,
            net_since: None,
            plan_seen: false,
        }
    }

    pub fn active(&self) -> bool {
        !self.state.empty()
    }

    pub fn summary(&self) -> String {
        let s = &self.state;
        format!(
            "{} lowered or raised, {} paused, power plan {}",
            s.prio.len(),
            s.suspended.len(),
            if s.plan.is_some() { "changed" } else { "untouched" }
        )
    }

    fn save(&self) {
        if self.state.empty() {
            let _ = fs::remove_file(&self.file);
            return;
        }
        if let Some(parent) = self.file.parent() {
            let _ = fs::create_dir_all(parent);
        }
        let _ = wisply_core::save(&self.file, self.state.to_json().to_string());
    }

    pub fn restore_all(&mut self, p: &mut dyn Platform) {
        let sample = p.sample();
        if sample.procs.is_empty() {
            return;
        }
        self.wake(p, &sample, |_| true);
        for h in std::mem::take(&mut self.state.prio) {
            if same(&sample, &h) && p.set_priority(h.pid, h.value) {
                self.log.add(
                    "priority",
                    &format!("{} back to normal", short_name(&h.name)),
                    &format!("pid {}", h.pid),
                    0,
                );
            }
        }
        if let Some(plan) = self.state.plan.take()
            && p.set_power_plan(&plan)
        {
            self.log.add("power", "power plan restored", &plan, 0);
        }
        self.save();
    }

    fn drop_gone(&mut self, sample: &Sample) {
        self.state.prio.retain(|h| same(sample, h));
        self.state.suspended.retain(|h| same(sample, h));
    }

    fn lower(&mut self, p: &mut dyn Platform, proc: &Proc, level: i32, why: &str) {
        if let Some(h) = self.state.prio.iter_mut().find(|h| h.pid == proc.pid) {
            if h.again < AGAIN && p.priority(proc.pid).is_some_and(|now| now != level) {
                h.again += 1;
                if p.set_priority(proc.pid, level) {
                    let what = format!("{} {why}, again", short_name(&proc.name));
                    self.log.add("priority", &what, &format!("pid {}", proc.pid), 0);
                }
            }
            return;
        }
        let Some(orig) = p.priority(proc.pid) else { return };
        if orig == level {
            return;
        }
        let held = Held { pid: proc.pid, name: proc.name.to_lowercase(), value: orig, since: 0, again: 0 };
        self.state.prio.push(held);
        self.save();
        if p.set_priority(proc.pid, level) {
            self.log.add("priority", &format!("{} {why}", short_name(&proc.name)), &format!("pid {}", proc.pid), 0);
        } else {
            self.state.prio.pop();
            self.save();
        }
    }

    fn power(&mut self, p: &mut dyn Platform) {
        if self.state.plan.is_some() || std::mem::replace(&mut self.plan_seen, true) {
            return;
        }
        let (Some(now), Some(fast)) = (p.power_plan(), p.fast_power_plan()) else { return };
        if now == fast {
            return;
        }
        self.state.plan = Some(now);
        self.save();
        if p.set_power_plan(&fast) {
            self.log.add("power", "high performance plan on", &fast, 0);
        } else {
            self.state.plan = None;
            self.save();
        }
    }

    fn pause(&mut self, p: &mut dyn Platform, v: &Proc, value: i32, why: &str) {
        self.state.suspended.push(Held {
            pid: v.pid,
            name: v.name.to_lowercase(),
            value,
            since: self.looked_ms,
            again: 0,
        });
        self.save();
        if p.suspend(v.pid) {
            self.log.add("pause", &format!("{} paused, {why}", short_name(&v.name)), &format!("pid {}", v.pid), 0);
        } else {
            self.state.suspended.pop();
            self.save();
        }
    }

    fn wake(&mut self, p: &mut dyn Platform, sample: &Sample, done: impl Fn(&Held) -> bool) {
        let (go, stay): (Vec<Held>, _) = std::mem::take(&mut self.state.suspended).into_iter().partition(done);
        self.state.suspended = stay;
        if go.is_empty() {
            return;
        }
        for h in go {
            if !same(sample, &h) {
                continue;
            }
            if p.resume(h.pid) {
                self.rested.insert(h.pid, sample.at_ms);
                self.log.add("resume", &format!("{} continued", short_name(&h.name)), &format!("pid {}", h.pid), 0);
            } else {
                self.state.suspended.push(h);
            }
        }
        self.save();
    }

    /// Whether a program waits already or had its pause a moment ago.
    fn had_its_turn(&self, pid: u32) -> bool {
        self.rested.contains_key(&pid) || self.state.suspended.iter().any(|h| h.pid == pid)
    }

    /// Bytes per second each program moved since the last look.
    fn rates(&mut self, sample: &Sample) -> HashMap<u32, u64> {
        let ms = sample.at_ms.saturating_sub(self.looked_ms);
        let now: HashMap<u32, u64> = sample.procs.iter().map(|x| (x.pid, x.io)).collect();
        let before = std::mem::replace(&mut self.moved, now);
        self.looked_ms = sample.at_ms;
        if ms == 0 {
            return HashMap::new();
        }
        let rate = |x: &Proc| before.get(&x.pid).map(|was| (x.pid, x.io.saturating_sub(*was) * 1000 / ms));
        sample.procs.iter().filter_map(rate).collect()
    }

    /// A full disk makes the game hang and a full line the voice chat: the program behind it waits, a minute at a time.
    fn brake(&mut self, p: &mut dyn Platform, sample: &Sample, cfg: &Config, spare: &[u32], game: &[String]) {
        let rates = self.rates(sample);
        if !cfg.brake {
            return;
        }
        let limit = cfg.net_busy_mbit * BYTES_PER_MBIT;
        let came = sample.net_in.unwrap_or(0);
        let disk_full = sample.disk_busy.is_some_and(|b| b >= cfg.disk_busy_pct);
        let disk = lasting(&mut self.disk_since, disk_full, sample.at_ms, cfg.brake_secs);
        let net = lasting(&mut self.net_since, limit > 0 && came >= limit, sample.at_ms, cfg.brake_secs);
        let (floor, why) = if disk {
            (DISK_CULPRIT, "a disk is fully busy".to_string())
        } else if net {
            (came / NET_CULPRIT_SHARE, format!("{} Mbit/s coming in", came / BYTES_PER_MBIT))
        } else {
            return;
        };
        let may = |x: &&Proc| {
            let short = short_name(&x.name);
            cfg.pausable.contains(&short)
                && !game.contains(&short)
                && !protected(cfg, &x.name)
                && !spare.contains(&x.pid)
                && !self.had_its_turn(x.pid)
        };
        let rate = |x: &Proc| rates.get(&x.pid).copied().unwrap_or(0);
        let culprit = sample.procs.iter().filter(may).max_by_key(|x| rate(x)).filter(|x| rate(x) >= floor);
        if let Some(v) = culprit {
            self.pause(p, v, FOR_LOAD, &why);
        }
    }

    fn suspend_for_ram(&mut self, p: &mut dyn Platform, sample: &Sample, cfg: &Config, spare: &[u32]) {
        let pct = sample.mem_pct();
        if pct > cfg.ram_suspend_pct {
            let victim = sample
                .procs
                .iter()
                .filter(|x| builder(cfg, x) && !spare.contains(&x.pid) && !self.had_its_turn(x.pid))
                .max_by_key(|x| x.rss);
            if let Some(v) = victim {
                self.pause(p, v, FOR_RAM, &format!("RAM at {pct:.0} %"));
            }
        } else if pct < cfg.ram_suspend_pct - RESUME_MARGIN_PCT {
            self.wake(p, sample, |h| h.value == FOR_RAM);
        }
    }

    fn trim_idle(&mut self, p: &mut dyn Platform, sample: &Sample, cfg: &Config, spare: &[u32], game: &[String]) {
        let now = sample.at_ms;
        if self.state.trimmed_at != 0 && now.saturating_sub(self.state.trimmed_at) < cfg.trim_every_secs * 1000 {
            return;
        }
        self.state.trimmed_at = now.max(1);
        let floor = cfg.trim_min_mb * MB;
        for x in &sample.procs {
            let skip = x.rss < floor
                || spare.contains(&x.pid)
                || protected(cfg, &x.name)
                || game.contains(&short_name(&x.name))
                || self.state.suspended.iter().any(|h| h.pid == x.pid);
            if !skip && p.trim(x.pid) {
                self.log.add(
                    "memory",
                    &format!("{} memory released", short_name(&x.name)),
                    &format!("pid {}", x.pid),
                    x.rss,
                );
            }
        }
    }

    pub fn tick(&mut self, p: &mut dyn Platform, sample: &Sample, cfg: &Config, game: Option<&str>, mode: Mode) {
        if !cfg.act || mode != Mode::Play {
            if self.active() {
                self.restore_all(p);
            }
            self.state.trimmed_at = 0;
            self.moved.clear();
            self.rested.clear();
            self.disk_since = None;
            self.net_since = None;
            self.plan_seen = false;
            return;
        }
        if sample.procs.is_empty() {
            return;
        }
        self.drop_gone(sample);
        let mut spare = sample.foreground.map(|f| sample.descendants(f)).unwrap_or_default();
        spare.push(std::process::id());
        let game_names: Vec<String> = game.map(|g| cfg.game_procs(g)).unwrap_or_default();
        let levels = p.levels();
        self.power(p);
        for x in &sample.procs {
            let short = short_name(&x.name);
            if game_names.contains(&short) {
                self.lower(p, x, levels.boost, "raised for the game");
            } else if spare.contains(&x.pid) || protected(cfg, &x.name) {
                continue;
            } else if builder(cfg, x) {
                self.lower(p, x, levels.lowest, "lowered while you play");
            } else if cfg.background.contains(&short) {
                self.lower(p, x, levels.low, "quieter while you play");
            }
        }
        let now = sample.at_ms;
        self.rested.retain(|_, woke| now.saturating_sub(*woke) < REST_MS);
        self.wake(p, sample, |h| now.saturating_sub(h.since) >= HOLD_MS || spare.contains(&h.pid));
        self.brake(p, sample, cfg, &spare, &game_names);
        self.suspend_for_ram(p, sample, cfg, &spare);
        self.trim_idle(p, sample, cfg, &spare, &game_names);
    }
}

pub fn builder(cfg: &Config, p: &Proc) -> bool {
    !protected(cfg, &p.name) && cfg.builders.contains(&short_name(&p.name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{BOOST, Fake, LOW, LOWEST, NORMAL, proc};
    use crate::model::GB;

    fn home(tag: &str) -> PathBuf {
        let h = std::env::temp_dir().join(format!("wpc-mode-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&h);
        h
    }

    fn acting() -> Config {
        Config { act: true, trim_min_mb: 100, ..Config::default() }
    }

    fn world() -> Fake {
        let mut f = Fake::with(vec![
            proc(1, 0, "wt.exe", 100 * MB),
            proc(2, 1, "claude.exe", 200 * MB),
            proc(3, 0, "claude.exe", 200 * MB),
            proc(4, 0, "cargo.exe", 300 * MB),
            proc(5, 0, "game.exe", GB),
            proc(6, 0, "OneDrive.exe", 400 * MB),
            proc(7, 0, "javaw.exe", 2 * GB),
            proc(8, 0, "notes.exe", 50 * MB),
        ]);
        f.sample.foreground = Some(1);
        f.sample.cores = 4;
        f
    }

    fn snap(f: &mut Fake, ms: u64) -> Sample {
        f.sample.at_ms = ms;
        f.sample()
    }

    #[test]
    fn the_mode_follows_game_input_and_hand_switches() {
        assert_eq!(decide(false, Some(0), 300, None), Mode::Off);
        assert_eq!(decide(true, Some(10), 300, None), Mode::Play);
        assert_eq!(decide(true, Some(299), 300, None), Mode::Play);
        assert_eq!(decide(true, Some(300), 300, None), Mode::Afk);
        assert_eq!(decide(true, Some(4000), 300, None), Mode::Afk);
        assert_eq!(decide(true, Some(0), 300, None), Mode::Play);
        assert_eq!(decide(true, None, 300, None), Mode::Play);
        assert_eq!(decide(false, None, 300, Some(Manual::Play)), Mode::Play);
        assert_eq!(decide(true, Some(0), 300, Some(Manual::Afk)), Mode::Afk);
    }

    #[test]
    fn playing_lowers_builders_but_not_the_foreground_session_or_protected_programs() {
        let h = home("lower");
        let mut e = Engine::load(&h);
        let mut f = world();
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        assert_eq!(f.prio[&3], LOWEST);
        assert_eq!(f.prio[&4], LOWEST);
        assert_eq!(f.prio[&2], NORMAL);
        assert_eq!(f.prio[&5], BOOST);
        assert_eq!(f.prio[&6], LOW);
        assert_eq!(f.prio[&7], NORMAL);
        assert_eq!(f.prio[&8], NORMAL);
        assert_eq!(f.plan, "fast");
        assert!(
            f.trimmed.contains(&3) && !f.trimmed.contains(&2) && !f.trimmed.contains(&5) && !f.trimmed.contains(&7)
        );
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn nothing_changes_while_acting_is_off() {
        let h = home("off");
        let mut e = Engine::load(&h);
        let mut f = world();
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &Config::default(), Some("game.exe"), Mode::Play);
        assert!(f.calls.is_empty() && !e.active());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn going_afk_or_leaving_the_game_restores_everything_exactly() {
        for end in [Mode::Afk, Mode::Off] {
            let h = home("restore");
            let mut e = Engine::load(&h);
            let mut f = world();
            f.prio.insert(4, 7);
            let before = f.prio.clone();
            let s = snap(&mut f, 1000);
            e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
            assert!(e.active() && h.join("pc").join(FILE).is_file());
            let s = snap(&mut f, 6000);
            e.tick(&mut f, &s, &acting(), Some("game.exe"), end);
            assert_eq!(f.prio, before);
            assert_eq!(f.plan, "balanced");
            assert!(!e.active() && !h.join("pc").join(FILE).exists());
            fs::remove_dir_all(&h).ok();
        }
    }

    #[test]
    fn the_power_plan_is_looked_at_once_a_game() {
        for plan in ["fast", "balanced"] {
            let h = home("plan-once");
            let mut e = Engine::load(&h);
            let mut f = world();
            f.plan = plan.into();
            for (round, mode) in [Mode::Play, Mode::Play, Mode::Play, Mode::Off, Mode::Play].into_iter().enumerate() {
                let s = snap(&mut f, 1000 + round as u64 * 5000);
                e.tick(&mut f, &s, &acting(), Some("game.exe"), mode);
                assert_eq!(f.plan, if mode == Mode::Play { "fast" } else { plan });
            }
            assert_eq!(f.plan_looks, 2, "{plan}");
            fs::remove_dir_all(&h).ok();
        }
    }

    #[test]
    fn a_crashed_daemon_restores_from_the_file_at_the_next_start() {
        let h = home("crash");
        let mut f = world();
        {
            let mut e = Engine::load(&h);
            let s = snap(&mut f, 1000);
            f.sample.mem_used = 95;
            let s2 = Sample { mem_used: 95, ..s };
            e.tick(&mut f, &s2, &acting(), Some("game.exe"), Mode::Play);
            assert!(!f.suspended.is_empty() && f.prio[&4] == LOWEST);
        }
        let mut again = Engine::load(&h);
        assert!(again.active());
        again.restore_all(&mut f);
        assert!(f.suspended.is_empty());
        assert_eq!(f.prio[&4], NORMAL);
        assert_eq!(f.plan, "balanced");
        assert!(!again.active());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_reused_process_id_is_never_touched_on_restore() {
        let h = home("reuse");
        let mut f = world();
        let mut e = Engine::load(&h);
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        f.sample.procs.iter_mut().find(|p| p.pid == 4).unwrap().name = "other.exe".into();
        f.calls.clear();
        e.restore_all(&mut f);
        assert!(!f.calls.iter().any(|c| c.starts_with("prio 4 ")));
        assert_eq!(f.prio[&3], NORMAL);
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_program_that_could_not_continue_is_tried_again() {
        let h = home("stuck");
        let (mut e, mut f, cfg) = (Engine::load(&h), world(), acting());
        f.sample.mem_used = 99;
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &cfg, Some("game"), Mode::Play);
        assert_eq!(f.suspended.len(), 1);
        f.stuck = true;
        e.restore_all(&mut f);
        assert!(f.suspended.len() == 1 && Engine::load(&h).active());
        f.stuck = false;
        let procs = std::mem::take(&mut f.sample.procs);
        e.restore_all(&mut f);
        assert_eq!(f.suspended.len(), 1, "an empty list of programs says nothing");
        f.sample.procs = procs;
        e.restore_all(&mut f);
        assert!(f.suspended.is_empty() && !e.active());
        let _ = fs::remove_dir_all(h);
    }

    #[test]
    fn scarce_memory_pauses_the_biggest_builder_and_lets_it_go_again() {
        let h = home("ram");
        let mut e = Engine::load(&h);
        let mut f = world();
        f.sample.mem_used = 95;
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        assert_eq!(f.suspended, [4]);
        let s = snap(&mut f, 6000);
        e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        assert_eq!(f.suspended.len(), 2);
        f.sample.mem_used = 70;
        let s = snap(&mut f, 11_000);
        e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        assert!(f.suspended.is_empty());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn the_game_mode_never_pauses_the_foreground_session_or_the_game() {
        let h = home("spare");
        let mut e = Engine::load(&h);
        let mut f = world();
        f.sample.mem_used = 99;
        for i in 0..6 {
            let s = snap(&mut f, 1000 + i * 5000);
            e.tick(&mut f, &s, &acting(), Some("game.exe"), Mode::Play);
        }
        assert!(f.suspended.iter().all(|p| [3, 4].contains(p)), "{:?}", f.suspended);
        assert!(!f.suspended.contains(&2) && !f.suspended.contains(&5) && !f.suspended.contains(&7));
        fs::remove_dir_all(&h).ok();
    }

    /// Ticks every 5 s; `move_mb` is what each program moves in between.
    fn play(e: &mut Engine, f: &mut Fake, cfg: &Config, ticks: std::ops::Range<u64>, move_mb: &[(u32, u64)]) {
        for i in ticks {
            for (pid, mb) in move_mb {
                if !f.suspended.contains(pid) {
                    f.sample.procs.iter_mut().find(|p| p.pid == *pid).unwrap().io += mb * MB;
                }
            }
            let s = snap(f, 1000 + i * 5000);
            e.tick(f, &s, cfg, Some("minecraft"), Mode::Play);
        }
    }

    fn loaded() -> Fake {
        let mut f = world();
        for (pid, name) in [(20, "python.exe"), (21, "curl.exe"), (22, "steam.exe")] {
            f.sample.procs.push(proc(pid, 0, name, 50 * MB));
            f.prio.insert(pid, NORMAL);
        }
        f.sample.foreground = Some(7);
        f
    }

    #[test]
    fn a_full_disk_pauses_the_program_behind_it_a_minute_at_a_time() {
        let h = home("disk");
        let (mut e, mut f) = (Engine::load(&h), loaded());
        f.sample.disk_busy = Some(100.0);
        let load = [(20, 200), (21, 6), (7, 900), (3, 800), (22, 700)];
        play(&mut e, &mut f, &acting(), 0..2, &load);
        assert!(f.suspended.is_empty(), "not before the load lasts");
        play(&mut e, &mut f, &acting(), 2..3, &load);
        assert_eq!(f.suspended, [20]);
        f.sample.disk_busy = Some(5.0);
        play(&mut e, &mut f, &acting(), 3..14, &[]);
        assert_eq!(f.suspended, [20]);
        play(&mut e, &mut f, &acting(), 14..15, &[]);
        assert!(f.suspended.is_empty(), "nobody waits longer than a minute");
        f.sample.disk_busy = Some(100.0);
        play(&mut e, &mut f, &acting(), 15..20, &[(20, 200)]);
        assert!(f.suspended.is_empty(), "it gets on between two pauses");
        play(&mut e, &mut f, &acting(), 20..21, &[(20, 200)]);
        assert_eq!(f.suspended, [20]);
        let s = snap(&mut f, 110_000);
        e.tick(&mut f, &s, &acting(), Some("minecraft"), Mode::Afk);
        assert!(f.suspended.is_empty() && !e.active());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_pause_for_memory_ends_too_when_memory_stays_scarce() {
        let h = home("ramlong");
        let (mut e, mut f) = (Engine::load(&h), world());
        f.sample.mem_used = 95;
        play(&mut e, &mut f, &acting(), 0..12, &[]);
        assert_eq!(f.suspended, [4, 3]);
        play(&mut e, &mut f, &acting(), 12..13, &[]);
        assert_eq!(f.suspended, [3], "a paused build never gives its memory back");
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_paused_program_you_open_goes_on_at_once() {
        let h = home("front");
        let (mut e, mut f) = (Engine::load(&h), world());
        f.sample.mem_used = 95;
        play(&mut e, &mut f, &acting(), 0..2, &[]);
        assert_eq!(f.suspended, [4, 3]);
        f.sample.foreground = Some(3);
        play(&mut e, &mut f, &acting(), 2..3, &[]);
        assert!(!f.suspended.contains(&3) && f.suspended.contains(&4));
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_full_line_pauses_the_download_but_not_a_program_that_only_works() {
        let h = home("net");
        let (mut e, mut f) = (Engine::load(&h), loaded());
        f.sample.net_in = Some(8 * MB);
        play(&mut e, &mut f, &acting(), 0..5, &[(20, 5), (22, 40)]);
        assert!(f.suspended.is_empty(), "the browser or Steam loads, not python");
        play(&mut e, &mut f, &acting(), 5..6, &[(20, 5), (21, 40)]);
        assert_eq!(f.suspended, [21]);
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_short_burst_the_front_window_or_a_switched_off_brake_pause_nothing() {
        let h = home("burst");
        let (mut e, mut f) = (Engine::load(&h), loaded());
        for i in 0..8 {
            f.sample.disk_busy = Some(if i % 2 == 0 { 100.0 } else { 10.0 });
            play(&mut e, &mut f, &acting(), i..i + 1, &[(20, 200)]);
        }
        f.sample.disk_busy = Some(100.0);
        f.sample.foreground = Some(20);
        play(&mut e, &mut f, &acting(), 8..14, &[(20, 200)]);
        f.sample.foreground = Some(7);
        let off = Config { brake: false, ..acting() };
        play(&mut e, &mut f, &off, 14..20, &[(20, 200)]);
        assert!(f.suspended.is_empty());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn free_memory_does_not_wake_what_the_brake_paused() {
        let h = home("both");
        let (mut e, mut f) = (Engine::load(&h), loaded());
        f.sample.disk_busy = Some(100.0);
        play(&mut e, &mut f, &acting(), 0..3, &[(20, 200)]);
        f.sample.disk_busy = Some(5.0);
        f.sample.mem_used = 95;
        play(&mut e, &mut f, &acting(), 3..4, &[]);
        assert_eq!(f.suspended, [20, 4]);
        f.sample.mem_used = 50;
        play(&mut e, &mut f, &acting(), 4..5, &[]);
        assert_eq!(f.suspended, [20]);
        assert_eq!(State::from_json(&e.state.to_json()).to_json(), e.state.to_json());
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn minecraft_is_raised_by_its_java_name_and_restored() {
        let h = home("mc");
        let mut e = Engine::load(&h);
        let mut f = world();
        let s = snap(&mut f, 1000);
        e.tick(&mut f, &s, &acting(), Some("minecraft"), Mode::Play);
        assert_eq!(f.prio[&7], BOOST);
        let s = snap(&mut f, 2000);
        e.tick(&mut f, &s, &acting(), None, Mode::Off);
        assert_eq!(f.prio[&7], NORMAL);
        assert!(!f.trimmed.contains(&7));
        fs::remove_dir_all(&h).ok();
    }

    #[test]
    fn a_priority_that_something_else_took_back_is_set_again_three_times() {
        let h = home("again");
        let (mut e, mut f) = (Engine::load(&h), world());
        for at in 1..=5 {
            let s = snap(&mut f, at * 1000);
            e.tick(&mut f, &s, &acting(), Some("minecraft"), Mode::Play);
            assert_eq!(f.prio[&7], if at <= 4 { BOOST } else { NORMAL }, "look {at}");
            f.prio.insert(7, NORMAL);
        }
        assert_eq!(f.calls.iter().filter(|c| *c == "prio 7 -5").count(), 4);
        let s = snap(&mut f, 6000);
        e.tick(&mut f, &s, &acting(), None, Mode::Off);
        assert_eq!(f.prio[&7], NORMAL);
        fs::remove_dir_all(&h).ok();
    }
}
