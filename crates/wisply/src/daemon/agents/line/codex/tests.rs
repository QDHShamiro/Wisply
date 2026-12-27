use std::io::{BufRead, Write};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use super::super::super::{ais, ais::Ai, chat, direct, transcript::talks};
use super::*;
use crate::daemon::claude::alone;

const HOME: &str = "WISPLY_FAKE_CODEX_HOME";
const CASE: &str = "WISPLY_FAKE_CODEX";
const PATIENT: Duration = Duration::from_secs(20);
const LOOK: Duration = Duration::from_millis(10);

fn test(name: &str) -> [String; 4] {
    let path = module_path!().split_once("::").unwrap().1;
    [format!("{path}::{name}"), "--exact".into(), "--ignored".into(), "--nocapture".into()]
}

fn change(id: &str, path: &str, kind: &str, diff: &str) -> Value {
    json!({"type": "fileChange", "id": id, "status": "inProgress",
        "changes": [{"path": path, "kind": {"type": kind}, "diff": diff}]})
}

/// Codex for the tests: this very program. Its lines are those of a recorded one, cut to what counts.
#[test]
#[ignore = "started by the test below"]
fn the_other_codex() {
    let Ok(case) = std::env::var(CASE) else { return };
    let say = |v: Value| {
        let mut out = std::io::stdout().lock();
        writeln!(out, "{v}").and_then(|()| out.flush()).unwrap();
    };
    let (mut n, mut archived) = (0, case == "archived");
    let (mut turn, mut decided, mut ended) = (String::new(), Value::Null, Vec::new());
    let note = |turn: &str, method: &str, mut p: Value| {
        (p["threadId"], p["turnId"]) = (json!("t1"), json!(turn));
        say(json!({"method": method, "params": p, "emittedAtMs": 1}));
    };
    let item = |turn: &str, done: bool, item: Value| {
        note(turn, if done { "item/completed" } else { "item/started" }, json!({"item": item}));
    };
    let words = |turn: &str, text: &str| {
        item(turn, false, json!({"type": "agentMessage", "id": "m1", "text": "", "phase": "final_answer"}));
        note(turn, "item/agentMessage/delta", json!({"itemId": "m1", "delta": &text[..1]}));
        item(turn, true, json!({"type": "agentMessage", "id": "m1", "text": text, "phase": "final_answer"}));
    };
    let end = |turn: &str, status: &str, error: Value| {
        note(turn, "turn/completed", json!({"turn": {"id": turn, "items": [], "status": status, "error": error}}));
    };
    println!("\nno message");
    if case == "oldest" {
        eprintln!("error: unexpected argument\n\nUsage: x");
        std::process::exit(2);
    }
    if case == "no terminal" {
        eprintln!("Error: stdin is not a terminal");
        std::process::exit(1);
    }
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let m: Value = serde_json::from_str(&line).unwrap();
        assert!(m["jsonrpc"].is_null());
        let p = &m["params"];
        let answer = |result: Value| say(json!({"id": m["id"], "result": result}));
        let refuse = |why: &str| say(json!({"id": m["id"], "error": {"code": -32600, "message": why}}));
        match m["method"].as_str().unwrap_or("") {
            "initialize" if case == "older" => {
                say(json!({"id": m["id"], "error": {"code": -32601, "message": "Method not found"}}));
            }
            "initialize" => answer(json!({"userAgent": "x"})),
            "account/read" if case == "out" => answer(json!({"account": null, "requiresOpenaiAuth": true})),
            "account/read" => answer(json!({"account": {"type": "chatgpt"}, "requiresOpenaiAuth": true})),
            "thread/resume" if case == "gone" => refuse("no rollout found for thread id t0"),
            "thread/resume" if case == "open" => refuse("thread t1 already has an active writer"),
            "thread/resume" if archived => refuse("session t1 is archived"),
            "thread/unarchive" => {
                archived = false;
                answer(json!({}));
            }
            "thread/start" | "thread/resume" => {
                answer(json!({"thread": {"id": "t1"}, "model": "gpt-luna", "reasoningEffort": null}));
            }
            "model/list" => answer(json!({"data": [{"id": "l", "model": "gpt-luna", "displayName": "Luna",
                "description": "Small", "hidden": false, "supportedReasoningEfforts": [{"reasoningEffort": "low"}]}]})),
            "skills/list" => answer(json!({"data": [{"skills": [
                {"name": "pdf", "description": "Reads\nPDFs", "enabled": true},
                {"name": "old", "description": "x", "enabled": false}]}]})),
            "thread/compact/start" => {
                (n, turn) = (n + 1, format!("u{}", n + 1));
                answer(json!({}));
                note(&turn, "turn/started", json!({"turn": {"id": turn}}));
                item(&turn, false, json!({"type": "contextCompaction", "id": "c1"}));
                item(&turn, true, json!({"type": "contextCompaction", "id": "c1"}));
                end(&turn, "completed", Value::Null);
            }
            "turn/start" => {
                (n, turn) = (n + 1, format!("u{}", n + 1));
                answer(json!({"turn": {"id": turn, "status": "inProgress"}}));
                note(&turn, "turn/started", json!({"turn": {"id": turn}}));
                let user = json!({"type": "userMessage", "id": "i1", "clientId": p["clientUserMessageId"]});
                item(&turn, false, user.clone());
                item(&turn, true, user);
                match p["input"][0]["text"].as_str().unwrap() {
                    "hi" => {
                        let thought = |parts: Value| json!({"type": "reasoning", "id": "r1", "summary": parts});
                        item(&turn, false, thought(json!([])));
                        for (n, part) in ["**One**", "**Two**"].into_iter().enumerate() {
                            note(&turn, "item/reasoning/summaryPartAdded", json!({"summaryIndex": n}));
                            note(&turn, "item/reasoning/summaryTextDelta", json!({"delta": part, "summaryIndex": n}));
                        }
                        item(&turn, true, thought(json!(["**One**", "**Two**"])));
                        words(&turn, "Hello");
                        // One of a helper: not for this talk.
                        say(json!({"method": "item/agentMessage/delta",
                            "params": {"threadId": "t2", "turnId": turn, "delta": "helper"}}));
                        note(
                            &turn,
                            "thread/tokenUsage/updated",
                            json!({"tokenUsage":
                            {"last": {"inputTokens": 22438, "outputTokens": 288}}}),
                        );
                        say(json!({"method": "thread/name/updated",
                            "params": {"threadId": "t1", "threadName": "A greeting"}}));
                        end(&turn, "completed", Value::Null);
                    }
                    "how" => {
                        let mut p = p.clone();
                        p["ended"] = json!(ended);
                        words(&turn, &p.to_string());
                        end(&turn, "completed", Value::Null);
                    }
                    "run" => {
                        let run = json!({"type": "commandExecution", "id": "e1", "command": "bash -lc 'ls -a'",
                            "status": "inProgress", "commandActions": [{"type": "unknown", "command": "ls -a"}]});
                        item(&turn, false, run);
                        say(json!({"method": "item/commandExecution/requestApproval", "id": 0, "params":
                            {"threadId": "t1", "turnId": turn, "itemId": "e1", "command": "bash -lc 'ls -a'",
                            "reason": if n == 1 { json!("May I look?") } else { json!(null) }}}));
                    }
                    "edit" => {
                        item(&turn, false, change("e2", "a.txt", "update", "@@ -1,2 +1,2 @@\n-old\n+new\n same\n"));
                        say(json!({"method": "item/fileChange/requestApproval", "id": 1, "params":
                            {"threadId": "t1", "turnId": turn, "itemId": "e2", "reason": null}}));
                    }
                    word @ ("helper" | "helper left" | "blind") => {
                        let of = |more: Value| {
                            let mut p = json!({"threadId": "t2", "turnId": "v1"});
                            p.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
                            p
                        };
                        if word != "blind" {
                            let item = change("h1", "b.txt", "add", "x\n");
                            say(json!({"method": "item/started", "params": of(json!({"item": item}))}));
                        }
                        let id = if word == "helper left" { 6 } else { 5 };
                        let why = if word == "helper" { json!("It is new") } else { Value::Null };
                        say(json!({"method": "item/fileChange/requestApproval", "id": id,
                            "params": of(json!({"itemId": if word == "blind" { "h9" } else { "h1" }, "reason": why}))}));
                        if word == "helper left" {
                            end(&turn, "completed", Value::Null);
                        }
                    }
                    "ask" => say(json!({"method": "item/tool/requestUserInput", "id": 2, "params":
                        {"threadId": "t1", "turnId": turn, "itemId": "q1", "questions": [{"id": "color",
                        "header": "Color", "question": "Which one?", "options": [{"label": "Red", "description": ""},
                        {"label": "Blue", "description": "Like the sky"}]}]}})),
                    "tool" => {
                        say(json!({"method": "attestation/generate", "id": 8, "params": {}}));
                        say(json!({"method": "mcpServer/elicitation/request", "id": 3, "params": {"threadId": "t1",
                            "serverName": "notes", "mode": "form", "message": "Allow notes to write?",
                            "requestedSchema": {"type": "object", "properties": {}},
                            "_meta": {"persist": ["session", "always"]}}}));
                    }
                    "plan" => {
                        note(
                            &turn,
                            "turn/plan/updated",
                            json!({"plan": [{"step": "Look", "status": "completed"},
                            {"step": "Build", "status": "inProgress"}, {"step": "Test", "status": "pending"}]}),
                        );
                        end(&turn, "completed", Value::Null);
                    }
                    "fail" => {
                        note(&turn, "error", json!({"willRetry": true, "error": {"message": "Reconnecting... 2/5"}}));
                    }
                    "limit" => {
                        let why =
                            json!({"message": "You've hit your usage limit.", "codexErrorInfo": "usageLimitExceeded"});
                        end(&turn, "failed", why);
                    }
                    "out" => end(&turn, "failed", json!({"message": "401", "codexErrorInfo": "unauthorized"})),
                    "long" => item(
                        &turn,
                        false,
                        json!({"type": "commandExecution", "id": "e9", "command": "sleep 9", "processId": "87",
                        "status": "inProgress", "commandActions": []}),
                    ),
                    _ => {
                        words(&turn, "ok");
                        end(&turn, "completed", Value::Null);
                    }
                }
            }
            "turn/steer" if p["input"][0]["text"] == "refuse" => refuse("cannot steer a review turn"),
            "turn/steer" => {
                assert_eq!(p["expectedTurnId"], turn.as_str());
                answer(json!({"turnId": turn}));
                if p["input"][0]["text"] != "unread" {
                    let user = json!({"type": "userMessage", "id": "i2", "clientId": p["clientUserMessageId"]});
                    item(&turn, false, user);
                    words(&turn, "seen");
                }
                if p["input"][0]["text"] == "finish" {
                    end(&turn, "completed", Value::Null);
                }
            }
            "thread/backgroundTerminals/terminate" => {
                ended.push(p["processId"].clone());
                answer(json!({"terminated": true}));
            }
            "turn/interrupt" => {
                assert_eq!(p["turnId"], turn.as_str());
                answer(json!({}));
                end(&turn, "interrupted", Value::Null);
            }
            "" if m["id"] == 8 => decided = m["error"]["code"].clone(),
            "" if m["id"] == 6 => ended.push(m["result"]["decision"].clone()),
            "" => {
                say(json!({"method": "serverRequest/resolved", "params": {"threadId": "t1", "requestId": m["id"]}}));
                match m["id"].as_i64() {
                    Some(0) => {
                        let no = m["result"]["decision"] == "decline";
                        let done = json!({"type": "commandExecution", "id": "e1", "command": "bash -lc 'ls -a'",
                            "status": if no { "declined" } else { "completed" }, "exitCode": if no { json!(null) } else { json!(0) },
                            "aggregatedOutput": if no { json!(null) } else { m["result"]["decision"].clone() }});
                        item(&turn, true, done);
                    }
                    Some(1) => {
                        let mut done = change("e2", "a.txt", "update", "@@ -1,2 +1,2 @@\n-old\n+new\n same\n");
                        done["status"] = json!("completed");
                        item(&turn, true, done);
                    }
                    _ => words(&turn, &format!("{}{}", m["result"], if decided.is_null() { "" } else { "refused" })),
                }
                end(&turn, "completed", Value::Null);
            }
            _ => {}
        }
    }
}

