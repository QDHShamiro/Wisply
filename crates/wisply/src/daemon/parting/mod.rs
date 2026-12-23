//! The old address of Claude Code: up to Wisply 6 its requests went through `http://127.0.0.1:47851` ("Wisply Auto").
//!
//! That is gone, and the first start takes it out of the Claude settings. A chat that was open during the update still
//! talks to the old address until it is closed, so for two weeks what arrives there goes on to Anthropic as it came.
//! Nothing is chosen or written down; only the model name `wisply-auto`, which Anthropic never knew, becomes Sonnet.

mod forward;
mod http;
mod settings;

use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use super::config;

const BASE: &str = "ANTHROPIC_BASE_URL";
const MODEL: &str = "wisply-auto";
const SONNET: &str = "claude-sonnet-5-5";
const ANTHROPIC: &str = "https://api.anthropic.com";
const PORT: u16 = 47851;
const KEYS: [&str; 5] = ["auto", "auto_pick", "auto_port", "auto_record", "auto_upstream"];
const KEEP_S: u64 = 14 * 86_400;
const BIND_TRIES: u32 = 60;
const BIND_NAP: Duration = Duration::from_millis(500);
const NAP: Duration = Duration::from_millis(20);

/// Where the old address was and what the user had before it.
struct Old {
    port: u16,
    upstream: String,
    /// When it was taken out of the settings, 0 as long as it was not.
    at: u64,
}

