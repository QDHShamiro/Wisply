use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Instant;

use serde_json::Value;

const CLIENT: &str = env!("CARGO_BIN_EXE_wisply");
const HOOKS: &str = include_str!("../../../hooks/hooks.json");

const REPS: usize = 25;
const SMALLEST_REAL: u64 = 3000;

fn fnv(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in s.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    h
}

fn session() -> String {
    (0..).map(|i| format!("s{i}")).find(|s| !fnv(s).is_multiple_of(10)).expect("session")
}

fn real() -> Vec<(String, String)> {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    let dir = PathBuf::from(home).join(".wisply").join("headroom").join("out");
    let mut files: Vec<_> = fs::read_dir(&dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    files.sort();
    files
        .into_iter()
        .filter(|p| fs::metadata(p).is_ok_and(|m| m.len() >= SMALLEST_REAL))
        .filter_map(|p| Some((p.file_name()?.to_string_lossy().into_owned(), fs::read_to_string(&p).ok()?)))
        .collect()
}

fn made() -> Vec<(String, String)> {
    let mut v = Vec::new();
    v.push((
        "gen-ticks".into(),
        (0..5000).map(|i| format!("[12:00:{:02} INFO]: tick {i}", i % 60)).collect::<Vec<_>>().join("\n"),
    ));
    let mut mvn: Vec<String> =
        (0..800).map(|i| format!("Downloaded from central: https://repo/x{i}.pom (2 kB at 9 kB/s)")).collect();
    mvn.insert(400, "[ERROR] Failed to execute goal compile on project shop".into());
    v.push(("gen-maven".into(), mvn.join("\n")));
    let mut trace: Vec<String> = (0..300).map(|i| format!("[21:00:{:02} INFO]: row {i}", i % 60)).collect();
    trace.push("java.lang.NullPointerException: x".into());
    trace.extend((0..400).map(|i| format!("\tat java.base/java.lang.reflect.M{i}.invoke(M.java:{i})")));
    v.push(("gen-trace".into(), trace.join("\n")));
    let rows: Vec<String> =
        (0..800).map(|i| format!("{{\"id\":{i},\"name\":\"user{i}\",\"error\":null,\"score\":{}}}", i % 97)).collect();
    v.push(("gen-jsonl".into(), rows.join("\n")));
    let arr: Vec<String> = (0..600).map(|i| format!("{{\"id\":{i},\"ok\":true,\"msg\":\"item {i}\"}}")).collect();
    v.push(("gen-json".into(), format!("[{}]", arr.join(","))));
    v.push((
        "gen-ansi".into(),
        (0..1500).map(|i| format!("\x1b[32m{i:05}\x1b[0m test case_{i} ... ok")).collect::<Vec<_>>().join("\r\n"),
    ));
    v.push((
        "gen-long".into(),
        (0..200).map(|i| format!("line {i} {}", "word ".repeat(100))).collect::<Vec<_>>().join("\n"),
    ));
    v
}

#[test]
#[ignore]
fn hook_process_time() {
    let home = std::env::temp_dir().join(format!("wisply-hook-speed-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    fs::create_dir_all(&home).expect("home");
    let sid = session();
    let mut set = real();
    let n_real = set.len();
    set.extend(made());
    let mut all = Vec::new();
    println!("{:<18} {:>9} {:>9} {:>9}", "input", "bytes", "med_ms", "p95_ms");
    for (name, text) in &set {
        let mut times = Vec::new();
        for rep in 0..REPS + 3 {
            let event = serde_json::json!({
                "session_id": sid, "tool_name": "Bash", "tool_use_id": format!("toolu_{name}_{rep}"),
                "tool_input": {"command": "npm test 2>&1"},
                "tool_response": {"stdout": text, "stderr": "", "interrupted": false, "isImage": false}
            })
            .to_string();
            let t = Instant::now();
            let mut child = Command::new(CLIENT)
                .args(["hook", "post"])
                .env("WISPLY_HOME", &home)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::null())
                .spawn()
                .expect("spawn");
            child.stdin.take().expect("stdin").write_all(event.as_bytes()).expect("write");
            let out = child.wait_with_output().expect("wait");
            let ms = t.elapsed().as_secs_f64() * 1000.0;
            assert!(out.status.success());
            if rep >= 3 {
                times.push(ms);
            }
        }
        times.sort_by(f64::total_cmp);
        let med = times[times.len() / 2];
        let p95 = times[((times.len() - 1) as f64 * 0.95).round() as usize];
        println!("{name:<18} {:>9} {med:>9.2} {p95:>9.2}", text.len());
        all.extend(times);
    }
    all.sort_by(f64::total_cmp);
    println!(
        "inputs={} (real {n_real}) process_median_ms={:.2} process_p95_ms={:.2}",
        set.len(),
        all[all.len() / 2],
        all[((all.len() - 1) as f64 * 0.95).round() as usize]
    );
    let _ = fs::remove_dir_all(&home);
}

/// A Claude folder with the plugin installed in it, next to an empty Wisply home.
struct Corner(PathBuf);

impl Corner {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("wisply-hooks-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let corner = Corner(dir);
        fs::create_dir_all(corner.root().join("hooks")).expect("plugin");
        fs::create_dir_all(corner.home()).expect("home");
        fs::write(corner.home().join("v3"), "").expect("marker");
        fs::write(corner.hooks(), HOOKS).expect("hooks");
        corner
    }

    fn root(&self) -> PathBuf {
        self.0.join("claude").join("plugins").join("wisply")
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    fn hooks(&self) -> PathBuf {
        self.root().join("hooks").join("hooks.json")
    }

    fn entry(&self, event: &str) -> Value {
        let all: Value = serde_json::from_str(&fs::read_to_string(self.hooks()).expect("hooks")).expect("json");
        all["hooks"][event][0]["hooks"][0].clone()
    }

    fn command(&self, exe: impl AsRef<std::ffi::OsStr>, args: &[&str], claude: &str) -> Command {
        let mut cmd = Command::new(exe);
        cmd.args(args)
            .env("CLAUDE_CONFIG_DIR", self.0.join("claude"))
            .env("CLAUDE_PLUGIN_ROOT", self.root())
            .env("AI_AGENT", claude)
            .env("WISPLY_HOME", self.home())
            .env("WISPLY_BIN", Path::new(CLIENT).parent().expect("bin"))
            .env_remove("WISPLY_CLIENT")
            .env_remove("CLAUDE_CODE_SESSION_ID")
            .stdin(Stdio::null());
        cmd
    }

    fn run(&self, args: &[&str], claude: &str) -> Output {
        self.command(CLIENT, args, claude).output().expect("client")
    }
}

impl Drop for Corner {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

const NEW: &str = "claude-code_2-1-354_harness";
const OLD: &str = "claude-code_2-1-138_harness";

fn quiet(out: &Output) -> bool {
    out.status.success() && out.stdout.is_empty() && out.stderr.is_empty()
}

fn shell() -> Option<PathBuf> {
    if cfg!(windows) {
        let git = PathBuf::from(std::env::var_os("ProgramFiles")?).join("Git").join("bin").join("bash.exe");
        return git.is_file().then_some(git);
    }
    Some("sh".into())
}

fn piped(mut cmd: Command, input: &str) -> Output {
    let mut child = cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().expect("spawn");
    child.stdin.take().expect("stdin").write_all(input.as_bytes()).expect("write");
    child.wait_with_output().expect("wait")
}

/// One session in ten is left alone and a hook past its 50 ms says nothing, so there are more tries.
fn squeezed(way: &str, make: impl Fn() -> Command) -> String {
    let mut answers = (0..20).map(|n| piped(make(), &long_bash(&format!("{way}{n}"))).stdout);
    String::from_utf8(answers.find(|out| !out.is_empty()).expect("an answer")).expect("text")
}

fn long_bash(session: &str) -> String {
    let log = (0..400).map(|i| format!("[12:00:{:02} INFO]: tick {i}", i % 60)).collect::<Vec<_>>().join("\n");
    serde_json::json!({
        "session_id": session, "hook_event_name": "PostToolUse", "tool_name": "Bash", "tool_use_id": "toolu_a",
        "tool_input": {"command": "npm test 2>&1"},
        "tool_response": {"stdout": log, "stderr": "", "interrupted": false, "isImage": false}
    })
    .to_string()
}

#[test]
fn the_first_session_takes_the_shell_out_of_every_later_hook_call() {
    let corner = Corner::new("direct");
    assert!(quiet(&corner.run(&["hook", "start"], NEW)));
    for event in ["SessionStart", "PreToolUse", "PostToolUse", "UserPromptSubmit", "Stop", "SessionEnd"] {
        let entry = corner.entry(event);
        let exe = PathBuf::from(entry["command"].as_str().expect("command"));
        assert_eq!(exe.canonicalize().expect("exe"), Path::new(CLIENT).canonicalize().expect("client"), "{event}");
        assert!(entry["args"].as_array().is_some_and(|a| !a.is_empty()), "{event}");
    }
    let entry = corner.entry("PostToolUse");
    let exe = entry["command"].as_str().expect("command");
    let direct = squeezed("direct", || corner.command(exe, &["hook", "post"], NEW));
    assert!(direct.contains("squeezed"), "{direct}");
    if let Some(sh) = shell() {
        let shipped: Value = serde_json::from_str(HOOKS).expect("json");
        let line = shipped["hooks"]["PostToolUse"][0]["hooks"][0]["command"].as_str().expect("line");
        let name = Path::new(CLIENT).file_name().expect("name");
        fs::create_dir_all(corner.home().join("bin")).expect("bin");
        fs::copy(CLIENT, corner.home().join("bin").join(name)).expect("copy");
        let by_shell = squeezed("shell", || {
            let mut cmd = corner.command(&sh, &["-c", line], NEW);
            cmd.env("WISPLY_CLIENT", name);
            cmd
        });
        assert_eq!(by_shell, direct);
    }
}

#[test]
fn a_claude_code_without_args_gets_the_shipped_hooks_back() {
    let corner = Corner::new("old");
    corner.run(&["hook", "start"], NEW);
    assert!(corner.entry("PreToolUse")["args"].is_array());
    assert!(quiet(&corner.run(&[], OLD)), "it starts the bare program");
    assert_eq!(fs::read_to_string(corner.hooks()).expect("hooks"), HOOKS);
    corner.run(&["hook", "start"], OLD);
    assert_eq!(fs::read_to_string(corner.hooks()).expect("hooks"), HOOKS);
    corner.run(&["hook", "start"], NEW);
    assert_eq!(fs::read_to_string(corner.hooks()).expect("hooks"), HOOKS);
}

#[test]
fn a_client_outside_of_wisply_bin_leaves_the_hooks_alone() {
    let corner = Corner::new("other");
    let mut start = corner.command(CLIENT, &["hook", "start"], NEW);
    assert!(quiet(&start.env("WISPLY_BIN", corner.home()).output().expect("client")));
    assert!(quiet(&start.env_remove("WISPLY_BIN").output().expect("client")));
    assert_eq!(fs::read_to_string(corner.hooks()).expect("hooks"), HOOKS);
}

#[test]
fn a_direct_hook_hands_over_to_the_client_of_wisply_home() {
    let corner = Corner::new("home");
    fs::remove_file(corner.home().join("v3")).expect("marker");
    let bin = corner.home().join("bin");
    let other = bin.join(Path::new(CLIENT).file_name().expect("name"));
    fs::create_dir_all(&bin).expect("bin");
    fs::copy(CLIENT, &other).expect("copy");
    let out = corner.run(&["hook", "stop"], NEW);
    let said = String::from_utf8_lossy(&out.stderr).into_owned();
    assert!(said.contains(&format!("is missing next to {}", other.display())), "{said}");
    assert_eq!(out.status.code(), Some(127));
}

#[test]
fn without_a_client_the_shipped_hooks_only_offer_the_setup_once() {
    let Some(sh) = shell() else { return };
    let corner = Corner::new("none");
    let shipped: Value = serde_json::from_str(HOOKS).expect("json");
    let kept = corner.hooks().with_file_name("hooks.shell.json");
    fs::write(corner.hooks(), "{}").expect("live");
    fs::write(&kept, HOOKS).expect("shipped");
    for (event, groups) in shipped["hooks"].as_object().expect("events") {
        for hook in groups.as_array().expect("groups").iter().flat_map(|g| g["hooks"].as_array().expect("hooks")) {
            let line = hook["command"].as_str().expect("line");
            let run = |entry: &str| {
                let mut cmd = corner.command(&sh, &["-c", line], NEW);
                cmd.env("WISPLY_BIN", corner.home()).env("CLAUDE_CODE_ENTRYPOINT", entry).output().expect("shell")
            };
            assert!(quiet(&run("sdk-cli")), "nobody there to answer, {event}: {line}");
            if event == "SessionStart" {
                let first = run("cli");
                let said = String::from_utf8_lossy(&first.stdout).into_owned();
                assert!(first.status.success() && first.stderr.is_empty() && said.lines().count() == 1, "{said}");
                assert!(said.contains("Set up Wisply now?") && said.contains("/commands/setup.md"), "{said}");
            }
            assert!(quiet(&run("cli")), "{event}: {line}");
        }
    }
    assert!(!kept.exists());
    assert_eq!(fs::read_to_string(corner.hooks()).expect("hooks"), HOOKS);
}

#[test]
#[ignore]
fn hook_chain_time() {
    let Some(sh) = shell() else { return };
    let corner = Corner::new("time");
    let name = Path::new(CLIENT).file_name().expect("name");
    fs::create_dir_all(corner.home().join("bin")).expect("bin");
    fs::copy(CLIENT, corner.home().join("bin").join(name)).expect("copy");
    let line = corner.entry("PreToolUse")["command"].as_str().expect("line").to_string();
    let exe = corner.home().join("bin").join(name);
    let event =
        r#"{"session_id":"s1","hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"ls"}}"#;
    let time = |make: &dyn Fn() -> Command| {
        let mut ms: Vec<f64> = (0..REPS + 3)
            .map(|_| {
                let started = Instant::now();
                assert!(piped(make(), event).status.success());
                started.elapsed().as_secs_f64() * 1000.0
            })
            .skip(3)
            .collect();
        ms.sort_by(f64::total_cmp);
        ms[ms.len() / 2]
    };
    let by_shell = time(&|| {
        let mut cmd = corner.command(&sh, &["-c", &line], NEW);
        cmd.env("WISPLY_CLIENT", name);
        cmd
    });
    let direct = time(&|| corner.command(&exe, &["hook", "post"], NEW));
    println!("one hook call, median of {REPS}: shell {by_shell:.1} ms, direct {direct:.1} ms");
}