fn session(talk: &str) -> String {
    let dir = std::env::temp_dir().display().to_string();
    let k = Known {
        sid: direct::uuid(),
        dir,
        ai: ID.into(),
        talk: talk.into(),
        talked: !talk.is_empty(),
        ..Known::default()
    };
    book::add(k)
}

fn start(id: &str, case: &'static str) -> Arc<Line> {
    let none = String::new;
    let ai = Ai {
        exe: std::env::current_exe().unwrap().display().to_string(),
        args: test("the_other_codex").to_vec(),
        env: vec![(CASE.into(), case.into())],
        login: none(),
        ..ais::get(ID).unwrap()
    };
    Line::start(id, move |line, input| {
        let k = book::get(&line.id)?;
        talk(line, &k, Peer::start(&ai, Path::new(&k.dir), files(&line.id).1, Some(input))?)
    })
}

#[track_caller]
fn until(what: &str, wait: Duration, done: impl Fn() -> bool) {
    let t0 = Instant::now();
    while !done() {
        assert!(t0.elapsed() < wait, "{what}");
        thread::sleep(LOOK);
    }
}

fn items(id: &str) -> Vec<Value> {
    let file = talks().join(format!("{}.jsonl", book::get(id).unwrap().sid));
    chat::before(&file, None).map(|v| v["items"].as_array().unwrap().clone()).unwrap_or_default()
}

