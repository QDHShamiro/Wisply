use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use wisply_memory::{Store, claude_dirs, know, now};

use super::super::{config, local};
use super::{early, embed, learner, watch};

const EVERY: Duration = Duration::from_secs(300);
const TICK: Duration = Duration::from_secs(60);
const RETRY: Duration = Duration::from_secs(2);
const VAULT_WATCHED: Duration = Duration::from_secs(3600);
/// Between these only projects with something new get their page written; this catches what was removed.
const ALL_PAGES: Duration = Duration::from_secs(3600);
const SETTLE: Duration = Duration::from_secs(3);
const EMBED_PASS: Duration = Duration::from_secs(50);
/// Background only: Wisply's own model needs ~30 s for its first long text on a busy CPU (buffers), later ~1.5 s.
const EMBED_WAIT: Duration = Duration::from_secs(120);
const EMBED_BATCH: usize = 32;
const VAULT_DIR: &str = "vault";

static WAKE: OnceLock<SyncSender<()>> = OnceLock::new();
static PROBLEM: Mutex<String> = Mutex::new(String::new());
/// Something in the vault changed since the last pass.
static VAULT: AtomicBool = AtomicBool::new(false);
static SOON: AtomicBool = AtomicBool::new(false);
static EMBED_STOP: Mutex<String> = Mutex::new(String::new());

#[derive(Default)]
struct Last {
    vault: Option<Instant>,
    claude: Option<Instant>,
    coach: Option<Instant>,
    pages: Option<Instant>,
    all_pages: Option<Instant>,
    pages_to: f64,
    early: early::Seen,
}

fn due(last: Option<Instant>, every: Duration) -> bool {
    last.is_none_or(|t| t.elapsed() >= every)
}

pub fn start(home: PathBuf) {
    let (tx, rx) = mpsc::sync_channel(1);
    if WAKE.set(tx).is_err() {
        return;
    }
    let vault_every = if watch::watch(&vault(&home), nudge) { VAULT_WATCHED } else { EVERY };
    let work = move || {
        let (mut store, mut last, mut woken) = (None, Last::default(), false);
        loop {
            let wait = match pass(&home, &mut store, &mut last, woken, vault_every) {
                Ok(()) => TICK,
                Err(why) => {
                    store = None;
                    if let Ok(mut p) = PROBLEM.lock() {
                        *p = why;
                    }
                    RETRY
                }
            };
            woken = match rx.recv_timeout(wait) {
                Ok(()) => {
                    while rx.recv_timeout(SETTLE).is_ok() {}
                    true
                }
                Err(RecvTimeoutError::Timeout) => false,
                Err(RecvTimeoutError::Disconnected) => return,
            };
        }
    };
    let _ = thread::Builder::new().name("index".into()).spawn(work);
}

fn wake() {
    if let Some(tx) = WAKE.get() {
        let _ = tx.try_send(());
    }
}

/// The vault changed: the next pass reads it.
pub fn nudge() {
    VAULT.store(true, Ordering::Relaxed);
    wake();
}

/// A new session may come with new Claude memory files; the vault reports its own changes.
pub fn session_started() {
    wake();
}

pub fn learn_now() {
    SOON.store(true, Ordering::Relaxed);
    wake();
}

pub fn problem() -> String {
    PROBLEM.lock().map(|p| p.clone()).unwrap_or_default()
}

pub fn vault(home: &Path) -> PathBuf {
    let own = config::text(&config::load(home), "vault");
    if own.trim().is_empty() { home.join(VAULT_DIR) } else { PathBuf::from(own.trim()) }
}

fn families(home: &Path, store: &mut Store) -> Result<(), String> {
    store.fold_projects(home).map_err(|e| format!("project families: {e}"))?;
    know(store.known_projects().map_err(|e| format!("project names: {e}"))?);
    Ok(())
}

