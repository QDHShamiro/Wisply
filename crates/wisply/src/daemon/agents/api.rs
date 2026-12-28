use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{Value, json};
use wisply_core::Fail;

use super::auth::{Auth, PairError, Verdict};
use super::board::safe_id;
use super::extra;
use super::far;
use super::files;
use super::model::{Row, Status};
use super::plan;
use super::remote::{self, Input, Shot};
use super::speech;
use super::tasks::{self, Answer, Start};

pub const BODY_MAX: usize = 16 * 1024;
const REPLY_MAX: usize = 4000;

pub trait Backend: Send + Sync {
    fn rows(&self) -> Result<Vec<Row>, Fail>;
    fn tail(&self, row: &Row) -> Vec<String>;
    fn reply(&self, row: &Row, text: &str) -> Result<(), Fail>;
    fn stop(&self, row: &Row) -> Result<(), Fail>;
    fn status(&self) -> Value;
    fn projects(&self) -> Vec<Value> {
        Vec::new()
    }
    fn start(&self, _: &Start) -> Result<(), Fail> {
        Err(Fail::new("starting is not supported here"))
    }
    fn asks(&self) -> Vec<Value> {
        Vec::new()
    }
    /// The code of the refusal: 404 without such an open question, 409 for one that is already past.
    fn answer(&self, _: &str, _: &Answer) -> Result<Value, u16> {
        Err(404)
    }
    fn screen(&self, _: u32) -> Option<Shot> {
        None
    }
    fn cursor(&self) -> Option<(f64, f64)> {
        None
    }
    fn input(&self, _: &Input) -> Result<(), Fail> {
        Err(Fail::new("no remote control here"))
    }
    fn apps(&self) -> Vec<(String, String)> {
        Vec::new()
    }
    fn action(&self, _: &str) -> Result<(), Fail> {
        Err(Fail::new("no remote control here"))
    }
    fn pc(&self) -> Value {
        json!({})
    }
    fn todos(&self) -> Vec<Value> {
        Vec::new()
    }
    /// The user's own folders the phone may look into, the one for files from the phone first.
    fn folders(&self) -> Vec<(String, PathBuf)> {
        Vec::new()
    }
    fn received(&self, _: &Path) {}
    fn speech(&self, _: &Path, _: Option<&str>) -> Result<String, Fail> {
        Err(Fail::new("no speech-to-text here"))
    }
    /// A command of the window about its sessions, with its exit code and what it says.
    fn live(&self, _: &[String], _: Option<&str>) -> (i32, String) {
        (1, "err: no sessions here".into())
    }
}

pub struct Api {
    pub home: PathBuf,
    pub auth: Auth,
    pub backend: Box<dyn Backend>,
}

pub type Work = Box<dyn FnOnce(&Api) -> Value + Send>;

pub enum Reply {
    Json(u16, Value),
    Stream(u64),
    /// A part of a file and the size of the whole one.
    Bytes(Vec<u8>, u64),
    /// Takes longer than a relay waits for a first word.
    Slow(Work),
}

pub fn fail(code: u16, word: &str) -> Reply {
    Reply::Json(code, json!({"error": word}))
}

fn denied() -> Reply {
    fail(401, "unauthorized")
}

fn query_since(query: &str, last_event_id: Option<&str>) -> u64 {
    query
        .split('&')
        .find_map(|kv| kv.strip_prefix("since="))
        .and_then(|v| v.parse().ok())
        .or_else(|| last_event_id.and_then(|v| v.trim().parse().ok()))
        .unwrap_or(0)
}

