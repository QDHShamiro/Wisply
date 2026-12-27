//! The folders of the videos: what was loaded is there for the next question, for some days and up to some size.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use wisply_core::Fail;

use super::super::hosts::lock;
use super::watch::Job;

const KEEP: Duration = Duration::from_secs(7 * 24 * 3600);
const KEEP_BYTES: u64 = 5 << 30;
/// A folder is left alone for so long after its last call.
const IN_USE: Duration = Duration::from_secs(1800);
const TIDY_EVERY: Duration = Duration::from_secs(600);
/// Its time says when a video was last asked for.
const USED: &str = "used";

type Gates = Mutex<HashMap<PathBuf, Arc<Mutex<()>>>>;

static GATES: LazyLock<Gates> = LazyLock::new(|| Mutex::new(HashMap::new()));
static TIDIED: Mutex<Option<Instant>> = Mutex::new(None);

/// The lock for a folder or for one part of it. Who wants the same thing at the same time waits and finds it there.
pub fn gate(path: &Path) -> Arc<Mutex<()>> {
    let mut gates = lock(&GATES);
    gates.retain(|_, g| Arc::strong_count(g) > 1);
    gates.entry(path.to_path_buf()).or_default().clone()
}

fn held(dir: &Path) -> bool {
    lock(&GATES).iter().any(|(path, g)| path.starts_with(dir) && Arc::strong_count(g) > 1)
}

/// The folder of a video, marked as used.
pub fn folder(home: &Path, job: &Job) -> Result<PathBuf, Fail> {
    let root = home.join("watch");
    let dir = root.join(format!("{:016x}", crate::hook::fnv(&[&job.key])));
    fs::create_dir_all(&dir).map_err(|e| Fail::new(format!("cannot use {} ({e})", dir.display())))?;
    let _ = fs::write(dir.join(USED), "1");
    let mut last = lock(&TIDIED);
    if last.is_none_or(|t| t.elapsed() > TIDY_EVERY) {
        *last = Some(Instant::now());
        thread::spawn(move || tidy(&root, KEEP_BYTES));
    }
    Ok(dir)
}

fn size(dir: &Path) -> u64 {
    let of = |e: fs::DirEntry| match e.metadata() {
        Ok(m) if m.is_dir() => size(&e.path()),
        Ok(m) => m.len(),
        Err(_) => 0,
    };
    fs::read_dir(dir).into_iter().flatten().flatten().map(of).sum()
}

fn idle(dir: &Path) -> Option<Duration> {
    let of = |path: &Path| fs::metadata(path).and_then(|m| m.modified()).ok();
    let last = of(&dir.join(USED)).or_else(|| of(dir))?;
    Some(SystemTime::now().duration_since(last).unwrap_or_default())
}

/// Old folders go, and the longest unused ones when all together are too big.
fn tidy(root: &Path, most: u64) {
    let dirs = fs::read_dir(root).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
    let mut all: Vec<(Duration, PathBuf)> = dirs.filter_map(|d| Some((idle(&d)?, d))).collect();
    all.sort();
    let mut sum = 0;
    for (age, dir) in all {
        sum += size(&dir);
        if (age > KEEP || sum > most) && age > IN_USE && !held(&dir) {
            let _ = fs::remove_dir_all(&dir);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::File;

    use super::*;

    #[test]
    fn old_videos_go_and_the_longest_unused_ones_when_it_gets_too_much() {
        let root = std::env::temp_dir().join(format!("wisply-tidy-{}", std::process::id()));
        let hours = |h: u64| SystemTime::now() - Duration::from_secs(h * 3600);
        for (name, age) in [("now", 0), ("busy", 30), ("new", 2), ("mid", 20), ("late", 40), ("old", 200)] {
            fs::create_dir_all(root.join(name)).unwrap();
            fs::write(root.join(name).join("video.mp4"), vec![0; 100]).unwrap();
            let used = File::create(root.join(name).join(USED)).unwrap();
            used.set_modified(hours(age)).unwrap();
        }
        let busy = gate(&root.join("busy").join("sound"));
        tidy(&root, 350);
        let mut left: Vec<String> =
            fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        left.sort();
        assert_eq!(left, vec!["busy", "mid", "new", "now"]);
        drop(busy);
        let _ = fs::remove_dir_all(&root);
    }
}
