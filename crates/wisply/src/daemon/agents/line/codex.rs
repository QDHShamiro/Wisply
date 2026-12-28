//! Codex, through its app-server.

use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::mpsc::Receiver;

use serde_json::{Value, json};
use wisply_core::Fail;

use super::super::ais::Ai;
use super::super::book::{self, Known, NAME_MAX, label};
use super::super::{menu, secret};
use super::rpc::{End, Event, Miss, Peer, START, Talk, UNKNOWN, answer_of, message_of, unfit};
use super::{Line, WHY_MAX, files};

const ID: &str = "codex";
/// Mode, name, what it means, who is asked when, and what a command can reach: at the start of a talk and of a turn.
const MODES: &[[&str; 7]] = &[
    [
        "default",
        "Asks first",
        "Asks before it changes files or runs commands",
        "untrusted",
        "user",
        // Every change is asked for. What was allowed must also reach the folder: in a read-only one
        // Codex sees only from English words of Windows that it was held back, and gives up.
        "workspace-write",
        "workspaceWrite",
    ],
    [
        "acceptEdits",
        "Edits freely",
        "Changes files in the folder at once, asks before it goes beyond it",
        "on-request",
        "user",
        "workspace-write",
        "workspaceWrite",
    ],
    [
        "auto",
        "Auto",
        "Decides itself and asks only when it is risky",
        "on-request",
        "auto_review",
        "workspace-write",
        "workspaceWrite",
    ],
    [
        "bypassPermissions",
        "Never asks",
        "Does everything without asking",
        "never",
        "user",
        "danger-full-access",
        "dangerFullAccess",
    ],
];
const COMPACT: &str = "/compact";
const ONCE: &str = "accept";
const SESSION: &str = "acceptForSession";
const NO: &str = "decline";
/// Their start says all of what they do. An edit has its lines only at the end, a search its words.
const CLEAR: &[&str] = &["commandExecution", "mcpToolCall", "dynamicToolCall", "collabAgentToolCall"];

/// What a request that was sent is for.
enum Call {
    Turn,
    Steer(String),
    Models,
    Skills,
}

struct Codex<'a> {
    line: &'a Line,
    peer: Peer,
    talk: Talk<'a>,
    /// The model, effort and mode go with every turn.
    k: Known,
    thread: String,
    /// The running turn, once Codex has named it.
    turn: String,
    /// What the user said first: the session is called that until Codex names it.
    first: String,
    stop: bool,
    /// So many messages were refused by this turn: the rest waits for its end.
    refused: usize,
    queue: VecDeque<(String, String)>,
    /// Given to the running turn, not read yet.
    given: Vec<(String, String)>,
    calls: HashMap<u64, Call>,
    /// What it works on.
    items: HashMap<String, Value>,
    /// The edits its helpers work on: they ask here for leave.
    edits: HashMap<String, Value>,
    /// Its open questions.
    asks: HashMap<String, Value>,
    models: Value,
    skills: Value,
    signed_out: bool,
}

/// The modes there are, each by its name.
pub fn modes() -> Vec<String> {
    MODES.iter().map(|m| m[0].to_string()).collect()
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

fn list(v: &Value) -> impl Iterator<Item = &Value> {
    v.as_array().into_iter().flatten()
}

fn mode_of(name: &str) -> &'static [&'static str; 7] {
    MODES.iter().find(|m| m[0] == name).unwrap_or(&MODES[0])
}

fn ask(peer: &mut Peer, method: &str, params: Value) -> Result<Value, Fail> {
    peer.call(method, params, START, |peer, m| peer.refuse(&m)).map_err(|miss| peer.unready(miss, START))
}

/// What has to be done before it can work, if anything.
fn greet(peer: &mut Peer) -> Result<Option<&'static str>, Fail> {
    let me = json!({"name": "wisply", "title": "Wisply", "version": env!("CARGO_PKG_VERSION")});
    let hello = json!({"clientInfo": me, "capabilities": {"experimentalApi": true}});
    match peer.call("initialize", hello, START, |peer, m| peer.refuse(&m)) {
        Ok(_) => {}
        Err(Miss::Refused(UNKNOWN, _)) => return Ok(Some("update")),
        Err(Miss::Gone) if peer.misused() => return Ok(Some("update")),
        Err(miss) => return Err(peer.unready(miss, START)),
    }
    peer.tell("initialized", json!({}));
    let who = ask(peer, "account/read", json!({"refreshToken": false}))?;
    Ok((who["account"].is_null() && who["requiresOpenaiAuth"] == true).then_some("login"))
}