impl Api {
    pub fn handle(
        &self,
        method: &str,
        target: &str,
        auth: Option<&str>,
        last_event_id: Option<&str>,
        peer: &str,
        body: &[u8],
    ) -> Reply {
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let now = Instant::now();
        if path == "/v1/pair" {
            return if method == "POST" { self.pair(peer, body, now) } else { denied() };
        }
        match self.auth.check(auth, now) {
            Verdict::Denied => return denied(),
            Verdict::Limited => return fail(429, "slow down"),
            Verdict::Allowed(_) => {}
        }
        let parts: Vec<&str> = path.trim_matches('/').split('/').collect();
        match (method, parts.as_slice()) {
            ("GET", ["v1", "status"]) => Reply::Json(200, self.backend.status()),
            ("GET", ["v1", "events"]) => Reply::Stream(query_since(query, last_event_id)),
            ("GET", ["v1", "agents"]) => match self.backend.rows() {
                Ok(rows) => Reply::Json(200, Value::Array(rows.iter().map(|r| self.wire(r)).collect())),
                Err(_) => fail(502, "claude is not answering"),
            },
            ("GET", ["v1", "agents", id]) => self.with_row(id, |row| {
                let mut v = self.wire(row);
                v["tail"] = json!(self.backend.tail(row));
                extra::attach(&mut v, &self.home, row);
                Reply::Json(200, v)
            }),
            ("POST", ["v1", "agents", id, "reply"]) => self.with_row(id, |row| self.reply(row, body)),
            ("POST", ["v1", "agents", id, "stop"]) => self.with_row(id, |row| match self.backend.stop(row) {
                Ok(()) => Reply::Json(202, json!({})),
                Err(_) => fail(502, "claude did not stop it"),
            }),
            ("POST", ["v1", "agents"]) => self.start(body),
            ("GET", ["v1", "projects"]) => Reply::Json(200, Value::Array(self.backend.projects())),
            ("GET", ["v1", "asks"]) => Reply::Json(200, Value::Array(self.backend.asks())),
            ("POST", ["v1", "asks", id, "answer"]) => self.answer(id, body),
            (m, p) => remote::route(self, m, p, query, body)
                .or_else(|| plan::route(self, m, p, query, body))
                .or_else(|| files::route(self, m, p, query, body))
                .or_else(|| speech::route(self, m, p, query, body))
                .or_else(|| far::route(self, m, p, query, body))
                .unwrap_or_else(|| fail(404, "not found")),
        }
    }

    fn start(&self, body: &[u8]) -> Reply {
        let Some(mut start) = tasks::parse_start(body) else { return fail(400, "text needed") };
        let Some(dir) = tasks::allowed(&self.backend.projects(), &start.dir) else {
            return fail(403, "not a known project");
        };
        start.dir = dir;
        match self.backend.start(&start) {
            Ok(()) => Reply::Json(202, json!({"dir": start.dir, "name": start.name})),
            Err(_) => fail(502, "claude did not start it"),
        }
    }

    fn answer(&self, id: &str, body: &[u8]) -> Reply {
        if id.is_empty() || id.len() > 32 || !id.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return fail(404, "not found");
        }
        let Some(answer) = tasks::parse_answer(body) else { return fail(400, "answer needed") };
        match self.backend.answer(id, &answer) {
            Ok(v) => Reply::Json(200, v),
            Err(409) => fail(409, "already answered"),
            Err(code) => fail(code, "no open question"),
        }
    }

    fn wire(&self, row: &Row) -> Value {
        let mut v = row.json();
        extra::flag(&mut v, &self.home, row);
        v
    }

    fn with_row(&self, id: &str, run: impl FnOnce(&Row) -> Reply) -> Reply {
        if !safe_id(id) {
            return fail(404, "not found");
        }
        match self.backend.rows() {
            Ok(rows) => rows.iter().find(|r| r.id == id).map_or_else(|| fail(404, "not found"), run),
            Err(_) => fail(502, "claude is not answering"),
        }
    }

    fn reply(&self, row: &Row, body: &[u8]) -> Reply {
        let text = serde_json::from_slice::<Value>(body)
            .ok()
            .and_then(|v| v["text"].as_str().map(|t| t.trim().to_string()))
            .filter(|t| !t.is_empty() && t.chars().count() <= REPLY_MAX);
        let Some(text) = text else { return fail(400, "text needed") };
        if !row.background || row.status == Status::Running {
            return fail(409, "not ready for a reply");
        }
        match self.backend.reply(row, &text) {
            Ok(()) => Reply::Json(202, json!({})),
            Err(_) => fail(502, "claude did not take it"),
        }
    }

    fn pair(&self, peer: &str, body: &[u8], now: Instant) -> Reply {
        let v: Value = serde_json::from_slice(body).unwrap_or(Value::Null);
        let (code, device) = (v["code"].as_str().unwrap_or(""), v["device"].as_str().unwrap_or(""));
        let created = super::board::now();
        match self.auth.redeem(code, device, peer, now, created) {
            Ok((token, name)) => Reply::Json(200, json!({"token": token, "name": name})),
            Err(PairError::Limited) => fail(429, "slow down"),
            Err(PairError::Rejected) => denied(),
            Err(PairError::Failed) => fail(500, "could not save"),
        }
    }
}