/// What a message brought into the talk.
#[track_caller]
fn turn(id: &str, line: &Line, words: &str) -> Vec<(String, String)> {
    let before = items(id).len();
    line.say(words).unwrap();
    until(words, PATIENT, || !line.busy() || line.question().is_some());
    brief(&items(id)[before..])
}

fn brief(items: &[Value]) -> Vec<(String, String)> {
    let word = |i: &Value| {
        if i["k"] == "tool" { format!("{}: {}", text(&i["name"]), text(&i["what"])) } else { text(&i["text"]) }
    };
    items.iter().map(|i| (text(&i["k"]), word(i))).collect()
}

fn pairs(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(k, t)| (k.to_string(), t.to_string())).collect()
}

fn pick(line: &Line, n: usize) {
    let key = text(&line.question().unwrap()["key"]);
    line.answer(&key, &[n], "").unwrap();
    until("the turn after the answer", PATIENT, || !line.busy());
}

/// The home holds for a whole process, so these get one of their own.
#[test]
fn codex_on_the_line() {
    let dir = std::env::temp_dir().join(format!("wisply-agents-codex-{}", std::process::id()));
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
    turns();
    questions();
    messages_in_a_turn();
    starts();
}

fn turns() {
    let id = session("");
    let line = start(&id, "good");
    book::change(&id, |k| k.name = "hi".into());
    let first = [("you", "hi"), ("think", "**One**\n\n**Two**"), ("ai", "Hello"), ("turn", "")];
    assert_eq!(turn(&id, &line, "hi"), pairs(&first));
    let k = book::get(&id).unwrap();
    assert_eq!((k.talk.as_str(), k.used, k.name.as_str(), k.talked), ("t1", 22438, "A greeting", true));

    let offer = std::fs::read_to_string(wisply_proto::home().join("agents/ais/codex.json")).unwrap();
    let offer: Value = serde_json::from_str(&offer).unwrap();
    let names: Vec<&Value> = list(&offer["commands"]).map(|c| &c["name"]).collect();
    assert_eq!(names, ["compact", "pdf"]);
    assert_eq!((&offer["commands"][1]["put"], &offer["commands"][1]["about"]), (&json!("$pdf"), &json!("Reads PDFs")));
    assert_eq!(
        offer["models"][0],
        json!({"value": "gpt-luna", "name": "Luna", "about": "Small", "efforts": ["low"], "more": false})
    );

    let said = |line: &Line| -> Value { serde_json::from_str(&turn(&id, line, "how")[1].1).unwrap() };
    let v = said(&line);
    assert!(v["model"].is_null() && v["effort"].is_null() && v["summary"] == "auto", "{v}");
    assert_eq!((&v["approvalPolicy"], &v["sandboxPolicy"]), (&json!("untrusted"), &json!({"type": "workspaceWrite"})));
    for order in [
        json!({"subtype": "set_model", "model": "gpt-sol"}),
        json!({"subtype": "apply_flag_settings", "settings": {"effortLevel": "high"}}),
        json!({"subtype": "set_permission_mode", "mode": "auto"}),
    ] {
        line.wait_for(&order, PATIENT).unwrap();
    }
    let v = said(&line);
    assert_eq!(
        (&v["model"], &v["effort"], &v["approvalsReviewer"]),
        (&json!("gpt-sol"), &json!("high"), &json!("auto_review"))
    );
    assert_eq!(v["sandboxPolicy"]["type"], "workspaceWrite");
    let ultra = json!({"subtype": "apply_flag_settings", "settings": {"ultracode": true}});
    assert_eq!(line.wait_for(&ultra, PATIENT).unwrap_err().msg, "Codex cannot do this here.");

    let shorter = [("you", "/compact"), ("note", "Codex shortened the talk above to keep going"), ("turn", "")];
    assert_eq!(turn(&id, &line, "/compact"), pairs(&shorter));
    turn(&id, &line, "plan");
    let steps = talks().join(format!("{}.plan.json", k.sid));
    let steps: Value = serde_json::from_str(&std::fs::read_to_string(steps).unwrap()).unwrap();
    assert_eq!((&steps[1]["name"], &steps[1]["state"]), (&json!("Build"), &json!("in_progress")));
    assert_eq!(turn(&id, &line, "limit")[1..], pairs(&[("bad", "You've hit your usage limit."), ("turn", "")]));
    line.end();
    until("rest", PATIENT, || line.gone());
    assert_eq!(line.json()["error"], "");

    // Signed out: it ends, so that the next start sees the new sign-in, and what waited goes back.
    let line = start(&id, "good");
    line.say("out").unwrap();
    line.say("/compact").unwrap();
    until("signed out", PATIENT, || line.gone());
    assert_eq!(brief(&items(&id)).iter().rev().nth(1).unwrap().1, "Codex is not signed in.");
    let v = line.json();
    assert_eq!((&v["error"], &v["fix"]), (&json!("Codex is not signed in."), &json!("login")));
    assert_eq!(v["lost"], json!(["/compact"]));
}

