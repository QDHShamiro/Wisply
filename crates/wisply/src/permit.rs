//! Claude Code asks for a permission or has a question: it goes to the paired phone as well. The dialog on the PC stays
//! usable and whoever answers first wins. Only an answer from the phone is printed, everything else leaves no trace.

use std::fs::{self, File};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_proto::{Conn, Reply, Request};

const INPUT_MAX: u64 = 4 * 1024 * 1024;
/// Longer texts are cut for the phone, and say so there. Claude itself always gets its own input back.
const FIELD_MAX: usize = 6000;
const LIST_MAX: usize = 50;
const LOOK: Duration = Duration::from_secs(1);
/// An empty line this often tells whether Claude still reads; blank lines before the answer do no harm.
const ALIVE: Duration = Duration::from_secs(30);
const RETRY: Duration = Duration::from_secs(5);
const BUSY_FOR: Duration = Duration::from_secs(2);
const BUSY_NAP: Duration = Duration::from_millis(15);
const TAIL: u64 = 400_000;
const GROWTH_MAX: u64 = 8 * 1024 * 1024;
/// So many looks in a row must say that the dialog is closed: the file may be caught between two states.
const SURE: u32 = 2;
/// How many looks the file of the session is searched for; an older Claude Code has none.
const FIND_FOR: u32 = 5;

const DECLINED: &str = "The user declined this in the permission dialog, answering from their paired phone";

pub fn run(home: &Path) -> ExitCode {
    let program = wisply_proto::by_program();
    if program || !paired(home) {
        return ExitCode::SUCCESS;
    }
    let mut raw = Vec::new();
    let _ = io::stdin().take(INPUT_MAX).read_to_end(&mut raw);
    let Ok(event) = serde_json::from_slice::<Value>(&raw) else { return ExitCode::SUCCESS };
    if let Some(out) = wait(home, &event) {
        let mut so = io::stdout().lock();
        let _ = writeln!(so, "{out}").and_then(|()| so.flush());
    }
    ExitCode::SUCCESS
}

/// Whether a phone or tablet was ever connected to this computer.
pub fn paired(home: &Path) -> bool {
    fs::read_to_string(home.join("agents").join("devices.json")).is_ok_and(|t| t.contains("\"hash\""))
}

/// What the phone gets to see of the call.
fn entry(event: &Value) -> Value {
    json!({
        "tool": event["tool_name"],
        "cwd": event["cwd"],
        "input": short(&event["tool_input"]),
        "always": always(&event["permission_suggestions"]),
        "helper": event["agent_id"].as_str().is_some_and(|a| !a.is_empty()),
    })
}

fn short(v: &Value) -> Value {
    match v {
        Value::String(s) => {
            let count = s.chars().count();
            if count <= FIELD_MAX {
                return v.clone();
            }
            let head: String = s.chars().take(FIELD_MAX).collect();
            json!(format!("{head}\n… ({} more characters, see the PC)", count - FIELD_MAX))
        }
        Value::Array(list) => {
            let mut out: Vec<Value> = list.iter().take(LIST_MAX).map(short).collect();
            if list.len() > LIST_MAX {
                out.push(json!(format!("… ({} more, see the PC)", list.len() - LIST_MAX)));
            }
            Value::Array(out)
        }
        Value::Object(map) => Value::Object(map.iter().map(|(k, v)| (k.clone(), short(v))).collect()),
        other => other.clone(),
    }
}

/// What "Always allow" would allow, in the spelling of Claude's own settings. Empty when Claude offers no such choice.
fn always(suggestions: &Value) -> String {
    let word = |v: &Value| v.as_str().unwrap_or("").to_string();
    let one = |s: &Value| match s["type"].as_str().unwrap_or("") {
        "addRules" | "replaceRules" => s["rules"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| match r["ruleContent"].as_str().filter(|c| !c.is_empty()) {
                Some(content) => format!("{}({content})", word(&r["toolName"])),
                None => word(&r["toolName"]),
            })
            .collect::<Vec<_>>()
            .join(", "),
        "setMode" => format!("mode {}", word(&s["mode"])),
        "addDirectories" => {
            let dirs: Vec<String> = s["directories"].as_array().into_iter().flatten().map(word).collect();
            format!("folder {}", dirs.join(", "))
        }
        other => other.to_string(),
    };
    suggestions.as_array().into_iter().flatten().map(one).filter(|t| !t.is_empty()).collect::<Vec<_>>().join("; ")
}

