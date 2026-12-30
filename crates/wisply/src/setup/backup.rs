use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::merge;

const DIR: [&str; 2] = ["setup", "backup"];
/// Files as the user had left them, saved where undo had to write over them.
const LATER: [&str; 2] = ["setup", "later"];
const MANIFEST: &str = "manifest.json";
const FILES: &str = "files";
const DID: &str = "did";
pub const UNDO: &str = "wisply setup --undo";

/// The content of the files setup may change, read before it changes them.
pub struct Snapshot {
    files: Vec<(PathBuf, Option<Vec<u8>>)>,
    dir: Option<PathBuf>,
}

fn under(home: &Path, parts: [&str; 2]) -> PathBuf {
    parts.iter().fold(home.to_path_buf(), |p, part| p.join(part))
}

fn fresh(root: &Path) -> PathBuf {
    let mut secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    loop {
        let dir = root.join(secs.to_string());
        if !dir.exists() {
            return dir;
        }
        secs += 1;
    }
}

impl Snapshot {
    pub fn take(files: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut seen: Vec<(PathBuf, Option<Vec<u8>>)> = Vec::new();
        for path in files {
            if !seen.iter().any(|(p, _)| *p == path) {
                let old = fs::read(&path).ok();
                seen.push((path, old));
            }
        }
        Snapshot { files: seen, dir: None }
    }

    /// The files whose content differs from the snapshot now.
    pub fn changed(&self) -> Vec<&Path> {
        self.files.iter().filter(|(p, old)| fs::read(p).ok() != *old).map(|(p, _)| p.as_path()).collect()
    }

    /// Writes the old and the new content of every changed file to a backup folder, with the names of what else setup
    /// did. A second call brings the same folder up to date. None when nothing changed.
    pub fn keep(&mut self, home: &Path, did: &[&str]) -> Result<Option<(PathBuf, usize)>, String> {
        let changed: Vec<_> =
            self.files.iter().map(|(p, old)| (p, old, fs::read(p).ok())).filter(|(_, old, new)| new != *old).collect();
        if changed.is_empty() && did.is_empty() {
            return Ok(None);
        }
        let dir = self.dir.clone().unwrap_or_else(|| fresh(&under(home, DIR)));
        let text = |e: std::io::Error| format!("backup in {}: {e}", dir.display());
        fs::create_dir_all(&dir).map_err(text)?;
        let write = |name: String, bytes: Option<&Vec<u8>>| -> Result<Value, String> {
            let Some(bytes) = bytes else { return Ok(Value::Null) };
            fs::write(dir.join(&name), bytes).map_err(text)?;
            Ok(Value::from(name))
        };
        let mut list = Vec::new();
        for (n, (path, old, new)) in changed.iter().enumerate() {
            let copy = write(format!("{n}.bak"), old.as_ref())?;
            let after = write(format!("{n}.new"), new.as_ref())?;
            list.push(json!({ "path": path.to_string_lossy(), "copy": copy, "after": after }));
        }
        fs::write(dir.join(MANIFEST), json!({ FILES: list, DID: did }).to_string()).map_err(text)?;
        let count = changed.len();
        self.dir = Some(dir.clone());
        Ok(Some((dir, count)))
    }

    /// Like `keep`, but without a backup no change stays: every file gets its old content again.
    pub fn keep_or_back(&mut self, home: &Path) -> Result<Option<(PathBuf, usize)>, String> {
        self.keep(home, &[]).map_err(|why| {
            let changed = self.files.iter().filter(|(p, old)| fs::read(p).ok() != *old);
            match changed.map(|(path, old)| put(path, old.as_deref())).fold(Ok(()), Result::and) {
                Ok(()) => format!("{why}; everything is as it was"),
                Err(e) => format!("{why}; and a changed file could not be put back: {e}"),
            }
        })
    }
}

fn all(home: &Path) -> Vec<(u64, PathBuf)> {
    let entries = fs::read_dir(under(home, DIR)).into_iter().flatten().flatten();
    let mut found: Vec<(u64, PathBuf)> =
        entries.filter_map(|e| Some((e.file_name().to_str()?.parse().ok()?, e.path()))).collect();
    found.sort();
    found
}

struct Entry {
    path: PathBuf,
    before: Option<Vec<u8>>,
    /// None: setup took the file away, or a backup of an older Wisply that did not write it down.
    after: Option<Vec<u8>>,
}