#[cfg(test)]
pub mod fake {
    use std::sync::Mutex;

    use super::*;

    #[derive(Default)]
    pub struct Fake {
        pub calls: Mutex<Vec<String>>,
        pub folders: Vec<(String, PathBuf)>,
        pub project: Option<PathBuf>,
    }

    pub fn row(id: &str, status: Status) -> Row {
        Row {
            id: id.into(),
            sid: format!("sid-{id}"),
            ai: String::new(),
            account: String::new(),
            name: "job".into(),
            dir: "C:\\private\\place".into(),
            dir_short: "place".into(),
            background: true,
            status,
            since: 10,
            last_line: "ok".into(),
            tokens: 5,
            cost: 0.5,
            context: 0,
            model: "sonnet-5-5".into(),
            effort: "high".into(),
            ultracode: false,
            reset_at: None,
        }
    }

    impl Backend for std::sync::Arc<Fake> {
        fn rows(&self) -> Result<Vec<Row>, Fail> {
            Ok(vec![row("aa11", Status::Done), row("bb22", Status::Running)])
        }

        fn tail(&self, _: &Row) -> Vec<String> {
            vec!["line one".into()]
        }

        fn reply(&self, row: &Row, text: &str) -> Result<(), Fail> {
            self.calls.lock().unwrap().push(format!("reply {} {text}", row.id));
            Ok(())
        }

        fn live(&self, argv: &[String], body: Option<&str>) -> (i32, String) {
            self.calls.lock().unwrap().push(format!("live {} {}", argv.join(" "), body.unwrap_or("-")));
            (0, json!({"id": "aa11", "text": "ghp_abcdefghijklmnopqrstuvwxyz0123456789"}).to_string())
        }

        fn stop(&self, row: &Row) -> Result<(), Fail> {
            self.calls.lock().unwrap().push(format!("stop {}", row.id));
            Ok(())
        }

        fn projects(&self) -> Vec<Value> {
            let dir = self.project.clone().unwrap_or_else(|| "E:/known".into());
            vec![json!({"dir": dir, "name": "known"})]
        }

        fn start(&self, s: &Start) -> Result<(), Fail> {
            self.calls.lock().unwrap().push(format!("start {} {} {}", s.dir, s.name, s.text));
            Ok(())
        }

        fn answer(&self, id: &str, a: &Answer) -> Result<Value, u16> {
            if id != "q1" {
                return Err(404);
            }
            if a.step.is_some_and(|s| s != 0) {
                return Err(409);
            }
            self.calls.lock().unwrap().push(format!("answer {id} {}", a.text));
            Ok(json!({"id": id, "answer": a.text}))
        }

        fn screen(&self, width: u32) -> Option<Shot> {
            Some(Shot { jpeg: width.to_be_bytes().to_vec(), w: width, h: width / 2 })
        }

        fn input(&self, i: &Input) -> Result<(), Fail> {
            self.calls.lock().unwrap().push(format!("input {i:?}"));
            Ok(())
        }

        fn apps(&self) -> Vec<(String, String)> {
            vec![("Brave".into(), "C:/b.exe".into())]
        }

        fn action(&self, name: &str) -> Result<(), Fail> {
            self.calls.lock().unwrap().push(format!("action {name}"));
            Ok(())
        }

        fn todos(&self) -> Vec<Value> {
            vec![json!({"id": 7, "project": "p", "task": "Mathe lernen", "priority": "high", "status": "open"})]
        }

        fn folders(&self) -> Vec<(String, PathBuf)> {
            self.folders.clone()
        }

