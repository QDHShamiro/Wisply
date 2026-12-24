use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use wisply_proto::Listener;

const THIN: &str = env!("CARGO_BIN_EXE_wisply");
const FULL: &str = env!("CARGO_BIN_EXE_wisply-full");

fn dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-fast-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

/// Windows holds on to a program for a moment after it ended (the virus scanner reads it): try again, never fail.
fn clear(dir: &std::path::Path) {
    for _ in 0..30 {
        if fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

fn exe(dir: &std::path::Path, stem: &str) -> PathBuf {
    dir.join(if cfg!(windows) { format!("{stem}.exe") } else { stem.to_string() })
}

fn run(program: &PathBuf, home: &std::path::Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(program)
        .args(args)
        .env("WISPLY_HOME", home)
        .env_remove("MSYSTEM")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).trim_end().to_string(),
        String::from_utf8_lossy(&out.stderr).trim_end().to_string(),
    )
}

#[test]
fn a_missing_full_client_is_reported_once_and_never_loops() {
    let dir = dir("alone");
    let thin = exe(&dir, "wisply");
    fs::copy(THIN, &thin).unwrap();
    let home = dir.join("home");
    for args in [&["version", "-v"][..], &["setup"], &["mcp"], &["status"]] {
        let (code, _, err) = run(&thin, &home, args);
        assert_eq!(code, 127, "{args:?}: {err}");
        assert!(err.contains("wisply-full") && err.contains("wisply setup"), "{err}");
    }
    let (code, out, err) = run(&thin, &home, &["version"]);
    assert_eq!((code, out.as_str()), (0, env!("CARGO_PKG_VERSION")), "a bare version needs no wisply-full: {err}");
    clear(&dir);
}

#[test]
fn the_small_client_hands_the_rest_to_the_full_one() {
    let dir = dir("pair");
    let thin = exe(&dir, "wisply");
    fs::copy(THIN, &thin).unwrap();
    fs::copy(FULL, exe(&dir, "wisply-full")).unwrap();
    let home = dir.join("home");
    // A bare `version` is answered by the small client itself; with one more word it goes to wisply-full.
    let (code, out, _) = run(&thin, &home, &["version", "-v"]);
    assert_eq!((code, out.as_str()), (0, env!("CARGO_PKG_VERSION")));
    clear(&dir);
}

/// A daemon that takes one command and is gone before it answers, as with `wisply stop` during a long watch.
#[test]
fn a_command_the_daemon_has_taken_is_not_sent_again() {
    let dir = dir("once");
    let thin = exe(&dir, "wisply");
    fs::copy(THIN, &thin).unwrap();
    fs::copy(FULL, exe(&dir, "wisply-full")).unwrap();
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("v3"), "").unwrap();
    fs::write(home.join("key"), "0123456789abcdef0123456789abcdef").unwrap();
    let mut daemon = Listener::bind(&home).unwrap();
    let (tx, rx) = mpsc::channel();
    let taken = std::thread::spawn(move || {
        let link = daemon.accept().unwrap();
        tx.send(link.recv().is_ok_and(|req| !req.is_empty())).unwrap();
    });
    let (code, out, err) = run(&thin, &home, &["click", "Send"]);
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true), "the command arrived");
    taken.join().unwrap();
    assert_eq!((code, out.as_str()), (1, ""), "{err}");
    assert!(err.contains("closed the connection"), "{err}");
    assert!(!home.join("daemon.log").exists(), "no second daemon was started");
    clear(&dir);
}

/// The daemon ends while a second `stop` is on its way: it takes the connection and never answers.
#[test]
fn a_stop_during_the_end_of_the_daemon_says_it_is_not_running() {
    let dir = dir("ending");
    let home = dir.join("home");
    fs::create_dir_all(&home).unwrap();
    fs::write(home.join("v3"), "").unwrap();
    fs::write(home.join("key"), "0123456789abcdef0123456789abcdef").unwrap();
    let mut daemon = Listener::bind(&home).unwrap();
    let ending = std::thread::spawn(move || {
        let link = daemon.accept().unwrap();
        let _ = link.recv();
    });
    let (code, out, err) = run(&PathBuf::from(FULL), &home, &["stop"]);
    ending.join().unwrap();
    assert_eq!((code, out.as_str()), (0, "wisply daemon not running"), "{err}");
    clear(&dir);
}
