//! `wisply update --restart <session>`: the running Claude session is asked "update Wisply now?" and on yes this
//! installs the update, ends that Claude and starts `claude --resume <session>` again in the same terminal, with a
//! first message that sends it back to the task that was interrupted.
//!
//! Two processes: `run` (called by Claude through Bash) installs the update and starts `relaunch` detached, then
//! returns so the Bash call ends cleanly; `relaunch` waits a moment, ends Claude and types the resume line into the
//! shell that started it. If typing does not bring a new Claude up, it opens a new window with the same line.

use std::path::Path;
use std::process::ExitCode;

use super::state;

pub const RESUME_PROMPT: &str = "Wisply was updated and this session restarted. First check what was interrupted by the restart (the last tool call or edit), then continue the task where it stopped.";

/// A session id is only letters, digits, `-` and `_`: it ends up in a shell line.
pub fn clean_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 80 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

/// The line typed into the shell after an update.
pub fn resume_line(session: &str) -> String {
    format!("claude --resume {session} \"{RESUME_PROMPT}\"")
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let Some(session) = args.first().filter(|s| clean_id(s)) else {
        println!("err: wisply update --restart <session id> (the id is in the Wisply hint)");
        return ExitCode::from(2);
    };
    let Some(target) = sys::find() else {
        println!(
            "err: this Claude was not started from a terminal Wisply can restart -> close it and run: {}",
            resume_line(session)
        );
        return ExitCode::from(1);
    };
    match install(home) {
        Ok(Some(version)) => println!("wisply {version} installed"),
        Ok(None) => println!("wisply is current, restarting Claude anyway"),
        Err(why) => {
            println!("err: {why}; Claude was not restarted");
            return ExitCode::from(1);
        }
    }
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    if sys::launch(home, &target, session, &cwd) {
        println!("restarting Claude in about a second: the same session opens again and continues");
        ExitCode::SUCCESS
    } else {
        println!("err: could not start the restart helper -> run: {}", resume_line(session));
        ExitCode::from(1)
    }
}

