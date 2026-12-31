use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;

use super::find::Way;
use super::*;

const FAKE: &str = "WISPLY_FAKE_MCP";

/// A small MCP server: this test program itself, started once more with `FAKE` set. Without it the test does nothing.
#[test]
fn fake_server() {
    if std::env::var_os(FAKE).is_none() {
        return;
    }
    let tools = json!([
        {"name": "get_user", "description": "Looks up a user.", "inputSchema": {"type": "object", "required": ["id"],
            "properties": {"id": {"type": "string"}, "short": {"type": "boolean"}}}},
        {"name": "drop_user", "description": "Deletes a user."},
        {"name": "read_picture", "annotations": {"readOnlyHint": true}},
        {"name": "read_nothing", "description": "Never answers."},
        {"name": "read_end", "description": "Ends the server."},
        {"name": "read_last", "description": "Answers and ends the server."}
    ]);
    println!("a line that is no message");
    for line in std::io::stdin().lines() {
        let m: Value = serde_json::from_str(&line.unwrap()).unwrap();
        let Some(id) = m.get("id") else { continue };
        let args = &m["params"]["arguments"];
        let text = |text: String| json!({"content": [{"type": "text", "text": text}]});
        let result = match (m["method"].as_str().unwrap(), m["params"]["name"].as_str().unwrap_or("")) {
            ("initialize", _) => json!({"protocolVersion": "2025-06-18", "instructions": "Users live here."}),
            ("tools/list", _) => json!({"tools": tools}),
            (_, "get_user") if args["id"] == "nobody" => {
                json!({"isError": true, "content": [{"type": "text", "text": "no such user"}]})
            }
            (_, "get_user") => text(json!({"id": args["id"], "short": args["short"]}).to_string()),
            (_, "drop_user" | "read_last") => text("gone".into()),
            (_, "read_picture") => {
                json!({"content": [{"type": "image", "mimeType": "image/png", "data": STANDARD.encode("png")}]})
            }
            (_, "read_nothing") => continue,
            _ => std::process::exit(0),
        };
        println!("{}", json!({"jsonrpc": "2.0", "id": id, "result": result}));
        if m["params"]["name"] == "read_last" {
            return;
        }
    }
}

fn folder(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("wisply-servers-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("work")).unwrap();
    dir
}

fn put(path: PathBuf, v: &Value) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, v.to_string()).unwrap();
}

fn places(dir: &Path) -> Places {
    Places {
        claude: dir.join(".claude"),
        state: dir.join(".claude.json"),
        managed: dir.join("managed.json"),
        others: dir.to_path_buf(),
        cwd: dir.join("work"),
    }
}

fn fake(name: &str, project: &Value, allow: &str, yes: bool) -> (PathBuf, Fleet) {
    let dir = folder(name);
    let args = ["--exact", "codemode::servers::tests::fake_server", "--nocapture"];
    let spec = json!({"command": std::env::current_exe().unwrap(), "args": args, "env": {FAKE: "1"}});
    let work = files::shown(&dir.join("work"));
    put(dir.join(".claude.json"), &json!({"mcpServers": {"My-Users": spec}, "projects": {work: project}}));
    let fleet = Fleet::new(&dir.join("home"), &places(&dir), Rules::default(), allowed(allow), yes);
    (dir, fleet)
}

fn ask(fleet: &Fleet, v: &Value, time: Duration) -> Result<Value, String> {
    match fleet.run(v, Instant::now() + time, &AtomicBool::new(false)) {
        Ok((text, _)) => Ok(serde_json::from_str(&text).unwrap()),
        Err(Stop::Fail(text)) => Err(text),
        Err(Stop::Halt(gate)) => Err(format!("HALT {}", gate.stop().unwrap().replace('\0', " -> "))),
    }
}

fn call(fleet: &Fleet, tool: &str, given: &Value) -> Result<Value, String> {
    ask(fleet, &json!({"server": "myUsers", "tool": tool, "given": given}), Duration::from_secs(30))
}

