//! Claude in the terminal the user types in. Both programs need this: the small one hands over, the full one stays beside
//! Claude.

use std::env;
use std::io::{self, IsTerminal};

/// What `wisply claude` does itself, without a Claude in this terminal.
const ELSEWHERE: &[&str] = &["list", "logs", "help"];
const ELSEWHERE_FLAGS: &[&str] = &["--bg", "--background", "--tab", "--help", "-h"];

fn wanted(raw: &[String]) -> bool {
    let Some((first, rest)) = raw.split_first() else { return false };
    let word = rest.first().map_or("", String::as_str);
    first.eq_ignore_ascii_case("claude")
        && !ELSEWHERE.contains(&word)
        && !rest.iter().take_while(|a| *a != "--").any(|a| ELSEWHERE_FLAGS.contains(&a.as_str()))
}

/// If this command starts Claude right here. An AI that calls it has no terminal and gets a window or the background.
pub fn claude(raw: &[String]) -> bool {
    wanted(raw) && env::var_os("CLAUDECODE").is_none() && io::stdin().is_terminal() && io::stdout().is_terminal()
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
    use super::wanted;

    #[test]
    fn a_list_a_tab_and_the_background_stay_where_they_were() {
        let of = |line: &str| wanted(&line.split(' ').map(String::from).collect::<Vec<_>>());
        assert!(of("claude") && of("claude -c") && of("claude --account work --resume x") && of("claude mcp list"));
        for line in ["claude list", "claude logs ab12", "claude --bg do", "claude task --yes --tab", "claude --help"] {
            assert!(!of(line), "{line}");
        }
        assert!(!of("tabs") && !wanted(&[]) && of("claude -- --help"));
    }
}