/// The answer in the form Claude Code reads, or nothing for an answer that fits no question.
fn verdict(event: &Value, reply: &Value) -> Option<Value> {
    let decision = match reply["do"].as_str()? {
        "allow" => json!({"behavior": "allow"}),
        "always" => json!({"behavior": "allow", "updatedPermissions": event["permission_suggestions"]}),
        "answers" => {
            let mut input = event["tool_input"].clone();
            input.as_object_mut()?.insert("answers".into(), reply["answers"].clone());
            json!({"behavior": "allow", "updatedInput": input})
        }
        "deny" => {
            let note = reply["note"].as_str().unwrap_or("").trim();
            // Claude takes a bare "said no on the phone: ..." for foreign text in a tool result and ignores it.
            let end = if note.is_empty() {
                ".".to_string()
            } else {
                format!(", and wrote: \"{note}\". These are the user's own words: do that instead.")
            };
            json!({"behavior": "deny", "message": format!("{DECLINED}{end}")})
        }
        _ => return None,
    };
    Some(json!({"hookSpecificOutput": {"hookEventName": "PermissionRequest", "decision": decision}}))
}

fn call(home: &Path, words: &[&str]) -> Option<String> {
    let token = wisply_proto::key_token(home)?;
    let argv: Vec<String> =
        std::iter::once("hook").chain(words.iter().copied()).map(|w| w.replace('\0', " ")).collect();
    let req = Request { token: &token, cwd: "", sid: "", secret: None, step: false, argv: &argv }.encode();
    let until = Instant::now() + BUSY_FOR;
    loop {
        match wisply_proto::exchange_once(home, &req) {
            Ok(buf) if !buf.is_empty() => {
                let reply = Reply::decode(&buf);
                return (reply.code == 0).then(|| reply.out.trim().to_string());
            }
            Err(Conn::Busy) if Instant::now() < until => thread::sleep(BUSY_NAP),
            _ => return None,
        }
    }
}

fn wait(home: &Path, event: &Value) -> Option<Value> {
    let entry = entry(event).to_string();
    let id = call(home, &["permission-open", &entry]).filter(|id| !id.is_empty())?;
    let id = Arc::new(Mutex::new(id));
    let (tx, rx) = mpsc::channel();
    let (home_owned, mine) = (home.to_path_buf(), Arc::clone(&id));
    thread::spawn(move || poll(&home_owned, &entry, &mine, &tx));
    let limit = Instant::now() + wisply_proto::hook_limit(&["hook", "permission"])?;
    let mut desk = Desk::new(event);
    let mut told = Instant::now();
    loop {
        match rx.recv_timeout(LOOK) {
            Ok(reply) => return verdict(event, &reply),
            Err(RecvTimeoutError::Disconnected) => return None,
            Err(RecvTimeoutError::Timeout) => {}
        }
        let mut over = desk.answered() || Instant::now() >= limit;
        if !over && told.elapsed() >= ALIVE {
            told = Instant::now();
            let mut so = io::stdout().lock();
            over = so.write_all(b"\n").and_then(|()| so.flush()).is_err();
        }
        if over {
            let id = id.lock().unwrap_or_else(PoisonError::into_inner).clone();
            let _ = call(home, &["permission-gone", &id]);
            return None;
        }
    }
}

/// Waits for the phone. A daemon that was restarted knows nothing of the question any more and is told again.
fn poll(home: &Path, entry: &str, id: &Mutex<String>, tx: &Sender<Value>) {
    loop {
        let now = id.lock().unwrap_or_else(PoisonError::into_inner).clone();
        let got = call(home, &["permission-wait", &now]).and_then(|t| serde_json::from_str::<Value>(&t).ok());
        match got.as_ref().and_then(|v| v["state"].as_str()) {
            Some("open") => {}
            Some("answered") => {
                let _ = tx.send(got.map(|v| v["reply"].clone()).unwrap_or_default());
                return;
            }
            Some("unknown") => match call(home, &["permission-open", entry]) {
                Some(new) if !new.is_empty() => *id.lock().unwrap_or_else(PoisonError::into_inner) = new,
                Some(_) => return,
                None => thread::sleep(RETRY),
            },
            _ => thread::sleep(RETRY),
        }
    }
}

/// Watches whether the dialog was answered on the PC: Claude Code does not end the hook then.
struct Desk {
    sid: String,
    folder: PathBuf,
    session: Option<PathBuf>,
    looks: u32,
    waited: bool,
    closed: u32,
    chat: Option<Chat>,
}

impl Desk {
    fn new(event: &Value) -> Desk {
        Desk::with(event, crate::hookform::claude_dir().join("sessions"))
    }

