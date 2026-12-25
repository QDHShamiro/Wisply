use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, SystemTime};

use serde_json::{Map, Value};

const SWAP_TRIES: u32 = if cfg!(windows) { 20 } else { 1 };
const SWAP_PAUSE: Duration = Duration::from_millis(5);
/// A file on its way that is older than this belongs to a program that was stopped.
const FORGOTTEN: Duration = Duration::from_secs(3600);

static NEXT: AtomicU32 = AtomicU32::new(0);

fn linked(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn spare(path: &Path) -> PathBuf {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let n = NEXT.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}.{n}.tmp", std::process::id()))
}

fn fill(tmp: &Path, path: &Path, data: &[u8], safe: bool) -> io::Result<()> {
    let mut f = File::create(tmp)?;
    if cfg!(unix)
        && let Ok(meta) = fs::metadata(path)
    {
        f.set_permissions(meta.permissions())?;
    }
    f.write_all(data)?;
    if safe { f.sync_data() } else { Ok(()) }
}

fn swap(tmp: &Path, path: &Path) -> io::Result<()> {
    let mut last = fs::rename(tmp, path);
    let mut tries = 1;
    while last.is_err() && tries < SWAP_TRIES {
        thread::sleep(SWAP_PAUSE);
        last = fs::rename(tmp, path);
        tries += 1;
    }
    last
}

pub fn save(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    put(path.as_ref(), data.as_ref(), true)
}

/// Like `save`, but does not wait for the disk: for a figure that is soon written again, by a program that must be quick.
pub fn note(path: impl AsRef<Path>, data: impl AsRef<[u8]>) -> io::Result<()> {
    put(path.as_ref(), data.as_ref(), false)
}

/// Removes what programs left in this folder that were stopped in the middle of a `save`.
pub fn sweep(dir: &Path) {
    sweep_older(dir, FORGOTTEN);
}

