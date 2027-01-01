//! Claude in a terminal changes its account: a small script stands in for Claude and writes down how it is started.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_proto::Listener;

const FULL: &str = env!("CARGO_BIN_EXE_wisply-full");
const LONG: Duration = Duration::from_secs(40);

#[cfg(windows)]
const CLAUDE: (&str, &str) = (
    "claude.cmd",
    "@echo off\r\n>>\"%~dp0log.txt\" echo [%CLAUDE_CONFIG_DIR%] %*\r\necho %* | findstr resume >nul && exit /b 5\r\n\
     ping -n 60 127.0.0.1 >nul\r\n",
);
#[cfg(unix)]
const CLAUDE: (&str, &str) = (
    "claude",
    "#!/bin/sh\necho \"[$CLAUDE_CONFIG_DIR] $*\" >> \"$(dirname \"$0\")/log.txt\"\n\
     case \"$*\" in *--resume*) exit 5;; esac\nexec sleep 60\n",
);

/// Ends what the test started, also when it fails.
struct Ends(Child);

impl Drop for Ends {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let t0 = Instant::now();
    loop {
        if let Some(found) = look() {
            return found;
        }
        assert!(t0.elapsed() < LONG, "never came: {what}");
        thread::sleep(Duration::from_millis(40));
    }
}

fn stand_in(dir: &Path) -> PathBuf {
    let exe = dir.join(CLAUDE.0);
    fs::write(&exe, CLAUDE.1).unwrap();
    #[cfg(unix)]
    fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    exe
}

#[test]
fn a_talk_goes_on_in_the_same_terminal_with_another_account() {
    let dir = std::env::temp_dir().join(format!("wisply-terminal-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (home, main) = (dir.join("home"), dir.join("main"));
    fs::create_dir_all(home.join("agents")).unwrap();
    fs::create_dir_all(&main).unwrap();
    fs::write(home.join("v3"), "").unwrap();
    fs::write(home.join("key"), "0123456789abcdef0123456789abcdef").unwrap();
    let accounts = json!({"accounts": [{"id": "claude-work", "of": "claude", "name": "Work"}]});
    fs::write(home.join("agents").join("ais.json"), accounts.to_string()).unwrap();

    let mut daemon = Listener::bind(&home).unwrap();
    let asked = thread::spawn(move || {
        let link = daemon.accept().unwrap();
        let said = String::from_utf8_lossy(&link.recv().unwrap()).replace('\0', " ");
        link.send(b"0\0\0{\"id\": \"claude\"}").unwrap();
        said
    });
    let start = dir.join("start.json");
    let args = ["--model", "opus", "--verbose", "the task"];
    fs::write(&start, json!({"exe": stand_in(&dir), "args": args}).to_string()).unwrap();
    let mut beside = Ends(
        Command::new(FULL)
            .arg("claude-start")
            .arg(&start)
            .current_dir(&dir)
            .env("WISPLY_HOME", &home)
            .env("CLAUDE_CONFIG_DIR", &main)
            .env_remove("CLAUDECODE")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .unwrap(),
    );
    let seats = home.join("agents").join("seats");
    let pid = beside.0.id();
    let seat: Value =
        until("the seat", || serde_json::from_str(&fs::read_to_string(seats.join(format!("{pid}.json"))).ok()?).ok());
    assert!(asked.join().unwrap().contains("agents seat"));
    assert_eq!(seat["account"], "");
    let log = || fs::read_to_string(dir.join("log.txt")).unwrap_or_default().replace('"', "");
    until("the first start", || log().contains("the task").then_some(()));

    let order = json!({"child": seat["child"], "to": "claude-work", "sid": "s-1", "dir": dir, "effort": "high",
        "mode": "default", "go_on": true});
    let half = seats.join("order.half");
    fs::write(&half, order.to_string()).unwrap();
    fs::rename(&half, seats.join(format!("{pid}.go"))).unwrap();

    let status = until("the end", || beside.0.try_wait().unwrap());
    assert_eq!(status.code(), Some(5), "what the second Claude ended with");
    let log = log();
    let lines: Vec<&str> = log.lines().map(str::trim_end).collect();
    assert_eq!(lines.len(), 2, "{log}");
    assert!(!lines[0].contains("claude-work") && lines[0].ends_with("--model opus --verbose the task"), "{log}");
    assert!(lines[1].contains("claude-work]"), "{log}");
    assert!(lines[1].ends_with("--verbose --effort high --resume s-1 continue"), "{log}");
    assert!(!seats.join(format!("{pid}.json")).exists(), "nobody sits there any more");
    for _ in 0..30 {
        if fs::remove_dir_all(&dir).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}
