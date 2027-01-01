//! Wisply's small program under the name `claude`, in a folder of its own that stands first on the PATH. What it does is
//! in `src/plain.rs`, when it is there in `daemon/agents/plain.rs`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

use super::place::{self, MAIN, exe_name};
use crate::here::PLAIN;

/// The program it was made from last, so that an unchanged one is not read again.
static MADE: Mutex<Option<(PathBuf, SystemTime)>> = Mutex::new(None);

fn folder(home: &Path) -> PathBuf {
    home.join(PLAIN)
}

fn program(home: &Path) -> PathBuf {
    folder(home).join(exe_name(PLAIN))
}

pub fn there(home: &Path) -> bool {
    program(home).is_file()
}

/// Only the Wisply of this user changes the PATH, not one in a test folder.
fn real(home: &Path) -> bool {
    wisply_proto::is_default_home(home)
}

pub fn set_up(home: &Path) -> io::Result<()> {
    let from = home.join("bin").join(exe_name(MAIN));
    let Ok(at) = fs::metadata(&from).and_then(|m| m.modified()) else { return Ok(()) };
    let mut made = MADE.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if there(home) && made.as_ref().is_some_and(|(path, when)| *path == from && *when == at) {
        return Ok(());
    }
    fs::create_dir_all(folder(home))?;
    place::replace(&from, &program(home))?;
    if real(home) {
        place::lead_path(&folder(home))?;
    }
    *made = Some((from, at));
    Ok(())
}

pub fn take_away(home: &Path) -> io::Result<()> {
    if !folder(home).is_dir() {
        return Ok(());
    }
    if real(home) {
        place::leave_path(&folder(home))?;
    }
    // One that still runs stays until the next time.
    place::drop_program(&program(home));
    let _ = fs::remove_dir(folder(home));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_program_comes_with_each_version_and_goes_without_a_trace() {
        let home = std::env::temp_dir().join(format!("wisply-plain-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let bin = home.join("bin").join(exe_name(MAIN));
        fs::create_dir_all(home.join("bin")).unwrap();
        set_up(&home).unwrap();
        assert!(!there(&home), "nothing to make it from");
        for (n, text) in ["one", "two"].into_iter().enumerate() {
            fs::write(&bin, text).unwrap();
            let at = SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_700_000_000 + n as u64);
            fs::File::options().write(true).open(&bin).unwrap().set_modified(at).unwrap();
            set_up(&home).unwrap();
            assert_eq!(fs::read_to_string(program(&home)).unwrap(), text);
        }
        take_away(&home).unwrap();
        assert!(!folder(&home).exists());
        take_away(&home).unwrap();
        fs::remove_dir_all(&home).unwrap();
    }
}
