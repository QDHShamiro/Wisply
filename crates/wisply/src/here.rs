//! Claude in the terminal the user types in. Both programs need this: the small one hands over, the full one stays beside
//! Claude.

use std::env;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};

/// The folder in the home of Wisply with its small program under the name `claude`. It stands first on the PATH, so that
/// plain `claude` comes by here (`plain.rs`).
pub const PLAIN: &str = "claude";
/// Tells the full program that the user typed plain `claude`.
pub const TYPED: &str = "WISPLY_TYPED_CLAUDE";

/// What `wisply claude` does itself, without a Claude in this terminal.
const ELSEWHERE: &[&str] = &["list", "logs", "help"];
const ELSEWHERE_FLAGS: &[&str] = &["--bg", "--background", "--tab", "--help", "-h"];

/// Commands of Claude Code that are no talk.
const TOOLS: &[&str] = &[
    "agents",
    "attach",
    "auth",
    "auto-mode",
    "config",
    "doctor",
    "install",
    "kill",
    "logs",
    "mcp",
    "migrate-installer",
    "plugin",
    "plugins",
    "project",
    "remote-control",
    "respawn",
    "rm",
    "setup-token",
    "stop",
    "ultrareview",
    "update",
    "upgrade",
];
/// Flags that ask for an answer and no talk.
const ONCE: &[&str] = &["-p", "--print", "-v", "--version"];
/// If Claude talks with the user there, and not only answers once or manages something.
pub fn talks(args: &[String]) -> bool {
    !args.first().is_some_and(|a| TOOLS.contains(&a.as_str()))
        && !args.iter().take_while(|a| *a != "--").any(|a| ONCE.contains(&a.as_str()))
}

/// Takes the folder with that program off the PATH of this process: whatever looks for Claude here, or in what it starts,
/// finds the real one. `me`: the program itself, when it runs under that name.
pub fn leave_path(me: Option<&Path>) {
    let Some(path) = env::var_os("PATH") else { return };
    let norm = |p: &Path| {
        let text = p.to_string_lossy().replace('\\', "/");
        let text = text.trim_end_matches('/');
        if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
    };
    let mut own = vec![norm(&wisply_proto::home().join(PLAIN))];
    own.extend(me.and_then(Path::parent).map(norm));
    let all: Vec<PathBuf> = env::split_paths(&path).collect();
    let kept: Vec<&PathBuf> = all.iter().filter(|p| !own.contains(&norm(p))).collect();
    if kept.len() < all.len()
        && let Ok(path) = env::join_paths(kept)
    {
        unsafe { env::set_var("PATH", path) };
    }
}

fn wanted(raw: &[String]) -> bool {
    let Some((first, rest)) = raw.split_first() else { return false };
    let word = rest.first().map_or("", String::as_str);
    first.eq_ignore_ascii_case("claude")
        && !ELSEWHERE.contains(&word)
        && !rest.iter().take_while(|a| *a != "--").any(|a| ELSEWHERE_FLAGS.contains(&a.as_str()))
}

/// If this command starts Claude right here. An AI that calls it has no terminal and gets a window or the background.
pub fn claude(raw: &[String]) -> bool {
    wanted(raw) && env::var_os("CLAUDECODE").is_none() && in_terminal()
}

pub fn in_terminal() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

/// Ctrl+C is for Claude: a process that waits beside it stays. The child does not inherit that.
#[cfg(windows)]
pub fn hold() {
    unsafe extern "system" fn on(event: u32) -> i32 {
        // Ctrl+C and Ctrl+Break, but not a window that closes.
        i32::from(event <= 1)
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn SetConsoleCtrlHandler(handler: unsafe extern "system" fn(u32) -> i32, add: i32) -> i32;
    }
    unsafe { SetConsoleCtrlHandler(on, 1) };
}

#[cfg(unix)]
pub fn hold() {
    extern "C" fn on(_: i32) {}
    const INTERRUPT: i32 = 2;
    unsafe extern "C" {
        fn signal(signal: i32, handler: extern "C" fn(i32)) -> usize;
    }
    unsafe { signal(INTERRUPT, on) };
}

#[cfg(test)]
mod tests {
    use super::{talks, wanted};

    fn words(line: &str) -> Vec<String> {
        line.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn only_a_talk_changes_its_account() {
        assert!(talks(&[]) && talks(&words("-c")) && talks(&words("fix it")) && talks(&words("x -- -p")));
        assert!(!talks(&words("mcp list")) && !talks(&words("hi -p")) && !talks(&words("auth login")));
    }

    #[test]
    fn a_list_a_tab_and_the_background_stay_where_they_were() {
        let of = |line: &str| wanted(&words(line));
        assert!(of("claude") && of("claude -c") && of("claude --account work --resume x") && of("claude mcp list"));
        for line in ["claude list", "claude logs ab12", "claude --bg do", "claude task --yes --tab", "claude --help"] {
            assert!(!of(line), "{line}");
        }
        assert!(!of("tabs") && !wanted(&[]) && of("claude -- --help"));
    }
}
