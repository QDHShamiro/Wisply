use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};
use std::thread;
use std::time::Duration;

use super::state;
use crate::daemon::net;
use crate::setup::place::{BODY, EXES, clear, copy_tree, exe_name};

const TRIES: usize = 3;
const PAUSE: Duration = Duration::from_secs(3);

fn run(exe: &Path, args: &[&str]) -> Result<String, String> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::hidden::hide(&mut cmd);
    let out = cmd.output().map_err(|e| format!("cannot start {} ({e})", exe.display()))?;
    let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if out.status.success() {
        Ok(text)
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("{} {} failed: {}", exe_name("wisply"), args.join(" "), err.lines().last().unwrap_or(&text)))
    }
}

fn bin(home: &Path) -> PathBuf {
    home.join("bin").join(exe_name("wisply"))
}

fn serves(home: &Path, version: &str) -> bool {
    for _ in 0..TRIES {
        let first = run(&bin(home), &["status"]).ok().and_then(|t| t.lines().next().map(String::from));
        if first.is_some_and(|l| l.starts_with(&format!("wisply {version} |"))) {
            return true;
        }
        thread::sleep(PAUSE);
    }
    false
}

pub fn swap_back(bin_dir: &Path) -> usize {
    let back = |name: &str| {
        let dst = bin_dir.join(name);
        let old = dst.with_extension("old");
        if !old.is_file() {
            return false;
        }
        clear(&dst);
        fs::rename(&old, &dst).or_else(|_| fs::copy(&old, &dst).map(|_| ())).is_ok()
    };
    // the engine reads only the body shapes it was made for, so they go back with it; they are no program
    back(BODY);
    EXES.iter().filter(|stem| back(&exe_name(stem))).count()
}

/// Puts the kept programs back and says which version that is.
pub fn rollback(home: &Path) -> Result<String, String> {
    let exe = bin(home);
    let _ = run(&exe, &["stop"]);
    thread::sleep(Duration::from_secs(1));
    let moved = swap_back(&home.join("bin"));
    if moved == 0 {
        return Err("no earlier version is kept (bin/*.old is missing)".into());
    }
    let prev = home.join("update").join("extension-prev");
    if prev.join("manifest.json").is_file() {
        let _ = copy_tree(&prev, &home.join("extension"));
    }
    let _ = run(&exe, &["status"]);
    Ok(run(&exe, &["version"]).unwrap_or_default())
}

/// The version `rollback` goes to, if its programs are still there.
pub fn kept(home: &Path) -> Option<String> {
    let last = &state::load(home)["last"];
    let here = last["ok"] == serde_json::json!(true) && last["to"] == serde_json::json!(state::VERSION);
    let from = last["from"].as_str().filter(|_| here && bin(home).with_extension("old").is_file())?;
    Some(from.to_string())
}

/// An update takes a minute at most; a lock older than this is a leftover of a crashed helper.
const LOCK_FRESH: u64 = 180;

fn lock_file(home: &Path) -> std::path::PathBuf {
    home.join("update").join("applying")
}

fn fresh(file: &Path) -> bool {
    fs::metadata(file)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|at| at.elapsed().ok())
        .is_some_and(|age| age.as_secs() < LOCK_FRESH)
}

/// Is an update helper running, or a release being downloaded? Two of them on one staged folder wipe each other's
/// programs.
pub fn busy(home: &Path) -> bool {
    fresh(&lock_file(home)) || fresh(&home.join("update").join("staging"))
}

/// Held while a release is downloaded and unpacked; gone again when it is dropped.
pub struct Staging(std::path::PathBuf);

