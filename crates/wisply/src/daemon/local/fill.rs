use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use super::{Kind, get, paused_by, release, state};
use crate::daemon::pc;

/// As long as this file is there, the daemon loads the search model; without it a running download stops.
const WANTED: &str = "wanted-embed.txt";
const LOCK: &str = "get.lock";
const LOOK: Duration = Duration::from_secs(2);
const AFTER_GAME: Duration = Duration::from_secs(60);
const AFTER_FAILURE: Duration = Duration::from_secs(30 * 60);
const LET_GO: Duration = Duration::from_secs(6);
const NAP: Duration = Duration::from_millis(100);
const LEAVE_FREE_GB: f64 = 4.0;
/// How `progress` begins when the download cannot go on.
const WAITS: &str = "waits: ";
const AGAIN: &str = "tries again in ";
const MIN_RAM_MB: u64 = 6 * 1024;
const GB: f64 = (1u64 << 30) as f64;
const MB: u64 = 1 << 20;

static BUSY: AtomicBool = AtomicBool::new(false);
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);

struct Working;

impl Drop for Working {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn mark(home: &Path) -> PathBuf {
    state::dir(home).join(WANTED)
}

pub fn wanted(home: &Path) -> bool {
    mark(home).is_file()
}

/// What the background download said last, while one is wanted.
pub fn progress(home: &Path) -> Option<String> {
    fs::read_to_string(mark(home)).ok().map(|t| t.trim().to_string())
}

/// Why a wanted download does not get on. A game it waits for is no reason.
pub fn stuck(home: &Path) -> Option<String> {
    progress(home).filter(|said| said.starts_with(WAITS) || said.starts_with(AGAIN))
}

/// Size in MB of everything the search by meaning still has to load.
pub fn missing_mb(home: &Path) -> u64 {
    get::missing(home, Kind::Embed) / MB
}

fn no_room(free_gb: Option<f64>, missing: u64) -> Option<String> {
    let need = missing as f64 / GB + LEAVE_FREE_GB;
    let free = free_gb.filter(|free| *free < need)?;
    Some(format!("needs {need:.1} GB free space, there are {free:.1}"))
}

/// Why this computer should not load the search model, if it should not.
pub fn unfit(home: &Path) -> Option<String> {
    if !get::offered(Kind::Embed) {
        return Some("no ready program for this system, put llama-server on the PATH".to_string());
    }
    let ram = super::sys::total_mb();
    if ram > 0 && ram < MIN_RAM_MB {
        return Some(format!("needs {} GB of memory", MIN_RAM_MB / 1024));
    }
    no_room(pc::facts(home).free_gb, get::missing(home, Kind::Embed))
}

pub fn want(home: &Path) -> Result<(), String> {
    let file = mark(home);
    fs::create_dir_all(state::dir(home))
        .and_then(|()| fs::write(&file, "starts within a minute"))
        .map_err(|e| format!("cannot write {} ({e})", file.display()))
}

/// Never creates the file: `wisply local rm` may have taken it away in the meantime.
fn note(home: &Path, text: &str) {
    if let Ok(mut file) = OpenOptions::new().write(true).truncate(true).open(mark(home)) {
        let _ = file.write_all(text.as_bytes());
    }
}

/// Held while one process loads local models: two of them would write into the same part file.
pub fn lock(home: &Path) -> Result<File, String> {
    let path = state::dir(home).join(LOCK);
    fs::create_dir_all(state::dir(home)).map_err(|e| format!("cannot create {} ({e})", path.display()))?;
    let file = File::create(&path).map_err(|e| format!("cannot write {} ({e})", path.display()))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(fs::TryLockError::WouldBlock) => {
            let how = progress(home).map(|p| format!(" ({p})")).unwrap_or_default();
            Err(format!("the local models are being loaded already{how}"))
        }
        // A file system without locks: go on as before.
        Err(fs::TryLockError::Error(_)) => Ok(file),
    }
}

/// Ends the background download and waits until its files are free.
pub fn call_off(home: &Path) {
    if fs::remove_file(mark(home)).is_err() {
        return;
    }
    let end = Instant::now() + LET_GO;
    while lock(home).is_err() && Instant::now() < end {
        thread::sleep(NAP);
    }
}

/// Takes the search model away again, with the programs nothing else uses. False: it was not there.
pub fn drop_search(home: &Path) -> bool {
    let was = wanted(home) || get::installed(home, Kind::Embed);
    if !was {
        return false;
    }
    call_off(home);
    for kind in [Kind::Embed, Kind::Names] {
        release(home, kind);
        get::remove(home, kind);
    }
    let _ = fs::remove_file(old_model(home));
    true
}

fn later(wait: Duration) {
    if let Ok(mut next) = NEXT.lock() {
        *next = Some(Instant::now() + wait);
    }
}

fn is_due() -> bool {
    NEXT.lock().map(|n| n.is_none_or(|at| Instant::now() >= at)).unwrap_or(false)
}