fn note(home: &Path) -> PathBuf {
    home.join("auto").join("gone.json")
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Old {
    fn of(home: &Path) -> Self {
        let noted = std::fs::read_to_string(note(home)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        if let Some(v) = noted {
            return Self {
                port: v["port"].as_u64().and_then(|p| u16::try_from(p).ok()).unwrap_or(PORT),
                upstream: v["upstream"].as_str().unwrap_or_default().to_string(),
                at: v["at"].as_u64().unwrap_or(0),
            };
        }
        let cfg = config::load(home);
        Self {
            port: config::text(&cfg, "auto_port").parse().unwrap_or(PORT),
            upstream: config::text(&cfg, "auto_upstream"),
            at: 0,
        }
    }

    fn url(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    fn save(&self, home: &Path) -> bool {
        let row = json!({"at": self.at, "port": self.port, "upstream": self.upstream});
        std::fs::create_dir_all(home.join("auto")).is_ok() && wisply_core::save(&note(home), row.to_string()).is_ok()
    }

    /// Chats from before the update may still be open.
    fn needed(&self, now: u64) -> bool {
        self.at > 0 && now.saturating_sub(self.at) < KEEP_S
    }
}

/// A Wisply with its own `WISPLY_HOME` (tests, a second copy) is not the one Claude was set up for: it stays out of the
/// port and the Claude settings unless `WISPLY_AUTO` asks for it. Setup and the updater start the daemon with
/// `WISPLY_HOME` set to the normal home, which is still the real one.
fn mine(home: &Path) -> bool {
    std::env::var_os("WISPLY_HOME").is_none() || std::env::var_os("WISPLY_AUTO").is_some() || is_default_home(home)
}

fn is_default_home(home: &Path) -> bool {
    let user = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from);
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    user.is_some_and(|u| norm(&u.join(".wisply")) == norm(home))
}

fn is_old(url: &str) -> bool {
    let low = url.trim().trim_end_matches('/').to_lowercase();
    low.strip_prefix("http://")
        .and_then(|rest| rest.strip_suffix(&format!(":{PORT}")))
        .is_some_and(|host| host == "127.0.0.1" || host == "localhost")
}

/// A Claude started from a chat that still has the old address goes to Anthropic itself.
pub fn drop_old(cmd: &mut Command) {
    if std::env::var(BASE).is_ok_and(|url| is_old(&url)) {
        cmd.env_remove(BASE);
    }
}

/// Takes the old address and the `/model` entry out of the Claude settings. The line to show when something changed.
pub fn clean(home: &Path) -> Option<String> {
    if !mine(home) {
        return None;
    }
    clean_file(home, &crate::setup::claude_env::settings_file())
}

fn clean_file(home: &Path, file: &Path) -> Option<String> {
    let mut old = Old::of(home);
    if settings::points_at(file, &old.url()) {
        // Written first: whoever starts next must know that open chats still need the address.
        old.at = now();
        old.save(home);
    }
    let changed = match settings::off(file, &old.url(), &old.upstream) {
        Ok(changed) => changed,
        Err(why) => return Some(format!("Wisply Auto is still in the Claude settings: {why}")),
    };
    config::forget(home, &KEYS);
    changed.then(|| {
        "Wisply Auto is gone: Claude talks to Anthropic itself again, so /remote-control works (restart a chat that is \
         open now first)"
            .to_string()
    })
}

pub fn start(home: PathBuf) {
    if !mine(&home) {
        return;
    }
    clean(&home);
    let old = Old::of(&home);
    if old.needed(now()) {
        let _ = thread::Builder::new().name("parting".into()).spawn(move || listen(old));
    }
}

/// The daemon before the update may hold the port for a moment, so this waits for it.
fn listen(old: Old) {
    for _ in 0..BIND_TRIES {
        if let Ok(listener) = TcpListener::bind(("127.0.0.1", old.port)) {
            let upstream = if old.upstream.is_empty() { ANTHROPIC.to_string() } else { old.upstream };
            return serve(&listener, &Arc::new(upstream));
        }
        thread::sleep(BIND_NAP);
    }
    eprintln!("wisply: 127.0.0.1:{} is taken, chats from before the update need a restart", old.port);
}

fn serve(listener: &TcpListener, upstream: &Arc<String>) {
    loop {
        match listener.accept() {
            Ok((conn, _)) => {
                let upstream = Arc::clone(upstream);
                let _ = thread::Builder::new().name("parting-conn".into()).spawn(move || handle(conn, &upstream));
            }
            Err(_) => thread::sleep(NAP),
        }
    }
}

fn handle(mut conn: TcpStream, upstream: &str) {
    let _ = conn.set_nodelay(true);
    let mut req = match http::read_request(&mut conn) {
        Ok(req) => req,
        Err(status) => return http::error(&mut conn, status, "wisply: cannot read the request"),
    };
    let body = known_model(std::mem::take(&mut req.body));
    if let Err(why) = forward::forward(&mut conn, &req, body, upstream) {
        http::error(&mut conn, 502, &format!("wisply: {why}"));
    }
}

/// The body as it came, except for a chat that still runs on the model name only Wisply knew.
fn known_model(body: Vec<u8>) -> Vec<u8> {
    let name = MODEL.as_bytes();
    if !body.windows(name.len()).any(|w| w == name) {
        return body;
    }
    let Ok(mut v) = serde_json::from_slice::<Value>(&body) else { return body };
    if v["model"] != MODEL {
        return body;
    }
    v["model"] = SONNET.into();
    serde_json::to_vec(&v).unwrap_or(body)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::{Read, Write};

    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-parting-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn an_update_cleans_the_settings_and_keeps_open_chats_alive() {
        let home = scratch("update");
        let file = home.join("settings.json");
        fs::write(home.join("config.json"), r#"{"auto":true,"auto_port":47999,"pointer":false}"#).unwrap();
        let base = "http://127.0.0.1:47999";
        fs::write(&file, json!({"model": MODEL, "env": {"ANTHROPIC_BASE_URL": base}}).to_string()).unwrap();
        assert!(clean_file(&home, &file).unwrap().contains("/remote-control works"));
        assert_eq!(fs::read_to_string(&file).unwrap().split_whitespace().collect::<String>(), "{}");
        let old = Old::of(&home);
        assert_eq!(old.port, 47999, "the port outlives the config keys");
        assert!(old.needed(now()) && !old.needed(now() + KEEP_S));
        let cfg: Value = serde_json::from_str(&fs::read_to_string(home.join("config.json")).unwrap()).unwrap();
        assert_eq!(cfg, json!({"pointer": false}));
        assert_eq!(clean_file(&home, &file), None, "the second start has nothing to do");
        assert!(Old::of(&home).needed(now()));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_fresh_install_opens_no_port() {
        let home = scratch("fresh");
        let file = home.join("settings.json");
        fs::write(&file, r#"{"model":"opus"}"#).unwrap();
        assert_eq!(clean_file(&home, &file), None);
        assert!(!Old::of(&home).needed(now()));
        assert!(!note(&home).exists());
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn only_the_old_address_counts_as_old() {
        assert!(is_old("http://127.0.0.1:47851") && is_old("http://LOCALHOST:47851/"));
        assert!(!is_old("https://api.anthropic.com") && !is_old("http://127.0.0.1:4785"));
        assert!(!is_old("http://127.0.0.1:47851.example.com") && !is_old("http://proxy.example:47851"));
    }

    #[test]
    fn the_normal_home_is_mine_even_with_wisply_home_set() {
        let user = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap();
        assert!(is_default_home(&PathBuf::from(user).join(".wisply")));
        assert!(!is_default_home(&std::env::temp_dir().join("lt-other-home")));
    }

    #[test]
    fn only_the_model_name_of_wisply_is_replaced() {
        let chat = br#"{"model": "claude-opus-5-5",  "messages": [{"content": "what was wisply-auto"}]}"#.to_vec();
        assert_eq!(known_model(chat.clone()), chat, "byte for byte, so the prompt cache holds");
        let own = known_model(br#"{"model":"wisply-auto","max_tokens":5}"#.to_vec());
        assert_eq!(String::from_utf8(own).unwrap(), format!(r#"{{"model":"{SONNET}","max_tokens":5}}"#));
    }

    /// One request through the old address against a stand-in for Anthropic: what it got and what came back.
    fn round(status: &'static str, body: &'static str) -> (String, String) {
        let behind = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let upstream = format!("http://{}", behind.local_addr().unwrap());
        let seen = thread::spawn(move || {
            let (mut conn, _) = behind.accept().unwrap();
            let req = http::read_request(&mut conn).unwrap();
            let head = format!("HTTP/1.1 {status}\r\nrequest-id: r1\r\ncontent-length: {}\r\n\r\n", body.len());
            conn.write_all(head.as_bytes()).unwrap();
            conn.write_all(body.as_bytes()).unwrap();
            let key = req.header("authorization").unwrap_or_default().to_string();
            format!("{} {} {key} {}", req.method, req.target, String::from_utf8(req.body).unwrap())
        });
        let front = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut client = TcpStream::connect(front.local_addr().unwrap()).unwrap();
        let worker = thread::spawn(move || handle(front.accept().unwrap().0, &upstream));
        client
            .write_all(
                b"POST /v1/messages?beta=true HTTP/1.1\r\nhost: x\r\nauthorization: k\r\ncontent-length: 8\r\n\r\n{\"a\": 1}",
            )
            .unwrap();
        let mut got = String::new();
        client.read_to_string(&mut got).unwrap();
        worker.join().unwrap();
        (seen.join().unwrap(), got)
    }

    #[test]
    fn a_request_and_its_answer_pass_unchanged() {
        let (seen, got) = round("200 OK", "event: ping\n\n");
        assert_eq!(seen, r#"POST /v1/messages?beta=true k {"a": 1}"#);
        assert!(got.starts_with("HTTP/1.1 200") && got.contains("request-id: r1") && got.contains("event: ping"));
    }

    #[test]
    fn a_refusal_of_anthropic_reaches_the_chat() {
        let (_, got) = round("429 Too Many Requests", r#"{"type":"error"}"#);
        assert!(got.starts_with("HTTP/1.1 429") && got.contains(r#"{"type":"error"}"#));
    }

    #[test]
    fn an_unreachable_anthropic_is_said_and_not_a_hang() {
        let gone = TcpListener::bind(("127.0.0.1", 0)).unwrap().local_addr().unwrap();
        let front = TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let mut client = TcpStream::connect(front.local_addr().unwrap()).unwrap();
        let worker = thread::spawn(move || handle(front.accept().unwrap().0, &format!("http://{gone}")));
        client.write_all(b"GET /v1/models HTTP/1.1\r\nhost: x\r\n\r\n").unwrap();
        let mut got = String::new();
        client.read_to_string(&mut got).unwrap();
        worker.join().unwrap();
        assert!(got.starts_with("HTTP/1.1 502") && got.contains("cannot reach"));
    }
}