impl Drop for Staging {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub fn staging(home: &Path) -> Result<Staging, String> {
    let file = home.join("update").join("staging");
    fs::create_dir_all(home.join("update")).map_err(|e| format!("cannot write the update folder ({e})"))?;
    if fresh(&file) {
        return Err("another download of the update is running right now".into());
    }
    fs::write(&file, "").map_err(|e| format!("cannot write the update lock ({e})"))?;
    Ok(Staging(file))
}

fn unlock(home: &Path) {
    let _ = fs::remove_file(lock_file(home));
}

pub fn launch(home: &Path, root: &Path, from: &str, to: &str) -> Result<(), String> {
    let dir = home.join("update");
    fs::create_dir_all(&dir).map_err(|e| format!("cannot write {} ({e})", dir.display()))?;
    if busy(home) {
        return Err("another update is running right now".into());
    }
    fs::write(lock_file(home), to).map_err(|e| format!("cannot write the update lock ({e})"))?;
    if let Ok(entries) = fs::read_dir(&dir) {
        for e in entries.flatten().filter(|e| e.file_name().to_string_lossy().starts_with("helper-")) {
            let _ = fs::remove_file(e.path());
        }
    }
    let me = std::env::current_exe().map_err(|e| {
        unlock(home);
        e.to_string()
    })?;
    let helper = dir.join(format!("helper-{}{}", std::process::id(), if cfg!(windows) { ".exe" } else { "" }));
    fs::copy(&me, &helper).map_err(|e| {
        unlock(home);
        format!("cannot copy the helper ({e})")
    })?;
    let root_arg = root.to_string_lossy().into_owned();
    let args = ["update", "--apply", root_arg.as_str(), from, to];
    if crate::spawn::detached(&helper, &args, home, &home.join("update.log")) {
        Ok(())
    } else {
        unlock(home);
        Err("could not start the update helper".into())
    }
}

fn swapped(home: &Path, new: &Path) -> bool {
    let (a, b) = (net::sha256_file(&bin(home)), net::sha256_file(new));
    a.is_some() && a == b
}

fn fail(home: &Path, from: &str, to: &str, why: &str, undo: bool) -> ExitCode {
    let why = if undo {
        match rollback(home) {
            Ok(_) => why.to_string(),
            Err(e) => format!("{why}; rollback: {e}"),
        }
    } else {
        let _ = run(&bin(home), &["status"]);
        why.to_string()
    };
    println!("update to {to} failed, {why}");
    state::finished(home, from, to, false, &why);
    ExitCode::from(1)
}

pub fn helper(home: &Path, args: &[String]) -> ExitCode {
    let code = apply_staged(home, args);
    unlock(home);
    code
}

fn apply_staged(home: &Path, args: &[String]) -> ExitCode {
    let [root, from, to] = args else { return ExitCode::from(2) };
    let new = Path::new(root).join(exe_name("wisply"));
    let ext = home.join("extension");
    let prev = home.join("update").join("extension-prev");
    let _ = fs::remove_dir_all(&prev);
    if ext.join("manifest.json").is_file() {
        let _ = copy_tree(&ext, &prev);
    }
    if let Err(e) = run(&new, &["setup", "--manual"]) {
        return fail(home, from, to, &e, swapped(home, &new));
    }
    if !serves(home, to) {
        return fail(home, from, to, "the new daemon did not answer as the new version", true);
    }
    let _ = run(&bin(home), &["ext-reload"]);
    state::finished(home, from, to, true, "");
    let _ = fs::remove_dir_all(home.join("update").join(to));
    println!("updated wisply {from} -> {to}");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_running_update_locks_out_a_second_one() {
        let home = std::env::temp_dir().join(format!("wisply-lock-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("update")).unwrap();
        assert!(!busy(&home));
        fs::write(lock_file(&home), "9.9.9").unwrap();
        assert!(busy(&home));
        let err = launch(&home, &home, "1.0.0", "9.9.9").unwrap_err();
        assert!(err.contains("another update"), "{err}");
        unlock(&home);
        assert!(!busy(&home));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn swap_back_puts_the_kept_programs_over_the_new_ones() {
        let dir = std::env::temp_dir().join(format!("wisply-swap-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let name = exe_name("wisply");
        fs::write(dir.join(&name), "new").unwrap();
        fs::write(dir.join(&name).with_extension("old"), "old").unwrap();
        fs::write(dir.join(exe_name("wisply-ui")), "ui-new").unwrap();
        fs::write(dir.join(exe_name("wisply-full")), "full-new").unwrap();
        fs::write(dir.join(exe_name("wisply-full")).with_extension("old"), "full-old").unwrap();
        fs::write(dir.join(BODY), "body-new").unwrap();
        fs::write(dir.join(BODY).with_extension("old"), "body-old").unwrap();
        assert_eq!(swap_back(&dir), 2);
        assert_eq!(fs::read_to_string(dir.join(BODY)).unwrap(), "body-old");
        assert_eq!(fs::read_to_string(dir.join(&name)).unwrap(), "old");
        assert_eq!(fs::read_to_string(dir.join(exe_name("wisply-ui"))).unwrap(), "ui-new");
        assert_eq!(fs::read_to_string(dir.join(exe_name("wisply-full"))).unwrap(), "full-old");
        assert!(!dir.join(&name).with_extension("old").exists());
        assert_eq!(swap_back(&dir), 0);
        fs::remove_dir_all(&dir).unwrap();
    }
}
