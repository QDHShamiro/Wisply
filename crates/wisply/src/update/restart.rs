//! `wisply update --restart <session>`: the running Claude session is asked "update Wisply now?" and on yes this
//! installs the update, ends that Claude and starts `claude --resume <session>` again in the same terminal, with a
//! first message that sends it back to the task that was interrupted.
//!
//! Two processes: `run` (called by Claude through Bash) installs the update and starts `relaunch` detached, then
//! returns so the Bash call ends cleanly; `relaunch` waits a moment, ends Claude and types the resume line into the
//! shell that started it. If typing does not bring a new Claude up, it opens a new window with the same line.
//!
//! `wisply rc --here` (in `rc.rs`) uses the same two steps to restart a session with Remote Control on: `Again`
//! says what the new Claude starts with.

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
    Again::Update.line(session)
}

/// What the restarted Claude starts with, besides `--resume <session>`.
#[derive(Debug, PartialEq, Eq)]
pub enum Again {
    /// After an update: back to the task that was interrupted.
    Update,
    /// Remote Control on and straight to Anthropic: the settings file of `auto::direct`, and the model and effort
    /// Wisply Auto chose last for this session (none: the settings decide).
    Rc { settings: String, model: Option<String>, effort: Option<String> },
    /// Back behind the Weiche, Remote Control off. `model` is `wisply-auto` when the session ran on Wisply Auto before:
    /// a resumed session keeps the model it used last, so without it the chat would stay on the RC model.
    Auto { model: Option<String> },
}

/// A model or effort name that may stand in a shell line: letters, digits and `-._[]`.
pub fn plain_word(word: &str) -> bool {
    !word.is_empty()
        && word.len() <= 80
        && word.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_' | '[' | ']'))
}

/// A settings path that may stand in double quotes in bash, PowerShell and cmd.
pub fn plain_path(path: &str) -> bool {
    !path.is_empty() && path.len() <= 260 && !path.chars().any(|c| c.is_control() || "\"%$`!&|<>^;'".contains(c))
}

const NONE: &str = "-";

impl Again {
    /// The line typed into the shell.
    pub fn line(&self, session: &str) -> String {
        match self {
            Self::Update => format!("claude --resume {session} \"{RESUME_PROMPT}\""),
            Self::Auto { model: None } => format!("claude --resume {session}"),
            Self::Auto { model: Some(m) } => format!("claude --resume {session} --model {m}"),
            Self::Rc { settings, model, effort } => {
                let mut line = format!("claude --resume {session} --settings \"{settings}\"");
                if let Some(m) = model {
                    line.push_str(&format!(" --model {m}"));
                }
                if let Some(e) = effort {
                    line.push_str(&format!(" --effort {e}"));
                }
                line.push_str(" --remote-control");
                line
            }
        }
    }

    /// The words the helper process gets, after `<claude> <shell> <session> <cwd>`.
    fn words(&self) -> Vec<String> {
        match self {
            Self::Update => Vec::new(),
            Self::Auto { model } => vec!["auto".into(), model.clone().unwrap_or_else(|| NONE.into())],
            Self::Rc { settings, model, effort } => vec![
                "rc".into(),
                settings.clone(),
                model.clone().unwrap_or_else(|| NONE.into()),
                effort.clone().unwrap_or_else(|| NONE.into()),
            ],
        }
    }

    /// Back from `words`; `None` for anything that is not plain enough for a shell line.
    fn from_words(words: &[String]) -> Option<Self> {
        let optional = |w: &str| if w == NONE { Some(None) } else { plain_word(w).then(|| Some(w.to_string())) };
        match words {
            [] => Some(Self::Update),
            [kind, model] if kind == "auto" => Some(Self::Auto { model: optional(model)? }),
            [kind, settings, model, effort] if kind == "rc" && plain_path(settings) => {
                Some(Self::Rc { settings: settings.clone(), model: optional(model)?, effort: optional(effort)? })
            }
            _ => None,
        }
    }
}

/// Claude above this process and the shell that started it, if Wisply can restart it.
pub fn target() -> Option<sys::Target> {
    sys::find()
}

