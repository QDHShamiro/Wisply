//! Plain `claude`, as the user types it: Wisply's small program under that name, in a folder of its own that stands first
//! on the PATH. For a talk in a terminal the full program waits beside Claude: at the limit it goes on with another
//! account, and the phone can write into it. Everything else goes to Claude Code untouched, and so does a talk when
//! anything is missing here.

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use crate::here;

const NAMES: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
const MISSING: u8 = 127;
/// With one of these the user has settled already whose Claude it is, or Claude itself called.
const SETTLED: &[&str] = &[
    "ANTHROPIC_API_KEY",
    "ANTHROPIC_AUTH_TOKEN",
    "ANTHROPIC_BASE_URL",
    "CLAUDECODE",
    "CLAUDE_CODE_OAUTH_TOKEN",
    "CLAUDE_CODE_USE_BEDROCK",
    "CLAUDE_CODE_USE_FOUNDRY",
    "CLAUDE_CODE_USE_VERTEX",
    "CLAUDE_CONFIG_DIR",
];
/// Flags for a start that does not stay in this terminal.
const AWAY: &[&str] = &["--background", "--bg", "--help", "-h"];

/// This program, if it runs under the name of Claude.
pub fn me() -> Option<PathBuf> {
    env::current_exe().ok().filter(|exe| exe.file_stem().is_some_and(|n| n.eq_ignore_ascii_case(here::PLAIN)))
}

fn beside(args: &[String], set: impl Fn(&str) -> bool) -> bool {
    here::talks(args)
        && !args.iter().take_while(|a| *a != "--").any(|a| AWAY.contains(&a.as_str()))
        && !SETTLED.iter().any(|key| set(key))
}

fn real() -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    let usual = env::home_dir().map(|home| home.join(".local").join("bin"));
    env::split_paths(&path).chain(usual).flat_map(|dir| NAMES.iter().map(move |n| dir.join(n))).find(|p| p.is_file())
}

fn code(n: Option<i32>) -> ExitCode {
    ExitCode::from(n.and_then(|n| u8::try_from(n).ok()).unwrap_or(1))
}

/// `full`: the program that waits beside Claude.
pub fn run(full: Option<PathBuf>) -> ExitCode {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    let words: Vec<String> = args.iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let wanted = || here::in_terminal() && beside(&words, |key| env::var_os(key).is_some_and(|v| !v.is_empty()));
    here::hold();
    if let Some(full) = full.filter(|_| wanted())
        && let Ok(status) = Command::new(full).arg("claude").args(&args).env(here::TYPED, "1").status()
    {
        return code(status.code());
    }
    let Some(claude) = real() else {
        eprintln!("claude: Claude Code is not installed -> https://claude.com/claude-code");
        return ExitCode::from(MISSING);
    };
    let mut cmd = Command::new(&claude);
    cmd.args(&args);
    #[cfg(unix)]
    let status = Err::<std::process::ExitStatus, _>(std::os::unix::process::CommandExt::exec(&mut cmd));
    #[cfg(windows)]
    let status = tied::status(&mut cmd);
    match status {
        Ok(status) => code(status.code()),
        Err(e) => {
            eprintln!("claude: could not start {}: {e}", claude.display());
            ExitCode::from(MISSING)
        }
    }
}

/// Claude ends when this program is ended from outside, as if it had been started itself. What Claude started stays.
#[cfg(windows)]
mod tied {
    use std::io;
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::process::{Command, ExitStatus};
    use std::ptr::null;

    /// JobObjectExtendedLimitInformation, its flags stand in the third of its 18 words.
    const LIMITS: i32 = 9;
    const ENDS_WITH_ME: u64 = 0x2000;
    const NOT_ITS_CHILDREN: u64 = 0x1000;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateJobObjectW(security: *const u8, name: *const u16) -> RawHandle;
        fn SetInformationJobObject(job: RawHandle, kind: i32, info: *const u64, size: u32) -> i32;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
    }

    pub fn status(cmd: &mut Command) -> io::Result<ExitStatus> {
        let job = unsafe { CreateJobObjectW(null(), null()) };
        let job = (!job.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(job) });
        let mut child = cmd.spawn()?;
        if let Some(job) = &job {
            let mut limits = [0u64; 18];
            limits[2] = ENDS_WITH_ME | NOT_ITS_CHILDREN;
            let job = job.as_raw_handle();
            // Without it Claude runs all the same.
            unsafe {
                SetInformationJobObject(job, LIMITS, limits.as_ptr(), size_of_val(&limits) as u32);
                AssignProcessToJobObject(job, child.as_raw_handle());
            }
        }
        child.wait()
    }
}

#[cfg(test)]
mod tests {
    use super::beside;

    #[test]
    fn only_a_talk_that_is_not_settled_otherwise_gets_company() {
        let of = |line: &str| beside(&line.split_whitespace().map(String::from).collect::<Vec<_>>(), |_| false);
        for line in ["", "-c", "fix-it", "--model opus", "--account work", "hi -- --bg"] {
            assert!(of(line), "{line}");
        }
        for line in ["-p hi", "--version", "mcp list", "update", "--bg hi", "hi --help", "auth login"] {
            assert!(!of(line), "{line}");
        }
        assert!(!beside(&[], |key| key == "ANTHROPIC_API_KEY") && !beside(&[], |key| key == "CLAUDECODE"));
    }
}