fn sweep_older(dir: &Path, age: Duration) {
    let now = SystemTime::now();
    for e in fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| is_spare(&e.file_name().to_string_lossy())) {
        let when = e.metadata().ok().filter(fs::Metadata::is_file).and_then(|m| m.modified().ok());
        if when.and_then(|t| now.duration_since(t).ok()).is_some_and(|gone| gone >= age) {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// True for a name that `spare` gives: `.<name>.<process>.<number>.tmp`.
fn is_spare(name: &str) -> bool {
    let digits = |part: Option<&str>| part.is_some_and(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    let Some(rest) = name.strip_prefix('.').and_then(|n| n.strip_suffix(".tmp")) else { return false };
    let mut parts = rest.rsplitn(3, '.');
    digits(parts.next()) && digits(parts.next()) && parts.next().is_some_and(|n| !n.is_empty())
}

fn put(path: &Path, data: &[u8], safe: bool) -> io::Result<()> {
    let real = if linked(path) { fs::canonicalize(path).ok() } else { Some(path.to_path_buf()) };
    let Some(real) = real else { return fs::write(path, data) };
    if let Some(dir) = real.parent().filter(|d| !d.as_os_str().is_empty()) {
        fs::create_dir_all(dir)?;
    }
    let tmp = spare(&real);
    if fill(&tmp, &real, data, safe).and_then(|()| swap(&tmp, &real)).is_ok() {
        return Ok(());
    }
    let _ = fs::remove_file(&tmp);
    fs::write(&real, data)
}

pub fn settings(path: impl AsRef<Path>) -> Result<Map<String, Value>, String> {
    let path = path.as_ref();
    let raw = match fs::read(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Map::new()),
        read => read.map_err(|e| format!("{} cannot be read ({e})", path.display()))?,
    };
    let raw = raw.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&raw);
    if raw.trim_ascii().is_empty() {
        return Ok(Map::new());
    }
    match serde_json::from_slice(raw) {
        Ok(Value::Object(saved)) => Ok(saved),
        Ok(_) => Err(format!("{} has a mistake (it must start with {{ and end with }})", path.display())),
        Err(e) => Err(format!("{} has a mistake ({e})", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::AtomicBool;

    use super::*;

    #[test]
    fn settings_tell_a_mistake_from_a_missing_file() {
        let dir = room("settings");
        let file = dir.join("config.json");
        assert_eq!(settings(&file), Ok(Map::new()));
        for (text, count) in [("", 0), (" \r\n", 0), ("\u{feff}{\"a\": 1}", 1)] {
            save(&file, text).unwrap();
            assert_eq!(settings(&file).unwrap().len(), count, "{text:?}");
        }
        for text in ["{\"a\": 1,}", "{\"a\": 1", "[]"] {
            save(&file, text).unwrap();
            assert!(settings(&file).unwrap_err().contains("has a mistake"), "{text:?}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    fn room(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-save-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut all: Vec<String> =
            fs::read_dir(dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        all.sort();
        all
    }

    #[test]
    fn a_save_makes_the_folder_replaces_the_file_and_leaves_nothing_behind() {
        let dir = room("plain");
        let file = dir.join("deep").join("state.json");
        save(&file, "one").unwrap();
        save(&file, b"two").unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "two");
        assert_eq!(names(&dir.join("deep")), ["state.json"]);
        assert!(save(dir.join("deep"), "x").is_err());
        assert_eq!(names(&dir), ["deep"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_forgotten_files_of_a_stopped_save_are_swept() {
        let dir = room("sweep");
        let file = dir.join("state.json");
        note(&file, "one").unwrap();
        let left = spare(&file);
        for other in [left.clone(), dir.join(".mine.tmp"), dir.join("a.12.0.tmp"), dir.join(".state.json.x.0.tmp")] {
            fs::write(other, "half").unwrap();
        }
        sweep(&dir);
        assert!(left.exists(), "it may still be on its way");
        sweep_older(&dir, Duration::ZERO);
        assert_eq!(names(&dir), [".mine.tmp", ".state.json.x.0.tmp", "a.12.0.tmp", "state.json"]);
        assert_eq!(fs::read_to_string(&file).unwrap(), "one");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_reader_never_sees_half_a_file_while_others_save() {
        const SIZE: usize = 256 * 1024;
        const ROUNDS: usize = 40;
        let dir = room("race");
        let file = dir.join("state.json");
        save(&file, vec![b'a'; SIZE]).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let reader = {
            let (file, stop) = (file.clone(), Arc::clone(&stop));
            thread::spawn(move || {
                let mut seen = 0usize;
                while !stop.load(Ordering::Relaxed) {
                    if let Ok(body) = fs::read(&file) {
                        assert_eq!(body.len(), SIZE, "a reader saw a short file");
                        assert!(body.iter().all(|b| *b == body[0]), "a reader saw a mixed file");
                        seen += 1;
                    }
                }
                seen
            })
        };
        let writers: Vec<_> = (*b"bcd")
            .into_iter()
            .map(|letter| {
                let file = file.clone();
                thread::spawn(move || {
                    for _ in 0..ROUNDS {
                        save(&file, vec![letter; SIZE]).unwrap();
                    }
                })
            })
            .collect();
        for w in writers {
            w.join().unwrap();
        }
        stop.store(true, Ordering::Relaxed);
        assert!(reader.join().unwrap() > 0);
        assert_eq!(names(&dir), ["state.json"]);
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn a_linked_file_stays_a_link_and_keeps_its_rights() {
        use std::os::unix::fs::PermissionsExt;
        let dir = room("link");
        fs::create_dir_all(dir.join("real")).unwrap();
        let real = dir.join("real").join("settings.json");
        fs::write(&real, "old").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("settings.json");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        save(&link, "new").unwrap();
        assert!(linked(&link));
        assert_eq!(fs::read_to_string(&real).unwrap(), "new");
        assert_eq!(fs::metadata(&real).unwrap().permissions().mode() & 0o777, 0o600);
        let _ = fs::remove_dir_all(&dir);
    }
}
