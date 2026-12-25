use std::cell::{Cell, RefCell};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::super::super::ais::{self, Ai, Speaks};
use super::super::super::book::{self, Known};
use super::super::super::transcript::talks;
use super::super::super::{chat, direct, live, menu, work};
use super::super::rpc::Peer;
use super::super::{Line, now};
use super::{Offer, Run, Tool};
use crate::daemon::claude::alone;
use crate::daemon::local::sys;

const HOME: &str = "WISPLY_ACP_HOME";
const PATIENT: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(10);
const GONE: &str = "Fake no longer has the earlier talk. It starts anew and does not know what stands above.";

fn test(name: &str) -> [String; 4] {
    let path = module_path!().split_once("::").unwrap().1;
    [format!("{path}::{name}"), "--exact".into(), "--ignored".into(), "--nocapture".into()]
}

/// A program that speaks ACP: this very one. A further word, `case-..`, says how it behaves.
#[test]
#[ignore = "started by the test below"]
fn the_other_ai() {
    let Some(case) = std::env::args().find_map(|a| a.strip_prefix("case-").map(String::from)) else { return };
    let say = |mut v: Value| {
        v["jsonrpc"] = json!("2.0");
        let mut out = std::io::stdout().lock();
        writeln!(out, "{v}").and_then(|()| out.flush()).unwrap();
    };
    let update = |sid: &str, u: Value| {
        say(json!({"method": "session/update", "params": {"sessionId": sid, "update": u}}));
    };
    let words = |kind: &str, text: &str| {
        let content = json!({"type": "text", "text": text});
        update("s1", json!({"sessionUpdate": kind, "messageId": "m1", "content": content}));
    };
    let speak = |text: &str| words("agent_message_chunk", text);
    let tool = |u: Value| update("s1", u);
    let set = RefCell::new(json!({"mode": "ask", "model": "small", "effort": "low"}));
    let config = || {
        let one = |id: &str, category: &str, values: &[&str]| {
            let options: Vec<Value> = values.iter().map(|v| json!({"value": v, "name": v.to_uppercase()})).collect();
            json!({"id": id, "category": category, "currentValue": set.borrow()[id], "options": options})
        };
        json!([
            one("mode", "mode", &["ask", "free"]),
            one("model", "model", &["small", "big", "broken"]),
            one("effort", "thought_level", &["low", "high"])
        ])
    };
    let offers = || {
        let commands = json!([{"name": "tidy", "description": "Tidies\n up", "input": {"hint": "what"}}]);
        update("s1", json!({"sessionUpdate": "available_commands_update", "availableCommands": commands}));
    };
    let (count, mut turn, mut asked) = (Cell::new(0), Value::Null, false);
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let m: Value = serde_json::from_str(&line).unwrap();
        let (id, p) = (m["id"].clone(), &m["params"]);
        let answer = |result: Value| say(json!({"id": id, "result": result}));
        let refuse = |code: i64, why: &str| say(json!({"id": id, "error": {"code": code, "message": why}}));
        let ends = |id: &Value, how: &str| say(json!({"id": id, "result": {"stopReason": how}}));
        match m["method"].as_str().unwrap_or("") {
            "initialize" if case == "dies" => {
                eprintln!("no luck");
                std::process::exit(3);
            }
            "initialize" => {
                let can = match case.as_str() {
                    "load" | "gone" => json!({"loadSession": true}),
                    "good" | "busy" => json!({"sessionCapabilities": {"resume": {}, "delete": {}}}),
                    _ => json!({}),
                };
                answer(json!({"protocolVersion": u8::from(case != "old"), "agentCapabilities": can}));
            }
            "session/new" if case == "out" => refuse(-32000, "Authentication required"),
            "session/new" => {
                if case == "shy" {
                    say(json!({"id": "shy", "method": "fs/read_text_file", "params": {}}));
                } else {
                    offers();
                }
                say(json!({"id": "x", "method": "fs/read_text_file", "params": {}}));
                if case == "plain" {
                    answer(json!({"sessionId": "s1",
                        "modes": {"currentModeId": "ask", "availableModes": [{"id": "ask", "name": "Ask"}, {"id": "free", "name": "Free"}]},
                        "models": {"currentModelId": "small", "availableModels": [{"modelId": "small", "name": "Small"}]}}));
                } else {
                    answer(json!({"sessionId": "s1", "configOptions": config()}));
                }
            }
            "session/load" if case == "gone" => refuse(-32602, "no such session"),
            "session/resume" if case == "busy" => refuse(-32603, "try again later"),
            "session/load" | "session/resume" => {
                assert_eq!(p["sessionId"], "s1");
                if case == "load" {
                    words("user_message_chunk", "from before");
                    speak("from before");
                    tool(json!({"sessionUpdate": "tool_call", "toolCallId": "old", "kind": "read", "title": "x"}));
                }
                answer(json!({"configOptions": config()}));
            }
            "session/set_config_option" if p["value"] == "broken" => refuse(-32603, "not today"),
            "session/set_config_option" => {
                set.borrow_mut()[p["configId"].as_str().unwrap()] = p["value"].clone();
                answer(json!({"configOptions": config()}));
            }
            "session/set_mode" => {
                set.borrow_mut()["mode"] = p["modeId"].clone();
                answer(json!({}));
            }
            "session/delete" => answer(json!({})),
            "session/cancel" => ends(&turn, "cancelled"),
            "session/prompt" => {
                count.set(count.get() + 1);
                match p["prompt"][0]["text"].as_str().unwrap() {
                    "hi" => {
                        words("agent_thought_chunk", "Hm");
                        speak("Hel");
                        update(
                            "other",
                            json!({"sessionUpdate": "agent_message_chunk", "content": {"type": "text", "text": "wrong"}}),
                        );
                        speak("lo");
                        tool(json!({"sessionUpdate": "usage_update", "used": 1200, "size": 9000}));
                        tool(json!({"sessionUpdate": "session_info_update", "title": "A greeting"}));
                        ends(&id, "end_turn");
                    }
                    "how" => {
                        speak(&format!(
                            "{} {} {} {}",
                            set.borrow()["mode"],
                            set.borrow()["model"],
                            set.borrow()["effort"],
                            count.get()
                        ));
                        ends(&id, "end_turn");
                    }
                    word @ ("run" | "run on") => {
                        turn = id.clone();
                        speak("I look");
                        tool(
                            json!({"sessionUpdate": "tool_call", "toolCallId": "t1", "kind": "execute", "title": "Shell", "status": "pending"}),
                        );
                        tool(
                            json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1", "rawInput": {"command": "ls"}}),
                        );
                        let options = json!([{"optionId": "y", "name": "Accept"}, {"optionId": "n", "name": "Reject"}]);
                        say(json!({"id": word, "method": "session/request_permission",
                            "params": {"sessionId": "s1", "toolCall": {"toolCallId": "t1", "title": "Run ls?"}, "options": options}}));
                    }
                    "edit two" => {
                        turn = id.clone();
                        let diff = |path: &str, old: &str, new: &str| json!({"type": "diff", "path": path, "oldText": old, "newText": new});
                        let call = json!({"toolCallId": "t3", "kind": "edit", "title": "Edit",
                            "content": [diff("/x/a.txt", "a", "b"), diff("/x/b.txt", "", "c")]});
                        let options = json!([{"optionId": "y", "name": "Accept"}, {"optionId": "n", "name": "Reject"}]);
                        say(json!({"id": "run", "method": "session/request_permission",
                            "params": {"sessionId": "s1", "toolCall": call, "options": options}}));
                    }
                    "edit" => {
                        let diff = json!([{"type": "diff", "path": "/x/a.txt", "oldText": "a", "newText": "b"}]);
                        tool(
                            json!({"sessionUpdate": "tool_call", "toolCallId": "t2", "kind": "edit", "title": "Edit", "content": diff}),
                        );
                        tool(json!({"sessionUpdate": "tool_call_update", "toolCallId": "t2", "status": "completed"}));
                        let steps = json!([{"content": "one", "status": "in_progress", "priority": "high"}]);
                        tool(json!({"sessionUpdate": "plan", "entries": steps}));
                        ends(&id, "end_turn");
                    }
                    "slow" => {
                        speak("so far");
                        thread::sleep(Duration::from_millis(700));
                        ends(&id, "end_turn");
                    }
                    "long" => {
                        turn = id.clone();
                        speak("so far");
                    }
                    "die" => {
                        speak("so far");
                        eprintln!("out of memory");
                        std::process::exit(1);
                    }
                    "no" => ends(&id, "refusal"),
                    "fail" => say(
                        json!({"id": id, "error": {"code": -32603, "message": "Internal error", "data": {"details": "limit reached"}}}),
                    ),
                    "signed out" => refuse(-32000, "Authentication required"),
                    word => panic!("{word}"),
                }
            }
            "" if m["id"] == "x" => assert_eq!(m["error"]["code"], -32601),
            "" if m["id"] == "shy" => {
                // Like one that goes on only once it has every answer.
                assert_eq!(m["error"]["code"], -32601);
                if asked {
                    offers();
                } else {
                    asked = true;
                    say(json!({"id": "shy", "method": "fs/read_text_file", "params": {}}));
                }
            }
            "" => {
                let picked = m["result"]["outcome"]["optionId"].as_str().unwrap_or("cancelled");
                let status = if picked == "y" { "completed" } else { "failed" };
                let out = json!({"output": picked, "exitCode": 0});
                tool(
                    json!({"sessionUpdate": "tool_call_update", "toolCallId": "t1", "status": status, "rawOutput": out}),
                );
                if m["id"] == "run" {
                    ends(&turn, "end_turn");
                }
            }
            other => panic!("{other}"),
        }
    }
}

