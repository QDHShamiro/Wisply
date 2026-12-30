use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::Duration;

use super::conf::{self, Settings, index, settings};
use super::plan::{self, Budget, Live, Prio};
use super::state::{self, Slot, State};
use super::{Kind, Why, fill, get, sys};
use crate::daemon::game;

const START_WAIT: Duration = Duration::from_secs(30);
/// How long one failed start keeps the re-sorting model off the graphics card. A PC that is busy, or a card a game has
/// filled, fails once and works an hour later.
const GPU_PAUSE: Duration = Duration::from_secs(3600);
const POLL: Duration = Duration::from_millis(250);
const CHECK: Duration = Duration::from_secs(15);
const HEALTH_WAIT: Duration = Duration::from_secs(2);
const CONTEXT: &str = "1024";
const EMBED_CONTEXT: &str = "2048";
const THINK_OFF: &str = "{\"enable_thinking\":false}";
const ASR_PATH: &str = "/v1/audio/transcriptions";
const ASKED_S: u64 = 60;
const LOCALHOST: &str = "127.0.0.1";
const MB: u64 = 1 << 20;
/// All layers of the re-sorting model on the graphics card. The model file is read and not mapped: a mapped file stays in
/// the RAM of the program, where nobody uses it once the layers are on the card.
const ON_GPU: &[&str] = &["-ngl", "99", "--load-mode", "none"];

static GATE: Mutex<()> = Mutex::new(());
static STATE: Mutex<()> = Mutex::new(());

fn edit<R>(home: &Path, f: impl FnOnce(&mut State) -> R) -> R {
    let _lock = STATE.lock().unwrap_or_else(|e| e.into_inner());
    let mut st = state::load(home);
    let out = f(&mut st);
    state::save(home, &st);
    out
}

fn url_of(port: u16) -> String {
    format!("http://{LOCALHOST}:{port}")
}

fn healthy(port: u16) -> bool {
    let url = format!("{}/health", url_of(port));
    ureq::get(&url).config().timeout_global(Some(HEALTH_WAIT)).build().call().is_ok()
}

fn bin_root(home: &Path) -> PathBuf {
    state::dir(home).join("bin")
}

fn log_file(home: &Path, kind: Kind) -> PathBuf {
    state::dir(home).join(format!("{}.log", kind.label()))
}

pub fn args(kind: Kind, model: &Path, port: u16, threads: usize) -> Vec<String> {
    let mut list = vec![
        "-m".to_string(),
        model.display().to_string(),
        "--host".into(),
        LOCALHOST.into(),
        "--port".into(),
        port.to_string(),
        "-t".into(),
        threads.to_string(),
    ];
    let extra: &[&str] = match kind {
        Kind::Llm => &[
            "-c",
            CONTEXT,
            "-np",
            "1",
            "--reasoning",
            "off",
            "--reasoning-budget",
            "0",
            "--chat-template-kwargs",
            THINK_OFF,
            "--no-webui",
            "-cram",
            "0",
            "--cache-reuse",
            "256",
        ],
        Kind::Asr => &["--inference-path", ASR_PATH, "-bo", "1", "-l", "auto"],
        // Eight slots on one shared cache: a question does not wait behind the background index, and the short control
        // labels of a page go through together. How the words become one vector stands in the model file. This model
        // reads a text in one piece, so a batch has to hold the longest one.
        Kind::Embed | Kind::Names => &[
            "--embedding",
            "-c",
            EMBED_CONTEXT,
            "-b",
            EMBED_CONTEXT,
            "-ub",
            EMBED_CONTEXT,
            "-np",
            "8",
            "-kvu",
            "--no-webui",
            "-cram",
            "0",
        ],
        // Six slots: the first six hits of a search are judged at once.
        Kind::Rerank => &["-c", EMBED_CONTEXT, "-np", "6", "-kvu", "--no-webui", "-cram", "0"],
    };
    list.extend(extra.iter().map(|a| (*a).to_string()));
    list
}

fn live(st: &State) -> Vec<Live> {
    st.running()
        .into_iter()
        .map(|(kind, s)| Live { kind, mb: s.mb, used: s.used, busy: s.busy(state::now()) })
        .collect()
}

fn drop_dead(st: &mut State) {
    for (kind, slot) in st.running() {
        if !sys::alive(slot.pid) {
            st.put(kind, None);
        }
    }
}

fn stop_in(st: &mut State, kind: Kind, root: &Path) {
    if let Some(slot) = st.slot(kind).cloned() {
        if sys::is_ours(slot.pid, root) {
            sys::kill(slot.pid);
        }
        st.put(kind, None);
    }
}