#[test]
fn a_script_calls_the_tools_of_a_server() {
    let (dir, fleet) = fake("calls", &json!({}), "", false);
    let time = Duration::from_secs(30);
    let list = ask(&fleet, &json!({"server": "my_users", "tool": ""}), time).unwrap();
    let list = list["text"].as_str().unwrap();
    assert!(list.starts_with("My-Users: 6 tools, called as await mcp.My_Users.<tool>({...})\nUsers live here.\n"));
    assert!(list.contains("\nget_user({id: string, short?: boolean})  Looks up a user.\n"), "{list}");
    let found = ask(&fleet, &json!({"words": "look up user"}), time).unwrap();
    assert!(found["text"].as_str().unwrap().starts_with("mcp.My_Users.get_user({id"), "{found}");
    assert_eq!(call(&fleet, "getUser", &json!(["7", true])).unwrap()["data"], json!({"id": "7", "short": true}));
    let wrong = "id is missing\nget_user({id: string, short?: boolean})";
    assert_eq!(call(&fleet, "get_user", &json!([{"short": true}])), Err(wrong.into()));
    let nobody = call(&fleet, "get_user", &json!(["nobody"])).unwrap_err();
    assert!(nobody.starts_with("no such user\nget_user("), "{nobody}");
    let unknown = call(&fleet, "find_user", &json!([])).unwrap_err();
    assert!(unknown.starts_with("My-Users has no tool find_user, it has: "), "{unknown}");
    let picture = call(&fleet, "read_picture", &json!([])).unwrap();
    assert_eq!(fs::read_to_string(picture["files"][0].as_str().unwrap()).unwrap(), "png");
    assert!(ask(&fleet, &json!({"server": "other"}), time).unwrap_err().contains("there are: My-Users"));
    fleet.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_call_without_an_answer_ends_in_time_and_a_dead_server_starts_again() {
    let (dir, fleet) = fake("slow", &json!({}), "", false);
    assert!(call(&fleet, "get_user", &json!(["1"])).is_ok());
    let slow = json!({"server": "myUsers", "tool": "read_nothing", "given": []});
    let started = Instant::now();
    assert_eq!(ask(&fleet, &slow, Duration::from_millis(300)), Err("My-Users.read_nothing: no answer in time".into()));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(call(&fleet, "read_end", &json!([])).unwrap_err().contains("the server has ended"));
    assert!(call(&fleet, "get_user", &json!(["1"])).is_ok());
    assert_eq!(call(&fleet, "read_last", &json!([])).unwrap()["text"], "gone");
    let ended = || locked(&fleet.slots[0]).link.as_ref().is_some_and(|link| link.ended());
    while !ended() && started.elapsed() < Duration::from_secs(20) {
        thread::sleep(Duration::from_millis(10));
    }
    assert!(ended());
    assert!(call(&fleet, "get_user", &json!(["1"])).is_ok(), "one that ended between two calls costs no call");
    fleet.close();
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn files_that_come_at_the_same_time_all_stay() {
    let (dir, fleet) = fake("files", &json!({}), "", false);
    let tool = "a_picture_of_everything_that_is_on_the_screen";
    let save = |n: usize| {
        let picture = json!({"type": "image", "mimeType": "image/png", "data": STANDARD.encode(n.to_string())});
        fleet.result(tool, &json!({"content": [picture]})).unwrap()["files"][0].as_str().unwrap().to_string()
    };
    let paths: Vec<String> = thread::scope(|s| {
        let all: Vec<_> = (0..24).map(|n| s.spawn(move || save(n))).collect();
        all.into_iter().map(|t| t.join().unwrap()).collect()
    });
    for (n, path) in paths.iter().enumerate() {
        assert_eq!(fs::read_to_string(path).unwrap(), n.to_string());
    }
    let lines = json!({"content": [{"type": "image", "mimeType": "image/png", "data": "cG\n5n\n"}, {"data": "?"}]});
    let out = fleet.result(tool, &lines).unwrap();
    assert_eq!(fs::read_to_string(out["files"][0].as_str().unwrap()).unwrap(), "png");
    assert_eq!(out["text"], format!("({tool} sent a file that could not be saved)"));
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn what_changes_something_asks_first_and_a_server_that_is_off_too() {
    let (dir, fleet) = fake("asks", &json!({}), "", false);
    let halt = call(&fleet, "drop_user", &json!([])).unwrap_err();
    assert!(halt.starts_with("HALT the tool My-Users.drop_user needs the user's ok first (it may change"), "{halt}");
    assert_ne!(fleet.scan("await mcp.my_users.dropUser()"), Gate::Pass);
    assert_eq!(fleet.scan("await mcp.my_users.get_user('1'); await mcp.nobody.x()"), Gate::Pass);
    fleet.close();
    fs::remove_dir_all(dir).unwrap();

    let off = json!({"disabledMcpServers": ["My-Users"]});
    let (dir, fleet) = fake("off", &off, "", false);
    assert!(call(&fleet, "get_user", &json!(["1"])).unwrap_err().starts_with("HALT the MCP server My-Users needs"));
    assert_ne!(fleet.scan("await mcp[\"My-Users\"].get_user('1')"), Gate::Pass);
    fs::remove_dir_all(dir).unwrap();

    for (name, allow, yes) in [("listed", "my-users.drop*", false), ("yes", "", true)] {
        let (dir, fleet) = fake(name, &off, allow, yes);
        assert_eq!(call(&fleet, "drop_user", &json!([])).unwrap()["text"], "gone", "{name}");
        assert_eq!(call(&fleet, "get_user", &json!(["1"])).is_ok(), yes);
        fleet.close();
        fs::remove_dir_all(dir).unwrap();
    }
}

#[test]
fn servers_are_found_where_the_programs_keep_them() {
    let dir = folder("find");
    let program = |name: &str| json!({"command": name});
    put(
        dir.join(".claude.json"),
        &json!({"mcpServers": {"one": program("a"), "two": program("b"), "wisply": program("wisply")},
            "projects": {files::shown(&dir.join("work")).to_uppercase(): {
                "mcpServers": {"One": program("near")}, "enabledMcpjsonServers": ["seen"],
                "disabledMcpServers": ["two", "plugin:kit:deep"]}}}),
    );
    put(
        dir.join("work").join(".mcp.json"),
        &json!({"mcpServers": {"seen": {"type": "http", "url": "https://${NOBODY_SET_THIS:-a.example}/mcp"},
            "unseen": program("c"), "old": {"type": "sse", "url": "https://b.example"},
            "bare": {"command": "x", "env": {"K": "${NOBODY_SET_THIS}"}}}}),
    );
    put(
        dir.join(".claude/settings.json"),
        &json!({"enabledPlugins": {"kit@shop": true, "off@shop": false}, "deniedMcpServers": [{"serverName": "never"}],
            "permissions": {"allow": ["mcp__two__*", "Bash(ls)"]}}),
    );
    let root = dir.join("kit");
    let place = json!([{"installPath": root}]);
    put(
        dir.join(".claude/plugins/installed_plugins.json"),
        &json!({"plugins": {"kit@shop": place, "off@shop": place}}),
    );
    put(root.join(".mcp.json"), &json!({"deep": {"command": "${CLAUDE_PLUGIN_ROOT}/run"}}));
    fs::create_dir_all(dir.join(".codex")).unwrap();
    let codex = "[mcp_servers.never]\ncommand = \"d\"\n[mcp_servers.codex]\ncommand = \"e\"\nenabled_tools = [\"t\"]\n";
    fs::write(dir.join(".codex/config.toml"), codex).unwrap();
    put(dir.join(".cursor/mcp.json"), &json!({"mcpServers": {"two": program("later"), "cursor": program("f")}}));

    let found = find::servers(&places(&dir));
    let names: Vec<&str> = found.servers.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["One", "seen", "unseen", "old", "bare", "two", "deep", "codex", "never", "cursor"]);
    assert_eq!(found.granted, ["mcp__two__*"]);
    let of = |name: &str| found.servers.iter().find(|s| s.name == name).unwrap();
    let runs = |name: &str| match &of(name).way {
        Way::Program { command, .. } => command.clone(),
        Way::Web { url, .. } => url.clone(),
        Way::None => String::new(),
    };
    assert_eq!((runs("One").as_str(), runs("seen").as_str()), ("near", "https://a.example/mcp"));
    assert_eq!((runs("deep"), of("deep").id.as_str()), (format!("{}/run", root.display()), "plugin_kit_deep"));
    let state = |name: &str| match of(name).state {
        State::On => "on",
        State::Off(_) => "off",
        State::Shut(_) => "shut",
    };
    assert_eq!(["One", "seen", "codex", "cursor"].map(state), ["on"; 4]);
    assert_eq!(["two", "deep"].map(state), ["off"; 2]);
    assert_eq!(["unseen", "old", "bare", "never"].map(state), ["shut"; 4]);
    assert!(of("codex").offers("t") && !of("codex").offers("u") && of("two").offers("u"));
    fs::remove_dir_all(dir).unwrap();
}

/// Answers `initialize` and `tools/list` as JSON and a call as an event stream, and wants its session back.
fn web() -> String {
    let socket = TcpListener::bind("127.0.0.1:0").unwrap();
    let at = format!("http://{}/mcp", socket.local_addr().unwrap());
    thread::spawn(move || {
        for stream in socket.incoming() {
            let mut from = BufReader::new(stream.unwrap());
            let (mut head, mut line) = (String::new(), String::new());
            while from.read_line(&mut line).is_ok_and(|n| n > 2) {
                head.push_str(&line.to_lowercase());
                line.clear();
            }
            let size = head.split("content-length: ").nth(1).and_then(|t| t.lines().next()).unwrap_or("0");
            let mut body = vec![0; size.trim().parse().unwrap()];
            from.read_exact(&mut body).unwrap();
            let m: Value = serde_json::from_slice(&body).unwrap();
            let reply = |result: Value| json!({"jsonrpc": "2.0", "id": m["id"], "result": result}).to_string();
            let (status, kind, text) = match m["method"].as_str().unwrap() {
                "initialize" => ("200 OK", "application/json", reply(json!({"protocolVersion": "2025-03-26"}))),
                _ if !head.contains("authorization: bearer k") => ("401 Unauthorized", "text/plain", String::new()),
                _ if !head.contains("mcp-session-id: s1") => ("400 Bad Request", "text/plain", "no session".into()),
                "tools/list" => ("200 OK", "application/json", reply(json!({"tools": [{"name": "list_all"}]}))),
                "tools/call" => {
                    let text = reply(json!({"content": [], "structuredContent": {"n": 3}}));
                    let other = json!({"jsonrpc": "2.0", "method": "notifications/progress"});
                    ("200 OK", "text/event-stream", format!("data: {other}\n\nevent: message\ndata: {text}\n\n"))
                }
                _ => ("202 Accepted", "text/plain", String::new()),
            };
            let size = text.len();
            let head = format!("HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nMcp-Session-Id: s1\r\nConnection: close");
            write!(from.get_mut(), "{head}\r\nContent-Length: {size}\r\n\r\n{text}").unwrap();
        }
    });
    at
}

#[test]
fn a_server_on_the_web_is_asked_the_same_way() {
    let dir = folder("web");
    let at = web();
    let good = json!({"type": "http", "url": at, "headers": {"Authorization": "Bearer k"}});
    let servers = json!({"good": good, "closed": {"type": "http", "url": at}});
    put(dir.join(".claude.json"), &json!({"mcpServers": servers}));
    let fleet = Fleet::new(&dir.join("home"), &places(&dir), Rules::default(), Vec::new(), false);
    let call = |server: &str| {
        let ask_for = json!({"server": server, "tool": "list_all", "given": []});
        ask(&fleet, &ask_for, Duration::from_secs(20))
    };
    assert_eq!(call("good").unwrap()["data"], json!({"n": 3}));
    assert!(call("closed").unwrap_err().contains("it wants a sign-in"));
    let find = |words: &str| {
        let found = ask(&fleet, &json!({"words": words}), Duration::from_secs(20)).unwrap();
        found["text"].as_str().unwrap().to_string()
    };
    assert!(find("list").ends_with("\nnot searched, no answer: closed"));
    let none = find("weather");
    assert!(none.starts_with("no tool fits 'weather'\nclosed did not list its tools: it wants"), "{none}");
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn calls_are_read_from_the_code() {
    let code = "const a = await mcp.sculta.eval({x: 1}); mcp['no'].x(); mcp[\"my-app\"].run (2); mcp.a(); mymcp.b.c()";
    let want = [("sculta", "eval"), ("no", "x"), ("my-app", "run")].map(|(a, b)| (a.to_string(), b.to_string()));
    assert_eq!(called(code), want);
}