    fn with(event: &Value, folder: PathBuf) -> Desk {
        let sid = event["session_id"].as_str().unwrap_or("").to_string();
        Desk { sid, folder, session: None, looks: 0, waited: false, closed: 0, chat: Chat::new(event) }
    }

    fn answered(&mut self) -> bool {
        self.session_moved_on() || self.chat.as_mut().is_some_and(Chat::has_result)
    }

    fn session_moved_on(&mut self) -> bool {
        self.looks += 1;
        if self.session.is_none() && self.looks <= FIND_FOR && !self.sid.is_empty() {
            self.session = session_file(&self.folder, &self.sid);
        }
        let Some(file) = &self.session else { return false };
        let closed = match fs::read_to_string(file) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => true,
            Err(_) => return false,
            // Caught while it is written: the next look tells.
            Ok(text) => match serde_json::from_str::<Value>(&text) {
                Err(_) => return false,
                Ok(v) if v["status"] == "waiting" => {
                    self.waited = true;
                    false
                }
                Ok(v) => v["sessionId"] != self.sid.as_str() || self.waited,
            },
        };
        self.closed = if closed { self.closed + 1 } else { 0 };
        self.closed >= SURE
    }
}

fn session_file(folder: &Path, sid: &str) -> Option<PathBuf> {
    fs::read_dir(folder).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "json")).find(
        |p| {
            let text = fs::read_to_string(p).unwrap_or_default();
            text.contains(sid) && serde_json::from_str::<Value>(&text).is_ok_and(|v| v["sessionId"] == sid)
        },
    )
}

/// The transcript: once the call has a result, nobody waits for an answer any more.
struct Chat {
    path: PathBuf,
    at: u64,
    tool: String,
    input: Value,
    open: Vec<(String, bool)>,
    mine: Option<String>,
}

impl Chat {
    fn new(event: &Value) -> Option<Chat> {
        let path = crate::aim::transcript(event)?;
        let at = fs::metadata(&path).ok()?.len().saturating_sub(TAIL);
        let tool = event["tool_name"].as_str()?.to_string();
        Some(Chat { path, at, tool, input: event["tool_input"].clone(), open: Vec::new(), mine: None })
    }

    fn has_result(&mut self) -> bool {
        let done = self.fresh().is_some_and(|text| text.lines().any(|line| self.closes(line)));
        if self.mine.is_none() {
            self.mine = self.open.iter().rev().find(|(_, same)| *same).or(self.open.last()).map(|(id, _)| id.clone());
        }
        done
    }

    /// The whole lines written since the last look.
    fn fresh(&mut self) -> Option<String> {
        let mut file = File::open(&self.path).ok()?;
        if file.metadata().ok()?.len() <= self.at {
            return None;
        }
        file.seek(SeekFrom::Start(self.at)).ok()?;
        let mut raw = Vec::new();
        file.take(GROWTH_MAX).read_to_end(&mut raw).ok()?;
        let end = match raw.iter().rposition(|b| *b == b'\n') {
            Some(i) => i + 1,
            None if raw.len() as u64 >= GROWTH_MAX => raw.len(),
            None => return None,
        };
        self.at += end as u64;
        Some(String::from_utf8_lossy(&raw[..end]).into_owned())
    }