fn load(home: &Path) {
    if let Some(game) = paused_by(home) {
        note(home, &format!("waits while {game} runs"));
        return later(AFTER_GAME);
    }
    if let Some(why) = unfit(home) {
        note(home, &format!("{WAITS}{why}"));
        return later(AFTER_FAILURE);
    }
    let looked = std::cell::Cell::new(Instant::now());
    let go = || {
        if looked.get().elapsed() < LOOK {
            return true;
        }
        looked.set(Instant::now());
        wanted(home) && paused_by(home).is_none()
    };
    let mut say = |line: String| note(home, line.trim_start_matches("local: "));
    match get::run_while(home, Some(Kind::Embed), &mut say, &go) {
        Ok(()) => {
            let _ = fs::remove_file(mark(home));
        }
        Err(why) if why == get::HELD => {
            note(home, "waits for the end of a game, goes on where it stopped");
            later(AFTER_GAME);
        }
        Err(why) => {
            note(home, &format!("{AGAIN}{} minutes: {why}", AFTER_FAILURE.as_secs() / 60));
            later(AFTER_FAILURE);
        }
    }
}

/// The search model an older Wisply loaded into its own folder.
fn old_model(home: &Path) -> PathBuf {
    state::dir(home).join("models").join(crate::daemon::memory::embed::FIRST_READER)
}

/// Whoever had the search by meaning before an update gets the new model by itself; once that is there, the old file goes, and
/// the programs for the graphics card with it, which the new one does not need.
fn renew(home: &Path) {
    let old = old_model(home);
    if wanted(home) {
        return;
    }
    let (notes, names) = (get::installed(home, Kind::Embed), get::installed(home, Kind::Names));
    if !old.is_file() {
        // One of the two is there and the other is not, or is an older one.
        if notes && !names {
            let _ = want(home);
        }
        return;
    }
    if notes && names {
        if fs::remove_file(old).is_ok() && !get::installed(home, Kind::Rerank) {
            get::drop_gpu(home);
        }
    } else {
        let _ = want(home);
    }
}

/// Called every few seconds by the daemon; one download at a time, in its own thread.
pub fn tick(home: &Path) {
    renew(home);
    if !wanted(home) || !is_due() || BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let working = Working;
    let home = home.to_path_buf();
    let _ = thread::Builder::new().name("local-get".into()).spawn(move || {
        let _working = working;
        load(&home);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("wisply-fill-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        home
    }

    #[test]
    fn a_wish_can_be_noted_and_called_off() {
        let home = temp("wish");
        note(&home, "20%");
        assert!(!wanted(&home), "a note alone never asks for the download");
        want(&home).unwrap();
        note(&home, "Qwen3 40% (256 MB)");
        assert_eq!(progress(&home).as_deref(), Some("Qwen3 40% (256 MB)"));
        assert_eq!(stuck(&home), None);
        note(&home, "waits while Minecraft runs");
        assert_eq!(stuck(&home), None, "a game ends by itself");
        note(&home, &format!("{WAITS}needs 5.0 GB free space, there are 4.1"));
        assert_eq!(stuck(&home).as_deref(), Some("waits: needs 5.0 GB free space, there are 4.1"));
        call_off(&home);
        assert!(!wanted(&home) && progress(&home).is_none() && stuck(&home).is_none());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn an_update_loads_the_new_model_only_where_the_old_one_was() {
        let home = temp("renew");
        renew(&home);
        assert!(!wanted(&home), "nobody asked for the search by meaning here");
        fs::create_dir_all(old_model(&home).parent().unwrap()).unwrap();
        fs::write(old_model(&home), b"old").unwrap();
        renew(&home);
        assert!(wanted(&home) && old_model(&home).is_file(), "the old file stays until the new one is there");
        let card = state::dir(&home).join("bin/llama-gpu");
        fs::create_dir_all(&card).unwrap();
        get::remove(&home, Kind::Asr);
        assert!(!card.exists(), "only the re-sorting model needs the programs for the graphics card");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn only_one_process_loads_at_a_time() {
        let home = temp("lock");
        want(&home).unwrap();
        let held = lock(&home).unwrap();
        let why = lock(&home).unwrap_err();
        assert!(why.starts_with("the local models are being loaded already (starts"), "{why}");
        drop(held);
        assert!(lock(&home).is_ok());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_full_disk_is_named_and_an_unknown_one_is_not() {
        assert_eq!(no_room(Some(4.1), 1 << 30).as_deref(), Some("needs 5.0 GB free space, there are 4.1"));
        assert_eq!(no_room(Some(5.1), 1 << 30), None);
        assert_eq!(no_room(None, 1 << 30), None);
    }

    #[test]
    fn taking_the_search_away_leaves_what_others_use() {
        let home = temp("drop");
        assert!(!drop_search(&home));
        let (search, chat) = (get::model_path(&home, Kind::Embed), get::model_path(&home, Kind::Llm));
        let names = get::model_path(&home, Kind::Names);
        fs::create_dir_all(search.parent().unwrap()).unwrap();
        fs::write(&search, "x").unwrap();
        fs::write(&names, "x").unwrap();
        fs::write(&chat, "x").unwrap();
        let programs = get::bin_dir(&home, Kind::Llm);
        fs::create_dir_all(&programs).unwrap();
        want(&home).unwrap();
        assert!(drop_search(&home));
        assert!(!search.exists() && !names.exists() && chat.exists() && programs.exists() && !wanted(&home));
        fs::remove_file(&chat).unwrap();
        want(&home).unwrap();
        assert!(drop_search(&home));
        assert!(!programs.exists(), "nothing needs llama.cpp any more");
        let _ = fs::remove_dir_all(&home);
    }
}