#[track_caller]
fn until(what: &str, done: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < PATIENT, "{what}");
        thread::sleep(LOOK);
    }
}

fn session(ai: &str, more: Known) -> String {
    let dir = if more.dir.is_empty() { std::env::temp_dir().display().to_string() } else { more.dir.clone() };
    book::add(Known { sid: direct::uuid(), ai: ai.into(), dir, started: now(), ..more })
}

fn talk_of(id: &str) -> Vec<(String, String)> {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let read = chat::before(&talks().join(format!("{}.jsonl", book::get(id).unwrap().sid)), None);
    let items = read.map(|v| v["items"].as_array().unwrap().clone()).unwrap_or_default();
    items.iter().map(|i| (text(&i["k"]), text(&i[if i["k"] == "tool" { "name" } else { "text" }]))).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect()
}

/// Says something and gives back what the talk got from it.
#[track_caller]
fn turn(id: &str, line: &Line, words: &str) -> Vec<(String, String)> {
    let from = talk_of(id).len();
    line.say(words).unwrap();
    until(words, || !line.busy() || line.question().is_some());
    talk_of(id).split_off(from)
}

/// The home holds for a whole process, so these get one of their own.
#[test]
fn an_ai_that_speaks_acp() {
    let dir = std::env::temp_dir().join(format!("wisply-agents-acp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut cmd = Command::new(std::env::current_exe().unwrap());
    cmd.args(test("in_its_own_home")).env("WISPLY_HOME", &dir).env(HOME, "1");
    alone(&mut cmd);
    let out = cmd.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(out.status.success() && said.contains("1 passed"), "{said}{}", String::from_utf8_lossy(&out.stderr));
    std::fs::remove_dir_all(&dir).unwrap();
}

fn ask(words: &[&str], body: &str) -> (i32, String) {
    let argv: Vec<String> = ["agents"].iter().chain(words).map(|w| (*w).to_string()).collect();
    let (home, cwd) = (wisply_proto::home(), std::env::temp_dir().display().to_string());
    live::run(&live::Ask { home: &home, argv: &argv, cwd: &cwd, sid: "", body: Some(body) })
}

#[test]
#[ignore = "started by the test above"]
fn in_its_own_home() {
    if std::env::var_os(HOME).is_none() {
        return;
    }
    let exe = std::env::current_exe().unwrap().display().to_string();
    for case in ["good", "load", "gone", "busy", "bare", "plain", "old", "out", "dies", "new", "shy"] {
        let args = format!("--args={} case-{case}", test("the_other_ai").join(" "));
        let (code, out) = ask(&["ai", "add", case, "--name=Fake", &format!("--exe={exe}"), &args], "");
        assert_eq!(code, 0, "{out}");
    }
    let (code, out) = ask(&["ai", "add", "none", "--name=Fake", "--exe=wisply-has-no-such-program"], "");
    assert_eq!(code, 0, "{out}");
    turns();
    leave_and_stop();
    settings();
    starts();
    going_on();
    through_the_commands();
    after_a_restart();
}

fn turns() {
    let id = session("good", Known::default());
    let line = Line::open(&id);
    assert_eq!(turn(&id, &line, "hi"), pairs(&[("you", "hi"), ("think", "Hm"), ("ai", "Hello"), ("turn", "")]));
    let k = book::get(&id).unwrap();
    assert_eq!((k.talk.as_str(), k.used, k.talked, k.name.as_str()), ("s1", 1200, true, "A greeting"));
    assert_eq!((k.mode.as_str(), k.model.as_str(), k.effort.as_str()), ("ask", "small", "low"));

    let edit = [("you", "edit"), ("tool", "Edit"), ("out", ""), ("tool", "TodoWrite"), ("out", ""), ("turn", "")];
    assert_eq!(turn(&id, &line, "edit"), pairs(&edit));
    assert_eq!(work::tasks(&k.sid), json!([{"name": "one", "about": "", "state": "in_progress"}]));
    let no = [("you", "no"), ("note", "Fake does not want to go on with this."), ("turn", "")];
    assert_eq!(turn(&id, &line, "no"), pairs(&no));
    let failed = "Fake could not go on: Internal error: limit reached";
    assert_eq!(turn(&id, &line, "fail"), pairs(&[("you", "fail"), ("bad", failed), ("turn", "")]));

    // One message at a time: the next ones wait here, and can be taken back.
    line.say("slow").unwrap();
    until("words", || line.json()["text"] == "so far");
    let from = talk_of(&id).len() - 1;
    line.say("how").unwrap();
    line.say("later").unwrap();
    assert_eq!(line.json()["next"], json!(["how", "later"]));
    line.back("later").unwrap();
    until("both", || !line.busy());
    let both = [
        ("you", "slow"),
        ("ai", "so far"),
        ("turn", ""),
        ("you", "how"),
        ("ai", "\"ask\" \"small\" \"low\" 6"),
        ("turn", ""),
    ];
    assert_eq!(talk_of(&id).split_off(from), pairs(&both));
    line.end();
    until("rest", || line.gone());
    assert_eq!(line.json()["error"], "");
}

fn leave_and_stop() {
    let id = session("good", Known::default());
    let line = Line::open(&id);
    for (n, out) in [(1, "y"), (2, "n")] {
        turn(&id, &line, "run");
        let q = line.question().unwrap();
        assert_eq!((&q["title"], &q["text"], &q["own"]), (&json!("Bash"), &json!("ls"), &json!(true)));
        assert_eq!((&q["options"], line.waits()), (&json!(["Accept", "Reject"]), "your leave"));
        line.answer("", &[n], "").unwrap();
        until("answer", || !line.busy());
        let run = [("you", "run"), ("ai", "I look"), ("tool", "Bash"), ("out", out), ("turn", "")];
        assert_eq!(talk_of(&id).split_off((n - 1) * 5), pairs(&run));
    }
    // Own words are a no, and a message after it.
    let from = talk_of(&id).len();
    turn(&id, &line, "run");
    line.answer("", &[], "how").unwrap();
    until("own words", || !line.busy() && talk_of(&id).contains(&("you".into(), "how".into())));
    let talk = talk_of(&id).split_off(from);
    assert!(talk.contains(&("out".into(), "n".into())) && talk[talk.len() - 2].0 == "ai", "{talk:?}");
    // One yes for two files: both stand there.
    turn(&id, &line, "edit two");
    let q = line.question().unwrap();
    assert_eq!((&q["title"], &q["text"]), (&json!("Edit"), &json!("/x/a.txt, /x/b.txt")));
    assert_eq!(q["item"]["more"], "/x/a.txt\n-a\n+b\n\n/x/b.txt\n+c");
    line.answer("", &[1], "").unwrap();
    until("answer", || !line.busy());

    // A stop answers what is still asked.
    let from = talk_of(&id).len();
    turn(&id, &line, "run on");
    line.halt();
    assert!(line.question().is_none());
    until("stop", || !line.busy());
    let stopped = talk_of(&id).split_off(from);
    let end = [("out", "cancelled"), ("note", "Stopped"), ("turn", "")];
    assert_eq!(stopped[3..], pairs(&end));

    // What waits behind a stopped turn goes back to the user.
    line.say("long").unwrap();
    until("words", || line.json()["text"] == "so far");
    line.say("hi").unwrap();
    line.halt();
    until("stop", || !line.busy());
    assert_eq!(line.json()["lost"], json!(["hi"]));
    assert_eq!(turn(&id, &line, "how")[1].1, "\"ask\" \"small\" \"low\" 8");
    line.cut();
}

fn settings() {
    let known = |mode: &str, model: &str, effort: &str| Known {
        mode: mode.into(),
        model: model.into(),
        effort: effort.into(),
        ..Known::default()
    };
    let id = session("good", known("free", "nope", "high"));
    let line = Line::open(&id);
    let first = [
        ("note", "Fake has no model 'nope' to choose here."),
        ("you", "how"),
        ("ai", "\"free\" \"small\" \"high\" 1"),
        ("turn", ""),
    ];
    assert_eq!(turn(&id, &line, "how"), pairs(&first));
    assert_eq!(book::get(&id).unwrap().model, "small");
    let model = |m: &str| line.wait_for(&json!({"subtype": "set_model", "model": m}), PATIENT);
    model("big").unwrap();
    assert_eq!(model("broken").unwrap_err().msg, "Fake did not take model 'broken': not today");
    assert_eq!(turn(&id, &line, "how")[1].1, "\"free\" \"big\" \"high\" 2");
    assert_eq!(book::get(&id).unwrap().model, "big");
    line.end();

    // An older program has modes and models beside its options.
    let id = session("plain", known("free", "small", ""));
    let line = Line::open(&id);
    assert_eq!(turn(&id, &line, "how")[1].1, "\"free\" \"small\" \"low\" 1");
    assert_eq!(book::get(&id).unwrap().mode, "free");
    line.end();
}

fn starts() {
    for (case, error, fix) in [
        ("old", "This version of Fake cannot be used from here.", "update"),
        ("out", "Fake is not signed in.", "login"),
        ("dies", "Fake ended: no luck", ""),
        ("none", "Fake is not installed.", "install"),
    ] {
        let id = session(case, Known::default());
        let line = Line::open(&id);
        line.say("hi").unwrap();
        until(case, || line.gone());
        let v = line.json();
        assert_eq!((&v["error"], &v["fix"], &v["lost"]), (&json!(error), &json!(fix), &json!(["hi"])));
        assert!(talk_of(&id).is_empty());
    }
    let id = session("good", Known::default());
    let line = Line::open(&id);
    line.say("signed out").unwrap();
    until("signed out", || line.gone());
    assert_eq!((&line.json()["error"], &line.json()["fix"]), (&json!("Fake is not signed in."), &json!("login")));
}

fn going_on() {
    let before = || Known { talk: "s1".into(), talked: true, ..Known::default() };
    let how = [("you", "how"), ("ai", "\"ask\" \"small\" \"low\" 1"), ("turn", "")];
    for (case, note) in [("good", false), ("load", false), ("gone", true), ("bare", true)] {
        let id = session(case, before());
        let line = Line::open(&id);
        let mut want = pairs(&how);
        if note {
            want.insert(0, ("note".into(), GONE.into()));
        }
        assert_eq!(turn(&id, &line, "how"), want, "{case}");
        line.end();
    }

    // One it cannot get at for now is not given up.
    let id = session("busy", before());
    let line = Line::open(&id);
    line.say("how").unwrap();
    until("busy", || line.gone());
    let v = line.json();
    assert_eq!((&v["error"], &v["lost"]), (&json!("Fake did not start: try again later"), &json!(["how"])));
    assert!(book::get(&id).unwrap().talk == "s1" && talk_of(&id).is_empty());

    // What broke off is not sent again.
    let id = session("good", Known::default());
    let line = Line::open(&id);
    line.say("die").unwrap();
    until("death", || line.gone());
    let line = Line::open(&id);
    turn(&id, &line, "how");
    let broke = "Fake ended while it worked: out of memory. Write to go on.";
    let want = [("you", "die"), ("ai", "so far"), ("bad", broke), ("turn", ""), how[0], how[1], how[2]];
    assert_eq!(talk_of(&id), pairs(&want));
    line.end();
}

fn through_the_commands() {
    let well = |words: &[&str], body: &str| {
        let (code, out) = ask(words, body);
        assert_eq!(code, 0, "{words:?}: {out}");
        out
    };
    let bad = |words: &[&str]| {
        let (code, out) = ask(words, "");
        assert_eq!(code, 1, "{words:?}: {out}");
        out
    };
    well(&["ai", "good", "--default", "--mode=free", "--model=big"], "");
    let opened: Value = serde_json::from_str(&well(&["open", "--model=small"], "how")).unwrap();
    let id = opened["id"].as_str().unwrap();
    until("answer", || talk_of(id).len() == 3);
    assert_eq!(talk_of(id)[1].1, "\"free\" \"small\" \"low\" 1");
    assert_eq!(book::get(id).unwrap().name, "how");
    let now = well(&["set", id, "--effort=high"], "");
    assert_eq!(serde_json::from_str::<Value>(&now).unwrap()["effort"], "high");
    well(&["say", id], "/permissions");
    until("a word only the screen of Claude knows", || {
        direct::live(&book::get(id).unwrap().sid).unwrap()["state"] == "off"
    });
    // The program does not know that word either and has ended: a line starts anew by itself.
    well(&["say", id], "how");
    until("again", || {
        talk_of(id).last().unwrap().0 == "turn" && talk_of(id).iter().filter(|i| i.0 == "turn").count() == 3
    });
    assert!(talk_of(id).iter().rev().nth(1).unwrap().1.starts_with("\"free\" \"small\" \"high\""));
    assert!(direct::to_background(id).unwrap_err().msg.contains("Fake cannot do this here."));
    assert!(bad(&["set", id, "--mode=nope"]).contains("Fake has no mode 'nope'"));
    assert!(
        bad(&["open", "--ai=codex", "--mode=ask"]).contains("--mode default, acceptEdits, auto, bypassPermissions")
    );
    assert!(bad(&["set", id, "--ultracode=on"]).contains("Fake cannot do this here."));
    #[cfg(windows)]
    assert!(bad(&["term", id]).contains("Fake cannot do this here."));
    assert!(bad(&["open", "--ai=good", "--under=x"]).contains("Fake cannot do this here."));
    assert!(bad(&["pick", id, "1"]).contains("Fake asks nothing right now"));
    assert!(bad(&["open", "--ai=nobody"]).contains("no AI 'nobody'"));
    #[cfg(windows)]
    assert!(bad(&["term", "ai-login-good"]).contains("Wisply cannot do this for Fake."));

    // The list of a program that no session used so far.
    let list =
        |case: &str| -> Value { serde_json::from_str(&well(&["commands", &format!("--ai={case}")], "")).unwrap() };
    assert_eq!(list("new"), json!({"commands": [], "models": [], "modes": [], "asking": true}));
    until("list", || list("plain")["asking"].is_null() && list("new")["asking"].is_null());
    let v = list("new");
    assert_eq!(
        v["commands"],
        json!([{"name": "tidy", "about": "Tidies up", "args": "what", "from": "ai", "alias": [], "put": ""}])
    );
    assert_eq!(
        v["models"][1],
        json!({"value": "big", "name": "BIG", "about": "", "efforts": ["low", "high"], "more": false})
    );
    assert_eq!(list("plain")["modes"][1], json!({"value": "free", "name": "Free", "about": ""}));
    list("shy");
    until("what it says once it is answered", || list("shy")["asking"].is_null());
    assert_eq!(list("shy")["commands"][0]["name"], "tidy");
    until("no list", || list("out")["error"].is_string());
    assert_eq!(list("out")["error"], "Fake is not signed in.");
    assert_eq!(list("none")["error"], "Fake is not installed.");
    menu::keep("new", &json!({"commands": [], "models": [], "modes": [{"value": "x"}]})).unwrap();
    assert!(list("new")["commands"][0]["name"] == "tidy" && list("new")["modes"][0]["value"] == "x");
    direct::end(id);
}

fn after_a_restart() {
    let opened: Value = serde_json::from_str(&ask(&["open", "--ai=good"], "long").1).unwrap();
    let id = opened["id"].as_str().unwrap();
    until("words", || direct::last_words(id) == "so far");
    let k = book::get(id).unwrap();
    let mark = direct::mark();
    assert!(direct::works() && sys::alive(k.pid) && k.born > 0);
    // As a new Wisply finds it: the talk open and the process still there.
    direct::sweep();
    until("the end of it", || !sys::alive(k.pid) && !direct::works());
    assert_ne!(direct::mark(), mark);

    let id = session("good", Known::default());
    let file = talks().join(format!("{}.jsonl", book::get(&id).unwrap().sid));
    std::fs::write(&file, "{\"type\":\"user\",\"message\":{\"content\":\"hi\"}}\n{\"type\":\"assis").unwrap();
    direct::sweep();
    direct::sweep();
    let broke = "Wisply was started again while Fake worked here. Write to go on.";
    assert_eq!(talk_of(&id), pairs(&[("you", "hi"), ("note", broke), ("turn", "")]));

    // A note in the middle of a turn is not its end.
    let note = "{\"type\":\"user\",\"message\":{\"content\":\"<local-command-stdout>hm</local-command-stdout>\"}}\n";
    std::fs::write(&file, format!("{{\"type\":\"user\",\"message\":{{\"content\":\"hi\"}}}}\n{note}")).unwrap();
    direct::sweep();
    direct::sweep();
    assert_eq!(talk_of(&id), pairs(&[("you", "hi"), ("note", "hm"), ("note", broke), ("turn", "")]));
    std::fs::write(&file, note).unwrap();
    direct::sweep();
    assert_eq!(talk_of(&id), pairs(&[("note", "hm")]));
}

#[test]
fn a_tool_of_kiro_becomes_one_of_claude() {
    let of = |parts: &[Value]| {
        let mut t = Tool::default();
        parts.iter().for_each(|p| t.merge(p));
        t
    };
    let write = json!({"kind": "edit", "title": "Write", "locations": [{"path": "C:\\x\\a.txt"}], "rawInput": {"path": "a.txt", "text": "hi"}});
    let blank = json!({"content": [{"type": "diff", "path": "file:///c%3A/x/a.txt", "oldText": "", "newText": ""}]});
    let t = of(&[json!({"kind": "edit", "title": "Write"}), write, blank]);
    assert!(t.clear() && !of(&[json!({"kind": "edit", "title": "Write", "rawInput": {}})]).clear());
    assert_eq!(t.calls(), [("Write".to_string(), json!({"file_path": "C:\\x\\a.txt", "content": "hi"}))]);
    let edit = json!({"kind": "edit", "rawInput": {"path": "b", "oldStr": "a", "newStr": "c"}});
    assert_eq!(
        of(&[edit]).calls(),
        [("Edit".to_string(), json!({"file_path": "b", "old_string": "a", "new_string": "c"}))]
    );
    let run = json!({"kind": "execute", "title": "Shell", "rawInput": {"command": "ls", "description": "Lists"},
        "status": "completed", "rawOutput": {"output": "no", "exitCode": 2}});
    let t = of(&[run]);
    assert_eq!(t.calls(), [("Bash".to_string(), json!({"command": "ls", "description": "Lists"}))]);
    assert_eq!(t.result(), ("no", true));
    let own = of(&[json!({"kind": "other", "title": "Ask\nthe web", "status": "in_progress"})]);
    assert_eq!(own.calls(), [("Ask the web".to_string(), json!({}))]);
}

#[test]
fn choices_can_stand_in_groups() {
    let mut offer = Offer::default();
    let groups =
        json!([{"name": "Fast", "options": [{"value": "a", "name": "A"}]}, {"options": [{"value": "b", "name": "B"}]}]);
    offer.take(&json!({"configOptions": [{"id": "model", "currentValue": "a", "options": groups}]}));
    assert_eq!(offer.choices("model").iter().map(|c| c.0).collect::<Vec<_>>(), ["a", "b"]);
    offer.set("model", "b");
    assert!(offer.current("model") == "b" && offer.current("mode").is_empty() && offer.choices("effort").is_empty());
}

/// Three messages to the real Kiro, for a hand to start: `WISPLY_HOME` an own folder, `WISPLY_KIRO_DIR` an empty one.
#[test]
#[ignore = "costs messages of the user"]
fn kiro_for_real() {
    let Some(dir) = std::env::var_os("WISPLY_KIRO_DIR") else { return };
    let dir: PathBuf = Path::new(&dir).components().collect();
    assert!(std::env::var_os("WISPLY_HOME").is_some());
    let wait = |what: &str, most: u64, done: &dyn Fn() -> bool| {
        let t0 = Instant::now();
        while !done() {
            assert!(t0.elapsed() < Duration::from_secs(most), "{what}");
            thread::sleep(LOOK);
        }
        println!("{what}: {:.1} s", t0.elapsed().as_secs_f32());
    };
    let ai: Ai = ais::get("kiro").unwrap();
    assert!(ai.speaks == Speaks::Acp);
    let offer = super::look(&ai, Path::new(&dir)).unwrap();
    let many = |key: &str| offer[key].as_array().unwrap().len();
    println!("offers {} commands, {} models, {} modes", many("commands"), many("models"), many("modes"));
    assert!(many("commands") > 0 && many("models") > 0 && many("modes") > 0);

    let id = session("kiro", Known { dir: dir.display().to_string(), ..Known::default() });
    let line: Arc<Line> = Line::start(&id, |line, input| {
        let k = book::get(&line.id)?;
        let mut peer = Peer::open(line, &k, input)?;
        let run = Run::open(line, &k, &mut peer)?;
        // By itself Kiro asks for nothing.
        let off = json!({"sessionId": run.sid, "configId": "autopilot", "value": "off"});
        assert!(peer.call("session/set_config_option", off, PATIENT, |_, _| {}).is_ok());
        run.work(peer)
    });
    line.say("Create the file hello.txt with the text: hi. Do nothing else and answer with one word.").unwrap();
    wait("first question", 120, &|| line.question().is_some());
    while line.busy() {
        if let Some(q) = line.question() {
            println!("asks {} {} {}", q["title"], q["text"], q["options"]);
            line.answer(q["key"].as_str().unwrap(), &[1], "").unwrap();
        }
        thread::sleep(LOOK);
    }
    println!("{:?}", talk_of(&id));
    assert!(std::fs::read_to_string(dir.join("hello.txt")).unwrap().starts_with("hi"));
    assert!(talk_of(&id).iter().any(|i| i.0 == "tool" && i.1 == "Write"));

    line.say("Count from 1 to 400, one number per line, without any tool.").unwrap();
    wait("first words", 120, &|| line.json()["text"] != "");
    line.halt();
    wait("stop", 11, &|| !line.busy());
    assert!(!line.gone() && talk_of(&id).iter().any(|i| i.1 == "Stopped"), "{:?}", talk_of(&id));
    let pid = line.pid();
    line.end();
    wait("end", 20, &|| line.gone() && !sys::alive(pid));

    let from = talk_of(&id).len();
    let line = Line::open(&id);
    line.say("What is the name of the file you made before? Answer with its name only.").unwrap();
    wait("answer after a new start", 120, &|| !line.busy());
    let last = talk_of(&id).split_off(from);
    println!("{last:?} {}", line.json()["error"]);
    assert!(last[0].0 == "you" && last.iter().any(|i| i.0 == "ai" && i.1.contains("hello.txt")));
    line.end();
    wait("end", 20, &|| line.gone());
}