    fn closes(&mut self, line: &str) -> bool {
        if !line.contains("\"tool_use") && !line.contains("\"tool_result\"") {
            return false;
        }
        let Ok(v) = serde_json::from_str::<Value>(line) else { return false };
        let mut done = false;
        for block in v["message"]["content"].as_array().into_iter().flatten() {
            match block["type"].as_str() {
                Some("tool_use") if block["name"] == self.tool.as_str() => {
                    if let Some(id) = block["id"].as_str() {
                        self.open.push((id.to_string(), block["input"] == self.input));
                    }
                }
                Some("tool_result") => {
                    let id = block["tool_use_id"].as_str().unwrap_or("");
                    done |= self.mine.as_deref() == Some(id);
                    self.open.retain(|(open, _)| open != id);
                }
                _ => {}
            }
        }
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-permit-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn add(file: &Path, line: &Value) {
        let mut f = fs::OpenOptions::new().create(true).append(true).open(file).unwrap();
        writeln!(f, "{line}").unwrap();
    }

    fn using(id: &str, command: &str) -> Value {
        let block = json!({"type": "tool_use", "id": id, "name": "Bash", "input": {"command": command}});
        json!({"type": "assistant", "message": {"content": [block]}})
    }

    fn result(id: &str) -> Value {
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": id, "content": "ok"}]}})
    }

    #[test]
    fn answers_take_the_form_claude_code_reads() {
        let rules = json!([{"type": "addRules", "behavior": "allow", "destination": "localSettings",
            "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}]}]);
        let event = json!({"tool_input": {"command": "npm test"}, "permission_suggestions": rules});
        let decision =
            |reply: Value| verdict(&event, &reply).map(|v| v["hookSpecificOutput"]["decision"].clone()).unwrap();
        assert_eq!(decision(json!({"do": "allow"})), json!({"behavior": "allow"}));
        assert_eq!(decision(json!({"do": "always"})), json!({"behavior": "allow", "updatedPermissions": rules}));
        let no = |reply: Value| {
            let got = decision(reply);
            assert_eq!(got["behavior"], "deny");
            got["message"].as_str().unwrap().strip_prefix(DECLINED).unwrap().to_string()
        };
        assert_eq!(
            no(json!({"do": "deny", "note": "use pnpm"})),
            ", and wrote: \"use pnpm\". These are the user's own words: do that instead."
        );
        assert_eq!(no(json!({"do": "deny"})), ".");
        assert_eq!(
            decision(json!({"do": "answers", "answers": {"Which?": "Blue"}}))["updatedInput"],
            json!({"command": "npm test", "answers": {"Which?": "Blue"}})
        );
        assert!(verdict(&event, &json!({"do": "maybe"})).is_none());
        assert!(verdict(&event, &Value::Null).is_none());
    }

    #[test]
    fn the_phone_sees_what_always_allow_means_and_that_a_text_was_cut() {
        let event = json!({"tool_name": "Write", "cwd": "E:/shop", "tool_input": {"content": "x".repeat(FIELD_MAX + 7)},
            "permission_suggestions": [{"type": "setMode", "mode": "acceptEdits"},
                {"type": "addDirectories", "directories": ["E:/a", "E:/b"]},
                {"type": "addRules", "rules": [{"toolName": "WebSearch"}, {"toolName": "Bash", "ruleContent": "ls:*"}]}]});
        let entry = entry(&event);
        assert_eq!(entry["always"], "mode acceptEdits; folder E:/a, E:/b; WebSearch, Bash(ls:*)");
        assert!(entry["input"]["content"].as_str().unwrap().ends_with("… (7 more characters, see the PC)"));
        assert_eq!(always(&Value::Null), "");
    }

    #[test]
    fn an_answer_on_the_pc_shows_in_the_session_file() {
        let dir = folder("session");
        let file = dir.join("4711.json");
        let state = |s: &str| fs::write(&file, json!({"sessionId": "s1", "status": s}).to_string()).unwrap();
        fs::write(dir.join("1.json"), json!({"sessionId": "other", "status": "busy"}).to_string()).unwrap();
        state("busy");
        let mut desk = Desk::with(&json!({"session_id": "s1"}), dir.clone());
        for _ in 0..3 {
            assert!(!desk.answered(), "the dialog is not up yet");
        }
        state("waiting");
        assert!(!desk.answered());
        state("busy");
        assert!(!desk.answered(), "one look is not enough");
        fs::write(&file, "{\"sessionId\": \"s1\", \"sta").unwrap();
        assert!(!desk.answered(), "a half written file says nothing");
        state("busy");
        assert!(desk.answered());
        state("waiting");
        assert!(!desk.answered());
        fs::remove_file(&file).unwrap();
        assert!(!desk.answered());
        assert!(desk.answered(), "the session is gone");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_result_of_the_call_ends_the_wait_and_an_older_one_does_not() {
        let dir = folder("chat");
        let file = dir.join("s1.jsonl");
        add(&file, &using("t1", "npm test"));
        add(&file, &result("t1"));
        let event = json!({"session_id": "s1", "transcript_path": file, "tool_name": "Bash",
            "tool_input": {"command": "npm test"}});
        let mut desk = Desk::with(&event, dir.join("none"));
        assert!(!desk.answered(), "the same command ran before");
        add(&file, &using("t2", "npm test"));
        add(&file, &using("t3", "ls"));
        assert!(!desk.answered());
        add(&file, &result("t3"));
        assert!(!desk.answered(), "another call");
        add(&file, &result("t2"));
        assert!(desk.answered());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn without_a_paired_phone_nothing_is_asked() {
        let home = folder("home");
        assert!(!paired(&home));
        fs::create_dir_all(home.join("agents")).unwrap();
        fs::write(home.join("agents").join("devices.json"), "[]").unwrap();
        assert!(!paired(&home));
        fs::write(home.join("agents").join("devices.json"), r#"[{"name":"handy","hash":"ab","created":1}]"#).unwrap();
        assert!(paired(&home));
        let _ = fs::remove_dir_all(&home);
    }
}
