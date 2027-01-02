//! Renders with the real `wisply motion` binary: one that is killed, a list of
//! projects, and an AI agent that changes its mind. All of it skips itself
//! without ffmpeg or a GPU.

use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

fn motion(dir: &Path, args: &[&str]) -> Command {
    let mut c = Command::new(env!("CARGO_BIN_EXE_wisply-motion"));
    c.args(args).current_dir(dir);
    c
}

/// Runs a command to its end. Err: what it has said, when it failed.
fn run(dir: &Path, args: &[&str]) -> Result<Value, String> {
    let o = motion(dir, args).output().unwrap();
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    if !o.status.success() {
        return Err(text(&o.stdout) + &text(&o.stderr));
    }
    Ok(serde_json::from_slice(&o.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&o.stdout))))
}

/// A folder with a test picture that moves for a second. None when nothing
/// can be rendered here.
fn desk() -> Option<tempfile::TempDir> {
    let tmp = tempfile::tempdir().unwrap();
    let pattern = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-f", "lavfi"])
        .args(["-i", "testsrc2=s=1280x720:r=30:d=1"])
        .args(["-pix_fmt", "yuv420p", "pattern.mp4"])
        .current_dir(tmp.path())
        .status();
    let gpu = run(tmp.path(), &["doctor"]).is_ok_and(|d| !d["gpu"].is_null());
    if !gpu || !pattern.is_ok_and(|s| s.success()) {
        eprintln!("skipped: no ffmpeg or no GPU");
        return None;
    }
    Some(tmp)
}

/// A project where a plain picture and the moving one take turns, a second
/// each. The plain one comes first.
fn project(dir: &Path, name: &str, secs: usize) {
    let clip = |s: usize| match s % 2 {
        0 => json!({ "start": s, "duration": 1, "color": "#336699" }),
        _ => json!({ "start": s, "duration": 1, "src": "pattern.mp4" }),
    };
    let clips: Vec<Value> = (0..secs).map(clip).collect();
    let project = json!({
        "settings": { "width": 1280, "height": 720, "fps": 30 },
        "tracks": [{ "id": "v1", "kind": "video", "clips": clips }],
    });
    std::fs::write(dir.join(name), project.to_string()).unwrap();
}

/// Looks at every frame of a video that was made from such a project.
fn check(dir: &Path, video: &str, secs: usize) {
    let o = Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-i", video])
        .args(["-vf", "scale=32:18", "-f", "rawvideo", "-pix_fmt", "gray"])
        .arg("-")
        .current_dir(dir)
        .output()
        .unwrap();
    let frames: Vec<&[u8]> = o.stdout.chunks(32 * 18).collect();
    assert_eq!(frames.len(), secs * 30, "frames of {video}");
    for (i, frame) in frames.iter().enumerate() {
        let (dark, bright) = (frame.iter().min(), frame.iter().max());
        let plain = bright.unwrap() - dark.unwrap() < 20;
        assert_eq!(plain, i / 30 % 2 == 0, "{video}: frame {i}");
    }
}

/// Starts to render `p.motion.json`, and comes back once more than a second of
/// it is on the disk.
fn begin(dir: &Path) -> Child {
    let mut render = motion(dir, &["render", "p.motion.json", "--no-hardware"])
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // Only the moving picture, the second one, needs so many bytes.
    let enough = || {
        let drafts = std::fs::read_dir(dir.join(".wisply-motion/export")).ok()?;
        let parts = drafts.flatten().map(|d| d.path().join("0.nut"));
        let sizes = parts.filter_map(|p| std::fs::metadata(p).ok());
        sizes.map(|m| m.len()).max().filter(|len| *len > 100_000)
    };
    while enough().is_none() {
        let ended = render.try_wait().unwrap();
        assert!(ended.is_none(), "it was over before it could be stopped");
        std::thread::sleep(Duration::from_millis(2));
    }
    render
}

/// Renders `p.motion.json` to its end after [`begin`] and a sudden stop.
fn go_on(dir: &Path, secs: usize) {
    assert!(!dir.join("p.mp4").exists(), "a video that is not done");
    let report = run(dir, &["render", "p.motion.json", "--no-hardware"]).unwrap();
    let resumed = report["resumed"].as_u64().expect("frames from before");
    let total = secs as u64 * 30;
    assert!((30..total).contains(&resumed), "{report}");
    assert_eq!(report["frames"], total);
    check(dir, "p.mp4", secs);
}

#[test]
fn a_render_that_was_killed_goes_on() {
    let Some(tmp) = desk() else { return };
    project(tmp.path(), "p.motion.json", 20);
    let mut render = begin(tmp.path());
    render.kill().unwrap();
    render.wait().unwrap();
    go_on(tmp.path(), 20);
}

