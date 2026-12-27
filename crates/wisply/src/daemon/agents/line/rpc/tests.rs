use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::super::super::ais::{Ai, Speaks};
use super::super::super::book::{self, Known};
use super::super::super::{chat, direct, work};
use super::super::{HALT_WAIT, Line};
use super::{End, Event, Miss, Peer, Talk, answer_of, clean, message_of, stamp};
use crate::daemon::claude::alone;
use crate::daemon::local::sys;

const HOME: &str = "WISPLY_FAKE_HOME";
const CASE: &str = "WISPLY_FAKE_AI";
/// A test program needs a moment to start on a busy computer.
const PATIENT: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(10);

fn test(name: &str) -> [String; 4] {
    let path = module_path!().split_once("::").unwrap().1;
    [format!("{path}::{name}"), "--exact".into(), "--ignored".into(), "--nocapture".into()]
}

fn fake(case: &str) -> Ai {
    let none = String::new;
    Ai {
        id: "kiro".into(),
        of: "kiro".into(),
        name: "Kiro".into(),
        exe: std::env::current_exe().unwrap().display().to_string(),
        args: test("the_other_ai").to_vec(),
        env: vec![(CASE.into(), case.into())],
        speaks: Speaks::Acp,
        check: Vec::new(),
        login: none(),
        install: none(),
        update: none(),
        site: none(),
        own: false,
    }
}

/// A program for the tests: this very one, so its first lines are those of the test runner.
#[test]
#[ignore = "started by the test below"]
fn the_other_ai() {
    let Ok(case) = std::env::var(CASE) else { return };
    let say = |v: Value| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{v}").and_then(|()| out.flush()).unwrap();
    };
    println!("\nno message");
    if case == "child" {
        thread::sleep(PATIENT * 3);
    }
    let mut turn = Value::Null;
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let m: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(m["jsonrpc"], "2.0");
        let answer = |result: Value| say(json!({"id": m["id"], "result": result}));
        match (m["method"].as_str().unwrap_or(""), case.as_str()) {
            ("initialize", "mute") => {}
            ("initialize", "dies") => {
                eprintln!("first\n\u{1b}[31mno luck, me@example.com\u{1b}[0m.");
                std::process::exit(3);
            }
            ("initialize", "stranger") => {
                say(json!({"id": m["id"], "error": {"code": -32000, "message": "who are you"}}));
            }
            ("initialize", _) => {
                say(json!({"id": "r1", "method": "strange"}));
                answer(json!({"v": 1}));
            }
            ("", _) if m["id"] == "r1" => say(json!({"method": "heard", "params": m["error"]["code"]})),
            ("", _) => {
                say(json!({"method": "word", "params": m["result"]}));
                say(json!({"id": turn, "result": {}}));
            }
            ("prompt", _) => match m["params"].as_str().unwrap() {
                "ask" => {
                    turn = m["id"].clone();
                    say(json!({"id": 7, "method": "leave", "params": {"command": "ls"}}));
                }
                word @ ("tree" | "far tree") => {
                    let mut cmd = Command::new(std::env::current_exe().unwrap());
                    cmd.args(test("the_other_ai")).env(CASE, "child").stdin(Stdio::null());
                    // Outside of Windows one in a group of its own is only found while its parent lives.
                    if cfg!(windows) || word == "far tree" {
                        alone(&mut cmd);
                    }
                    say(json!({"method": "word", "params": cmd.spawn().unwrap().id().to_string()}));
                }
                "wait" => say(json!({"method": "word", "params": "so far"})),
                "die" => {
                    say(json!({"method": "word", "params": "so far"}));
                    eprintln!("out of memory");
                    std::process::exit(1);
                }
                _ => {
                    say(json!({"method": "word", "params": "Hel"}));
                    say(json!({"method": "word", "params": "lo"}));
                    answer(json!({}));
                }
            },
            ("bye", _) => std::process::exit(0),
            _ => {}
        }
    }
}