pub fn release(home: &Path, kind: Kind) {
    let root = bin_root(home);
    edit(home, |st| stop_in(st, kind, &root));
}

pub fn stop_all(home: &Path) -> usize {
    let root = bin_root(home);
    edit(home, |st| {
        let n = st.running().len();
        super::KINDS.into_iter().for_each(|k| stop_in(st, k, &root));
        n
    })
}

pub fn flight(home: &Path, kind: Kind, begin: bool) {
    edit(home, |st| {
        let now = state::now();
        let Some(s) = st.slot_mut(kind) else { return };
        let open = s.busy(now);
        s.used = now;
        if begin {
            s.flight = if open { s.flight + 1 } else { 1 };
            s.flight_at = now;
        } else {
            s.flight = s.flight.saturating_sub(1);
        }
    });
}

fn cleanup(home: &Path) {
    stop_all(home);
}

fn reuse(home: &Path, kind: Kind) -> Option<String> {
    let slot = edit(home, |st| st.slot(kind).cloned())?;
    if !sys::alive(slot.pid) || !healthy(slot.port) {
        return None;
    }
    edit(home, |st| {
        if let Some(s) = st.slot_mut(kind) {
            s.used = state::now();
        }
    });
    Some(url_of(slot.port))
}

fn make_room(home: &Path, kind: Kind, set: &Settings) -> Result<(), Why> {
    let root = bin_root(home);
    edit(home, |st| {
        drop_dead(st);
        for (k, slot) in st.running() {
            if let Some(mb) = sys::rss_mb(slot.pid)
                && let Some(s) = st.slot_mut(k)
            {
                s.mb = mb;
            }
        }
        // The re-sorting model on the graphics card was seen with several GB of working set for a moment while
        // judging (the driver's buffers), though it holds about 900 MB; its file size is the fairer guess.
        let seen = if kind == Kind::Rerank { 0 } else { st.seen[index(kind)] };
        let expect = plan::expect(seen, set.start_mb[index(kind)]);
        match plan::budget(set.ram_mb, &live(st), kind, expect) {
            Budget::Fits => Ok(()),
            Budget::Kill(kinds) => {
                kinds.into_iter().for_each(|k| stop_in(st, k, &root));
                Ok(())
            }
            Budget::Refuse => Err(Why::Failed("the other local program is busy, try again in a moment".into())),
        }
    })
}

fn gpu_rests(home: &Path) -> bool {
    let failed = fs::metadata(get::gpu_off(home)).and_then(|m| m.modified());
    failed.is_ok_and(|at| at.elapsed().is_ok_and(|ago| ago < GPU_PAUSE))
}

fn launch(home: &Path, kind: Kind, set: &Settings, playing: &str) -> Result<Slot, Why> {
    if kind == Kind::Rerank
        && !gpu_rests(home)
        && let Some(gpu) = get::gpu_exe(home)
    {
        match spawn_on(home, kind, set, playing, &gpu, ON_GPU) {
            Ok(slot) => {
                let _ = fs::remove_file(get::gpu_off(home));
                return Ok(slot);
            }
            Err(why) => {
                let _ = fs::write(get::gpu_off(home), format!("{why:?}\n"));
            }
        }
    }
    let exe = get::server_exe(home, kind).ok_or(Why::NotInstalled)?;
    spawn_on(home, kind, set, playing, &exe, &[])
}

fn spawn_on(home: &Path, kind: Kind, set: &Settings, playing: &str, exe: &Path, more: &[&str]) -> Result<Slot, Why> {
    let port = sys::free_port().ok_or_else(|| Why::Failed("no free port".into()))?;
    let model = get::model_path(home, kind);
    let mut list = args(kind, &model, port, set.threads);
    list.extend(more.iter().map(|a| (*a).to_string()));
    let dir = exe.parent().map_or_else(|| state::dir(home), Path::to_path_buf);
    let _ = fs::create_dir_all(state::dir(home));
    let waits = kind == Kind::Asr && waited_for();
    let prio = if waits { Prio::Normal } else { plan::priority(kind, &set.game_mode, playing) };
    let pid = sys::spawn(exe, &list, &dir, &log_file(home, kind), prio)
        .ok_or_else(|| Why::Failed(format!("could not start {}", get::server_name(kind))))?;
    let began = state::now();
    let mut waited = Duration::ZERO;
    while waited < START_WAIT {
        if !sys::alive(pid) {
            return Err(Why::Failed(format!("{} stopped at start, see local/{}.log", kind.label(), kind.label())));
        }
        if healthy(port) {
            let mb = sys::rss_mb(pid).unwrap_or(0);
            return Ok(Slot { pid, port, used: state::now(), mb, started: began, flight: 0, flight_at: 0.0 });
        }
        thread::sleep(POLL);
        waited += POLL;
    }
    sys::kill(pid);
    Err(Why::Failed(format!("{} did not get ready in {} s", kind.label(), START_WAIT.as_secs())))
}

