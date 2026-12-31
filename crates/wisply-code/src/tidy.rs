//! Keeps the folder of code maps small. A map is made again in seconds, so one that nobody used for weeks or whose
//! project is gone can go, and a log that an older version left behind shrinks.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use rusqlite::{Connection, OpenFlags};

const DAY: Duration = Duration::from_secs(86_400);
const UNUSED: Duration = Duration::from_secs(30 * 86_400);
const LOG_MAX: u64 = 4 << 20;
/// Writing a log back into its map is disk work: a few per pass, the rest in the next ones.
const LOGS_A_PASS: usize = 4;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Tidied {
    pub maps: usize,
    pub bytes: u64,
}

fn beside(map: &Path, end: &str) -> PathBuf {
    let mut name = map.as_os_str().to_owned();
    name.push(end);
    PathBuf::from(name)
}

fn size(path: &Path) -> u64 {
    fs::metadata(path).map_or(0, |m| m.len())
}

fn age(path: &Path) -> Option<Duration> {
    let at = fs::metadata(path).and_then(|m| m.modified()).ok()?;
    Some(SystemTime::now().duration_since(at).unwrap_or_default())
}

/// Only a name like `Wisply-47a37b9f.db` is a map.
fn is_map(path: &Path) -> bool {
    let name = path.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
    let hash = name.strip_suffix(".db").and_then(|n| n.rsplit_once('-')).map_or("", |(_, hash)| hash);
    hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit())
}

/// The map of a whole drive has no name before its hash. Versions up to 7.5.0 made such maps, and they take gigabytes.
fn of_drive(map: &Path) -> bool {
    map.file_name().is_some_and(|n| n.to_string_lossy().starts_with('-'))
}

fn open(map: &Path) -> Option<Connection> {
    Connection::open_with_flags(map, OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_NO_MUTEX).ok()
}

/// The project of a map is gone, not just its drive.
fn orphan(db: &Connection) -> bool {
    let root: Option<String> = db.query_row("select v from meta where k = 'root'", [], |r| r.get(0)).ok();
    root.map(PathBuf::from).is_some_and(|root| !root.exists() && root.ancestors().last().is_some_and(Path::exists))
}

/// Marks a map as used, once a day is enough.
pub(crate) fn mark(map: &Path) {
    if age(map).is_some_and(|a| a > DAY)
        && let Ok(file) = File::options().append(true).open(map)
    {
        let _ = file.set_modified(SystemTime::now());
    }
}

fn remove(map: &Path) -> bool {
    let gone = fs::remove_file(map).is_ok();
    if gone {
        let _ = fs::remove_file(beside(map, "-wal"));
        let _ = fs::remove_file(beside(map, "-shm"));
    }
    gone
}

/// Removes the maps of whole drives. That is one look at a folder, so it needs no quiet moment.
pub fn drop_drives(home: &Path) -> usize {
    let Ok(entries) = fs::read_dir(home.join("code")) else { return 0 };
    entries.flatten().map(|e| e.path()).filter(|p| is_map(p) && of_drive(p) && remove(p)).count()
}

pub fn tidy(home: &Path) -> Tidied {
    let (mut done, mut logs) = (Tidied::default(), 0);
    let Ok(entries) = fs::read_dir(home.join("code")) else { return done };
    for map in entries.flatten().map(|e| e.path()).filter(|p| is_map(p)) {
        let log = beside(&map, "-wal");
        let Some(idle) = age(&map).map(|a| age(&log).map_or(a, |b| a.min(b))) else { continue };
        if idle < DAY {
            continue;
        }
        let held = size(&map) + size(&log);
        if idle >= UNUSED || open(&map).is_some_and(|db| orphan(&db)) {
            if remove(&map) {
                done.maps += 1;
                done.bytes += held;
            }
        } else if size(&log) > LOG_MAX && logs < LOGS_A_PASS {
            logs += 1;
            if let Some(db) = open(&map) {
                let _ = db.query_row("pragma wal_checkpoint(truncate)", [], |_| Ok(()));
            }
            done.bytes += held.saturating_sub(size(&map) + size(&log));
        }
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Index;

    fn base(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-tidy-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("home/code")).unwrap();
        dir
    }

    fn map_of(dir: &Path, project: &str) -> PathBuf {
        let root = dir.join(project);
        fs::create_dir_all(&root).unwrap();
        let index = Index::open(&dir.join("home"), &root).unwrap();
        PathBuf::from(index.db.path().unwrap())
    }

    fn aged(path: &Path, days: u32) {
        for end in ["", "-wal"] {
            if let Ok(file) = File::options().append(true).open(beside(path, end)) {
                file.set_modified(SystemTime::now() - DAY * days).unwrap();
            }
        }
    }

    #[test]
    fn unused_maps_and_maps_of_gone_projects_go_and_nothing_else() {
        let dir = base("old");
        let (used, week, old, gone) =
            (map_of(&dir, "used"), map_of(&dir, "week"), map_of(&dir, "old"), map_of(&dir, "gone"));
        fs::remove_dir_all(dir.join("gone")).unwrap();
        for (map, days) in [(&week, 7), (&old, 31), (&gone, 2)] {
            aged(map, days);
        }
        let other = dir.join("home/code/notes.db");
        fs::write(&other, "not a map").unwrap();
        aged(&other, 90);
        let done = tidy(&dir.join("home"));
        assert_eq!((done.maps, done.bytes > 0), (2, true));
        assert_eq!([&used, &week, &old, &gone, &other].map(|p| p.exists()), [true, true, false, false, true]);
        assert_eq!(tidy(&dir.join("home")), Tidied::default());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_whole_drive_gets_no_map_and_an_old_one_of_it_goes_at_once() {
        let dir = base("drive");
        let top = dir.ancestors().last().unwrap();
        assert!(Index::open(&dir.join("home"), top).is_err());
        let (old, app) = (dir.join("home/code/-f696dd19.db"), map_of(&dir, "app"));
        fs::write(&old, "big").unwrap();
        assert_eq!(drop_drives(&dir.join("home")), 1);
        assert_eq!((old.exists(), app.exists()), (false, true));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn opening_a_map_keeps_it_for_another_month() {
        let dir = base("mark");
        let map = map_of(&dir, "app");
        aged(&map, 40);
        map_of(&dir, "app");
        assert_eq!(tidy(&dir.join("home")).maps, 0);
        assert!(map.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_big_log_goes_back_into_its_map() {
        let dir = base("log");
        let map = map_of(&dir, "app");
        // A second reader keeps SQLite from tidying the log itself when the writer closes.
        let reader = open(&map).unwrap();
        reader.execute_batch("begin; select count(*) from files;").unwrap();
        let writer = open(&map).unwrap();
        writer.execute_batch("create table big(t text); insert into big values (hex(zeroblob(4000000)));").unwrap();
        let copy = map.with_file_name("copy-0123abcd.db");
        for end in ["", "-wal"] {
            fs::copy(beside(&map, end), beside(&copy, end)).unwrap();
        }
        drop((writer, reader));
        aged(&copy, 2);
        assert!(size(&beside(&copy, "-wal")) > LOG_MAX);
        assert_eq!(tidy(&dir.join("home")).maps, 0);
        assert!(copy.exists() && size(&beside(&copy, "-wal")) == 0);
        let kept: i64 = open(&copy).unwrap().query_row("select length(t) from big", [], |r| r.get(0)).unwrap();
        assert_eq!(kept, 8_000_000);
        let _ = fs::remove_dir_all(&dir);
    }
}