/// The smallest translator there can be.
fn translate(line: &Line, input: Receiver<String>, case: &str, wait: Duration) -> Result<(), Fail> {
    let k = book::get(&line.id)?;
    let mut peer = Peer::join(line, &k, &fake(case), input)?;
    let mut heard = Vec::new();
    let greeted = peer.call("initialize", json!({}), wait, |peer, m| {
        peer.refuse(&m);
        heard.push(m);
    });
    match greeted {
        Ok(v) => assert_eq!(v["v"], 1),
        Err(Miss::Refused(-32000, _)) => return Err(line.needs("login")),
        Err(miss) => return Err(peer.unready(miss, wait)),
    }
    assert!(heard.len() == 1 && heard[0]["method"] == "strange");
    let (mut talk, mut turn) = (Talk::new(line, &k), 0);
    loop {
        match peer.step(line) {
            None => {}
            Some(Event::Order(o)) => match (message_of(&o), answer_of(&o)) {
                (Some((_, "bye")), _) => peer.tell("bye", json!({})),
                // A program that takes one at a time: the test looks at what happens to the second.
                (Some(_), _) if talk.on() => {}
                (Some((id, text)), _) => {
                    talk.read(id, text);
                    turn = peer.send("prompt", json!(text));
                }
                (_, Some((id, said))) => peer.reply(&id, said["behavior"].clone()),
                _ if o["request"]["subtype"] == "interrupt" => {}
                _ => line.done(&o, Ok(json!({}))),
            },
            Some(Event::Said(m)) => match m["method"].as_str() {
                Some("word") => talk.says(m["params"].as_str().unwrap(), false),
                Some("heard") => talk.model = m["params"].to_string(),
                Some("leave") => line.asks(&m["id"], "Bash", &m["params"], &Value::Null),
                _ => {
                    assert_eq!(m["id"], turn);
                    talk.end(&End::Done);
                }
            },
            Some(Event::Shut | Event::Gone) => {
                talk.over(peer);
                return Ok(());
            }
        }
    }
}

fn start(id: &str, case: &'static str, wait: Duration) -> Arc<Line> {
    Line::start(id, move |line, input| translate(line, input, case, wait))
}

fn session() -> String {
    book::add(Known { sid: direct::uuid(), ai: "kiro".into(), started: super::super::now(), ..Known::default() })
}

#[track_caller]
fn until(what: &str, done: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < PATIENT, "{what}");
        thread::sleep(LOOK);
    }
}

fn file_of(id: &str) -> PathBuf {
    super::talks().join(format!("{}.jsonl", book::get(id).unwrap().sid))
}

/// The talk like the window gets it.
fn talk_of(id: &str) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let read = chat::before(&file_of(id), None);
    let items = read.map(|v| v["items"].as_array().unwrap().clone()).unwrap_or_default();
    items.iter().map(|i| (text(&i["k"]), text(&i["text"]))).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect()
}