/// The talk at Codex, and if it had to begin a new one although there was one before.
fn open(peer: &mut Peer, k: &Known) -> Result<(Value, bool), Fail> {
    let m = mode_of(&k.mode);
    let mut new = json!({"cwd": k.dir, "approvalPolicy": m[3], "approvalsReviewer": m[4], "sandbox": m[5]});
    if !k.model.is_empty() {
        new["model"] = json!(k.model);
    }
    if k.talk.is_empty() {
        return Ok((ask(peer, "thread/start", new)?, false));
    }
    let mut old = new.clone();
    (old["threadId"], old["excludeTurns"]) = (json!(k.talk), json!(true));
    let resume = |peer: &mut Peer| peer.call("thread/resume", old.clone(), START, |peer, m| peer.refuse(&m));
    let mut got = resume(peer);
    if matches!(&got, Err(Miss::Refused(_, why)) if why.contains("is archived")) {
        ask(peer, "thread/unarchive", json!({"threadId": k.talk}))?;
        got = resume(peer);
    }
    match got {
        Ok(v) => Ok((v, false)),
        Err(Miss::Refused(_, why)) if why.contains("no rollout found") => Ok((ask(peer, "thread/start", new)?, true)),
        Err(Miss::Refused(_, why)) if why.contains("already has an active writer") => {
            Err(Fail::new("This talk is open in another Codex. Close it there first."))
        }
        Err(miss) => Err(peer.unready(miss, START)),
    }
}

fn models_wanted() -> Value {
    json!({"limit": 100, "includeHidden": false})
}

fn skills_wanted(dir: &str) -> Value {
    json!({"cwds": [dir]})
}

/// What can be chosen and typed, from its lists of models and skills.
fn offer(models: &Value, skills: &Value) -> Value {
    let command = |name: &str, about: &str, put: String| json!({"name": name, "about": menu::short(about), "args": "", "from": "ai", "alias": [], "put": put});
    let mut commands = vec![command("compact", "Shorten the talk so far to make room", String::new())];
    for s in list(&skills["data"]).flat_map(|d| list(&d["skills"])).filter(|s| s["enabled"] != false) {
        let name = text(&s["name"]);
        let about = s["shortDescription"].as_str().or(s["description"].as_str()).unwrap_or("");
        commands.push(command(&name, about, format!("${name}")));
    }
    let models = list(&models["data"]).filter(|m| m["hidden"] != true).map(|m| {
        let efforts: Vec<&Value> = list(&m["supportedReasoningEfforts"]).map(|e| &e["reasoningEffort"]).collect();
        json!({"value": m["model"], "name": m["displayName"], "about": m["description"], "efforts": efforts, "more": false})
    });
    let modes = MODES.iter().map(|m| json!({"value": m[0], "name": m[1], "about": m[2]}));
    json!({"commands": commands, "models": models.collect::<Vec<_>>(), "modes": modes.collect::<Vec<_>>()})
}

/// Asks a Codex of its own what it offers in this folder. No talk begins and nothing is paid for.
pub fn look(ai: &Ai, dir: &Path) -> Result<Value, Fail> {
    let mut peer = Peer::start(ai, dir, files(&format!("look-{}", ai.id)).1, None)?;
    if let Some(fix) = greet(&mut peer)? {
        return Err(unfit(&ai.name, fix));
    }
    let models = ask(&mut peer, "model/list", models_wanted())?;
    let skills = ask(&mut peer, "skills/list", skills_wanted(&dir.display().to_string()))?;
    peer.close();
    Ok(offer(&models, &skills))
}

/// How much of the plan is used. No talk begins and nothing is paid for.
pub fn limits(ai: &Ai, dir: &Path) -> Result<Value, Fail> {
    let mut peer = Peer::start(ai, dir, files(&format!("limits-{}", ai.id)).1, None)?;
    if let Some(fix) = greet(&mut peer)? {
        return Err(unfit(&ai.name, fix));
    }
    let said = ask(&mut peer, "account/rateLimits/read", Value::Null)?;
    peer.close();
    Ok(said)
}

