use std::panic::{self, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::{Call, Fail};
use wisply_pc::config::Config;
use wisply_pc::mode::{Manual, Mode};
use wisply_pc::{Pc, notify, plat};

use super::{Daemon, Out, game};

const OFF_CHECK: Duration = Duration::from_secs(10);
/// A look costs some 14 ms of CPU. Only a running game that Wisply makes room for needs one at every tick.
const CALM_TICKS: u64 = 2;
const ABANDONED_EVERY: Duration = Duration::from_secs(600);

static PC: OnceLock<Mutex<Pc>> = OnceLock::new();

fn make(home: &Path) -> Mutex<Pc> {
    Mutex::new(Pc::new(home, &wisply_proto::user_dir(), plat::system(), Box::new(notify::send)))
}

fn lock(home: &Path) -> MutexGuard<'static, Pc> {
    PC.get_or_init(|| make(home)).lock().unwrap_or_else(|e| e.into_inner())
}

fn nap(cfg: &Config, playing: &str) -> Duration {
    let ticks = if cfg.act && !playing.is_empty() { 1 } else { CALM_TICKS };
    Duration::from_secs(cfg.tick_secs.saturating_mul(ticks))
}

pub fn start(home: PathBuf) {
    let _ = thread::Builder::new().name("pc".into()).spawn(move || {
        drop(lock(&home));
        let mut cleaned: Option<Instant> = None;
        loop {
            if cleaned.is_none_or(|at| at.elapsed() >= ABANDONED_EVERY) {
                cleaned = Some(Instant::now());
                end_abandoned(&home);
            }
            let cfg = Config::load(&home);
            if !cfg.enabled {
                thread::sleep(OFF_CHECK);
                continue;
            }
            let playing = game::running();
            let tick = panic::catch_unwind(AssertUnwindSafe(|| lock(&home).tick(&playing)));
            if tick.is_err() {
                eprintln!("wisply pc: a check failed, see the panic above");
            }
            thread::sleep(nap(&cfg, &playing));
        }
    });
}

/// Our own programs that were started and never ran, as a status line whose starter Claude Code ended too early.
#[cfg(windows)]
fn end_abandoned(home: &Path) {
    let ended = plat::table::end_abandoned(&home.join("bin"));
    if ended > 0 {
        eprintln!("wisply pc: ended {ended} programs of Wisply that never got to run");
    }
}

#[cfg(not(windows))]
fn end_abandoned(_home: &Path) {}

pub fn run(d: &Daemon, c: &Call) -> Result<Out, Fail> {
    let mut args = c.pos.clone();
    if c.on("dry") {
        args.push("--dry".into());
    }
    if args.first().is_some_and(|a| a.eq_ignore_ascii_case("updates")) {
        return Ok(Out::Text(wisply_pc::health::updates((wisply_pc::model::secs() / 86_400) as i64)));
    }
    lock(&d.home).command(&args).map(Out::Text).map_err(|(text, hint)| Fail::hint(text, hint))
}

pub fn status_line(d: &Daemon) -> Option<String> {
    let pc = lock(&d.home);
    let view = pc.last.as_ref()?;
    Some(format!("pc | {}/100 | acting {}", view.report.score, if pc.cfg.act { "on" } else { "off" }))
}

pub struct Facts {
    pub free_gb: Option<f64>,
    pub free_ram_gb: Option<f64>,
    pub playing: bool,
}

const GB: f64 = 1_073_741_824.0;

pub fn facts(home: &Path) -> Facts {
    let pc = lock(home);
    let Some(view) = pc.last.as_ref() else {
        return Facts {
            free_gb: None,
            free_ram_gb: None,
            playing: pc.manual == Some(Manual::Play) || !game::running().is_empty(),
        };
    };
    let disks = &view.sample.disks;
    let main = disks.iter().find(|d| d.mount.to_lowercase().starts_with('c')).or_else(|| disks.first());
    let playing = match pc.manual {
        Some(Manual::Play) => true,
        Some(Manual::Afk) => false,
        None => view.mode == Mode::Play,
    };
    let sample = &view.sample;
    let ram = (sample.mem_total > 0)
        .then(|| (sample.mem_total.saturating_sub(sample.mem_used) as f64 / GB * 10.0).round() / 10.0);
    Facts { free_ram_gb: ram, free_gb: main.map(|d| (d.free as f64 / GB * 10.0).round() / 10.0), playing }
}

pub fn sample(home: &Path) -> Option<wisply_pc::model::Sample> {
    lock(home).last.as_ref().map(|v| v.sample.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_game_that_wisply_makes_room_for_is_watched_at_every_tick() {
        let mut cfg = Config { act: true, tick_secs: 5, ..Config::default() };
        assert_eq!(nap(&cfg, "minecraft").as_secs(), 5);
        assert_eq!(nap(&cfg, "").as_secs(), 10);
        cfg.act = false;
        assert_eq!(nap(&cfg, "minecraft").as_secs(), 10);
    }
}
