//! Agents: Claude sessions another session started and gives work to. Each has a folder with its task and its answer.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use wisply_core::Fail;

use super::extra::work_dir;

const FILE: &str = "crew.json";
const PROMPT: &str = "PROMPT.md";
const RESULT: &str = "RESULT.md";
const RESULT_MARK: &str = "{RESULT}";
const NAME_MAX: usize = 24;
const SHORT: usize = 8;
const RESULT_MAX: usize = 20_000;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Member {
    /// The talk that started it; empty for a session the user only hid.
    pub parent: String,
    pub name: String,
    pub folder: String,
    pub hidden: bool,
    /// When it was asked something after its task: an older answer file does not answer that.
    pub asked: i64,
}

impl Member {
    pub fn result(&self) -> Option<String> {
        if self.folder.is_empty() {
            return None;
        }
        let file = Path::new(&self.folder).join(RESULT);
        let written = fs::metadata(&file).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
        if i64::try_from(written).is_ok_and(|at| at < self.asked) {
            return None;
        }
        let text = fs::read_to_string(file).ok()?;
        Some(text.trim().chars().take(RESULT_MAX).collect::<String>()).filter(|t| !t.is_empty())
    }
}

pub type Crew = BTreeMap<String, Member>;

static LOCK: Mutex<()> = Mutex::new(());

fn file(home: &Path) -> PathBuf {
    home.join("agents").join(FILE)
}

pub fn load(home: &Path) -> Crew {
    fs::read_to_string(file(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

pub fn change(home: &Path, edit: impl FnOnce(&mut Crew)) -> Result<(), Fail> {
    let _lock = LOCK.lock().unwrap_or_else(PoisonError::into_inner);
    let mut crew = load(home);
    edit(&mut crew);
    crew.retain(|_, m| m.hidden || !m.parent.is_empty());
    let text = serde_json::to_string_pretty(&crew).unwrap_or_default();
    let _ = fs::create_dir_all(home.join("agents"));
    wisply_core::save(file(home), text).map_err(|e| Fail::new(format!("could not keep the agents: {e}")))
}

pub fn name_ok(name: &str) -> Result<(), Fail> {
    let plain = name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    if name.is_empty() || name.len() > NAME_MAX || !plain || name.starts_with('-') {
        return Err(Fail::hint(
            format!("'{name}' is no agent name: a-z, 0-9 and -, {NAME_MAX} at most"),
            "wisply agents start lint-fix --model haiku --file task.md",
        ));
    }
    Ok(())
}

/// The folder of a new agent with its task in it; `{RESULT}` in the task becomes the path of the answer file.
pub fn prepare(home: &Path, parent: &str, name: &str, task: &str) -> Result<(PathBuf, PathBuf), Fail> {
    let work = work_dir(home).ok_or_else(|| Fail::new("no home folder for the agents"))?;
    let short: String = parent.chars().filter(char::is_ascii_alphanumeric).take(SHORT).collect();
    let folder = (1..)
        .map(|n| work.join(if n == 1 { format!("{short}-{name}") } else { format!("{short}-{name}-{n}") }))
        .find(|f| !f.exists())
        .unwrap_or_default();
    let failed = |e: std::io::Error| Fail::new(format!("could not write {}: {e}", folder.display()));
    fs::create_dir_all(&folder).map_err(failed)?;
    let prompt = folder.join(PROMPT);
    fs::write(&prompt, task.replace(RESULT_MARK, &folder.join(RESULT).display().to_string())).map_err(failed)?;
    Ok((folder, prompt))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_agent_gets_a_folder_a_task_and_is_kept() {
        let home = std::env::temp_dir().join(format!("wisply-crew-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let cfg = serde_json::json!({"agents_work": home.join("work").display().to_string()});
        fs::write(home.join("config.json"), cfg.to_string()).unwrap();
        let (folder, prompt) = prepare(&home, "e9f97c58-e494", "lint", "write {RESULT} at the end").unwrap();
        assert!(folder.ends_with("e9f97c58-lint"));
        let answer = folder.join(RESULT);
        assert_eq!(fs::read_to_string(prompt).unwrap(), format!("write {} at the end", answer.display()));
        assert!(prepare(&home, "e9f97c58-e494", "lint", "x").unwrap().0.ends_with("e9f97c58-lint-2"));

        let lint = Member {
            parent: "e9".into(),
            name: "lint".into(),
            folder: folder.display().to_string(),
            ..Member::default()
        };
        assert_eq!(lint.result(), None);
        fs::write(answer, "fixed 3\n").unwrap();
        assert_eq!(lint.result().as_deref(), Some("fixed 3"));
        assert_eq!(Member { asked: i64::MAX, ..lint.clone() }.result(), None);
        change(&home, |c| {
            c.insert("aa11".into(), lint.clone());
            c.insert("bb22".into(), Member { hidden: true, ..Member::default() });
        })
        .unwrap();
        change(&home, |c| c.get_mut("bb22").unwrap().hidden = false).unwrap();
        assert_eq!(load(&home).into_iter().collect::<Vec<_>>(), [("aa11".to_string(), lint)]);
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn names_stay_plain() {
        assert!(name_ok("lint-fix2").is_ok());
        for bad in ["", "Lint", "a b", "../x", "-x", &"x".repeat(25)] {
            assert!(name_ok(bad).is_err(), "{bad}");
        }
    }
}