        fn speech(&self, file: &Path, lang: Option<&str>) -> Result<String, Fail> {
            let heard = std::fs::read_to_string(file).unwrap();
            if heard == "game" { Err(Fail::new("paused")) } else { Ok(format!("{heard} {}", lang.unwrap_or("?"))) }
        }

        fn status(&self) -> Value {
            json!({"version": "t", "pc": {"free_gb_c": 12, "game_mode": false}, "limit": {"hit": false, "reset_at": null}})
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::fake::Fake;
    use super::*;

    fn api(tag: &str) -> (Api, Arc<Fake>, String, PathBuf) {
        let home = std::env::temp_dir().join(format!("wisply-agents-api-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let fake = Arc::new(Fake::default());
        let api = Api { home: home.clone(), auth: Auth::new(&home), backend: Box::new(Arc::clone(&fake)) };
        let code = api.auth.new_code("handy", Instant::now()).unwrap();
        let body = json!({"code": code, "device": "handy"}).to_string();
        let Reply::Json(200, v) = api.handle("POST", "/v1/pair", None, None, "1.1.1.1", body.as_bytes()) else {
            panic!("pair")
        };
        let header = format!("Bearer {}", v["token"].as_str().unwrap());
        (api, fake, header, home)
    }

    fn code_of(r: Reply) -> u16 {
        match r {
            Reply::Json(c, _) => c,
            _ => 200,
        }
    }

    #[test]
    fn every_path_but_pair_needs_a_token_and_says_nothing_else() {
        let (api, _, header, home) = api("auth");
        for (m, p) in [
            ("GET", "/v1/status"),
            ("GET", "/v1/agents"),
            ("GET", "/v1/agents/aa11"),
            ("POST", "/v1/agents/aa11/stop"),
            ("GET", "/v1/events"),
            ("GET", "/nothing"),
            ("GET", "/v1/agents/zz99"),
        ] {
            for h in [None, Some("Bearer wrong")] {
                let Reply::Json(code, v) = api.handle(m, p, h, None, "p", b"") else { panic!("{p}") };
                assert_eq!((code, v), (401, json!({"error": "unauthorized"})), "{m} {p}");
            }
        }
        assert_eq!(code_of(api.handle("GET", "/v1/status", Some(&header), None, "p", b"")), 200);
        assert_eq!(code_of(api.handle("GET", "/nothing", Some(&header), None, "p", b"")), 404);
        assert_eq!(code_of(api.handle("GET", "/v1/pair", None, None, "p", b"")), 401);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_board_shows_only_the_contract_fields() {
        let (api, _, header, home) = api("board");
        let Reply::Json(200, v) = api.handle("GET", "/v1/agents", Some(&header), None, "p", b"") else { panic!() };
        let first = v[0].as_object().unwrap();
        let mut keys: Vec<&str> = first.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            [
                "account",
                "account_id",
                "ai",
                "ai_name",
                "cost_est",
                "dir_short",
                "effort",
                "has_result",
                "id",
                "last_line",
                "model",
                "name",
                "since",
                "status",
                "tokens"
            ]
        );
        assert!(!v.to_string().contains("private"));
        let Reply::Json(200, one) = api.handle("GET", "/v1/agents/aa11", Some(&header), None, "p", b"") else {
            panic!()
        };
        assert_eq!(one["tail"], json!(["line one"]));
        assert_eq!(code_of(api.handle("GET", "/v1/agents/..%2f", Some(&header), None, "p", b"")), 404);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn reply_and_stop_reach_the_backend_and_bad_input_is_refused() {
        let (api, fake, header, home) = api("act");
        let h = Some(header.as_str());
        let go = |p: &str, b: &str| code_of(api.handle("POST", p, h, None, "p", b.as_bytes()));
        assert_eq!(go("/v1/agents/aa11/reply", r#"{"text":" weiter "}"#), 202);
        assert_eq!(go("/v1/agents/aa11/reply", r#"{"text":""}"#), 400);
        assert_eq!(go("/v1/agents/aa11/reply", "garbage"), 400);
        assert_eq!(go("/v1/agents/bb22/reply", r#"{"text":"x"}"#), 409);
        assert_eq!(go("/v1/agents/zz99/reply", r#"{"text":"x"}"#), 404);
        assert_eq!(go("/v1/agents/bb22/stop", ""), 202);
        assert_eq!(*fake.calls.lock().unwrap(), ["reply aa11 weiter", "stop bb22"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn new_tasks_only_start_in_known_projects_and_questions_get_answers() {
        let (api, fake, header, home) = api("task");
        let h = Some(header.as_str());
        let go = |p: &str, b: &str| code_of(api.handle("POST", p, h, None, "p", b.as_bytes()));
        assert_eq!(go("/v1/agents", r#"{"dir":"e:/KNOWN/","text":"bau es"}"#), 202);
        assert_eq!(go("/v1/agents", r#"{"dir":"C:/Windows","text":"bau es"}"#), 403);
        assert_eq!(go("/v1/agents", r#"{"dir":"E:/known","text":""}"#), 400);
        assert_eq!(go("/v1/asks/q1/answer", r#"{"answer":"ja"}"#), 200);
        assert_eq!(go("/v1/asks/q1/answer", r#"{"answer":"ja","step":1}"#), 409);
        assert_eq!(go("/v1/asks/q2/answer", r#"{"answer":"ja"}"#), 404);
        assert_eq!(go("/v1/asks/q..1/answer", r#"{"answer":"ja"}"#), 404);
        assert_eq!(code_of(api.handle("GET", "/v1/projects", h, None, "p", b"")), 200);
        assert_eq!(code_of(api.handle("GET", "/v1/asks", None, None, "p", b"")), 401);
        assert_eq!(*fake.calls.lock().unwrap(), ["start E:/known Handy KNOWN bau es", "answer q1 ja"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn remote_control_needs_a_token_known_actions_and_a_yes_for_risky_ones() {
        let (api, fake, header, home) = api("remote");
        let h = Some(header.as_str());
        let go = |p: &str, b: &str| code_of(api.handle("POST", p, h, None, "p", b.as_bytes()));
        assert_eq!(go("/v1/input", r#"{"kind":"key","combo":"ctrl+c"}"#), 202);
        assert_eq!(go("/v1/input", r#"{"kind":"move","x":3,"y":0}"#), 400);
        assert_eq!(go("/v1/actions/lock", ""), 202);
        assert_eq!(go("/v1/actions/shutdown", ""), 428);
        assert_eq!(go("/v1/actions/shutdown", r#"{"sure":true}"#), 202);
        assert_eq!(go("/v1/actions/open-Brave", ""), 202);
        assert_eq!(go("/v1/actions/open-cmd", ""), 404);
        let Reply::Json(200, shot) = api.handle("GET", "/v1/screen?w=640", h, None, "p", b"") else { panic!() };
        assert_eq!(shot["jpeg"], "AAACgA==");
        assert_eq!(shot["h"], 320);
        let again = format!("/v1/screen?w=640&seen={}", shot["hash"].as_str().unwrap());
        let Reply::Json(200, same) = api.handle("GET", &again, h, None, "p", b"") else { panic!() };
        assert_eq!(same, json!({"same": true, "hash": shot["hash"], "at": null}));
        let Reply::Json(200, list) = api.handle("GET", "/v1/actions", h, None, "p", b"") else { panic!() };
        assert_eq!(list["apps"], json!(["Brave"]));
        assert_eq!(code_of(api.handle("GET", "/v1/screen", None, None, "p", b"")), 401);
        assert_eq!(code_of(api.handle("POST", "/v1/input", None, None, "p", b"{}")), 401);
        let calls = fake.calls.lock().unwrap().clone();
        assert_eq!(calls, ["input Key(\"ctrl+c\")", "action lock", "action shutdown", "action open-Brave"]);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn events_stream_starts_from_the_asked_number() {
        let (api, _, header, home) = api("ev");
        let h = Some(header.as_str());
        let Reply::Stream(n) = api.handle("GET", "/v1/events?since=7", h, None, "p", b"") else { panic!() };
        assert_eq!(n, 7);
        let Reply::Stream(n) = api.handle("GET", "/v1/events", h, Some("9"), "p", b"") else { panic!() };
        assert_eq!(n, 9);
        let _ = std::fs::remove_dir_all(&home);
    }
}