fn entry(dir: &Path, item: &Value) -> Result<Option<Entry>, String> {
    let Some(path) = item.get("path").and_then(Value::as_str) else { return Ok(None) };
    let read = |key: &str| {
        let name = item.get(key).and_then(Value::as_str);
        name.map(|n| fs::read(dir.join(n)).map_err(|e| format!("{path}: its copy cannot be read ({e})"))).transpose()
    };
    Ok(Some(Entry { path: path.into(), before: read("copy")?, after: read("after")? }))
}

fn utf8(bytes: &Option<Vec<u8>>) -> Option<&str> {
    std::str::from_utf8(bytes.as_deref().unwrap_or_default()).ok()
}

fn put(path: &Path, bytes: Option<&[u8]>) -> std::io::Result<()> {
    match bytes {
        Some(bytes) => wisply_core::save(path, bytes),
        None => fs::remove_file(path).or_else(|e| if e.kind() == ErrorKind::NotFound { Ok(()) } else { Err(e) }),
    }
}

impl Entry {
    /// One file back to what it was. What the user wrote into it since setup stays, or is copied to `later` first.
    fn back(&self, later: &Path) -> std::io::Result<Option<String>> {
        let (path, now) = (self.path.display(), fs::read(&self.path).ok());
        if now == self.before {
            return Ok(None);
        }
        let whole = if self.before.is_some() { "put back" } else { "removed (setup had created it)" };
        if now == self.after || now.is_none() {
            put(&self.path, self.before.as_deref())?;
            return Ok(Some(format!("{whole} {path}")));
        }
        let texts = self.after.as_ref().and_then(|_| Some((utf8(&self.before)?, utf8(&self.after)?, utf8(&now)?)));
        if let Some(rest) = texts.and_then(|(before, after, now)| merge::without(before, after, now)) {
            let gone = self.before.is_none() && rest.trim().is_empty();
            put(&self.path, (!gone).then_some(rest.as_bytes()))?;
            return Ok(Some(if gone {
                format!("{whole} {path}")
            } else {
                format!("took setup's part out of {path}, your later changes stay")
            }));
        }
        let name = self.path.file_name().map_or_else(|| "file".into(), |n| n.to_string_lossy().into_owned());
        let copy = (0..).map(|n| later.join(format!("{n}-{name}"))).find(|p| !p.exists()).unwrap_or_default();
        fs::create_dir_all(later).and_then(|()| fs::write(&copy, now.unwrap_or_default()))?;
        put(&self.path, self.before.as_deref())?;
        Ok(Some(format!("{whole} {path}, its later version is in {}", copy.display())))
    }
}

/// What one undo did, and what else setup had done in that run (`did` of `Snapshot::keep`).
#[derive(Debug, Default)]
pub struct Undone {
    pub lines: Vec<String>,
    pub did: Vec<String>,
    dir: PathBuf,
    /// Backups of earlier runs that are still there.
    pub left: usize,
}