/// The lines before and after, out of a diff.
fn sides(diff: &str) -> (String, String) {
    let (mut old, mut new) = (Vec::new(), Vec::new());
    for l in diff.lines().skip_while(|l| !l.starts_with("@@")) {
        match (l.chars().next(), l.get(1..)) {
            (Some('-'), Some(l)) => old.push(l),
            (Some('+'), Some(l)) => new.push(l),
            (Some(' '), Some(l)) => {
                old.push(l);
                new.push(l);
            }
            (Some('@'), _) if !old.is_empty() || !new.is_empty() => {
                old.push("…");
                new.push("…");
            }
            _ => {}
        }
    }
    (old.join("\n"), new.join("\n"))
}

/// The tools of an item, in the words of Claude: id, name and input.
fn tools_of(item: &Value, dir: &str) -> Vec<(String, String, Value)> {
    let id = text(&item["id"]);
    let (name, input) = match item["type"].as_str().unwrap_or("") {
        "commandExecution" => {
            let plain: Vec<String> = list(&item["commandActions"]).map(|a| text(&a["command"])).collect();
            let about = Some(plain.join(", ")).filter(|p| !p.is_empty());
            ("Bash".into(), json!({"command": item["command"], "description": about}))
        }
        "fileChange" => {
            let files = list(&item["changes"]).enumerate().map(|(n, c)| {
                let path = Path::new(dir).join(text(&c["path"])).display().to_string();
                let (name, input) = match c["kind"]["type"].as_str() {
                    Some("add") => ("Write", json!({"file_path": path, "content": c["diff"]})),
                    Some("delete") => ("Edit", json!({"file_path": path, "old_string": c["diff"], "new_string": ""})),
                    _ => {
                        let (old, new) = sides(c["diff"].as_str().unwrap_or(""));
                        ("Edit", json!({"file_path": path, "old_string": old, "new_string": new}))
                    }
                };
                (format!("{id}:{n}"), name.into(), input)
            });
            return files.collect();
        }
        "webSearch" => match item["action"]["url"].as_str() {
            Some(url) => ("WebFetch".into(), json!({"url": url})),
            None => ("WebSearch".into(), json!({"query": item["query"]})),
        },
        "mcpToolCall" | "dynamicToolCall" => (text(&item["tool"]), item["arguments"].clone()),
        "collabAgentToolCall" => ("Agent".into(), json!({"description": item["tool"], "prompt": item["prompt"]})),
        "imageView" => ("Read".into(), json!({"file_path": item["path"]})),
        _ => return Vec::new(),
    };
    vec![(id, name, input)]
}

/// What came out of an item, and if it went wrong.
fn outcome(item: &Value) -> (String, bool) {
    let status = item["status"].as_str().unwrap_or("");
    let bad = matches!(status, "failed" | "declined");
    let said = item["aggregatedOutput"].as_str().or(item["error"]["message"].as_str()).map(String::from);
    let said = said.unwrap_or_else(|| {
        list(&item["result"]["content"]).filter_map(|c| c["text"].as_str()).collect::<Vec<_>>().join("\n")
    });
    let why = || item["exitCode"].as_i64().map_or_else(|| status.to_string(), |n| format!("Exit code {n}"));
    (if bad && said.is_empty() { why() } else { said }, bad)
}

pub fn run(line: &Line, k: &Known, input: Receiver<String>) -> Result<(), Fail> {
    talk(line, k, Peer::open(line, k, input)?)
}

