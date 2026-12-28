//! After an update the window and the overlay still run the old program. This starts the new one in their place.

use std::path::PathBuf;
use std::process::{Command, Stdio};

const AFTER: &str = "WISPLY_UI_AFTER";
const NAME: &str = if cfg!(windows) { "wisply-ui.exe" } else { "wisply-ui" };
/// The page that says what is new.
const PAGE: &str = "changelog";

/// The program as it lies on the disk now, not the renamed file this one was started from.
fn program() -> std::io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    Ok(me.parent().map(|dir| dir.join(NAME)).filter(|p| p.is_file()).unwrap_or(me))
}

pub fn start() -> std::io::Result<()> {
    let mut cmd = Command::new(program()?);
    cmd.args(std::env::args().nth(1).filter(|a| a == super::OVERLAY)).env(AFTER, std::process::id().to_string());
    cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map(drop)
}

/// Waits until the program that started this one is gone, and names the page to open then.
pub fn wait() -> Option<&'static str> {
    let old = std::env::var(AFTER).ok()?.parse().ok()?;
    // SAFETY: main calls this first, no other thread runs yet. Programs started later must not see it.
    unsafe { std::env::remove_var(AFTER) };
    gone(old);
    Some(PAGE)
}

#[cfg(windows)]
fn gone(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    const MOST_MS: u32 = 10_000;
    if let Ok(old) = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, pid) } {
        unsafe {
            WaitForSingleObject(old, MOST_MS);
            let _ = CloseHandle(old);
        }
    }
}

#[cfg(not(windows))]
fn gone(_: u32) {}
