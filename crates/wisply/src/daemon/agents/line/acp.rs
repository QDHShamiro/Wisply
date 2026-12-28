//! The other AIs, through the Agent Client Protocol.

use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::env;
use std::path::Path;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::super::ais::{self, Ai};
use super::super::direct::FIRST_NAME;
use super::super::menu;
use super::book::{self, Known, NAME_MAX, label};
use super::rpc::{End, Event, Miss, Peer, START, Talk, answer_of, clean, message_of, unfit};
use super::{Line, files};

const VERSION: u64 = 1;
/// The program wants a sign-in first.
const SIGN_IN: i64 = -32000;
const GEMINI_KEY: (&str, &str) = ("gemini-api-key", "GEMINI_API_KEY");
/// There is no such talk: a word for it, and what ACP says about a value it cannot use.
const NO_TALK: [i64; 2] = [-32002, -32602];
const SET_WAIT: Duration = Duration::from_secs(10);
/// Some settings are only told a moment after the answer.
const SHOWN_WAIT: Duration = Duration::from_secs(2);
/// Kiro forgets a stop that comes before its turn has begun.
const HOLD: Duration = Duration::from_secs(2);
const KIRO: &str = "kiro";

/// Why a talk could not be opened: something the user can do about it, or a sentence.
enum Bar {
    Fix(&'static str),
    Why(Fail),
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

/// If the earlier talk is gone for good, not only out of reach for now.
fn forgotten(code: i64, why: &str) -> bool {
    let why = why.to_lowercase();
    NO_TALK.contains(&code) || ["not found", "no such session"].iter().any(|w| why.contains(w))
}

fn cancelled() -> Value {
    json!({"outcome": {"outcome": "cancelled"}})
}

/// What the program offers, and what of it is set.
#[derive(Default)]
struct Offer {
    commands: Value,
    config: Value,
    modes: Value,
    models: Value,
}

impl Offer {
    /// From an answer or an update, whatever stands in it.
    fn take(&mut self, v: &Value) {
        let slots = [
            (&mut self.commands, "availableCommands"),
            (&mut self.config, "configOptions"),
            (&mut self.modes, "modes"),
            (&mut self.models, "models"),
        ];
        for (slot, key) in slots {
            if !v[key].is_null() {
                slot.clone_from(&v[key]);
            }
        }
        if let Some(mode) = v["currentModeId"].as_str() {
            self.set("mode", mode);
        }
    }

    fn is(option: &Value, what: &str) -> bool {
        let (category, id) = if what == "effort" { ("thought_level", "effortLevel") } else { (what, what) };
        option["category"] == category || option["id"] == id
    }

    fn option(&self, what: &str) -> Option<&Value> {
        self.config.as_array()?.iter().find(|o| Offer::is(o, what))
    }

    fn set(&mut self, what: &str, value: &str) {
        let option = self.config.as_array_mut().and_then(|all| all.iter_mut().find(|o| Offer::is(o, what)));
        match (option, what) {
            (Some(o), _) => o["currentValue"] = json!(value),
            (None, "mode") => self.modes["currentModeId"] = json!(value),
            (None, "model") => self.models["currentModelId"] = json!(value),
            _ => {}
        }
    }

    fn current(&self, what: &str) -> &str {
        text(match (self.option(what), what) {
            (Some(o), _) => &o["currentValue"],
            (None, "mode") => &self.modes["currentModeId"],
            (None, "model") => &self.models["currentModelId"],
            _ => &Value::Null,
        })
    }

    /// The values to choose from, each with its description.
    fn choices(&self, what: &str) -> Vec<(&str, &Value)> {
        let (list, key) = match (self.option(what), what) {
            (Some(o), _) => (&o["options"], "value"),
            (None, "mode") => (&self.modes["availableModes"], "id"),
            (None, "model") => (&self.models["availableModels"], "modelId"),
            _ => return Vec::new(),
        };
        let list = list.as_array().into_iter().flatten();
        // A list can be made of groups.
        let flat = list.flat_map(|o| o["options"].as_array().map_or(std::slice::from_ref(o), Vec::as_slice));
        flat.map(|o| (text(&o[key]), o)).filter(|(value, _)| !value.is_empty()).collect()
    }

    fn full(&self) -> bool {
        !self.commands.is_null() && !self.choices("model").is_empty()
    }

    fn json(&self) -> Value {
        let commands = self.commands.as_array().into_iter().flatten().map(|c| {
            let name = text(&c["name"]).trim_start_matches('/');
            json!({
                "name": name, "about": menu::short(text(&c["description"])),
                "args": menu::short(text(&c["input"]["hint"])), "from": "ai", "alias": [], "put": "",
            })
        });
        let efforts: Vec<&str> = self.choices("effort").iter().map(|c| c.0).collect();
        let one = |(value, o): &(&str, &Value)| {
            let name = Some(text(&o["name"])).filter(|n| !n.is_empty()).unwrap_or(value).to_string();
            json!({"value": value, "name": name, "about": menu::short(text(&o["description"]))})
        };
        let models = self.choices("model").into_iter().map(|c| {
            let mut m = one(&c);
            let none = c.1["_meta"][KIRO]["hasEffort"] == false;
            m["efforts"] = json!(if none { &[][..] } else { &efforts });
            m["more"] = json!(false);
            m
        });
        json!({
            "commands": commands.collect::<Vec<_>>(), "models": models.collect::<Vec<_>>(),
            "modes": self.choices("mode").iter().map(one).collect::<Vec<_>>(),
        })
    }
}

#[derive(Default)]
struct Tool {
    title: String,
    kind: String,
    status: String,
    path: String,
    input: Value,
    out: Value,
    said: String,
    diffs: Vec<Value>,
    /// Works for the program itself.
    hidden: bool,
    named: bool,
    /// So many tools of the talk it became.
    shown: usize,
}

impl Tool {
    /// Every part that comes takes the place of the one before.
    fn merge(&mut self, u: &Value) {
        for (slot, v) in [
            (&mut self.title, &u["title"]),
            (&mut self.kind, &u["kind"]),
            (&mut self.status, &u["status"]),
            (&mut self.path, &u["locations"][0]["path"]),
        ] {
            if let Some(v) = v.as_str().filter(|v| !v.is_empty()) {
                *slot = v.to_string();
            }
        }
        for (slot, v) in [(&mut self.input, &u["rawInput"]), (&mut self.out, &u["rawOutput"])] {
            if !v.is_null() {
                slot.clone_from(v);
            }
        }
        let parts = u["content"].as_array().into_iter().flatten();
        let said: Vec<&str> = parts.clone().filter_map(|c| c["content"]["text"].as_str()).collect();
        if !said.is_empty() {
            self.said = said.join("\n");
        }
        let differs = |c: &&Value| c["type"] == "diff" && text(&c["oldText"]) != text(&c["newText"]);
        let diffs: Vec<Value> = parts.filter(differs).cloned().collect();
        if !diffs.is_empty() {
            self.diffs = diffs;
        }
        self.hidden |= u["_meta"][KIRO]["toolId"] == "fetch_cloud_config";
    }

    fn raw(&self, keys: &[&str]) -> Option<&str> {
        keys.iter().find_map(|k| self.input[*k].as_str())
    }

    fn written(&self) -> Option<&str> {
        self.raw(&["newStr", "new_string", "newString", "text", "content"])
    }

    fn done(&self) -> bool {
        self.status == "completed" || self.status == "failed"
    }

    /// If it says by now what it does.
    fn clear(&self) -> bool {
        let filled = self.input.as_object().is_some_and(|o| !o.is_empty());
        let clear = if self.kind == "edit" { self.written().is_some() } else { filled || self.status == "in_progress" };
        clear || self.done() || !self.diffs.is_empty()
    }

    /// As tools of Claude: one, or one for each file it changes.
    fn calls(&self) -> Vec<(String, Value)> {
        let edit = |path: &str, old: &str, new: &str| match old {
            "" => ("Write".to_string(), json!({"file_path": path, "content": new})),
            _ => ("Edit".to_string(), json!({"file_path": path, "old_string": old, "new_string": new})),
        };
        let own = Some(self.path.as_str()).filter(|p| !p.is_empty());
        let path = own.or_else(|| self.raw(&["path", "file_path", "filePath", "absolute_path"]));
        if self.kind == "edit"
            && let Some((path, new)) = path.zip(self.written())
        {
            return vec![edit(path, self.raw(&["oldStr", "old_string", "oldString"]).unwrap_or(""), new)];
        }
        if !self.diffs.is_empty() {
            let one = path.filter(|_| self.diffs.len() == 1);
            let all = self.diffs.iter();
            return all
                .map(|d| edit(one.unwrap_or(text(&d["path"])), text(&d["oldText"]), text(&d["newText"])))
                .collect();
        }
        let title = Some(label(&self.title, NAME_MAX)).filter(|t| !t.is_empty()).unwrap_or_else(|| "Tool".into());
        let (name, input) = match (self.kind.as_str(), path) {
            ("read", Some(path)) => ("Read", json!({"file_path": path})),
            ("edit", Some(path)) => ("Edit", json!({"file_path": path})),
            ("search", _) => {
                let query = self.raw(&["query", "pattern", "regex", "includePattern"]).unwrap_or(&self.title);
                ("Grep", json!({"pattern": query}))
            }
            ("execute", _) => {
                let words = self.input["command"].as_array().into_iter().flatten().filter_map(Value::as_str);
                let words = words.collect::<Vec<_>>().join(" ");
                let words = if words.is_empty() { &self.title } else { &words };
                let mut input = json!({"command": self.raw(&["command", "cmd"]).unwrap_or(words)});
                if let Some(about) = self.raw(&["description"]) {
                    input["description"] = json!(about);
                }
                ("Bash", input)
            }
            ("fetch", _) if self.raw(&["url"]).is_some() => ("WebFetch", json!({"url": self.raw(&["url"])})),
            _ => (title.as_str(), if self.input.is_object() { self.input.clone() } else { json!({}) }),
        };
        vec![(name.to_string(), input)]
    }

    fn result(&self) -> (&str, bool) {
        let out = &self.out;
        let words = [text(&out["output"]), &self.said, text(out), text(&out["message"])];
        let bad = self.status == "failed" || out["exitCode"].as_i64().is_some_and(|c| c != 0);
        (words.into_iter().find(|w| !w.is_empty()).unwrap_or(""), bad)
    }
}

fn hello(peer: &mut Peer, ai: &Ai) -> Result<Value, Bar> {
    let own = json!({"name": "wisply", "title": "Wisply", "version": env!("CARGO_PKG_VERSION")});
    let can = json!({"fs": {"readTextFile": false, "writeTextFile": false}, "terminal": false});
    let ask = json!({"protocolVersion": VERSION, "clientCapabilities": can, "clientInfo": own});
    match peer.call("initialize", ask, START, |peer, m| peer.refuse(&m)) {
        Ok(v) if v["protocolVersion"] == VERSION => Ok(v["agentCapabilities"].clone()),
        Ok(_) => Err(Bar::Fix("update")),
        Err(miss) => Err(bar(peer, ai, miss)),
    }
}

/// Gemini takes the key of the environment for a new talk, for an earlier one only after it was told to.
fn by_key(peer: &mut Peer, ai: &Ai) -> bool {
    let (method, key) = GEMINI_KEY;
    ai.id == "gemini"
        && env::var_os(key).is_some_and(|k| !k.is_empty())
        && peer.call("authenticate", json!({"methodId": method}), START, |peer, m| peer.refuse(&m)).is_ok()
}

fn bar(peer: &Peer, ai: &Ai, miss: Miss) -> Bar {
    let out = matches!(miss, Miss::Refused(SIGN_IN, _)) || ais::state(ai, false)["state"] == "signin";
    if out { Bar::Fix("login") } else { Bar::Why(peer.unready(miss, START)) }
}

struct Run<'a> {
    line: &'a Line,
    ai: Ai,
    talk: Talk<'a>,
    /// The id of the talk over there. Until it is known, everything belongs to it.
    sid: String,
    offer: Offer,
    kept: Value,
    /// Settings change right now: what is in between is not written down.
    setting: bool,
    /// The number of the message it works on.
    turn: Option<u64>,
    began: bool,
    stop: Option<Instant>,
    stopping: bool,
    /// It takes one message at a time.
    queue: VecDeque<(String, String)>,
    /// Requests for leave without an answer.
    open: Vec<Value>,
    tools: HashMap<String, Tool>,
    /// The id of the message it writes.
    message: String,
    plan: Value,
    /// The earlier talk came back.
    replayed: bool,
    /// For the talk, once something is said in it.
    note: Option<String>,
    /// The name this gave the session.
    name: String,
    signed_out: bool,
}

pub fn run(line: &Line, k: &Known, input: Receiver<String>) -> Result<(), Fail> {
    let mut peer = Peer::open(line, k, input)?;
    Run::open(line, k, &mut peer)?.work(peer)
}

impl<'a> Run<'a> {
    fn open(line: &'a Line, k: &Known, peer: &mut Peer) -> Result<Run<'a>, Fail> {
        let ai = ais::of_session(k)?;
        let mut run = Run {
            line,
            ai,
            talk: Talk::new(line, k),
            sid: String::new(),
            offer: Offer::default(),
            kept: Value::Null,
            setting: true,
            turn: None,
            began: false,
            stop: None,
            stopping: false,
            queue: VecDeque::new(),
            open: Vec::new(),
            tools: HashMap::new(),
            message: String::new(),
            plan: Value::Null,
            replayed: false,
            note: None,
            name: String::new(),
            signed_out: false,
        };
        run.enter(k, peer).map_err(|bar| match bar {
            Bar::Fix(fix) => line.needs(fix),
            Bar::Why(why) => why,
        })?;
        let want = [("mode", k.mode.clone()), ("model", k.model.clone()), ("effort", k.effort.clone())];
        for (_, why) in run.settle(peer, want) {
            run.talk.note(&why);
        }
        Ok(run)
    }

    /// Goes on with the talk, or begins one.
    fn enter(&mut self, k: &Known, peer: &mut Peer) -> Result<(), Bar> {
        let caps = hello(peer, &self.ai)?;
        let mut ask = json!({"cwd": k.dir, "mcpServers": []});
        let how = match () {
            () if k.talk.is_empty() => None,
            () if !caps["sessionCapabilities"]["resume"].is_null() => Some("session/resume"),
            () if caps["loadSession"] == true => Some("session/load"),
            () => None,
        };
        let mut back = None;
        if let Some(how) = how {
            self.sid.clone_from(&k.talk);
            ask["sessionId"] = json!(k.talk);
            let mut said = peer.call(how, ask.clone(), START, |peer, m| self.said(peer, m));
            if matches!(said, Err(Miss::Refused(SIGN_IN, _))) && by_key(peer, &self.ai) {
                said = peer.call(how, ask.clone(), START, |peer, m| self.said(peer, m));
            }
            match said {
                Ok(v) => back = Some(v),
                Err(Miss::Refused(code, why)) if forgotten(code, &why) => self.sid.clear(),
                Err(miss) => return Err(bar(peer, &self.ai, miss)),
            }
        }
        // Kiro opens an empty talk under an id it does not know.
        let lost = back.is_none() || (self.ai.id == KIRO && !self.replayed);
        if k.talked && lost {
            let name = &self.ai.name;
            self.note = Some(format!(
                "{name} no longer has the earlier talk. It starts anew and does not know what stands above."
            ));
        }
        let answer = match back {
            Some(v) => v,
            None => {
                ask.as_object_mut().map(|a| a.remove("sessionId"));
                let new = peer.call("session/new", ask, START, |peer, m| self.said(peer, m));
                let new = new.map_err(|miss| bar(peer, &self.ai, miss))?;
                self.sid = text(&new["sessionId"]).to_string();
                if self.sid.is_empty() {
                    return Err(Bar::Why(Fail::new(format!("{} did not open a talk.", self.ai.name))));
                }
                book::change(&self.line.id, |k| k.talk.clone_from(&self.sid));
                new
            }
        };
        self.offer.take(&answer);
        Ok(())
    }

    fn work(mut self, mut peer: Peer) -> Result<(), Fail> {
        loop {
            if self.stop.is_some_and(|t| self.began || t.elapsed() > HOLD) {
                self.stop = None;
                peer.tell("session/cancel", json!({"sessionId": self.sid}));
            }
            match peer.step(self.line) {
                None => {}
                Some(Event::Order(o)) => self.order(&mut peer, &o),
                Some(Event::Said(m)) => self.said(&mut peer, m),
                Some(Event::Shut | Event::Gone) => {
                    self.talk.over(peer);
                    return Ok(());
                }
            }
            if self.signed_out {
                // It would not see the new sign-in.
                peer.close();
                return Err(self.line.needs("login"));
            }
        }
    }

    fn order(&mut self, peer: &mut Peer, o: &Value) {
        if let Some((id, words)) = message_of(o) {
            return if self.turn.is_some() {
                self.queue.push_back((id.into(), words.into()));
            } else {
                self.prompt(peer, id, words);
            };
        }
        if let Some((id, said)) = answer_of(o) {
            if let Some(at) = self.open.iter().position(|i| *i == id) {
                self.open.remove(at);
                let picked = said["optionId"].as_str();
                let picked = picked.map(|p| json!({"outcome": {"outcome": "selected", "optionId": p}}));
                peer.reply(&id, picked.unwrap_or_else(cancelled));
            }
            return;
        }
        let r = &o["request"];
        let effort = &r["settings"]["effortLevel"];
        match text(&r["subtype"]) {
            "initialize" => self.line.done(o, Ok(json!({}))),
            "interrupt" => {
                self.halt(peer);
                self.line.done(o, Ok(json!({})));
            }
            "cancel_async_message" => {
                let at = self.queue.iter().position(|(id, _)| r["message_uuid"] == id.as_str());
                let taken = at.and_then(|at| self.queue.remove(at)).is_some();
                self.line.done(o, Ok(json!({"cancelled": taken})));
            }
            "set_model" => self.change(peer, o, "model", text(&r["model"])),
            "set_permission_mode" => self.change(peer, o, "mode", text(&r["mode"])),
            "apply_flag_settings" if effort.is_string() => self.change(peer, o, "effort", text(effort)),
            _ => self.line.done(o, Err(&format!("{} cannot do this here.", self.ai.name))),
        }
    }

    fn prompt(&mut self, peer: &mut Peer, id: &str, words: &str) {
        if let Some(note) = self.note.take() {
            self.talk.note(&note);
        }
        if self.name.is_empty() {
            self.name = label(words, FIRST_NAME);
        }
        self.talk.read(id, words);
        let prompt = json!([{"type": "text", "text": words}]);
        self.turn = Some(peer.send("session/prompt", json!({"sessionId": self.sid, "prompt": prompt})));
        self.began = self.ai.id != KIRO;
    }

    fn halt(&mut self, peer: &Peer) {
        if self.turn.is_some() {
            self.open.drain(..).for_each(|id| peer.reply(&id, cancelled()));
            (self.stop, self.stopping) = (Some(Instant::now()), true);
        }
    }

    fn change(&mut self, peer: &mut Peer, o: &Value, what: &str, value: &str) {
        let k = book::known(&self.line.id).unwrap_or_default();
        let want = [("mode", k.mode), ("model", k.model), ("effort", k.effort)];
        let want = want.map(|(w, old)| (w, if w == what { value.to_string() } else { old }));
        let (own, others): (Vec<_>, Vec<_>) = self.settle(peer, want).into_iter().partition(|(w, _)| *w == what);
        for (_, why) in others {
            self.talk.note(&why);
        }
        self.line.done(o, own.first().map_or(Ok(json!({})), |(_, why)| Err(why)));
    }

    /// Puts the settings in place, in this order: with a mode comes a model, and with a model its efforts. Gives back
    /// what did not work and why.
    fn settle(&mut self, peer: &mut Peer, want: [(&'static str, String); 3]) -> Vec<(&'static str, String)> {
        self.setting = true;
        let mut missed = Vec::new();
        for (what, value) in want.into_iter().filter(|(_, value)| !value.is_empty()) {
            if self.offer.choices(what).is_empty() {
                peer.listen(SHOWN_WAIT, |peer, m| {
                    self.said(peer, m);
                    !self.offer.choices(what).is_empty()
                });
            }
            if self.offer.current(what) != value
                && let Err(why) = self.put(peer, what, &value)
            {
                missed.push((what, why));
            }
        }
        self.setting = false;
        self.offered();
        missed
    }

    fn put(&mut self, peer: &mut Peer, what: &str, value: &str) -> Result<(), String> {
        let name = self.ai.name.clone();
        // Kiro takes every word, and then cannot work with it.
        if !self.offer.choices(what).iter().any(|c| c.0 == value) {
            return Err(format!("{name} has no {what} '{value}' to choose here."));
        }
        let (method, mut ask) = match (self.offer.option(what), what) {
            (Some(o), _) => ("session/set_config_option", json!({"configId": o["id"], "value": value})),
            (None, "mode") => ("session/set_mode", json!({"modeId": value})),
            (None, _) => ("session/set_model", json!({"modelId": value})),
        };
        ask["sessionId"] = json!(self.sid);
        match peer.call(method, ask, SET_WAIT, |peer, m| self.said(peer, m)) {
            Ok(v) => {
                self.offer.set(what, value);
                self.offer.take(&v);
                Ok(())
            }
            Err(Miss::Refused(_, why)) => Err(format!("{name} did not take {what} '{value}': {}", clean(&why))),
            Err(_) => Err(format!("{name} did not answer when asked for {what} '{value}'.")),
        }
    }

    /// Keeps what is offered and set, for the window and the next start.
    fn offered(&mut self) {
        if self.setting {
            return;
        }
        let [mode, model, effort] = ["mode", "model", "effort"].map(|w| self.offer.current(w).to_string());
        self.talk.model.clone_from(&model);
        let mut new = false;
        book::change(&self.line.id, |k| {
            new = (&k.mode, &k.model, &k.effort) != (&mode, &model, &effort);
            (k.mode, k.model, k.effort) = (mode, model, effort);
        });
        if new {
            self.line.now().changed();
        }
        let offer = self.offer.json();
        if offer != self.kept {
            let _ = menu::keep(&self.ai.id, &offer);
            self.kept = offer;
        }
    }

    fn said(&mut self, peer: &mut Peer, m: Value) {
        let p = &m["params"];
        match m["method"].as_str() {
            None if self.turn.is_some_and(|t| m["id"] == t) => self.ended(peer, &m),
            None => {}
            Some("session/update") if self.sid.is_empty() || p["sessionId"] == self.sid.as_str() => {
                self.update(&p["update"]);
            }
            Some("session/request_permission") => self.leave(peer, &m["id"], p),
            Some(_) => peer.refuse(&m),
        }
    }

    fn update(&mut self, u: &Value) {
        let (kind, on) = (text(&u["sessionUpdate"]), self.talk.on());
        let begins = ["agent_message_chunk", "agent_thought_chunk", "tool_call"].contains(&kind);
        self.began |= begins || u["_meta"][KIRO]["kind"] == "turn_start";
        match kind {
            "user_message_chunk" | "agent_message_chunk" | "agent_thought_chunk" if !on => self.replayed = true,
            "agent_message_chunk" | "agent_thought_chunk" => {
                if let Some(id) = u["messageId"].as_str().filter(|id| *id != self.message) {
                    self.talk.flush();
                    self.message = id.to_string();
                }
                self.talk.says(text(&u["content"]["text"]), kind == "agent_thought_chunk");
            }
            "tool_call" | "tool_call_update" if on => self.tool(u),
            "plan" if on && u["entries"] != self.plan => {
                self.plan.clone_from(&u["entries"]);
                let steps = self.plan.as_array().into_iter().flatten();
                let steps = steps.map(|e| json!({"name": e["content"], "about": "", "state": e["status"]}));
                self.talk.plan(&steps.collect());
            }
            "available_commands_update" | "config_option_update" | "current_mode_update" => {
                self.offer.take(u);
                self.offered();
            }
            "usage_update" => {
                if let Some(used) = u["used"].as_i64() {
                    book::change(&self.line.id, |k| k.used = used);
                }
            }
            "session_info_update" => {
                let title = label(text(&u["title"]), NAME_MAX);
                if !title.is_empty() {
                    let old = std::mem::replace(&mut self.name, title.clone());
                    book::change(&self.line.id, |k| {
                        if k.name.is_empty() || k.name == old {
                            k.name = title;
                        }
                    });
                }
            }
            _ => {}
        }
    }

    fn tool(&mut self, u: &Value) {
        let id = text(&u["toolCallId"]);
        let t = self.tools.entry(id.to_string()).or_default();
        t.merge(u);
        if t.hidden {
            return;
        }
        let part = |n: usize| if n == 0 { id.to_string() } else { format!("{id}#{n}") };
        if t.shown == 0 && t.clear() {
            let calls = t.calls();
            t.shown = calls.len();
            for (n, (name, input)) in calls.iter().enumerate() {
                self.talk.tool(&part(n), name, input);
            }
        } else if t.shown == 0 && !t.named {
            t.named = true;
            self.talk.doing(&t.calls()[0].0);
        }
        if t.done() {
            let (out, bad) = t.result();
            (0..t.shown).for_each(|n| self.talk.result(&part(n), out, bad));
        }
    }

    /// It asks if it may go on.
    fn leave(&mut self, peer: &Peer, id: &Value, p: &Value) {
        if self.stopping {
            return peer.reply(id, cancelled());
        }
        let mut call = p["toolCall"].clone();
        let tool = text(&call["toolCallId"]).to_string();
        if self.tools.contains_key(&tool) {
            // A known tool keeps its name: here stands the question.
            call["title"] = Value::Null;
        }
        let t = self.tools.entry(tool).or_default();
        t.merge(&call);
        let mut calls = t.calls();
        let files = p["_meta"][KIRO]["files"].as_array().into_iter().flatten();
        let mut files: Vec<&str> = files.filter_map(|f| f["path"].as_str()).collect();
        let (name, input) = if calls.len() > 1 || files.len() > 1 {
            // One yes for all of them, so all of them have to stand there.
            let parts = calls.iter().map(|(_, i)| {
                let [path, old, new, whole] = ["file_path", "old_string", "new_string", "content"].map(|k| text(&i[k]));
                let sides = [("-", old), ("+", new), ("+", whole)];
                let lines = sides.iter().flat_map(|(sign, s)| s.lines().map(move |l| format!("{sign}{l}")));
                [path.to_string()].into_iter().chain(lines).collect::<Vec<_>>().join("\n")
            });
            let content = parts.collect::<Vec<_>>().join("\n\n");
            if files.is_empty() {
                files = calls.iter().filter_map(|(_, i)| i["file_path"].as_str()).collect();
            }
            ("Edit".to_string(), json!({"description": files.join(", "), "content": content}))
        } else {
            let (name, mut input) = calls.swap_remove(0);
            if !files.is_empty() {
                input["description"] = json!(files.join(", "));
            }
            (name, input)
        };
        self.open.push(id.clone());
        self.line.asks(id, &name, &input, &p["options"]);
    }

    fn ended(&mut self, peer: &mut Peer, m: &Value) {
        let (name, stopped) = (&self.ai.name, self.stopping);
        (self.turn, self.stop, self.stopping) = (None, None, false);
        self.open.clear();
        self.tools.clear();
        let note = |text: &str| Some(format!("{name} {text}"));
        let (how, note) = match m["result"]["stopReason"].as_str() {
            Some("cancelled") => (End::Stopped, None),
            Some("max_tokens") => (End::Done, note("reached the longest answer it can give. Write to go on.")),
            Some("max_turn_requests") => (End::Done, note("stopped after many steps. Write to go on.")),
            Some("refusal") => (End::Done, note("does not want to go on with this.")),
            Some(_) => (End::Done, None),
            None if stopped => (End::Stopped, None),
            None => {
                let e = &m["error"];
                // Kiro also says this about a model it does not have.
                self.signed_out = e["code"] == SIGN_IN && self.ai.id != KIRO;
                let more = [&e["data"]["details"], &e["data"]["message"], &e["data"]].map(text);
                let more = more.into_iter().find(|t| !t.is_empty() && *t != text(&e["message"]));
                let why =
                    clean(&[Some(text(&e["message"])), more].into_iter().flatten().collect::<Vec<_>>().join(": "));
                (End::Broke(format!("{name} could not go on: {why}")), None)
            }
        };
        if let Some(note) = note {
            self.talk.note(&note);
        }
        self.talk.end(&how);
        if !self.signed_out
            && let Some((id, words)) = self.queue.pop_front()
        {
            self.prompt(peer, &id, &words);
        }
    }
}

/// What this AI offers in a folder: opens an empty talk there, reads, and takes it away again.
pub fn look(ai: &Ai, dir: &Path) -> Result<Value, Fail> {
    let mut peer = Peer::start(ai, dir, files(&format!("look-{}", ai.id)).1, None)?;
    let found = offers(&mut peer, ai, dir);
    peer.close();
    found.map_err(|bar| match bar {
        Bar::Fix(fix) => unfit(&ai.name, fix),
        Bar::Why(why) => why,
    })
}

fn offers(peer: &mut Peer, ai: &Ai, dir: &Path) -> Result<Value, Bar> {
    let caps = hello(peer, ai)?;
    let offer = RefCell::new(Offer::default());
    let hear = |peer: &mut Peer, m: Value| {
        if m["method"] == "session/update" {
            offer.borrow_mut().take(&m["params"]["update"]);
        } else {
            peer.refuse(&m);
        }
    };
    let ask = json!({"cwd": dir.display().to_string(), "mcpServers": []});
    let new = peer.call("session/new", ask, START, hear);
    offer.borrow_mut().take(&new.as_ref().ok().cloned().unwrap_or_default());
    let new = new.map_err(|miss| bar(peer, ai, miss))?;
    if !offer.borrow().full() {
        peer.listen(SHOWN_WAIT, |peer, m| {
            hear(peer, m);
            offer.borrow().full()
        });
    }
    for way in ["delete", "close"] {
        if !caps["sessionCapabilities"][way].is_null() {
            let _ = peer.call(&format!("session/{way}"), json!({"sessionId": new["sessionId"]}), SET_WAIT, hear);
            break;
        }
    }
    Ok(offer.into_inner().json())
}

#[cfg(test)]
mod tests;