impl Undone {
    /// Call it once everything is back; until then the backup stays and undo can be run again.
    pub fn finish(&self) {
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Puts back the files of the newest setup backup. None: there is no backup.
pub fn undo(home: &Path) -> Result<Option<Undone>, String> {
    let mut backups = all(home);
    let Some((_, dir)) = backups.pop() else { return Ok(None) };
    undo_at(home, dir, backups.len()).map(Some)
}

/// Puts back the files of one backup, whatever came after it.
pub fn undo_one(home: &Path, dir: &Path) -> Result<Undone, String> {
    let backups = all(home);
    let dir = backups.iter().map(|(_, d)| d).find(|d| *d == dir).ok_or("this backup is no longer there")?;
    undo_at(home, dir.clone(), backups.len() - 1)
}

fn undo_at(home: &Path, dir: PathBuf, left: usize) -> Result<Undone, String> {
    let broken = || format!("backup {} is broken, delete that folder", dir.display());
    let raw = fs::read_to_string(dir.join(MANIFEST)).map_err(|_| broken())?;
    let manifest: Value = serde_json::from_str(&raw).map_err(|_| broken())?;
    // Up to 6.1 the manifest was the bare list.
    let list = manifest.get(FILES).unwrap_or(&manifest).as_array().ok_or_else(broken)?;
    let did = manifest.get(DID).and_then(Value::as_array).into_iter().flatten();
    let did = did.filter_map(Value::as_str).map(str::to_string).collect();
    let later = fresh(&under(home, LATER));
    let (mut lines, mut failed) = (Vec::new(), Vec::new());
    for item in list {
        let Some(one) = entry(&dir, item)? else { continue };
        match one.back(&later) {
            Ok(line) => lines.extend(line),
            Err(e) => failed.push(format!("{}: {e}", one.path.display())),
        }
    }
    if !failed.is_empty() {
        return Err(format!("{}; close the program that holds the file and run it again", failed.join("; ")));
    }
    Ok(Undone { lines, did, left, dir })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("wisply-setup-backup-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        home
    }

    fn undone(home: &Path) -> Undone {
        let one = undo(home).unwrap().unwrap();
        one.finish();
        one
    }

    #[test]
    fn only_changed_files_are_kept_and_undo_puts_them_back() {
        let home = temp("plain");
        let (same, edited, created) = (home.join("same.json"), home.join("edited.json"), home.join("new.json"));
        fs::write(&same, "{}").unwrap();
        fs::write(&edited, "old").unwrap();
        let mut snap = Snapshot::take([same.clone(), edited.clone(), created.clone(), edited.clone()]);
        assert!(snap.keep(&home, &[]).unwrap().is_none());
        fs::write(&edited, "new").unwrap();
        fs::write(&created, "made").unwrap();
        assert_eq!(snap.changed(), vec![edited.as_path(), created.as_path()]);
        let (dir, n) = snap.keep(&home, &[]).unwrap().unwrap();
        assert!(n == 2 && dir.starts_with(home.join("setup")));
        let one = undone(&home);
        assert_eq!((one.lines.len(), one.did.len(), one.left), (2, 0, 0), "{:?}", one.lines);
        assert_eq!(fs::read_to_string(&edited).unwrap(), "old");
        assert!(!created.exists() && same.exists() && !dir.exists());
        assert!(undo(&home).unwrap().is_none());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn one_run_keeps_one_backup_with_what_else_it_did() {
        let home = temp("twice");
        let file = home.join("a.txt");
        let mut first = Snapshot::take([file.clone()]);
        fs::write(&file, "1").unwrap();
        let dir = first.keep(&home, &[]).unwrap().unwrap().0;
        fs::write(&file, "2").unwrap();
        assert_eq!(first.keep(&home, &["phone"]).unwrap().unwrap(), (dir.clone(), 1));
        let mut second = Snapshot::take([file.clone()]);
        let other = second.keep(&home, &["search"]).unwrap().unwrap();
        assert!(other.0 != dir && other.1 == 0);
        let one = undone(&home);
        assert_eq!((one.did, one.left, one.lines.len()), (vec!["search".to_string()], 1, 0));
        let one = undone(&home);
        assert_eq!((one.did, one.left), (vec!["phone".to_string()], 0));
        assert_eq!(one.lines, [format!("removed (setup had created it) {}", file.display())]);
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn what_the_user_wrote_since_setup_is_never_lost() {
        let home = temp("later");
        let (settings, rules, odd) = (home.join("s.json"), home.join("r.md"), home.join("o.toml"));
        fs::write(&settings, r#"{"a":1}"#).unwrap();
        fs::write(&odd, "x = 1\n").unwrap();
        let mut snap = Snapshot::take([settings.clone(), rules.clone(), odd.clone()]);
        fs::write(&settings, r#"{"a":1,"ours":1}"#).unwrap();
        fs::write(&rules, "ours\n").unwrap();
        fs::write(&odd, "x = 1\nours = 1\n").unwrap();
        snap.keep(&home, &[]).unwrap();
        fs::write(&settings, r#"{"a":2,"ours":1}"#).unwrap();
        fs::write(&rules, "ours\nmine\n").unwrap();
        fs::write(&odd, "x = 1\nours = 2\n").unwrap();
        let one = undone(&home);
        assert_eq!(fs::read_to_string(&settings).unwrap(), "{\n  \"a\": 2\n}\n");
        assert_eq!(fs::read_to_string(&rules).unwrap(), "mine\n");
        assert_eq!(fs::read_to_string(&odd).unwrap(), "x = 1\n");
        assert!(one.lines[0].starts_with("took setup's part out of "), "{:?}", one.lines);
        let copy = one.lines[2].rsplit(" is in ").next().unwrap();
        assert_eq!(fs::read_to_string(copy).unwrap(), "x = 1\nours = 2\n");
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_backup_of_an_older_version_still_works() {
        let home = temp("old");
        let file = home.join("a.json");
        fs::write(&file, "new").unwrap();
        let dir = under(&home, DIR).join("1700000000");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("0.bak"), "old").unwrap();
        fs::write(dir.join(MANIFEST), json!([{"path": file.to_string_lossy(), "copy": "0.bak"}]).to_string()).unwrap();
        let one = undone(&home);
        assert_eq!(fs::read_to_string(&file).unwrap(), "old");
        assert!(one.lines[0].contains("its later version is in "), "{:?}", one.lines);
        let _ = fs::remove_dir_all(&home);
    }
}
