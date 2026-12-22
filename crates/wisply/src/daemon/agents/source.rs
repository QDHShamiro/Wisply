//! A cheap look at the files `claude agents` reads, to see if starting that program (~0.3 s of CPU) can bring
//! anything new. Only the change counts here: what the files mean stays the business of `claude agents`.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use serde_json::Value;

/// Fields a running session rewrites all the time without a new state.
const NOISE: &[&str] = &[
    "updatedAt",
    "statusUpdatedAt",
    "promptedAt",
    "detail",
    "tokens",
    "inFlight",
    "fan",
    "children",
    "linkScanOffset",
    "linkScanPath",
];

struct Seen {
    time: Option<SystemTime>,
    len: u64,
    digest: u64,
}

#[derive(Default)]
pub struct Source {
    files: HashMap<PathBuf, Seen>,
}

pub fn hash_of(parts: impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    parts.hash(&mut h);
    h.finish()
}

/// Nothing for a session at a keyboard: the board only lists sessions with a job id.
fn digest(text: &str) -> Option<u64> {
    let mut v: Value = serde_json::from_str(text).ok()?;
    if v["kind"] == "interactive" {
        return Some(0);
    }
    let map = v.as_object_mut()?;
    NOISE.iter().for_each(|k| {
        map.remove(*k);
    });
    Some(hash_of(v.to_string()))
}

fn listed(claude: &Path) -> Option<Vec<PathBuf>> {
    let jobs = fs::read_dir(claude.join("jobs")).ok()?;
    let mut files: Vec<PathBuf> = jobs.flatten().map(|d| d.path().join("state.json")).collect();
    let sessions = fs::read_dir(claude.join("sessions")).into_iter().flatten().flatten().map(|f| f.path());
    files.extend(sessions.filter(|p| p.extension().is_some_and(|e| e == "json")));
    Some(files)
}

impl Source {
    /// One number for the state of all sessions, or nothing when this Claude Code keeps no such files.
    pub fn mark(&mut self, claude: &Path) -> Option<u64> {
        let files = listed(claude)?;
        let mut now = HashMap::with_capacity(files.len());
        let mut sum = 0u64;
        for path in files {
            let Ok(meta) = fs::metadata(&path) else { continue };
            let (time, len) = (meta.modified().ok(), meta.len());
            let old = self.files.remove(&path);
            let seen = match old {
                Some(s) if s.time == time && s.len == len => s,
                old => match fs::read_to_string(&path).ok().and_then(|t| digest(&t)) {
                    Some(digest) => Seen { time, len, digest },
                    // Caught in the middle of a write: the old state counts until the next look.
                    None => Seen { time: None, len: 0, digest: old.map_or(0, |s| s.digest) },
                },
            };
            if seen.digest != 0 {
                sum = sum.wrapping_add(hash_of((&path, seen.digest)));
            }
            now.insert(path, seen);
        }
        self.files = now;
        Some(sum)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn put(home: &Path, name: &str, text: &str) {
        let file = home.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }

    #[test]
    fn only_a_new_state_changes_the_mark() {
        let home = std::env::temp_dir().join(format!("wisply-agents-source-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let mut s = Source::default();
        assert_eq!(s.mark(&home), None);

        let job = "jobs/aa11/state.json";
        put(&home, job, r#"{"state":"working","detail":"reading","tokens":5}"#);
        let working = s.mark(&home);
        assert!(working.is_some());
        put(&home, job, r#"{"state":"working","detail":"now building","tokens":500}"#);
        assert_eq!(s.mark(&home), working);
        put(&home, "sessions/12.json", r#"{"kind":"interactive","status":"busy"}"#);
        assert_eq!(s.mark(&home), working);
        put(&home, job, r#"{"state":"wor"#);
        assert_eq!(s.mark(&home), working);
        put(&home, job, r#"{"state":"blocked","detail":"now building","tokens":500}"#);
        let blocked = s.mark(&home);
        assert_ne!(blocked, working);
        put(&home, "sessions/13.json", r#"{"kind":"bg","status":"busy","waitingFor":"Bash"}"#);
        assert_ne!(s.mark(&home), blocked);
        fs::remove_file(home.join("sessions/13.json")).unwrap();
        assert_eq!(s.mark(&home), blocked);
        fs::remove_dir_all(home.join("jobs/aa11")).unwrap();
        assert_ne!(s.mark(&home), blocked);
        fs::remove_dir_all(&home).unwrap();
    }
}