fn talk(line: &Line, k: &Known, mut peer: Peer) -> Result<(), Fail> {
    if let Some(fix) = greet(&mut peer)? {
        return Err(line.needs(fix));
    }
    let (opened, anew) = open(&mut peer, k)?;
    let thread = text(&opened["thread"]["id"]);
    book::change(&line.id, |k| k.talk.clone_from(&thread));
    let mut talk = Talk::new(line, k);
    if talk.model.is_empty() {
        talk.model = text(&opened["model"]);
    }
    if anew && k.talked {
        let name = &line.name;
        talk.note(&format!(
            "{name} no longer has the earlier talk. It starts anew and does not know what stands above."
        ));
    }
    let calls = HashMap::from([
        (peer.send("model/list", models_wanted()), Call::Models),
        (peer.send("skills/list", skills_wanted(&k.dir)), Call::Skills),
    ]);
    let mut codex = Codex {
        line,
        peer,
        talk,
        k: k.clone(),
        thread,
        turn: String::new(),
        first: String::new(),
        stop: false,
        refused: 0,
        queue: VecDeque::new(),
        given: Vec::new(),
        calls,
        items: HashMap::new(),
        edits: HashMap::new(),
        asks: HashMap::new(),
        models: Value::Null,
        skills: Value::Null,
        signed_out: false,
    };
    loop {
        match codex.peer.step(line) {
            None => {}
            Some(Event::Order(o)) => codex.order(&o),
            Some(Event::Said(m)) => codex.hear(&m),
            Some(Event::Shut | Event::Gone) => {
                codex.talk.over(codex.peer);
                return Ok(());
            }
        }
        if codex.signed_out {
            // It would not see the new sign-in, and what waits would only fail as well.
            codex.peer.close();
            return Err(line.needs("login"));
        }
        codex.pass();
    }
}