static ASKED: AtomicU64 = AtomicU64::new(0);

/// For what the user does right now with their own hands, like talking into the window: for a minute a game in the
/// background pauses nothing, one in front still does.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn asked() {
    ASKED.store(state::now() as u64 + ASKED_S, Ordering::Relaxed);
}

fn waited_for() -> bool {
    (state::now() as u64) < ASKED.load(Ordering::Relaxed)
}

fn paused(set: &Settings, playing: &str) -> bool {
    plan::gaming(&set.game_mode, playing) && (!waited_for() || game::in_front())
}

pub fn ensure(home: &Path, kind: Kind) -> Result<String, Why> {
    if !get::installed(home, kind) {
        return Err(Why::NotInstalled);
    }
    let set = settings(home);
    let playing = game::running();
    if paused(&set, &playing) {
        return Err(Why::Gaming);
    }
    let _gate = GATE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(url) = reuse(home, kind) {
        return Ok(url);
    }
    release(home, kind);
    make_room(home, kind, &set)?;
    let slot = launch(home, kind, &set, &playing)?;
    let url = url_of(slot.port);
    edit(home, |st| {
        // Counted anew at each start: another build or model may need less than the one before.
        st.seen[index(kind)] = slot.mb;
        st.put(kind, Some(slot));
    });
    Ok(url)
}

fn tick(home: &Path) {
    let root = bin_root(home);
    let running = edit(home, |st| {
        drop_dead(st);
        st.running()
    });
    if running.is_empty() {
        return;
    }
    let set = settings(home);
    let paused = paused(&set, &game::running());
    let now = state::now();
    let lives: Vec<Live> =
        running.iter().map(|(kind, s)| Live { kind: *kind, mb: s.mb, used: s.used, busy: s.busy(now) }).collect();
    let due = plan::due(&lives, now, set.idle_s, paused);
    edit(home, |st| {
        for kind in due {
            stop_in(st, kind, &root);
        }
        for (kind, slot) in st.running() {
            if let Some(mb) = sys::rss_mb(slot.pid) {
                st.seen[index(kind)] = st.seen[index(kind)].max(mb);
                if let Some(s) = st.slot_mut(kind) {
                    s.mb = mb;
                }
            }
        }
    });
}

/// The running game the local models pause for, if any (`local_game` "allow" never pauses them).
pub fn paused_by(home: &Path) -> Option<String> {
    let playing = game::running();
    plan::gaming(&settings(home).game_mode, &playing).then_some(playing)
}

pub fn start(home: PathBuf) {
    cleanup(&home);
    let _ = thread::Builder::new().name("local".into()).spawn(move || {
        loop {
            thread::sleep(CHECK);
            let _ = std::panic::catch_unwind(|| tick(&home));
            fill::tick(&home);
        }
    });
}

fn ago(now: f64, then: f64) -> String {
    let secs = (now - then).max(0.0) as u64;
    if secs < 90 { format!("{secs} s ago") } else { format!("{} min ago", secs / 60) }
}

pub fn status(home: &Path) -> String {
    let st = edit(home, |st| {
        drop_dead(st);
        st.clone()
    });
    let now = state::now();
    let limit = conf::limit_line(&settings(home));
    let lines = super::KINDS
        .into_iter()
        .map(|kind| {
            if kind == Kind::Embed
                && let Some(how) = fill::progress(home)
            {
                return format!("embed: loads in the background, {how} (wisply local rm stops it)");
            }
            if !get::installed(home, kind) {
                return format!("{}: not installed (wisply local get)", kind.label());
            }
            match st.slot(kind) {
                Some(s) => format!(
                    "{}: running on port {}, {} MB, used {}",
                    kind.label(),
                    s.port,
                    sys::rss_mb(s.pid).unwrap_or(s.mb),
                    ago(now, s.used)
                ),
                None => format!("{}: installed, stopped", kind.label()),
            }
        })
        .chain(talk_line(home))
        .chain([limit])
        .collect::<Vec<_>>();
    lines.join("\n")
}

fn talk_line(home: &Path) -> Option<String> {
    let there = get::talk_files(home, crate::daemon::talk_lang()).is_some();
    let state =
        if there { "installed, writes along in a session" } else { "not installed (wisply local get --only talk)" };
    cfg!(windows).then(|| format!("talk: {state}"))
}