#[cfg(unix)]
#[test]
fn ctrl_c_stops_a_render_and_it_goes_on() {
    let Some(tmp) = desk() else { return };
    project(tmp.path(), "p.motion.json", 20);
    let render = begin(tmp.path());
    let pid = render.id().to_string();
    let sent = Command::new("kill").args(["-INT", &pid]).status().unwrap();
    assert!(sent.success());
    let o = render.wait_with_output().unwrap();
    let said = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success() && said.contains("cancelled"), "{said}");
    go_on(tmp.path(), 20);
}

#[test]
fn one_broken_project_does_not_stop_the_others() {
    let Some(tmp) = desk() else { return };
    let dir = tmp.path();
    project(dir, "a.motion.json", 2);
    project(dir, "b.motion.json", 0);
    project(dir, "c.motion.json", 3);
    let all = ["render", "a.motion.json", "b.motion.json", "c.motion.json", "-o", "out"];
    let said = run(dir, &all).expect_err("there is nothing in b");
    assert!(said.contains("1 of 3 videos failed"), "{said}");
    assert!(said.contains("b.motion.json: nothing to export"), "{said}");
    check(dir, "out/a.mp4", 2);
    check(dir, "out/c.mp4", 3);
    // Once that is repaired, only the missing one is rendered.
    project(dir, "b.motion.json", 2);
    let report = run(dir, &all).unwrap();
    let videos = report["videos"].as_array().unwrap();
    let same: Vec<bool> = videos.iter().map(|v| v["unchanged"] == true).collect();
    assert_eq!(same, [true, false, true], "{report}");
    check(dir, "out/b.mp4", 2);
}

/// An AI agent that talks to `wisply motion mcp`.
struct Agent {
    server: Child,
    stdin: ChildStdin,
    heard: mpsc::Receiver<Value>,
}

impl Agent {
    fn start(dir: &Path) -> Agent {
        let mut server = motion(dir, &["mcp"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let stdin = server.stdin.take().unwrap();
        let stdout = BufReader::new(server.stdout.take().unwrap());
        let (tx, heard) = mpsc::channel();
        std::thread::spawn(move || {
            for line in stdout.lines().map_while(Result::ok) {
                let _ = tx.send(serde_json::from_str(&line).unwrap());
            }
        });
        Agent { server, stdin, heard }
    }

    fn say(&mut self, msg: Value) {
        writeln!(self.stdin, "{msg}").unwrap();
    }

    fn render(&mut self, id: u64) {
        self.say(json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": {
                "name": "render",
                "arguments": { "project": "p.motion.json", "no_hardware": true },
                "_meta": { "progressToken": format!("render {id}") },
            },
        }));
    }

    fn hear(&self) -> Value {
        let limit = Duration::from_secs(120);
        self.heard.recv_timeout(limit).expect("a message")
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.server.kill();
        let _ = self.server.wait();
    }
}

#[test]
fn an_agent_hears_how_far_a_render_is_and_can_cancel_it() {
    let Some(tmp) = desk() else { return };
    project(tmp.path(), "p.motion.json", 20);
    let mut agent = Agent::start(tmp.path());
    agent.render(1);
    let first = agent.hear();
    assert_eq!(first["method"], "notifications/progress", "{first}");
    let params = &first["params"];
    assert_eq!(params["progressToken"], "render 1");
    assert_eq!(params["total"], 1);
    let text = params["message"].as_str().unwrap();
    assert!(text.contains("of 600 frames"), "{text}");
    // While it renders, the server still listens.
    agent.say(json!({
        "jsonrpc": "2.0", "method": "notifications/cancelled", "params": { "requestId": 1 },
    }));
    agent.say(json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }));
    let answer = loop {
        let msg = agent.hear();
        if msg.get("id").is_some() {
            break msg;
        }
    };
    assert_eq!(answer["id"], 2, "a cancelled request gets no answer");
    assert!(!tmp.path().join("p.mp4").exists());

    agent.render(3);
    let mut before = 0.0;
    let answer = loop {
        let msg = agent.hear();
        if msg.get("id").is_some() {
            break msg;
        }
        let now = msg["params"]["progress"].as_f64().unwrap();
        assert!(now > before && now <= 1.0, "{before}, then {now}");
        before = now;
    };
    assert_eq!(answer["id"], 3);
    assert_eq!(answer["result"]["isError"], false, "{answer}");
    let report = answer["result"]["content"][0]["text"].as_str().unwrap();
    let report: Value = serde_json::from_str(report).unwrap();
    assert!(report["resumed"].as_u64().unwrap() > 0, "{report}");
    check(tmp.path(), "p.mp4", 20);
}