fn questions() {
    let id = session("");
    let line = start(&id, "good");
    turn(&id, &line, "run");
    let q = line.question().unwrap();
    assert_eq!(
        (&q["title"], &q["text"], &q["item"]["more"]),
        (&json!("Bash"), &json!("May I look?"), &json!("bash -lc 'ls -a'"))
    );
    pick(&line, 1);
    let run = [("you", "run"), ("tool", "Bash: ls -a"), ("out", "accept"), ("turn", "")];
    assert_eq!(brief(&items(&id)), pairs(&run));
    turn(&id, &line, "run");
    let q = line.question().unwrap();
    assert_eq!((&q["text"], &q["item"]["more"]), (&json!("ls -a"), &json!("bash -lc 'ls -a'")));
    let last = list(&q["options"]).count();
    pick(&line, last);
    let out = items(&id).into_iter().rfind(|i| i["k"] == "out").unwrap();
    assert!(out["text"] == "declined" && out["bad"] == true, "{out}");

    turn(&id, &line, "edit");
    let q = line.question().unwrap();
    assert_eq!(
        (&q["title"], &q["item"]["old"], &q["item"]["new"]),
        (&json!("Edit"), &json!("old\nsame"), &json!("new\nsame"))
    );
    pick(&line, 1);
    let edit = items(&id).into_iter().rfind(|i| i["name"] == "Edit").unwrap();
    assert_eq!((&edit["old"], &edit["new"]), (&json!("old\nsame"), &json!("new\nsame")));

    turn(&id, &line, "ask");
    let q = line.question().unwrap();
    assert_eq!(
        (&q["kind"], &q["text"], &q["hints"][1]),
        (&json!("question"), &json!("Which one?"), &json!("Like the sky"))
    );
    pick(&line, 2);
    let talk = brief(&items(&id));
    assert_eq!(
        talk[talk.len() - 3..],
        pairs(&[
            ("out", r#""Which one?"="Blue""#),
            ("ai", r#"{"answers":{"color":{"answers":["Blue"]}}}"#),
            ("turn", "")
        ])
    );

    turn(&id, &line, "tool");
    assert_eq!(line.question().unwrap()["title"], "notes");
    pick(&line, 1);
    let talk = brief(&items(&id));
    assert!(talk[talk.len() - 2].1.contains(r#""action":"accept""#) && talk[talk.len() - 2].1.ends_with("refused"));

    // One of its helpers asks: what for has to stand there as well.
    for (word, about, more) in
        [("helper", "b.txt, It is new", "b.txt\nx\n"), ("blind", "Codex did not say which files", "")]
    {
        turn(&id, &line, word);
        let q = line.question().unwrap();
        assert_eq!((&q["title"], &q["text"], &q["item"]["more"]), (&json!("Edit"), &json!(about), &json!(more)));
        pick(&line, 1);
        assert!(brief(&items(&id)).iter().rev().nth(1).unwrap().1.contains(r#""decision":"accept""#));
    }
    // It is answered when the turn is over before the user said anything.
    line.say("helper left").unwrap();
    until("the turn with an open question", PATIENT, || !line.busy());
    assert!(line.question().is_none());
    let how = turn(&id, &line, "how").swap_remove(1).1;
    assert!(how.contains(r#""ended":["decline"]"#), "{how}");
    line.end();
}

fn messages_in_a_turn() {
    let id = session("");
    let line = start(&id, "good");
    let go = |words: &str| {
        line.say(words).unwrap();
        until(words, PATIENT, || brief(&items(&id)).last().is_some_and(|(k, _)| k == "tool"));
    };
    let from = |n: usize| brief(&items(&id)[n..]);
    go("long");
    line.say("more").unwrap();
    until("read in the turn", PATIENT, || from(0).last().unwrap().1 == "seen");
    assert!(line.busy() && line.json()["next"] == json!([]));
    // One the turn does not take waits for its end, and so does all behind it.
    line.say("refuse").unwrap();
    thread::sleep(Duration::from_millis(300));
    line.say("later").unwrap();
    until("both wait", PATIENT, || line.json()["next"] == json!(["refuse", "later"]));
    line.back("later").unwrap();
    line.say("last").unwrap();
    line.halt();
    until("stop", PATIENT, || !line.busy());
    let want = [
        ("you", "long"),
        ("tool", "Bash: sleep 9"),
        ("you", "more"),
        ("ai", "seen"),
        ("out", ""),
        ("note", "Stopped"),
        ("turn", ""),
    ];
    assert_eq!(from(0), pairs(&want));
    assert_eq!(line.json()["lost"], json!(["refuse", "last"]));
    // The command that ran was ended with it, by its number.
    let how = turn(&id, &line, "how").swap_remove(1).1;
    assert!(how.contains(r#""ended":["87"]"#), "{how}");

    // Without a stop it goes out by itself.
    let n = items(&id).len();
    go("long");
    line.say("refuse").unwrap();
    until("it waits", PATIENT, || line.json()["next"] == json!(["refuse"]));
    thread::sleep(Duration::from_millis(300));
    line.say("finish").unwrap();
    line.halt();
    until("stop", PATIENT, || !line.busy());
    go("long");
    line.say("finish").unwrap();
    until("end", PATIENT, || !line.busy());
    assert_eq!(from(n + 5)[2..], pairs(&[("you", "finish"), ("ai", "seen"), ("out", ""), ("turn", "")]));

    // A lost connection shows, and a stop right behind the message waits for the id of its turn.
    line.say("fail").unwrap();
    until("retry", PATIENT, || line.json()["doing"] == "retry 2/5");
    line.halt();
    until("stop", PATIENT, || !line.busy());
    line.say("long").unwrap();
    line.halt();
    until("early stop", PATIENT, || !line.busy());
    assert_eq!(line.json()["error"], "");
    line.cut();
}

fn starts() {
    for (case, error, fix) in [
        ("out", "Codex is not signed in.", "login"),
        ("open", "This talk is open in another Codex. Close it there first.", ""),
        ("older", "This version of Codex cannot be used from here.", "update"),
        ("oldest", "This version of Codex cannot be used from here.", "update"),
        ("no terminal", "This version of Codex cannot be used from here.", "update"),
    ] {
        let id = session("t0");
        let line = start(&id, case);
        line.say("hi").unwrap();
        until(case, PATIENT, || line.gone());
        let v = line.json();
        assert_eq!((&v["error"], &v["fix"], &v["lost"]), (&json!(error), &json!(fix), &json!(["hi"])));
    }
    let gone = "Codex no longer has the earlier talk. It starts anew and does not know what stands above.";
    for (case, want) in [
        ("gone", vec![("note", gone), ("you", "x"), ("ai", "ok"), ("turn", "")]),
        ("archived", vec![("you", "x"), ("ai", "ok"), ("turn", "")]),
    ] {
        let id = session("t0");
        let line = start(&id, case);
        assert_eq!(turn(&id, &line, "x"), pairs(&want), "{case}");
        line.end();
        until(case, PATIENT, || line.gone());
    }
}

#[test]
fn an_item_becomes_the_tool_claude_has_for_it() {
    let one = |item: Value| tools_of(&item, "/work").remove(0);
    let new = one(change("e1", "a/b.txt", "add", "x\n"));
    assert_eq!((new.0.as_str(), new.1.as_str(), &new.2["content"]), ("e1:0", "Write", &json!("x\n")));
    let path = Path::new("/work").join("a/b.txt").display().to_string();
    assert_eq!(new.2["file_path"], path);
    let gone = one(change("e1", "/other/c", "delete", "x\n"));
    assert_eq!((gone.1.as_str(), &gone.2["old_string"], &gone.2["new_string"]), ("Edit", &json!("x\n"), &json!("")));
    let web = json!({"type": "webSearch", "id": "w", "query": "tea", "action": {"type": "search", "query": "tea"}});
    assert_eq!(one(web).1, "WebSearch");
    let page =
        json!({"type": "webSearch", "id": "w", "query": "", "action": {"type": "openPage", "url": "https://x.y"}});
    assert_eq!(one(page).2["url"], "https://x.y");
    assert!(tools_of(&json!({"type": "sleep", "id": "s", "durationMs": 5}), "/work").is_empty());

    let bad = json!({"type": "commandExecution", "status": "failed", "exitCode": 3, "aggregatedOutput": ""});
    assert_eq!(outcome(&bad), ("Exit code 3".into(), true));
    let mcp =
        json!({"type": "mcpToolCall", "status": "completed", "result": {"content": [{"type": "text", "text": "42"}]}});
    assert_eq!(outcome(&mcp), ("42".into(), false));
}

#[test]
fn a_diff_has_two_sides() {
    let diff = "--- a\n+++ b\n@@ -1,2 +1,2 @@\n-a\n+b\n c\n@@ -9 +9 @@\n---x\n+\n\\ No newline at end of file\n\n\nMoved to: d";
    assert_eq!(sides(diff), ("a\nc\n…\n--x".into(), "b\nc\n…\n".into()));
}

const REAL: &str = "WISPLY_REAL_CODEX";
const LONG: Duration = Duration::from_mins(4);

/// Says yes to every question until it rests, and tells what came.
fn rest(id: &str, line: &Line, what: &str) {
    until(what, LONG, || {
        if let Some(q) = line.question() {
            println!("question {q}");
            line.answer(&text(&q["key"]), &[1], "").unwrap();
        }
        !line.busy()
    });
    println!("{what}: {:#?} error {}", brief(&items(id)), line.json()["error"]);
}

/// Three short messages to the real one, in the folder that is named: it costs a little of the plan.
#[test]
#[ignore = "talks to the real Codex: set WISPLY_HOME and WISPLY_REAL_CODEX to empty folders"]
fn the_real_codex() {
    let Ok(dir) = std::env::var(REAL) else { return };
    let offer = look(&ais::get(ID).unwrap(), Path::new(&dir)).unwrap();
    println!("models {}", offer["models"]);
    let k = Known { sid: direct::uuid(), dir: dir.clone(), ai: ID.into(), effort: "low".into(), ..Known::default() };
    let id = book::add(k);
    let line = Line::start(&id, |line, input| run(line, &book::get(&line.id)?, input));
    line.say("Run exactly this command once: Start-Sleep -Seconds 12; echo ready. Then say done.").unwrap();
    until("leave to run it", LONG, || line.question().is_some());
    line.answer(&text(&line.question().unwrap()["key"]), &[1], "").unwrap();
    until("the answer went", LONG, || line.question().is_none());
    line.say("Also end your last answer with the word BANANA.").unwrap();
    rest(&id, &line, "two messages in one turn");
    assert_eq!(items(&id).iter().filter(|i| i["k"] == "turn").count(), 1);

    let model = text(&list(&offer["models"]).last().unwrap()["value"]);
    line.wait_for(&json!({"subtype": "set_model", "model": model}), PATIENT).unwrap();
    line.wait_for(&json!({"subtype": "set_permission_mode", "mode": "acceptEdits"}), PATIENT).unwrap();
    let tea = Path::new(&dir).join("tea.txt");
    std::fs::write(&tea, "green\nblack\nwhite\n").unwrap();
    line.say("In tea.txt change black to red with your patch tool. Say nothing else than ok.").unwrap();
    rest(&id, &line, "an edit");
    let edit = items(&id).into_iter().rfind(|i| i["name"] == "Edit").unwrap();
    assert_eq!((&edit["old"], &edit["new"]), (&json!("green\nblack\nwhite"), &json!("green\nred\nwhite")));
    assert!(std::fs::read_to_string(tea).unwrap().contains("red"));
    line.end();
    until("the end", PATIENT, || line.gone());
}

/// One more, in the home and the folder the test above left: a new start goes on, and a stop ends a command.
#[test]
#[ignore = "talks to the real Codex, after the test above"]
fn the_real_codex_goes_on() {
    let Ok(dir) = std::env::var(REAL) else { return };
    let id = book::book(|b| b.keys().next().cloned()).unwrap();
    let talk = book::get(&id).unwrap().talk;
    let line = Line::start(&id, |line, input| run(line, &book::get(&line.id)?, input));
    line.wait_for(&json!({"subtype": "set_permission_mode", "mode": "bypassPermissions"}), LONG).unwrap();
    let before = items(&id).len();
    line.say("Run exactly this command once: Start-Sleep -Seconds 25; Set-Content late.txt x").unwrap();
    let runs = |i: &Value| i["k"] == "tool" && text(&i["what"]).contains("late.txt");
    until("a command that runs", LONG, || items(&id)[before..].iter().any(runs));
    thread::sleep(Duration::from_secs(4));
    line.halt();
    rest(&id, &line, "a stop");
    thread::sleep(Duration::from_secs(30));
    // A thread it could not go on with would be another one now.
    assert_eq!(book::get(&id).unwrap().talk, talk);
    assert!(!Path::new(&dir).join("late.txt").exists());
    line.end();
    until("the end", PATIENT, || line.gone());
}
