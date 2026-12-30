//! Old outputs in `~/.wisply/out`: what has to go, the oldest first, until the folder is small enough again.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

/// Above the first number the folder counts as full, down to the second one it is emptied.
const FULL: u64 = 500_000_000;
const DOWN_TO: u64 = 400_000_000;
/// What a session of the last days may still ask for stays.
const KEEP: Duration = Duration::from_secs(3 * 24 * 3600);

#[derive(Debug, Default, PartialEq)]
pub struct Old {
    pub files: Vec<PathBuf>,
    pub bytes: u64,
    pub all: u64,
}

/// The files that can go. Empty when there is room, or when everything is new.
pub fn old(dir: &Path, now: SystemTime) -> Old {
    let mut files: Vec<(SystemTime, u64, PathBuf)> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let meta = e.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((meta.modified().ok()?, meta.len(), e.path()))
        })
        .collect();
    let all: u64 = files.iter().map(|(_, size, _)| size).sum();
    let mut found = Old { all, ..Old::default() };
    if all <= FULL {
        return found;
    }
    files.sort();
    for (at, size, path) in files {
        let age = now.duration_since(at).unwrap_or_default();
        if age < KEEP || all - found.bytes <= DOWN_TO {
            break;
        }
        found.bytes += size;
        found.files.push(path);
    }
    found
}

/// Deletes them; how many went and how many bytes that were.
pub fn delete(old: &Old) -> (usize, u64) {
    let gone = old.files.iter().filter_map(|file| {
        let size = fs::metadata(file).ok()?.len();
        fs::remove_file(file).ok().map(|()| size)
    });
    gone.fold((0, 0), |(n, bytes), size| (n + 1, bytes + size))
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: Duration = Duration::from_secs(24 * 3600);

    fn file(dir: &Path, name: &str, mb: u64, age: u32) {
        let f = fs::File::create(dir.join(name)).unwrap();
        f.set_len(mb * 1_000_000).unwrap();
        f.set_modified(SystemTime::now() - DAY * age).unwrap();
    }

    #[test]
    fn the_oldest_go_until_there_is_room_and_new_ones_stay() {
        let dir = std::env::temp_dir().join(format!("wisply-space-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("folder")).unwrap();
        let now = SystemTime::now();
        file(&dir, "a", 60, 9);
        file(&dir, "b", 60, 8);
        file(&dir, "c", 60, 7);
        file(&dir, "new", 310, 1);
        assert_eq!(old(&dir, now), Old { all: 490_000_000, ..Old::default() });
        file(&dir, "d", 30, 6);
        let found = old(&dir, now);
        assert_eq!(found.files, [dir.join("a"), dir.join("b")]);
        assert_eq!(delete(&found), (2, 120_000_000));
        assert!(dir.join("c").exists() && dir.join("new").exists());
        file(&dir, "new2", 400, 2);
        assert_eq!(old(&dir, now).files, [dir.join("c"), dir.join("d")]);
        delete(&old(&dir, now));
        assert!(old(&dir, now).files.is_empty(), "only new ones are left, they stay");
        fs::remove_dir_all(&dir).unwrap();
    }
}
