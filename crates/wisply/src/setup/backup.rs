use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

const DIR: [&str; 2] = ["setup", "backup"];
const MANIFEST: &str = "manifest.json";
pub const UNDO_HINT: &str = "wisply setup --undo puts them back";

/// The content of the files setup may change, read before it changes them.
pub struct Snapshot(Vec<(PathBuf, Option<Vec<u8>>)>);

fn root(home: &Path) -> PathBuf {
    DIR.iter().fold(home.to_path_buf(), |p, part| p.join(part))
}

fn fresh(home: &Path) -> PathBuf {
    let mut secs = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
    loop {
        let dir = root(home).join(secs.to_string());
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
        Snapshot(seen)
    }

    /// The files whose content differs from the snapshot now.
    pub fn changed(&self) -> Vec<&Path> {
        self.0.iter().filter(|(p, old)| fs::read(p).ok() != *old).map(|(p, _)| p.as_path()).collect()
    }

    /// Writes the old content of every changed file to a new backup folder. None when nothing changed.
    pub fn keep(&self, home: &Path) -> Result<Option<(PathBuf, usize)>, String> {
        let changed: Vec<&(PathBuf, Option<Vec<u8>>)> =
            self.0.iter().filter(|(p, old)| fs::read(p).ok() != *old).collect();
        if changed.is_empty() {
            return Ok(None);
        }
        let dir = fresh(home);
        let text = |e: std::io::Error| format!("backup in {}: {e}", dir.display());
        fs::create_dir_all(&dir).map_err(text)?;
        let mut list = Vec::new();
        for (n, (path, old)) in changed.iter().enumerate() {
            let copy = match old {
                Some(bytes) => {
                    let name = format!("{n}.bak");
                    fs::write(dir.join(&name), bytes).map_err(text)?;
                    Value::from(name)
                }
                None => Value::Null,
            };
            list.push(json!({ "path": path.to_string_lossy(), "copy": copy }));
        }
        fs::write(dir.join(MANIFEST), Value::Array(list).to_string()).map_err(text)?;
        Ok(Some((dir, changed.len())))
    }
}

fn newest(home: &Path) -> Option<PathBuf> {
    fs::read_dir(root(home))
        .ok()?
        .flatten()
        .filter_map(|e| e.file_name().to_str()?.parse::<u64>().ok().map(|n| (n, e.path())))
        .max_by_key(|(n, _)| *n)
        .map(|(_, p)| p)
}

/// Puts back the files of the newest setup backup: old content back, files setup created removed.
pub fn undo(home: &Path) -> Result<Vec<String>, String> {
    let Some(dir) = newest(home) else { return Ok(vec!["no setup backup to put back".into()]) };
    let list: Vec<Value> = fs::read_to_string(dir.join(MANIFEST))
        .ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .ok_or_else(|| format!("backup {} is broken, delete that folder", dir.display()))?;
    let mut lines = Vec::new();
    let mut failed = Vec::new();
    for item in &list {
        let Some(path) = item.get("path").and_then(Value::as_str) else { continue };
        let done = match item.get("copy").and_then(Value::as_str) {
            Some(copy) => fs::read(dir.join(copy)).and_then(|bytes| fs::write(path, bytes)).map(|()| "put back"),
            None => match fs::remove_file(path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok("removed (setup had created it)"),
            },
        };
        match done {
            Ok(what) => lines.push(format!("{what} {path}")),
            Err(e) => failed.push(format!("{path}: {e}")),
        }
    }
    if !failed.is_empty() {
        return Err(format!("{}; close the program that holds the file and run it again", failed.join("; ")));
    }
    let _ = fs::remove_dir_all(&dir);
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_changed_files_are_kept_and_undo_puts_them_back() {
        let home = std::env::temp_dir().join(format!("wisply-setup-backup-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let (same, edited, created) = (home.join("same.json"), home.join("edited.json"), home.join("new.json"));
        fs::write(&same, "{}").unwrap();
        fs::write(&edited, "old").unwrap();
        let snap = Snapshot::take([same.clone(), edited.clone(), created.clone(), edited.clone()]);
        assert!(snap.keep(&home).unwrap().is_none());
        fs::write(&edited, "new").unwrap();
        fs::write(&created, "made").unwrap();
        assert_eq!(snap.changed(), vec![edited.as_path(), created.as_path()]);
        let (dir, n) = snap.keep(&home).unwrap().unwrap();
        assert!(n == 2 && dir.starts_with(home.join("setup")));
        let lines = undo(&home).unwrap();
        assert_eq!(lines.len(), 2, "{lines:?}");
        assert_eq!(fs::read_to_string(&edited).unwrap(), "old");
        assert!(!created.exists() && same.exists() && !dir.exists());
        assert_eq!(undo(&home).unwrap(), vec!["no setup backup to put back".to_string()]);
        let _ = fs::remove_dir_all(&home);
    }
}
