use std::path::Path;
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tao::event_loop::EventLoopProxy;
use wisply_proto::{Conn, Reply, Request, WINDOW_SID, exchange_once, key_token};

use super::Ev;

const START_WAIT: Duration = Duration::from_secs(15);
const RETRY: Duration = Duration::from_millis(100);
const ALLOWED: &[&str] = &[
    "board", "status", "abort", "tokens", "brain", "memory", "todo", "wiki", "config", "version", "agents", "remote",
    "graph",
];
const PICK_FOLDER: &str = "pick-folder";
const THEME: &str = "theme";
const REOPEN: &str = "reopen";
const UPDATE: &str = "update";
const VIDEO: &str = "video";
const CLI: &str = if cfg!(windows) { "wisply.exe" } else { "wisply" };

fn argv_of(msg: &Value) -> Vec<String> {
    msg["argv"].as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default()
}

pub fn allowed(argv: &[String]) -> bool {
    argv.first().is_some_and(|a| ALLOWED.contains(&a.as_str()))
}

/// The page may ask for the newest version, for one by its number, or for the one before.
fn moves(argv: &[String]) -> bool {
    let number = |v: &str| v.split('.').count() == 3 && v.split('.').all(|n| n.parse::<u16>().is_ok());
    match argv {
        [cmd] => cmd == UPDATE,
        [cmd, to] => cmd == UPDATE && (to == "--rollback" || number(to)),
        _ => false,
    }
}

/// Not through the daemon: it ends while the programs are changed.
fn update(argv: &[String]) -> (i32, String) {
    let Some(mut cmd) = cli() else { return (1, "err: the wisply program is missing next to the window".into()) };
    match cmd.args(argv).stdin(Stdio::null()).stderr(Stdio::null()).output() {
        Ok(out) => (out.status.code().unwrap_or(1), String::from_utf8_lossy(&out.stdout).trim().to_string()),
        Err(e) => (1, format!("err: {e}")),
    }
}

pub fn ask(home: &Path, proxy: &EventLoopProxy<Ev>, body: &str) {
    let Ok(msg) = serde_json::from_str::<Value>(body) else { return };
    let id = msg["id"].as_u64().unwrap_or(0);
    let argv = argv_of(&msg);
    // In order and at once: the card follows the mouse with these.
    #[cfg(windows)]
    if argv.first().is_some_and(|a| a == super::OVERLAY) {
        let _ = proxy.send_event(Ev::Card(id, argv));
        return;
    }
    let secret = msg["body"].as_str().map(String::from);
    let (home, proxy) = (home.to_path_buf(), proxy.clone());
    thread::spawn(move || {
        let (code, out) = if argv.first().is_some_and(|a| a == PICK_FOLDER) {
            super::folder::pick(argv.get(1).map(String::as_str))
        } else if argv.first().is_some_and(|a| a == THEME) {
            super::win::theme(argv.get(1).map(String::as_str))
        } else if argv.first().is_some_and(|a| a == VIDEO) {
            super::video::run(&home, &argv)
        } else if argv.first().is_some_and(|a| a == REOPEN) {
            match super::reopen::start() {
                Ok(()) => {
                    let _ = proxy.send_event(Ev::Quit);
                    return;
                }
                Err(e) => (1, format!("err: {e}")),
            }
        } else if moves(&argv) {
            update(&argv)
        } else if allowed(&argv) {
            call(&home, &argv, secret.as_deref())
        } else {
            (2, "err: the window may not run this command".into())
        };
        let _ = proxy.send_event(Ev::Reply(id, code, out));
    });
}

/// The program for the command line next to this one, without a console of its own.
fn cli() -> Option<Command> {
    let path = std::env::current_exe().ok()?.parent()?.join(CLI);
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    Some(cmd)
}

fn start_daemon() {
    if let Some(mut cmd) = cli() {
        let _ = cmd.arg("ping").stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
    }
}

fn call(home: &Path, argv: &[String], secret: Option<&str>) -> (i32, String) {
    let deadline = Instant::now() + START_WAIT;
    let mut started = false;
    loop {
        let token = key_token(home).unwrap_or_default();
        let req = Request { token: &token, cwd: "", sid: WINDOW_SID, secret, step: false, argv }.encode();
        match exchange_once(home, &req) {
            Ok(raw) if !raw.is_empty() => {
                let r = Reply::decode(&raw);
                return (r.code, r.out);
            }
            Ok(_) => return (1, "err: the Wisply daemon closed the connection".into()),
            Err(Conn::Missing) if !started => {
                started = true;
                start_daemon();
            }
            Err(_) => {}
        }
        if Instant::now() > deadline {
            return (1, "err: the Wisply daemon did not start".into());
        }
        thread::sleep(RETRY);
    }
}

pub fn open_outside(url: &str) {
    if !(url.starts_with("https://") || url.starts_with("http://")) || url.chars().any(char::is_whitespace) {
        return;
    }
    let mut cmd = if cfg!(windows) {
        let mut c = Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    } else if cfg!(target_os = "macos") {
        let mut c = Command::new("open");
        c.arg(url);
        c
    } else {
        let mut c = Command::new("xdg-open");
        c.arg(url);
        c
    };
    let _ = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_only_reaches_read_and_manage_commands() {
        let v: Value = serde_json::from_str(r#"{"id": 3, "argv": ["board", "home", 5]}"#).unwrap();
        assert_eq!(argv_of(&v), ["board", "home"]);
        assert!(allowed(&argv_of(&v)));
        for bad in [["click", "e1"], ["open", "x"], ["type", "e2"]] {
            assert!(!allowed(&bad.map(String::from)));
        }
        assert!(!allowed(&[]));
    }

    #[test]
    fn the_window_changes_the_version_and_nothing_else_of_update() {
        let may = |line: &str| moves(&line.split(' ').map(String::from).collect::<Vec<_>>());
        assert!(may("update") && may("update 7.5.1") && may("update --rollback"));
        for bad in ["update --apply", "update --apply x 1 2", "update 7.5", "update 7.5.x", "update --restart", "setup"]
        {
            assert!(!may(bad), "{bad}");
        }
    }
}