fn size_of_dir(dir: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(dir) else { return 0 };
    entries
        .flatten()
        .map(|e| match e.metadata() {
            Ok(m) if m.is_dir() => size_of_dir(&e.path()),
            Ok(m) => m.len(),
            Err(_) => 0,
        })
        .sum()
}

pub fn wipe(home: &Path, yes: bool) -> Result<String, String> {
    let dir = state::dir(home);
    if !dir.exists() {
        return Ok("local: nothing to delete".to_string());
    }
    let size = size_of_dir(&dir) / MB;
    if !yes {
        return Ok(format!("local: would delete {} ({size} MB), run again with --yes", dir.display()));
    }
    fill::call_off(home);
    stop_all(home);
    fs::remove_dir_all(&dir).map_err(|e| format!("cannot delete {} ({e})", dir.display()))?;
    Ok(format!("local: deleted {} ({size} MB)", dir.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_llm_gets_a_small_context_no_thinking_and_one_slot() {
        let list = args(Kind::Llm, Path::new("m.gguf"), 5000, 2).join(" ");
        assert!(list.contains("-m m.gguf") && list.contains("--host 127.0.0.1") && list.contains("--port 5000"));
        assert!(list.contains("-t 2") && list.contains("-c 1024") && list.contains("-np 1"));
        assert!(list.contains("--reasoning-budget 0") && list.contains("enable_thinking"));
        assert!(list.contains("--cache-reuse 256"));
    }

    #[test]
    fn the_embed_model_keeps_slots_free_on_one_shared_cache() {
        let list = args(Kind::Embed, Path::new("e.gguf"), 5002, 2).join(" ");
        assert!(list.contains("--embedding") && list.contains("-c 2048") && list.contains("-np 8 -kvu"));
    }

    #[test]
    fn whisper_listens_on_the_openai_path() {
        let list = args(Kind::Asr, Path::new("w.bin"), 5001, 3);
        assert!(list.windows(2).any(|w| w[0] == "--inference-path" && w[1] == "/v1/audio/transcriptions"));
        assert!(!list.contains(&"-c".to_string()));
        assert!(!list.contains(&"-nt".to_string()));
    }

    #[test]
    fn whisper_detects_the_language_unless_the_request_names_one() {
        let list = args(Kind::Asr, Path::new("w.bin"), 5001, 3);
        assert!(list.windows(2).any(|w| w[0] == "-l" && w[1] == "auto"));
    }

    #[test]
    fn nothing_starts_when_nothing_is_installed() {
        let home = std::env::temp_dir().join(format!("wisply-local-run-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        assert_eq!(ensure(&home, Kind::Llm), Err(Why::NotInstalled));
        assert_eq!(ensure(&home, Kind::Asr), Err(Why::NotInstalled));
        assert!(status(&home).contains("llm: not installed"));
        assert_eq!(stop_all(&home), 0);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn rm_only_says_what_it_would_delete_without_yes() {
        let home = std::env::temp_dir().join(format!("wisply-local-rm-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(state::dir(&home)).unwrap();
        fs::write(state::dir(&home).join("x.bin"), vec![0u8; 3 << 20]).unwrap();
        let said = wipe(&home, false).unwrap();
        assert!(said.contains("would delete") && said.contains("3 MB") && state::dir(&home).exists());
        assert!(wipe(&home, true).unwrap().contains("deleted") && !state::dir(&home).exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn one_failed_start_keeps_the_card_away_for_an_hour_and_not_for_good() {
        let home = std::env::temp_dir().join(format!("wisply-local-gpu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(state::dir(&home)).unwrap();
        assert!(!gpu_rests(&home));
        fs::write(get::gpu_off(&home), "embed did not get ready in 30 s").unwrap();
        assert!(gpu_rests(&home));
        let file = fs::File::options().write(true).open(get::gpu_off(&home)).unwrap();
        file.set_modified(std::time::SystemTime::now() - GPU_PAUSE - Duration::from_secs(1)).unwrap();
        assert!(!gpu_rests(&home));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_dead_pid_in_the_state_is_dropped() {
        let home = std::env::temp_dir().join(format!("wisply-local-dead-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        edit(&home, |st| {
            st.put(
                Kind::Asr,
                Some(Slot { pid: 4_000_000_000, port: 9, used: 0.0, mb: 1, started: 0.0, flight: 0, flight_at: 0.0 }),
            )
        });
        assert!(status(&home).contains("asr: not installed"));
        assert!(edit(&home, |st| st.slot(Kind::Asr).is_none()));
        let _ = fs::remove_dir_all(&home);
    }
}