impl Codex<'_> {
    fn order(&mut self, o: &Value) {
        if let Some((id, words)) = message_of(o) {
            return self.queue.push_back((id.into(), words.into()));
        }
        if let Some((id, said)) = answer_of(o) {
            return self.answer(&id, said);
        }
        let r = &o["request"];
        let mut result = Value::Null;
        match r["subtype"].as_str().unwrap_or("") {
            "initialize" => {}
            "set_model" => {
                self.k.model = text(&r["model"]);
                self.talk.model.clone_from(&self.k.model);
            }
            "set_permission_mode" => self.k.mode = text(&r["mode"]),
            "apply_flag_settings" if r["settings"]["effortLevel"].is_string() => {
                self.k.effort = text(&r["settings"]["effortLevel"]);
            }
            "cancel_async_message" => {
                let before = self.queue.len();
                self.queue.retain(|(id, _)| r["message_uuid"] != id.as_str());
                result = json!({"cancelled": self.queue.len() < before});
            }
            "interrupt" => {
                self.stop = self.talk.on();
                self.interrupt();
                if !self.stop {
                    // Nothing runs that could end.
                    self.line.took(&json!({"type": "system", "subtype": "session_state_changed", "state": "idle"}));
                }
            }
            _ => return self.line.done(o, Err("Codex cannot do this here.")),
        }
        self.line.done(o, Ok(result));
    }

    /// Without the id of the turn it waits until Codex has told it.
    fn interrupt(&mut self) {
        if self.stop && !self.turn.is_empty() {
            self.peer.send("turn/interrupt", json!({"threadId": self.thread, "turnId": self.turn}));
        }
    }

    /// Passes on what waits: it begins a turn, or goes into the one that runs.
    fn pass(&mut self) {
        while let Some((_, words)) = self.queue.front() {
            let (on, compact) = (self.talk.on(), words.trim() == COMPACT);
            if on && (self.turn.is_empty() || self.stop || self.refused > 0 || compact) {
                return;
            }
            let Some((id, words)) = self.queue.pop_front() else { return };
            let mut p = json!({"threadId": self.thread});
            if !compact {
                p["input"] = json!([{"type": "text", "text": words}]);
                p["clientUserMessageId"] = json!(id);
            }
            let (method, call) = if on {
                p["expectedTurnId"] = json!(self.turn);
                self.given.push((id.clone(), words));
                ("turn/steer", Call::Steer(id))
            } else {
                self.talk.read(&id, &words);
                if self.first.is_empty() {
                    self.first = label(&words, NAME_MAX);
                }
                if !compact {
                    self.settings(&mut p);
                }
                (if compact { "thread/compact/start" } else { "turn/start" }, Call::Turn)
            };
            let sent = self.peer.send(method, p);
            self.calls.insert(sent, call);
        }
    }

    fn settings(&self, p: &mut Value) {
        let m = mode_of(&self.k.mode);
        p["approvalPolicy"] = json!(m[3]);
        p["approvalsReviewer"] = json!(m[4]);
        p["sandboxPolicy"] = json!({"type": m[6]});
        // Without it nothing is said of what it thinks.
        p["summary"] = json!("auto");
        for (key, value) in [("model", &self.k.model), ("effort", &self.k.effort)] {
            if !value.is_empty() {
                p[key] = json!(value);
            }
        }
    }

    fn began(&mut self, id: &Value) {
        if self.talk.on() && self.turn.is_empty() {
            self.turn = text(id);
            self.interrupt();
        }
    }

    fn end(&mut self, how: &End) {
        if self.stop {
            // Codex ends the turn only: a command that runs would go on to its end.
            for pid in self.items.values().map(|i| &i["processId"]).filter(|p| p.is_string()) {
                let p = json!({"threadId": self.thread, "processId": pid});
                self.peer.send("thread/backgroundTerminals/terminate", p);
            }
        } else {
            // After a stop the user has them back.
            for (at, message) in self.given.drain(..).enumerate() {
                self.queue.insert(at, message);
            }
        }
        self.talk.end(how);
        // Nobody can answer these any more, and a helper would wait for it.
        let open: Vec<Value> = self.asks.values().map(|m| m["id"].clone()).collect();
        open.iter().for_each(|id| self.answer(id, &Value::Null));
        self.given.clear();
        self.items.clear();
        self.turn.clear();
        (self.stop, self.refused) = (false, 0);
    }

    fn hear(&mut self, m: &Value) {
        let Some(method) = m["method"].as_str() else { return self.result(m) };
        if !m["id"].is_null() {
            return self.asked(m);
        }
        let p = &m["params"];
        // Its helpers have threads of their own, but they ask here as well.
        if method == "serverRequest/resolved" {
            self.line.unask(&p["requestId"]);
            if let Some(m) = self.asks.remove(&p["requestId"].to_string()) {
                self.talk.result(&text(&m["params"]["itemId"]), "", false);
            }
            return;
        }
        if method == "account/rateLimits/updated" {
            return super::super::usage::codex_said(self.whose(), &p["rateLimits"]);
        }
        if p["threadId"] != self.thread.as_str() {
            let (item, id) = (&p["item"], text(&p["item"]["id"]));
            if method == "item/completed" {
                self.edits.remove(&id);
            } else if method == "item/started" && item["type"] == "fileChange" {
                self.edits.insert(id, item.clone());
            }
            return;
        }
        match method {
            "turn/started" => self.began(&p["turn"]["id"]),
            "turn/completed" if p["turn"]["id"] == self.turn.as_str() => {
                let turn = &p["turn"];
                let how = match turn["status"].as_str() {
                    Some("completed") => End::Done,
                    Some("failed") => End::Broke(self.why(&turn["error"])),
                    _ => End::Stopped,
                };
                self.end(&how);
            }
            "thread/tokenUsage/updated" => {
                let used = p["tokenUsage"]["last"]["inputTokens"].as_i64().unwrap_or(0);
                book::change(&self.line.id, |k| k.used = used);
            }
            "thread/name/updated" => {
                let name = label(p["threadName"].as_str().unwrap_or(""), NAME_MAX);
                book::change(&self.line.id, |k| {
                    if !name.is_empty() && self.first.starts_with(&k.name) {
                        k.name = name;
                    }
                });
            }
            _ if self.turn.is_empty() || p["turnId"] != self.turn.as_str() => {}
            "item/agentMessage/delta" => self.talk.says(p["delta"].as_str().unwrap_or(""), false),
            "item/reasoning/summaryPartAdded" if p["summaryIndex"] != 0 => self.talk.says("\n\n", true),
            "item/reasoning/summaryTextDelta" => self.talk.says(p["delta"].as_str().unwrap_or(""), true),
            "item/started" => self.started(&p["item"]),
            "item/completed" => self.completed(&p["item"]),
            "turn/plan/updated" => {
                let steps = list(&p["plan"]).map(|s| {
                    let state = if s["status"] == "inProgress" { json!("in_progress") } else { s["status"].clone() };
                    json!({"name": s["step"], "about": "", "state": state})
                });
                self.talk.plan(&steps.collect());
            }
            "error" if p["willRetry"] == true => {
                // "Reconnecting... 2/5"
                let said = text(&p["error"]["message"]);
                let tries = said.rsplit(' ').next().and_then(|w| w.split_once('/'));
                let tries = tries.and_then(|(n, of)| Some((n.parse::<u32>().ok()?, of.parse::<u32>().ok()?)));
                let (n, of) = tries.unwrap_or((1, 1));
                self.line.took(&json!({"type": "system", "subtype": "api_retry", "attempt": n, "max_retries": of}));
            }
            _ => {}
        }
    }

    fn why(&mut self, error: &Value) -> String {
        if error["codexErrorInfo"] == "unauthorized" {
            self.signed_out = true;
            return unfit(&self.line.name, "login").msg;
        }
        secret::scrub(error["message"].as_str().unwrap_or("The turn failed."), WHY_MAX)
    }

    /// The answer to something that was sent.
    fn result(&mut self, m: &Value) {
        let Some(call) = m["id"].as_u64().and_then(|id| self.calls.remove(&id)) else { return };
        let failed = !m["error"].is_null();
        match call {
            Call::Turn if failed => {
                let why = self.why(&m["error"]);
                self.end(&End::Broke(why));
            }
            Call::Turn => self.began(&m["result"]["turn"]["id"]),
            Call::Steer(id) if failed => {
                if let Some(at) = self.given.iter().position(|(given, _)| *given == id) {
                    self.queue.insert(self.refused, self.given.remove(at));
                    self.refused += 1;
                }
            }
            Call::Steer(_) => {}
            Call::Models | Call::Skills if failed => {}
            Call::Models => self.offers(|c| c.models = m["result"].clone()),
            Call::Skills => self.offers(|c| c.skills = m["result"].clone()),
        }
    }

    fn whose(&self) -> &str {
        if self.k.account.is_empty() { ID } else { &self.k.account }
    }

    /// Keeps what it offers for the next session.
    fn offers(&mut self, got: impl FnOnce(&mut Self)) {
        got(self);
        if self.models.is_null() || self.skills.is_null() {
            return;
        }
        let _ = menu::keep(self.whose(), &offer(&self.models, &self.skills));
    }

    fn started(&mut self, item: &Value) {
        let kind = item["type"].as_str().unwrap_or("");
        match kind {
            "userMessage" => {
                let read = self.given.iter().position(|(id, _)| item["clientId"] == id.as_str());
                if let Some(at) = read {
                    let (id, words) = self.given.remove(at);
                    self.talk.read(&id, &words);
                }
            }
            "reasoning" => self.talk.doing("thinking"),
            "contextCompaction" => self.talk.doing("compacting"),
            _ => {
                for (id, name, input) in tools_of(item, &self.k.dir) {
                    if CLEAR.contains(&kind) {
                        self.talk.tool(&id, &name, &input);
                    } else {
                        self.talk.doing(&name);
                    }
                }
                self.items.insert(text(&item["id"]), item.clone());
            }
        }
    }

    fn completed(&mut self, item: &Value) {
        let kind = item["type"].as_str().unwrap_or("");
        let known = self.items.remove(item["id"].as_str().unwrap_or("")).is_some();
        match kind {
            "agentMessage" => self.talk.whole(item["text"].as_str().unwrap_or(""), false),
            "reasoning" => {
                let parts: Vec<&str> = list(&item["summary"]).filter_map(Value::as_str).collect();
                self.talk.whole(&parts.join("\n\n"), true);
            }
            "contextCompaction" => {
                self.talk.note(&format!("{} shortened the talk above to keep going", self.line.name));
            }
            _ => {
                let (out, bad) = outcome(item);
                for (id, name, input) in tools_of(item, &self.k.dir) {
                    if !known || !CLEAR.contains(&kind) {
                        self.talk.tool(&id, &name, &input);
                    }
                    self.talk.result(&id, &out, bad);
                }
            }
        }
    }

    /// Codex asks something.
    fn asked(&mut self, m: &Value) {
        let (id, p) = (&m["id"], &m["params"]);
        let choice = |id: &str, name: &str| json!({"optionId": id, "name": name});
        let mut choices =
            vec![choice(ONCE, "Yes, this time"), choice(SESSION, "Yes, in this session"), choice(NO, "No")];
        let item = p["itemId"].as_str().unwrap_or("");
        let item = self.items.get(item).or_else(|| self.edits.get(item)).unwrap_or(&Value::Null);
        let (tool, input) = match m["method"].as_str().unwrap_or("") {
            "item/commandExecution/requestApproval" => match p["networkApprovalContext"]["host"].as_str() {
                Some(host) => ("Network".into(), json!({"url": host})),
                None => {
                    // Without its shell around it, when there is no reason. The whole of it stands below.
                    let about = p["reason"].as_str().map(|r| json!(r)).or_else(|| {
                        tools_of(item, &self.k.dir).first().map(|(_, _, input)| input["description"].clone())
                    });
                    let command = p["command"].as_str().or(item["command"].as_str());
                    ("Bash".into(), json!({"command": command, "description": about}))
                }
            },
            // The request itself does not say which files.
            "item/fileChange/requestApproval" => {
                let mut tools = tools_of(item, &self.k.dir);
                let root = p["grantRoot"].as_str().map(|r| format!("and everything else in {r} from now on"));
                let more: Vec<String> = p["reason"].as_str().map(String::from).into_iter().chain(root).collect();
                if tools.len() == 1 && more.is_empty() {
                    let (_, name, input) = tools.remove(0);
                    (name, input)
                } else {
                    let changes: Vec<&Value> = list(&item["changes"]).collect();
                    let diffs = changes.iter().map(|c| format!("{}\n{}", text(&c["path"]), text(&c["diff"])));
                    let diffs = diffs.collect::<Vec<_>>().join("\n\n");
                    let mut about: Vec<String> = changes.iter().map(|c| text(&c["path"])).collect();
                    if about.is_empty() {
                        about.push(format!("{} did not say which files", self.line.name));
                    }
                    about.extend(more);
                    ("Edit".into(), json!({"description": about.join(", "), "content": diffs}))
                }
            }
            // Leave for a tool of an MCP server. A form to fill in is not shown.
            "mcpServer/elicitation/request"
                if p["mode"] == "form"
                    && p["requestedSchema"]["properties"].as_object().is_none_or(serde_json::Map::is_empty) =>
            {
                if !list(&p["_meta"]["persist"]).any(|v| v == "session") {
                    choices.remove(1);
                }
                (text(&p["serverName"]), json!({"description": p["message"]}))
            }
            "item/tool/requestUserInput" => {
                let questions = list(&p["questions"]).map(|q| {
                    let options: Vec<&Value> = list(&q["options"]).collect();
                    json!({"question": q["question"], "header": q["header"], "options": options, "multiSelect": false})
                });
                choices.clear();
                let input = json!({"questions": questions.collect::<Vec<_>>()});
                self.talk.tool(&text(&p["itemId"]), "AskUserQuestion", &input);
                ("AskUserQuestion".into(), input)
            }
            _ => return self.peer.refuse(m),
        };
        self.line.asks(id, &tool, &input, &json!(choices));
        self.asks.insert(id.to_string(), m.clone());
    }

    fn answer(&mut self, id: &Value, said: &Value) {
        let Some(m) = self.asks.remove(&id.to_string()) else { return };
        let yes = if said["behavior"] == "allow" { ONCE } else { NO };
        let choice = said["optionId"].as_str().unwrap_or(yes);
        let p = &m["params"];
        let reply = match m["method"].as_str().unwrap_or("") {
            "item/tool/requestUserInput" => {
                let (mut answers, mut told) = (json!({}), Vec::new());
                for q in list(&p["questions"]) {
                    let answer = text(&said["updatedInput"]["answers"][text(&q["question"])]);
                    // One that is secret stays out of the talk.
                    told.push(format!(
                        "{}={}",
                        q["question"],
                        json!(if q["isSecret"] == true { "•••" } else { &answer })
                    ));
                    answers[text(&q["id"])] = json!({"answers": [answer]});
                }
                self.talk.result(&text(&p["itemId"]), &told.join(", "), false);
                json!({"answers": answers})
            }
            "mcpServer/elicitation/request" if choice == NO => json!({"action": NO}),
            "mcpServer/elicitation/request" => {
                let kept = if choice == SESSION { json!({"persist": "session"}) } else { Value::Null };
                json!({"action": ONCE, "content": {}, "_meta": kept})
            }
            _ => json!({"decision": choice}),
        };
        self.peer.reply(id, reply);
    }
}

#[cfg(test)]
mod tests;