/// Installs the staged or latest release and waits until the new daemon serves it. `Ok(None)`: nothing to install.
fn install(home: &Path) -> Result<Option<String>, String> {
    use super::{apply, release};
    // An update that runs already (the daemon's own, or one a second session started) must finish first: two of
    // them on one staged folder delete the programs under each other.
    for _ in 0..150 {
        if !apply::busy(home) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    if let Some(done) = installed_meanwhile(home) {
        return Ok(Some(done));
    }
    let found = match super::auto::staged(home) {
        Some((version, root, _)) => Some((version, root)),
        None => {
            let latest = release::latest()?;
            if release::newer(state::VERSION, &latest.version) {
                let root = release::stage(home, &latest)?;
                Some((latest.version, root))
            } else {
                None
            }
        }
    };
    let Some((version, root)) = found else { return Ok(None) };
    apply::launch(home, &root, state::VERSION, &version)?;
    for _ in 0..120 {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let last = &state::load(home)["last"];
        if last["to"].as_str() == Some(version.as_str()) {
            return if last["ok"] == serde_json::json!(true) {
                Ok(Some(version))
            } else {
                Err(format!("the update to {version} failed: {}", last["why"].as_str().unwrap_or("unknown")))
            };
        }
    }
    Err(format!("the update to {version} did not finish in 2 minutes"))
}

/// The update another process finished while this one waited: the version it installed is newer than this program.
fn installed_meanwhile(home: &Path) -> Option<String> {
    let last = &state::load(home)["last"];
    let to = last["to"].as_str()?;
    (last["ok"] == serde_json::json!(true) && super::release::newer(state::VERSION, to)).then(|| to.to_string())
}

/// The newer version Wisply knows of, if it is not installed yet, updates are not off and nobody chose this one by hand.
pub fn waiting(home: &Path) -> Option<String> {
    if state::mode(home) == "off" || state::held(home) || !super::auto::managed(home) {
        return None;
    }
    let s = state::load(home);
    ["staged", "latest"].iter().find_map(|k| {
        let v = if *k == "staged" { s["staged"]["version"].as_str() } else { s["latest"].as_str() };
        v.filter(|v| super::release::newer(state::VERSION, v)).map(String::from)
    })
}

/// What Claude is told when an update is waiting: ask once, and on yes restart through `wisply update --restart`.
pub fn offer_line(version: &str, session: &str) -> String {
    format!(
        "Wisply {version} is ready (this session runs {}). Ask the user once, in their language, with AskUserQuestion: \"Update Wisply now?\" with the answers \"Yes, restart now\" and \"Later\". On yes run `wisply update --restart {session}` as the last step: the update installs, this terminal restarts in about a second and the same session opens again and continues. On later say nothing more about it.",
        state::VERSION
    )
}

/// `wisply update --relaunch <claude pid> <shell pid> <session> <cwd>`: the second process.
pub fn relaunch(args: &[String]) -> ExitCode {
    let [claude, shell, session, cwd] = args else { return ExitCode::from(2) };
    let (Ok(claude), Ok(shell)) = (claude.parse::<u32>(), shell.parse::<u32>()) else { return ExitCode::from(2) };
    if !clean_id(session) {
        return ExitCode::from(2);
    }
    sys::relaunch(claude, shell, &resume_line(session), cwd);
    ExitCode::SUCCESS
}

#[cfg(windows)]
pub mod sys {
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use crate::proctree::{Proc, list};
    use crate::typein;

    const LET_GO: Duration = Duration::from_millis(1200);
    const SHELLS: [&str; 5] = ["powershell.exe", "pwsh.exe", "cmd.exe", "bash.exe", "wsl.exe"];
    const CLAUDE: &str = "claude.exe";
    /// What may stand between Claude and the shell: Wisply waits beside it (`launch.rs`), maybe under its name (`plain.rs`).
    const BESIDE: [&str; 3] = [CLAUDE, "wisply-full.exe", "wisply.exe"];
    const UP_MAX: usize = 12;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn FreeConsole() -> i32;
    }

    pub struct Target {
        pub claude: u32,
        pub shell: u32,
    }

    pub fn find() -> Option<Target> {
        above(&list(), std::process::id())
    }

    /// Claude (the first `claude.exe` above this process), with what waits beside it, and the shell that started it.
    fn above(procs: &[Proc], me: u32) -> Option<Target> {
        let up = |p: &Proc| procs.iter().find(|u| u.pid == p.parent && u.pid != p.pid);
        let me = procs.iter().find(|p| p.pid == me)?;
        let claude = std::iter::successors(up(me), |p| up(p)).take(UP_MAX).find(|p| p.file == CLAUDE)?;
        let line = std::iter::successors(Some(claude), |p| up(p)).take(UP_MAX);
        let top = line.take_while(|p| BESIDE.contains(&p.file.as_str())).last()?;
        let shell = up(top).filter(|p| SHELLS.contains(&p.file.as_str()))?;
        Some(Target { claude: top.pid, shell: shell.pid })
    }

    pub fn launch(home: &Path, target: &Target, session: &str, cwd: &str) -> bool {
        let Ok(me) = std::env::current_exe() else { return false };
        let (claude, shell) = (target.claude.to_string(), target.shell.to_string());
        let args = [
            "update",
            "--relaunch",
            claude.as_str(),
            shell.as_str(),
            session,
            if cwd.contains('"') { "." } else { cwd },
        ];
        let quoted: Vec<String> =
            args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { (*a).to_string() }).collect();
        let refs: Vec<&str> = quoted.iter().map(String::as_str).collect();
        crate::spawn::detached(&me, &refs, home, &home.join("update.log"))
    }

    fn alive(pid: u32) -> bool {
        list().iter().any(|p| p.pid == pid)
    }

    fn typed(shell: u32, line: &str) -> bool {
        unsafe { FreeConsole() };
        let ok = unsafe { AttachConsole(shell) } != 0 && typein::keys(line, true).is_ok();
        unsafe { FreeConsole() };
        ok
    }

    fn came_back(shell: u32, old: u32) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if list().iter().any(|p| p.file == CLAUDE && p.parent == shell && p.pid != old) {
                return true;
            }
            thread::sleep(Duration::from_millis(300));
        }
        false
    }

    pub fn relaunch(claude: u32, shell: u32, line: &str, cwd: &str) {
        thread::sleep(LET_GO);
        let _ = Command::new("taskkill").args(["/PID", &claude.to_string(), "/T", "/F"]).output();
        for _ in 0..50 {
            if !alive(claude) {
                break;
            }
            thread::sleep(Duration::from_millis(100));
        }
        if typed(shell, line) && came_back(shell, claude) {
            return;
        }
        let dir = if Path::new(cwd).is_dir() { cwd } else { "." };
        let _ = Command::new("cmd").raw_arg(format!("/c start \"Claude\" /D \"{dir}\" cmd /k {line}")).spawn();
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn a_restart_ends_all_between_the_shell_and_claude() {
            let of = |names: &[&str]| {
                let procs: Vec<Proc> = names
                    .iter()
                    .enumerate()
                    .map(|(n, file)| Proc { pid: n as u32 + 1, parent: n as u32, file: (*file).to_string() })
                    .collect();
                above(&procs, names.len() as u32).map(|t| (t.claude, t.shell))
            };
            let tail = ["bash.exe", "wisply.exe", "wisply-full.exe"];
            let line = |front: &[&str]| of(&[front, &tail].concat());
            assert_eq!(line(&["explorer.exe", "pwsh.exe", "claude.exe"]), Some((3, 2)));
            assert_eq!(line(&["cmd.exe", "claude.exe", "wisply-full.exe", "claude.exe"]), Some((2, 1)));
            assert_eq!(line(&["cmd.exe", "wisply.exe", "wisply-full.exe", "claude.exe"]), Some((2, 1)));
            assert_eq!(line(&["code.exe", "claude.exe"]), None);
        }
    }
}

#[cfg(not(windows))]
pub mod sys {
    use std::path::Path;

    pub struct Target;

    pub fn find() -> Option<Target> {
        None
    }

    pub fn launch(_: &Path, _: &Target, _: &str, _: &str) -> bool {
        false
    }

    pub fn relaunch(_: u32, _: u32, _: &str, _: &str) {}
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_session_ids_reach_the_shell() {
        assert!(clean_id("827e25f1-af80-481a-a037-8fa5f22f9cba"));
        assert!(!clean_id(""));
        assert!(!clean_id("a b"));
        assert!(!clean_id("a\"; rm -rf ~"));
        assert!(!clean_id("a&b"));
    }

    #[test]
    fn the_resume_line_names_the_session_and_the_interrupted_work() {
        let line = resume_line("abc-1");
        assert!(line.starts_with("claude --resume abc-1 \""));
        assert!(line.contains("what was interrupted"));
        assert!(!RESUME_PROMPT.contains(['"', '`', '$', '!', '&']));
    }
}
