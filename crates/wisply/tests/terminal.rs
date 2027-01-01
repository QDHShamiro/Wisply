//! Claude in a terminal changes its account and takes words from the phone, and plain `claude` finds its way. A small
//! script stands in for Claude and writes down how it is started.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_proto::Listener;

const FULL: &str = env!("CARGO_BIN_EXE_wisply-full");
const THIN: &str = env!("CARGO_BIN_EXE_wisply");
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
    gone(&dir);
}

/// A program that just ended keeps its folder for a moment.
fn gone(dir: &Path) {
    for _ in 0..30 {
        if fs::remove_dir_all(dir).is_ok() {
            break;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Everything that is no talk in a terminal reaches the real Claude as it was typed, with its answer and its exit code.
#[test]
fn plain_claude_hands_over_what_is_no_talk() {
    let dir = std::env::temp_dir().join(format!("wisply-typed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (own, real) = (dir.join("home").join("claude"), dir.join("real"));
    fs::create_dir_all(&own).unwrap();
    fs::create_dir_all(&real).unwrap();
    let typed = own.join(if cfg!(windows) { "claude.exe" } else { "claude" });
    fs::copy(THIN, &typed).unwrap();
    let (name, script) = if cfg!(windows) {
        ("claude.cmd", "@echo off\r\necho real %*\r\nexit /b 7\r\n")
    } else {
        ("claude", "#!/bin/sh\necho \"real $*\"\nexit 7\n")
    };
    fs::write(real.join(name), script).unwrap();
    #[cfg(unix)]
    fs::set_permissions(real.join(name), std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
    let usual = std::env::var_os("PATH").unwrap_or_default();
    let path = std::env::join_paths([own.clone(), real].into_iter().chain(std::env::split_paths(&usual))).unwrap();
    for line in ["-p hi", "--version", "mcp list", "--account x"] {
        let out = Command::new(&typed)
            .args(line.split(' '))
            .env("PATH", &path)
            .env("WISPLY_HOME", dir.join("home"))
            .stdin(Stdio::null())
            .output()
            .unwrap();
        assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), format!("real {line}"));
        assert_eq!(out.status.code(), Some(7), "{line}");
    }
    gone(&dir);
}

/// Reads keys like Claude does, from the terminal itself, and writes down their letters as numbers.
#[cfg(windows)]
const READER: &str = "@echo off\r\npowershell -NoProfile -Command \"Set-Content '%~dp0ready.txt' 1; \
    $k = while ($true) { $c = [int][Console]::ReadKey($true).KeyChar; $c; if ($c -eq 13) { break } }; \
    Set-Content '%~dp0keys.txt' ($k -join ' ')\" <CON\r\n";

#[cfg(windows)]
#[test]
fn words_from_the_phone_are_typed_into_the_terminal() {
    use std::os::windows::process::CommandExt;
    /// A console of its own that nobody sees.
    const NO_WINDOW: u32 = 0x0800_0000;
    let dir = std::env::temp_dir().join(format!("wisply-typein-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    let (home, main) = (dir.join("home"), dir.join("main"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&main).unwrap();
    let exe = dir.join("claude.cmd");
    fs::write(&exe, READER).unwrap();
    let start = dir.join("start.json");
    fs::write(&start, json!({"exe": exe, "args": ["the task"]}).to_string()).unwrap();
    let mut beside = Ends(
        Command::new(FULL)
            .arg("claude-start")
            .arg(&start)
            .current_dir(&dir)
            .env("WISPLY_HOME", &home)
            .env("CLAUDE_CONFIG_DIR", &main)
            .env_remove("CLAUDECODE")
            .creation_flags(NO_WINDOW)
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
    until("the reader", || dir.join("ready.txt").is_file().then_some(()));

    let say = seats.join(format!("{pid}.say"));
    let half = seats.join("say.half");
    let tell = |child: u64, text: &str| {
        fs::write(&half, json!({"child": child, "text": text, "enter": true}).to_string()).unwrap();
        fs::rename(&half, &say).unwrap();
        until("the words are taken", || (!say.exists()).then_some(()));
    };
    let child = seat["child"].as_u64().unwrap();
    tell(child + 1, "for another one");
    tell(child, "\x1b[200~h\u{e4}\u{1f600}\x1b[201~\ny");
    let keys = until("the keys", || fs::read_to_string(dir.join("keys.txt")).ok().filter(|k| k.contains("13")));
    let want: Vec<String> = "\x1b[200~h\u{e4}\u{1f600}\x1b[201~\ny\r".encode_utf16().map(|c| c.to_string()).collect();
    assert_eq!(keys.trim(), want.join(" "));
    assert!(!seats.join(format!("{pid}.no")).exists());
    until("the end", || beside.0.try_wait().unwrap());
    gone(&dir);
}
