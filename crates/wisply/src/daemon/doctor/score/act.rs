//! Puts one finding right. Files outside Wisply's own folder are copied first, so that every step can be taken back.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::super::super::lean;
use super::super::super::local::fill;
use super::super::{Level, ai, install, mb, ytdlp};
use super::{check, own_hooks, space};
use crate::setup::backup::{self, Snapshot};
use crate::setup::{agents, claude_env, doubles, place};

/// What was done, and how `undo` finds the way back. None: it cannot be taken back.
#[derive(Debug, PartialEq)]
pub struct Did {
    pub say: String,
    pub back: Option<String>,
}

const FOLDER: &str = "copy:";
const PLUGIN: &str = "plugin";

fn did(say: impl Into<String>, back: Option<String>) -> Did {
    Did { say: say.into(), back }
}

/// Runs `work` and keeps the old content of every file it changed. Without a copy no change stays.
fn with_copy(
    home: &Path,
    files: impl IntoIterator<Item = PathBuf>,
    work: impl FnOnce() -> Result<String, String>,
) -> Result<Did, String> {
    let files: Vec<PathBuf> = files.into_iter().collect();
    // To the snapshot it would look like a file that is not there, and `undo` would take it away.
    if let Some(file) = files.iter().find(|f| f.is_file() && fs::read(f).is_err()) {
        return Err(format!("{} cannot be read, nothing was changed", file.display()));
    }
    let mut snap = Snapshot::take(files);
    let done = work();
    // A half finished change needs its copy as well.
    let kept = snap.keep_or_back(home)?;
    Ok(did(done?, kept.map(|(dir, _)| format!("{FOLDER}{}", dir.display()))))
}

fn app(home: &Path, name: &str) -> Result<Did, String> {
    let exe = home.join("bin").join(place::exe_name("wisply"));
    if !exe.is_file() {
        return Err(format!("{} is not there -> run: wisply setup", exe.display()));
    }
    with_copy(home, agents::files(name), || {
        agents::install(name, &exe, place::source_root().as_deref()).map_err(|e| e.to_string())?;
        Ok(format!("Added Wisply to {name}, restart it once"))
    })
}

fn heads(home: &Path) -> Result<Did, String> {
    let files = ai::repairable();
    with_copy(home, files.clone(), || {
        let bad: Vec<String> = ai::repair_files(home, &files)
            .into_iter()
            .filter(|r| r.level == Level::Fail)
            .map(|r| format!("{} ({})", r.text, r.fix))
            .collect();
        if bad.is_empty() { Ok(format!("Repaired the head of {} files", files.len())) } else { Err(bad.join("; ")) }
    })
}

fn idle(home: &Path) -> Result<Did, String> {
    let out = lean::save_idle(home)?;
    if out.is_empty() {
        return Err("nothing unused was found any more".to_string());
    }
    let list: Vec<String> = out.iter().map(|(group, n)| check::unused(group, *n)).collect();
    Ok(did(
        format!("Took out of every request: {}", list.join(", ")),
        Some(format!("{}{}", check::LEAN, lean::IDLE_ALL)),
    ))
}

pub fn run(home: &Path, key: &str) -> Result<Did, String> {
    if let Some(name) = key.strip_prefix(check::APP) {
        return app(home, name);
    }
    if let Some(name) = key.strip_prefix(check::DOUBLE) {
        return with_copy(home, [claude_env::settings_file()], || {
            let names = doubles::off(&doubles::found(), &[name.to_string()])?;
            Ok(format!("Switched off {}", names.join(", ")))
        });
    }
    if let Some(group) = key.strip_prefix(check::LEAN) {
        let out = lean::apply_group(home, group)?;
        return Ok(did(out.first().cloned().unwrap_or_default(), Some(key.to_string())));
    }
    match key {
        check::HEADS => heads(home),
        check::IDLE => idle(home),
        check::HOOKS => with_copy(home, [claude_env::settings_file()], || {
            let count = own_hooks::repair(&claude_env::settings_file())?;
            Ok(format!("{count} hooks start without a shell from the next session on"))
        }),
        check::SPACE => {
            let (count, bytes) = space::delete(&space::old(&home.join("out"), SystemTime::now()));
            Ok(did(format!("Deleted {count} old outputs, {}", mb(bytes)), None))
        }
        check::RECALL => {
            fill::want(home)?;
            Ok(did("The search by meaning is being loaded", None))
        }
        check::PLUGIN => match crate::update::add_plugin(home) {
            Some(added) => {
                added.map(|_| did("Added the Wisply plugin to Claude Code, restart it once", Some(PLUGIN.to_string())))
            }
            None => Ok(did("Claude Code has the Wisply plugin", None)),
        },
        "tool:ffmpeg" => install::ffmpeg(home).map(|say| did(say, None)),
        "tool:yt-dlp" => ytdlp::fix(home).map(|say| did(say, None)),
        _ => Err(format!("'{key}' cannot be repaired by Wisply")),
    }
}

/// Takes one step back; `back` is what `run` gave.
pub fn undo(home: &Path, back: &str) -> Result<String, String> {
    if let Some(group) = back.strip_prefix(check::LEAN) {
        return lean::undo_group(home, group).map(|lines| lines.join("; "));
    }
    if let Some(dir) = back.strip_prefix(FOLDER) {
        let done = backup::undo_one(home, Path::new(dir))?;
        done.finish();
        return Ok(done.lines.join("; "));
    }
    if back == PLUGIN {
        return crate::update::drop_plugin(home).ok_or_else(|| "the plugin was not added by Wisply".to_string());
    }
    Err(format!("'{back}' cannot be taken back"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_changed_file_comes_back_even_after_a_later_step() {
        let home = std::env::temp_dir().join(format!("wisply-score-act-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let (a, b) = (home.join("a.json"), home.join("b.json"));
        for file in [&a, &b] {
            fs::write(file, "old").unwrap();
        }
        let write = |file: &PathBuf| {
            let to = file.clone();
            with_copy(&home, [file.clone()], move || {
                fs::write(&to, "new").map_err(|e| e.to_string())?;
                Ok("done".into())
            })
        };
        let (first, _second) = (write(&a).unwrap(), write(&b).unwrap());
        undo(&home, first.back.as_deref().unwrap()).unwrap();
        assert_eq!((fs::read_to_string(&a).unwrap(), fs::read_to_string(&b).unwrap()), ("old".into(), "new".into()));
        assert!(undo(&home, first.back.as_deref().unwrap()).is_err(), "only once");
        assert_eq!(with_copy(&home, [a.clone()], || Ok("same".into())).unwrap(), did("same", None));
        assert!(run(&home, "daemon").is_err() && undo(&home, "x").is_err());
        assert!(run(&home, "app:cursor").unwrap_err().contains("wisply setup"));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn without_a_copy_no_change_stays() {
        let dir = std::env::temp_dir().join(format!("wisply-score-copy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let (home, old, new) = (dir.join("home"), dir.join("old.json"), dir.join("new.json"));
        // A file sits where the folder for the copies belongs.
        fs::write(&home, "").unwrap();
        fs::write(&old, "old").unwrap();
        let why = with_copy(&home, [old.clone(), new.clone()], || {
            for file in [&old, &new] {
                fs::write(file, "changed").unwrap();
            }
            Ok("done".into())
        });
        assert!(why.unwrap_err().ends_with("everything is as it was"));
        assert_eq!(fs::read_to_string(&old).unwrap(), "old");
        assert!(!new.exists());
        fs::remove_dir_all(&dir).unwrap();
    }
}