fn pass(
    home: &Path,
    slot: &mut Option<Store>,
    last: &mut Last,
    woken: bool,
    vault_every: Duration,
) -> Result<(), String> {
    let cfg = config::load(home);
    if !config::on(&cfg, "memory") {
        return Ok(());
    }
    let force = slot.is_none();
    if force {
        *slot = Some(Store::open(home).map_err(|e| format!("cannot open memory.db ({e})"))?);
    }
    let Some(store) = slot.as_mut() else { return Ok(()) };
    if force || due(last.claude, if woken { TICK } else { EVERY }) {
        families(home, store)?;
        store.index_claude(&claude_dirs(&wisply_proto::user_dir())).map_err(|e| format!("Claude memory index: {e}"))?;
        last.claude = Some(Instant::now());
    }
    let unwatched = vault_every == EVERY;
    if force || due(last.pages, EVERY) {
        let all = force || due(last.all_pages, ALL_PAGES);
        let from = now();
        store
            .write_project_pages(&vault(home), (!all).then_some(last.pages_to))
            .map_err(|e| format!("project pages: {e}"))?;
        (last.pages, last.pages_to) = (Some(Instant::now()), from);
        if all {
            last.all_pages = last.pages;
        }
    }
    let changed = VAULT.swap(false, Ordering::Relaxed);
    if force || changed || due(last.vault, if woken && unwatched { TICK } else { vault_every }) {
        let inbox = config::text(&cfg, "vault_inbox");
        let root = vault(home);
        store.index_vault(&root, &inbox).map_err(|e| format!("vault index: {e}"))?;
        store.index_extra(&config::paths(&cfg, "memory_files")).map_err(|e| format!("memory files index: {e}"))?;
        last.vault = Some(Instant::now());
    }
    if let Ok(mut p) = PROBLEM.lock() {
        p.clear();
    }
    if config::on(&cfg, "memory_learn") {
        early::notes(store, &mut last.early);
    }
    learner::tick(home, store, SOON.swap(false, Ordering::Relaxed));
    super::tidy::tick(home, store);
    if due(last.coach, TICK) {
        super::coach::tick(home, store);
        last.coach = Some(Instant::now());
    }
    store.warm();
    embed_some(home, store);
    super::code::background(home);
    Ok(())
}

fn embed_some(home: &Path, store: &mut Store) {
    let end = Instant::now() + EMBED_PASS;
    let why = 'pass: loop {
        if Instant::now() >= end {
            break String::new();
        }
        if !embed::ready(home) {
            break "the model is not ready".to_string();
        }
        match embed::settle(home, store) {
            Ok(true) => {}
            Ok(false) => break "the set model is away".to_string(),
            Err(e) => break format!("cannot tell who read the notes ({e})"),
        }
        // The search for notes without numbers goes through all of them, so it fetches many at once.
        let todo = match store.unembedded(EMBED_BATCH) {
            Ok(todo) => todo,
            Err(e) => break format!("cannot list the notes ({e})"),
        };
        if todo.is_empty() {
            break String::new();
        }
        let mut saved = 0;
        for part in todo.chunks(embed::batch(home, EMBED_BATCH)) {
            if let Some(game) = local::paused_by(home) {
                break 'pass format!("paused while {game} runs (wisply config local_game allow keeps them going)");
            }
            // A click waits on the model right now; the notes get their vectors on a later pass.
            if Instant::now() >= end || embed::held() {
                break 'pass String::new();
            }
            let texts: Vec<String> = part.iter().map(|(_, t)| t.clone()).collect();
            let vecs = match embed::notes(home, &texts, EMBED_WAIT) {
                // The set server came or went in between: the next pass decides anew.
                Ok((_, by)) if store.read_by().ok().flatten().is_some_and(|was| was != by) => {
                    break 'pass String::new();
                }
                Ok((vecs, _)) => vecs,
                Err(e) => break 'pass e,
            };
            match store.save_read(part, &vecs) {
                Ok(n) => saved += n,
                Err(e) => break 'pass format!("cannot save the vectors ({e})"),
            }
        }
        // All of them changed while they were read: the next pass takes them, instead of the same ones over and over.
        if saved == 0 {
            break String::new();
        }
    };
    stopped(&why);
}

/// Why notes got no vectors in the last background pass, empty when all went well.
pub fn embed_stop() -> String {
    EMBED_STOP.lock().map(|s| s.clone()).unwrap_or_default()
}

/// Logs why notes get no vectors, once each time the reason changes; an empty reason means all is well.
fn stopped(why: &str) {
    let Ok(mut last) = EMBED_STOP.lock() else { return };
    if *last != why {
        if !why.is_empty() {
            eprintln!("wisply daemon: notes get no vectors: {why}");
        }
        *last = why.to_string();
    }
}