/// Starts the helper that ends Claude and starts it again with `again`.
pub fn restart(home: &Path, target: &sys::Target, session: &str, cwd: &str, again: &Again) -> bool {
    sys::launch(home, target, session, cwd, &again.words())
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
    if restart(home, &target, session, &cwd, &Again::Update) {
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

/// The newer version Wisply knows of, if it is not installed yet and updates are not off.
pub fn waiting(home: &Path) -> Option<String> {
    if state::mode(home) == "off" || !super::auto::managed(home) {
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

/// `wisply update --relaunch <claude pid> <shell pid> <session> <cwd> [auto | rc <settings> <model> <effort>]`: the
/// second process.
pub fn relaunch(args: &[String]) -> ExitCode {
    let [claude, shell, session, cwd, rest @ ..] = args else { return ExitCode::from(2) };
    let (Ok(claude), Ok(shell)) = (claude.parse::<u32>(), shell.parse::<u32>()) else { return ExitCode::from(2) };
    let Some(again) = Again::from_words(rest) else { return ExitCode::from(2) };
    if !clean_id(session) {
        return ExitCode::from(2);
    }
    sys::relaunch(claude, shell, &again.line(session), cwd);
    ExitCode::SUCCESS
}

#[cfg(windows)]
pub mod sys {
    use std::ffi::c_void;
    use std::os::windows::ffi::OsStrExt;
    use std::os::windows::process::CommandExt;
    use std::path::Path;
    use std::process::Command;
    use std::thread;
    use std::time::{Duration, Instant};

    use crate::proctree::list;

    type Handle = *mut c_void;

    const READ_WRITE: u32 = 0xC000_0000;
    const SHARE_RW: u32 = 3;
    const OPEN_EXISTING: u32 = 3;
    const KEY_EVENT: u16 = 1;
    const ENTER: u16 = 0x0D;
    const LET_GO: Duration = Duration::from_millis(1200);
    const SHELLS: [&str; 5] = ["powershell.exe", "pwsh.exe", "cmd.exe", "bash.exe", "wsl.exe"];

    #[repr(C)]
    struct Key {
        kind: u16,
        pad: u16,
        down: i32,
        repeat: u16,
        vk: u16,
        scan: u16,
        ch: u16,
        state: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn AttachConsole(pid: u32) -> i32;
        fn FreeConsole() -> i32;
        fn CreateFileW(
            name: *const u16,
            access: u32,
            share: u32,
            sec: *const c_void,
            create: u32,
            flags: u32,
            template: Handle,
        ) -> Handle;
        fn WriteConsoleInputW(console: Handle, records: *const Key, count: u32, written: *mut u32) -> i32;
        fn CloseHandle(handle: Handle) -> i32;
    }

    pub struct Target {
        pub claude: u32,
        pub shell: u32,
    }

    impl Target {
        pub fn claude_pid(&self) -> u32 {
            self.claude
        }
    }

    /// Claude (the first `claude.exe` above this process) and the shell that started it.
    pub fn find() -> Option<Target> {
        let procs = list();
        let mut at = procs.iter().find(|p| p.pid == std::process::id())?;
        for _ in 0..12 {
            let up = procs.iter().find(|p| p.pid == at.parent && p.pid != at.pid)?;
            if up.file == "claude.exe" {
                let shell = procs.iter().find(|p| p.pid == up.parent && SHELLS.contains(&p.file.as_str()))?;
                return Some(Target { claude: up.pid, shell: shell.pid });
            }
            at = up;
        }
        None
    }

    pub fn launch(home: &Path, target: &Target, session: &str, cwd: &str, more: &[String]) -> bool {
        let Ok(me) = std::env::current_exe() else { return false };
        let (claude, shell) = (target.claude.to_string(), target.shell.to_string());
        let mut args = vec![
            "update",
            "--relaunch",
            claude.as_str(),
            shell.as_str(),
            session,
            if cwd.contains('"') { "." } else { cwd },
        ];
        args.extend(more.iter().map(String::as_str));
        let quoted: Vec<String> =
            args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { (*a).to_string() }).collect();
        let refs: Vec<&str> = quoted.iter().map(String::as_str).collect();
        crate::spawn::detached(&me, &refs, home, &home.join("update.log"))
    }

    fn alive(pid: u32) -> bool {
        list().iter().any(|p| p.pid == pid)
    }

    fn typed(shell: u32, line: &str) -> bool {
        unsafe {
            FreeConsole();
            if AttachConsole(shell) == 0 {
                return false;
            }
            let name: Vec<u16> = std::ffi::OsStr::new("CONIN$").encode_wide().chain([0]).collect();
            let input = CreateFileW(
                name.as_ptr(),
                READ_WRITE,
                SHARE_RW,
                std::ptr::null(),
                OPEN_EXISTING,
                0,
                std::ptr::null_mut(),
            );
            let ok = input as isize != -1 && !input.is_null() && {
                let mut keys: Vec<Key> = Vec::new();
                for ch in line.encode_utf16().chain([u16::from(b'\r')]) {
                    let vk = if ch == u16::from(b'\r') { ENTER } else { 0 };
                    for down in [1, 0] {
                        keys.push(Key { kind: KEY_EVENT, pad: 0, down, repeat: 1, vk, scan: 0, ch, state: 0 });
                    }
                }
                let mut written = 0u32;
                WriteConsoleInputW(input, keys.as_ptr(), keys.len() as u32, &raw mut written) != 0
                    && written as usize == keys.len()
            };
            if input as isize != -1 && !input.is_null() {
                CloseHandle(input);
            }
            FreeConsole();
            ok
        }
    }

    fn came_back(shell: u32, old: u32) -> bool {
        let until = Instant::now() + Duration::from_secs(10);
        while Instant::now() < until {
            if list().iter().any(|p| p.file == "claude.exe" && p.parent == shell && p.pid != old) {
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
}

#[cfg(not(windows))]
pub mod sys {
    use std::path::Path;

    pub struct Target;

    impl Target {
        pub fn claude_pid(&self) -> u32 {
            0
        }
    }

    pub fn find() -> Option<Target> {
        None
    }

    pub fn launch(_: &Path, _: &Target, _: &str, _: &str, _: &[String]) -> bool {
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
    fn a_remote_control_restart_goes_straight_to_anthropic_on_the_chosen_model() {
        let rc = Again::Rc {
            settings: "C:/Users/U/.wisply/auto/direct.json".into(),
            model: Some("claude-sonnet-5-5".into()),
            effort: Some("medium".into()),
        };
        assert_eq!(
            rc.line("abc-1"),
            "claude --resume abc-1 --settings \"C:/Users/U/.wisply/auto/direct.json\" --model claude-sonnet-5-5 \
             --effort medium --remote-control"
        );
        let bare = Again::Rc { settings: "/home/u/.wisply/auto/direct.json".into(), model: None, effort: None };
        assert_eq!(
            bare.line("s"),
            "claude --resume s --settings \"/home/u/.wisply/auto/direct.json\" --remote-control"
        );
        assert_eq!(Again::Auto { model: None }.line("s"), "claude --resume s");
        assert_eq!(
            Again::Auto { model: Some("wisply-auto".into()) }.line("s"),
            "claude --resume s --model wisply-auto"
        );
    }

    #[test]
    fn the_helper_gets_back_what_it_was_given_and_nothing_unsafe() {
        for again in [
            Again::Update,
            Again::Auto { model: None },
            Again::Auto { model: Some("wisply-auto".into()) },
            Again::Rc { settings: "C:/U/.wisply/auto/direct.json".into(), model: None, effort: Some("high".into()) },
            Again::Rc {
                settings: "C:/U/.wisply/auto/direct.json".into(),
                model: Some("claude-opus-5-5[1m]".into()),
                effort: None,
            },
        ] {
            assert_eq!(Again::from_words(&again.words()).as_ref(), Some(&again));
        }
        let words = |w: &[&str]| w.iter().map(|s| (*s).to_string()).collect::<Vec<_>>();
        assert_eq!(Again::from_words(&words(&["rc", "C:/a\"b", "-", "-"])), None);
        assert_eq!(Again::from_words(&words(&["rc", "C:/a&calc", "-", "-"])), None);
        assert_eq!(Again::from_words(&words(&["rc", "C:/ok.json", "x;y", "-"])), None);
        assert_eq!(Again::from_words(&words(&["rc", "C:/ok.json", "-", "$(x)"])), None);
        assert_eq!(Again::from_words(&words(&["auto", "x y"])), None);
        assert_eq!(Again::from_words(&words(&["other"])), None);
    }

    #[test]
    fn the_resume_line_names_the_session_and_the_interrupted_work() {
        let line = resume_line("abc-1");
        assert!(line.starts_with("claude --resume abc-1 \""));
        assert!(line.contains("what was interrupted"));
        assert!(!RESUME_PROMPT.contains(['"', '`', '$', '!', '&']));
    }
}