/// The home holds for a whole process, so these get one of their own.
#[test]
fn another_ai_on_the_line() {
    let dir = std::env::temp_dir().join(format!("wisply-agents-rpc-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(test("in_its_own_home")).env("WISPLY_HOME", &dir).env(HOME, "1");
    alone(&mut cmd);
    let out = cmd.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
#[ignore = "started by the test above"]
fn in_its_own_home() {
    if std::env::var_os(HOME).is_none() {
        return;
    }
    turns_and_a_rest();
    failed_starts();
    broken_turns();
    a_talk_is_written_like_one_of_claude();
}

fn turns_and_a_rest() {
    let id = session();
    let line = start(&id, "good", PATIENT);
    line.say("hi").unwrap();
    until("first turn", || !line.busy());
    let first = [("you", "hi"), ("ai", "Hello"), ("turn", "")];
    assert_eq!(talk_of(&id), pairs(&first));
    let raw = std::fs::read_to_string(file_of(&id)).unwrap();
    assert!(raw.contains(r#""model":"-32601""#) && !raw.contains("usage"), "{raw}");
    let k = book::get(&id).unwrap();
    assert!(k.talked && k.pid == line.pid() && sys::started(k.pid).unwrap_or(0) == k.born);

    line.say("ask").unwrap();
    until("question", || line.question().is_some());
    assert!(line.say("no").unwrap_err().msg.starts_with("Kiro waits for your leave"));
    let q = line.question().unwrap();
    assert_eq!((q["title"].as_str(), q["text"].as_str()), (Some("Bash"), Some("ls")));
    line.answer(q["key"].as_str().unwrap(), &[1], "").unwrap();
    until("second turn", || !line.busy());
    assert_eq!(talk_of(&id)[3..], pairs(&[("you", "ask"), ("ai", "allow"), ("turn", "")]));

    // It ends while it rests: nothing to say about that, and the next message starts it again.
    line.say("bye").unwrap();
    until("end", || line.gone());
    assert_eq!(line.json()["error"], "");
    assert_eq!(line.json()["lost"], json!(["bye"]));
    assert!(!sys::alive(k.pid));
    let line = start(&id, "good", PATIENT);
    line.say("hi").unwrap();
    until("turn after the end", || !line.busy());
    assert_eq!(talk_of(&id)[6..], pairs(&first));
    let pid = line.pid();
    line.end();
    until("rest", || line.gone());
    assert!(!sys::alive(pid) && line.json()["error"] == "");
}

fn failed_starts() {
    let short = Duration::from_secs(1);
    for (case, wait, error, fix) in [
        ("mute", short, "Kiro did not start within 1 seconds", ""),
        ("dies", PATIENT, "Kiro ended: no luck, [mail]", ""),
        ("stranger", PATIENT, "Kiro is not signed in.", "login"),
    ] {
        let id = session();
        let line = start(&id, case, wait);
        line.say("hi").unwrap();
        until(case, || line.gone());
        let v = line.json();
        assert!(v["error"].as_str().unwrap().starts_with(error), "{case}: {v}");
        assert_eq!((v["fix"].as_str(), &v["lost"]), (Some(fix), &json!(["hi"])), "{case}");
        assert!(!sys::alive(line.pid()) && talk_of(&id).is_empty(), "{case}");
    }

    let mut nowhere = fake("good");
    nowhere.exe = "no-such-program-of-wisply".into();
    let failed = Peer::start(&nowhere, &std::env::temp_dir(), super::super::files("none").1, None).err().unwrap();
    assert_eq!(failed.msg, "Kiro is not installed.");
}

fn broken_turns() {
    // It dies in a turn: what it said stays, and what waited goes back.
    let id = session();
    let line = start(&id, "good", PATIENT);
    line.say("die").unwrap();
    line.say("later").unwrap();
    until("death", || line.gone());
    let broke = "Kiro ended while it worked: out of memory. Write to go on.";
    assert_eq!(talk_of(&id), pairs(&[("you", "die"), ("ai", "so far"), ("bad", broke), ("turn", "")]));
    assert_eq!((line.json()["error"].as_str(), &line.json()["lost"]), (Some(""), &json!(["later"])));

    // Ended by the user, with all it started.
    let id = session();
    let line = start(&id, "good", PATIENT);
    line.say("far tree").unwrap();
    until("child", || line.json()["text"] != "");
    let child: u32 = line.json()["text"].as_str().unwrap().parse().unwrap();
    let pid = line.pid();
    assert!(sys::alive(child) && sys::alive(pid));
    line.cut();
    until("cut", || line.gone() && !sys::alive(child) && !sys::alive(pid));
    assert_eq!(talk_of(&id)[2..], pairs(&[("note", "Stopped"), ("turn", "")]));
    assert_eq!(line.json()["error"], "");

    // What it started goes with it too when it ends by itself, in a turn or because nobody needs it.
    for bye in [true, false] {
        let id = session();
        let line = start(&id, "good", PATIENT);
        line.say("tree").unwrap();
        until("child", || line.json()["text"] != "");
        let child: u32 = line.json()["text"].as_str().unwrap().parse().unwrap();
        assert!(sys::alive(child));
        if bye {
            line.say("bye").unwrap()
        } else {
            line.end()
        }
        until("the child of one that ended", || line.gone() && !sys::alive(child));
    }

    // It does not listen to a stop.
    let id = session();
    let line = start(&id, "good", PATIENT);
    line.say("wait").unwrap();
    until("words", || line.json()["text"] == "so far");
    line.halt();
    assert_eq!(line.json()["state"], "stopping");
    line.now().halting = Instant::now().checked_sub(HALT_WAIT + LOOK);
    until("late stop", || line.gone());
    assert!(line.json()["error"].as_str().unwrap().starts_with("Kiro did not stop by itself"), "{}", line.json());
    assert_eq!(talk_of(&id)[1..], pairs(&[("ai", "so far"), ("note", "Stopped"), ("turn", "")]));

    // Left over from before: ended by number and start time, and only then.
    let id = session();
    let old = Peer::start(&fake("good"), &std::env::temp_dir(), super::super::files("old").1, None).unwrap();
    let pid = old.child.id();
    if let Some(born) = sys::started(pid) {
        let wrong = Known { pid, born: born + 1, ..book::get(&id).unwrap() };
        let right = Known { born, ..wrong.clone() };
        for (k, alive) in [(wrong, true), (right, false)] {
            let line = Line::start(&id, move |line, input| Peer::join(line, &k, &fake("good"), input).map(Peer::close));
            until("start", || line.gone());
            assert_eq!(sys::alive(pid), alive);
        }
    }
}

fn a_talk_is_written_like_one_of_claude() {
    let id = session();
    let line = Line::start(&id, |_, input| {
        input.iter().for_each(drop);
        Ok(())
    });
    let k = book::get(&id).unwrap();
    let mut talk = Talk::new(&line, &k);
    talk.read("u1", "go");
    talk.says("Hm", true);
    assert!(line.json()["aside"] == true && line.json()["text"] == "Hm");
    talk.says("Now", false);
    talk.tool("t1", "Edit", &json!({"file_path": "/x/a.rs", "old_string": "a", "new_string": "b"}));
    assert_eq!((line.json()["doing"].as_str(), line.json()["state"].as_str()), (Some("Edit"), Some("working")));
    talk.result("t1", &"x".repeat(super::OUT_MAX + 9), false);
    talk.result("t1", "twice", true);
    assert_eq!(line.json()["doing"], "");
    let steps = json!([{"name": "one", "about": "", "state": "in_progress"}]);
    talk.plan(&steps);
    talk.says("half", false);
    talk.whole("half a sentence", false);
    talk.note("The model stays as it is");
    talk.tool("t2", "Bash", &json!({"command": "sleep 9"}));
    talk.end(&End::Stopped);
    assert!(!talk.on() && line.json()["state"] == "idle");
    let kinds: Vec<String> = talk_of(&id).into_iter().map(|i| i.0).collect();
    let want = ["you", "think", "ai", "tool", "out", "tool", "out", "ai", "note", "tool", "out", "note", "turn"];
    assert_eq!(kinds, want);
    assert_eq!(talk_of(&id)[7].1, "half a sentence");
    assert_eq!(work::tasks(&k.sid), steps);
    line.end();
}

#[test]
fn a_mail_across_the_edge_is_hidden_whole() {
    let said = clean(&format!("first\n{} me@example.com", "x ".repeat(148)));
    assert!(said.ends_with("x [ma…") && !said.contains("me@"), "{said}");
}

#[test]
fn a_stamp_is_the_time_in_utc() {
    let now = stamp();
    let secs = wisply_core::stamp_secs(&now[..19].replace('T', " ")).unwrap();
    assert!((secs - super::super::now()).abs() < 5 && now.len() == 24 && now.ends_with('Z'), "{now}");
}
