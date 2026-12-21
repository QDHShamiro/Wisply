//! Wisply Auto: a small local Weiche between Claude Code and Anthropic.
//!
//! Claude Code is pointed at `http://127.0.0.1:<auto_port>` (`ANTHROPIC_BASE_URL`). Every request goes on to
//! Anthropic unchanged, except those for the model `wisply-auto` (the entry in `/model`): their model and effort are
//! chosen per request by `pick`, and what happened is written down by `record`. If anything in here goes wrong the
//! request is sent on as it came, so a bug in the Weiche never stops Claude.

mod forward;
mod http;
pub mod pick;
pub mod record;
mod report;

use std::collections::HashMap;
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use serde_json::Value;

use super::config;
use http::Request;

pub const MODEL: &str = "wisply-auto";
const NAP: Duration = Duration::from_millis(20);
const SESSIONS_MAX: usize = 200;

pub struct Ctx {
    home: PathBuf,
    upstream: String,
    record: record::Mode,
    sessions: Mutex<HashMap<String, pick::Session>>,
}

/// A Wisply with its own `WISPLY_HOME` (tests, a second copy) is not the one Claude is set up for: it stays out of the
/// port and the Claude settings unless `WISPLY_AUTO` asks for it. Setup and the updater start the daemon with
/// `WISPLY_HOME` set to the normal home, which is still the real one.
fn mine(home: &std::path::Path) -> bool {
    std::env::var_os("WISPLY_HOME").is_none() || std::env::var_os("WISPLY_AUTO").is_some() || is_default_home(home)
}

fn is_default_home(home: &std::path::Path) -> bool {
    let user = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from);
    let norm = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    user.is_some_and(|u| norm(&u.join(".wisply")) == norm(home))
}

pub fn start(home: PathBuf) {
    let cfg = config::load(&home);
    if !mine(&home) || !config::on(&cfg, "auto") {
        return;
    }
    let port = port_of(&cfg);
    let listener = match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("wisply auto: cannot listen on 127.0.0.1:{port}: {e}");
            // Another Wisply daemon may already be the Weiche. If nothing answers, Claude must not point at it.
            if !alive(port) {
                let _ = unsync(&home);
            }
            return;
        }
    };
    let upstream = config::text(&cfg, "auto_upstream");
    let ctx = Arc::new(Ctx {
        home: home.clone(),
        upstream: if upstream.is_empty() { "https://api.anthropic.com".into() } else { upstream },
        record: record::Mode::of(&config::text(&cfg, "auto_record")),
        sessions: Mutex::new(HashMap::new()),
    });
    let _ = thread::Builder::new().name("auto".into()).spawn(move || serve(&listener, &ctx));
}

/// Room the local model leaves for the answer; the rest is the window Claude Code may fill before it compacts.
const EMBER_ANSWER_ROOM: u64 = 8_192;
const EMBER_DEFAULT_CTX: u64 = 65_536;

/// The window of the local model when the entry "Ember" is on.
fn ember_window(cfg: &serde_json::Map<String, Value>) -> Option<u64> {
    if !config::on(cfg, "ember") {
        return None;
    }
    let ctx = cfg.get("fallback_local_ctx").and_then(Value::as_u64).filter(|n| *n > 0).unwrap_or(EMBER_DEFAULT_CTX);
    Some(ctx.saturating_sub(EMBER_ANSWER_ROOM).max(EMBER_ANSWER_ROOM))
}

fn port_of(cfg: &serde_json::Map<String, Value>) -> u16 {
    config::text(cfg, "auto_port").parse::<u16>().unwrap_or(47851)
}

pub fn url_of(cfg: &serde_json::Map<String, Value>) -> String {
    format!("http://127.0.0.1:{}", port_of(cfg))
}

/// The model a Remote Control session gets when the default model is Wisply Auto: the Weiche is not in its path.
pub const DIRECT_MODEL: &str = "sonnet";
const ANTHROPIC: &str = "https://api.anthropic.com";

/// Claude Code allows Remote Control only while it talks to api.anthropic.com itself, so a session pointed at the
/// Weiche cannot use it. A Remote Control session therefore starts with these settings as `--settings`: they win over
/// the user settings, set the base URL back to Anthropic (or the URL the user had before Wisply Auto), mark the session
/// with `WISPLY_DIRECT` for the status line and swap a `wisply-auto` default model for Sonnet. `None` while the
/// settings do not point at the Weiche: then there is nothing to undo.
pub fn direct_settings(settings: &serde_json::Map<String, Value>, weiche: &str, upstream: &str) -> Option<Value> {
    let base = settings.get("env")?.get("ANTHROPIC_BASE_URL")?.as_str()?;
    if base.trim().trim_end_matches('/') != weiche.trim_end_matches('/') {
        return None;
    }
    let target = if upstream.trim().is_empty() { ANTHROPIC } else { upstream.trim() };
    let mut out = serde_json::json!({"env": {"ANTHROPIC_BASE_URL": target, "WISPLY_DIRECT": "1"}});
    if settings.get("model").and_then(Value::as_str).is_some_and(|m| m.trim().eq_ignore_ascii_case(MODEL)) {
        out["model"] = DIRECT_MODEL.into();
    }
    Some(out)
}

/// Writes the settings of `direct_settings` to `<home>/auto/direct.json` for a Remote Control start.
pub fn direct(home: &std::path::Path) -> Option<PathBuf> {
    let cfg = config::load(home);
    let settings = crate::setup::claude_env::load(&crate::setup::claude_env::settings_file()).ok()?;
    let value = direct_settings(&settings, &url_of(&cfg), &config::text(&cfg, "auto_upstream"))?;
    let file = home.join("auto").join("direct.json");
    std::fs::create_dir_all(home.join("auto")).ok()?;
    wisply_core::save(&file, value.to_string()).ok()?;
    Some(file)
}

/// Does a Weiche answer on this port?
pub fn alive(port: u16) -> bool {
    use std::io::{Read, Write};
    let Ok(mut conn) = TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)) else {
        return false;
    };
    let _ = conn.set_read_timeout(Some(Duration::from_secs(1)));
    let _ = conn.write_all(b"GET /wisply-auto/health HTTP/1.1\r\nhost: 127.0.0.1\r\nconnection: close\r\n\r\n");
    let mut text = String::new();
    let _ = conn.read_to_string(&mut text);
    text.starts_with("HTTP/1.1 200") && text.ends_with("ok")
}

/// Brings the Claude settings in line with the `auto` switch: on = base URL and `/model` entry, off = gone again.
pub fn sync(home: &std::path::Path) -> Option<String> {
    if !mine(home) {
        return None;
    }
    let cfg = config::load(home);
    let file = crate::setup::claude_env::settings_file();
    let url = url_of(&cfg);
    if config::on(&cfg, "auto") {
        if !(0..30).any(|i| {
            let up = alive(port_of(&cfg));
            if !up && i < 29 {
                thread::sleep(Duration::from_millis(200));
            }
            up
        }) {
            return Some("Wisply Auto: the Weiche does not answer yet, so the Claude settings are left alone (run `wisply setup` again)".into());
        }
        let (changed, own) =
            crate::setup::auto::on(&file, &url, config::on(&cfg, "auto_pick"), ember_window(&cfg)).ok()?;
        if let Some(own) = own {
            let _ = config::command(home, &["auto_upstream".into(), own]);
        }
        let pick = config::on(&cfg, "auto_pick");
        return changed.then(|| {
            let entry = if pick { "pick \"Wisply Auto\" in /model" } else { "tasks are written down locally" };
            format!("Wisply Auto is on: {entry} ({url} is the Weiche, `wisply config auto off` removes it)")
        });
    }
    let restore = config::text(&cfg, "auto_upstream");
    crate::setup::auto::off(&file, &url, &restore)
        .ok()?
        .then(|| "Wisply Auto is off: Claude goes straight to Anthropic again".to_string())
}

/// Used by uninstall: the settings never keep a base URL that nothing answers.
pub fn unsync(home: &std::path::Path) -> Option<String> {
    if !mine(home) {
        return None;
    }
    let cfg = config::load(home);
    let file = crate::setup::claude_env::settings_file();
    let restore = config::text(&cfg, "auto_upstream");
    crate::setup::auto::off(&file, &url_of(&cfg), &restore)
        .ok()?
        .then(|| "removed Wisply Auto from the Claude settings".to_string())
}

const NOTICE_DAYS: u64 = 3;

/// `wisply auto [status | report]`
pub fn command(home: &std::path::Path, args: &[String]) -> (String, bool) {
    let cfg = config::load(home);
    let word = args.first().map_or("report", String::as_str);
    let port = port_of(&cfg);
    let mut out = match word {
        "report" | "status" => {
            let state = if !config::on(&cfg, "auto") {
                "off".to_string()
            } else if alive(port) {
                format!("on, answering on 127.0.0.1:{port}")
            } else {
                format!("on, but nothing answers on 127.0.0.1:{port} (the daemon starts it)")
            };
            let mut lines = vec![format!(
                "Wisply Auto: {state}; /model entry {}; recording {}",
                if config::on(&cfg, "auto_pick") { "on" } else { "off" },
                config::text(&cfg, "auto_record")
            )];
            lines.extend(report::run(home));
            lines
        }
        _ => {
            return (
                "wisply auto [status | report]   (wisply config auto on|off, auto_record full|numbers|off)".into(),
                false,
            );
        }
    };
    out.retain(|l| !l.is_empty());
    (out.join("\n"), true)
}

/// For the first three days after Wisply Auto came to a PC: what it is, what it writes down and how to switch it off.
pub fn notice(home: &std::path::Path) -> Option<String> {
    let cfg = config::load(home);
    if !mine(home) || !config::on(&cfg, "auto") {
        return None;
    }
    let file = home.join("auto").join("since");
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let since = std::fs::read_to_string(&file).ok().and_then(|t| t.trim().parse::<u64>().ok()).unwrap_or_else(|| {
        let _ = std::fs::create_dir_all(home.join("auto"));
        let _ = std::fs::write(&file, now.to_string());
        now
    });
    if now.saturating_sub(since) > NOTICE_DAYS * 86_400 {
        return None;
    }
    let record = match record::Mode::of(&config::text(&cfg, "auto_record")) {
        record::Mode::Off => "nothing is written down",
        record::Mode::Numbers => "only numbers are written down (no text)",
        record::Mode::Full => "your tasks are written down in full, on this PC only, for later benchmarks",
    };
    Some(format!(
        "Wisply Auto: pick \"Wisply Auto\" in /model and Wisply chooses model and effort for each task; {record}. Remote Control: /remote-control cannot work while Claude talks to the Weiche, type /wisply:rc instead (this chat restarts straight to Anthropic with Remote Control on). Off: `wisply config auto off`, no recording: `wisply config auto_record off`. (Shown for the first {NOTICE_DAYS} days.)"
    ))
}

pub fn serve(listener: &TcpListener, ctx: &Arc<Ctx>) {
    loop {
        match listener.accept() {
            Ok((conn, _)) => {
                let ctx = Arc::clone(ctx);
                let _ = thread::Builder::new().name("auto-conn".into()).spawn(move || handle(&ctx, conn));
            }
            Err(_) => thread::sleep(NAP),
        }
    }
}

fn handle(ctx: &Ctx, mut conn: TcpStream) {
    let _ = conn.set_nodelay(true);
    let req = match http::read_request(&mut conn) {
        Ok(r) => r,
        Err(status) => return http::error(&mut conn, status, "wisply auto: cannot read the request"),
    };
    dump(&req);
    if req.path() == "/wisply-auto/health" {
        return http::reply(&mut conn, 200, "text/plain", "ok");
    }
    let ember = config::on(&config::load(&ctx.home), "ember");
    if ember && asks_ember(&req) {
        return to_ember(ctx, &req, &mut conn, None);
    }
    let (body, chosen) = route(ctx, &req);
    if let Some(c) = chosen.as_ref().filter(|c| c.routed) {
        record::last(&ctx.home, ctx.record, c);
    }
    let started = std::time::Instant::now();
    // With Ember on, a refusal is kept back too: the usage limit goes to the local model instead.
    let hold = chosen.as_ref().is_some_and(|c| c.routed) || (ember && is_messages(&req));
    let sent = forward::forward(&mut conn, &req, body, &ctx.upstream, hold);
    let (done, chosen) = match sent {
        Ok(done) if done.refused.is_some() => match retry(ctx, &req, chosen.as_ref(), done.status, &mut conn) {
            Some(again) => again,
            None => (done, chosen),
        },
        Ok(done) => (done, chosen),
        Err(e) => return http::error(&mut conn, 502, &format!("wisply auto: {e}")),
    };
    if let Some(chosen) = &chosen {
        record::finish(&ctx.home, ctx.record, chosen, done.status, &done.usage, started.elapsed());
    }
    if let Some(text) = &done.refused {
        if ember && done.limit {
            // The status line of an Auto session then shows `Auto→Ember`.
            if let Some(c) = chosen.as_ref().filter(|c| c.routed) {
                let moved = record::Chosen { model: super::relay::EMBER_MODEL.into(), effort: None, ..c.clone() };
                record::last(&ctx.home, ctx.record, &moved);
            }
            return to_ember(ctx, &req, &mut conn, Some((done.status, text.clone())));
        }
        // No fallback took it: tell Claude exactly what Anthropic said.
        http::reply(&mut conn, done.status, "application/json", text);
    }
}

fn is_messages(req: &Request) -> bool {
    req.method == "POST" && req.path().starts_with("/v1/messages")
}

/// A request for the entry "Ember".
fn asks_ember(req: &Request) -> bool {
    is_messages(req)
        && serde_json::from_slice::<Value>(&req.body)
            .is_ok_and(|b| b.get("model").and_then(Value::as_str) == Some(super::relay::EMBER_MODEL))
}

/// Sends the request to the relay's free lane, where the local model answers. `limited` is Anthropic's answer when
/// the Claude limit is the reason: if the local model cannot take over either, Claude Code gets that answer as before.
fn to_ember(ctx: &Ctx, req: &Request, conn: &mut TcpStream, limited: Option<(u16, String)>) {
    let lane = match super::relay::ember_lane(&ctx.home) {
        Ok(lane) => lane,
        Err(e) => {
            return match limited {
                Some((status, text)) => http::reply(conn, status, "application/json", &text),
                None => http::error(conn, 502, &format!("ember: the relay does not start: {e}")),
            };
        }
    };
    match forward::forward(conn, req, as_ember(&req.body), &lane, true) {
        Ok(done) => {
            if let Some(text) = done.refused {
                let (status, text) = limited.unwrap_or((done.status, text));
                http::reply(conn, status, "application/json", &text);
            }
        }
        Err(e) => match limited {
            Some((status, text)) => http::reply(conn, status, "application/json", &text),
            None => http::error(conn, 502, &format!("ember: {e}")),
        },
    }
}

/// The request with Ember as its model: the relay then keeps it on this PC, also when the Claude limit sent it.
fn as_ember(raw: &[u8]) -> Vec<u8> {
    let Ok(mut body) = serde_json::from_slice::<Value>(raw) else { return raw.to_vec() };
    body["model"] = Value::from(super::relay::EMBER_MODEL);
    serde_json::to_vec(&body).unwrap_or_else(|_| raw.to_vec())
}

/// How long Haiku rests after Anthropic was busy on it, and after it refused a request.
const HAIKU_REST_BUSY: u64 = 600;
const HAIKU_REST_REFUSED: u64 = 3600;

/// Anthropic refused the request we changed (an effort or a thinking mode the chosen model does not take) or had no
/// room on the chosen model: once more on Sonnet, so a wrong guess or a full model never reaches the user. Haiku then
/// rests for a while, so the next requests do not wait for it again.
fn retry(
    ctx: &Ctx,
    req: &Request,
    chosen: Option<&record::Chosen>,
    status: u16,
    conn: &mut TcpStream,
) -> Option<(forward::Done, Option<record::Chosen>)> {
    let chosen = chosen.filter(|c| c.routed)?;
    let busy = forward::busy(status);
    let from = chosen.decision.model;
    if from == pick::SONNET && (busy || chosen.decision.effort == Some("medium")) {
        return None;
    }
    if from == pick::HAIKU {
        pick::rest_haiku(if busy { HAIKU_REST_BUSY } else { HAIKU_REST_REFUSED });
    }
    let mut body: Value = serde_json::from_slice(&req.body).ok()?;
    super::relay::strip_own_thinking(&mut body);
    let mut again = chosen.decision.clone();
    again.model = pick::SONNET;
    again.effort = Some(if busy && from == pick::OPUS {
        "high"
    } else if busy {
        "low"
    } else {
        "medium"
    });
    let what = if busy { "was busy" } else { "refused it" };
    again.why = format!("{} (sent to sonnet: {} {what})", again.why, pick::short(from));
    pick::apply(&mut body, &again);
    let out = serde_json::to_vec(&body).ok()?;
    let moved = record::Chosen::new(&chosen.session, &again, &req.body);
    record::last(&ctx.home, ctx.record, &moved);
    let done = forward::forward(conn, req, out, &ctx.upstream, false).ok()?;
    Some((done, Some(moved)))
}

/// The body to send on and, for a `wisply-auto` request, what was chosen for it.
fn route(ctx: &Ctx, req: &Request) -> (Vec<u8>, Option<record::Chosen>) {
    let plain = || (req.body.clone(), None);
    if req.method != "POST" || !req.path().starts_with("/v1/messages") {
        return plain();
    }
    let Ok(mut body) = serde_json::from_slice::<Value>(&req.body) else { return plain() };
    // Ember's thinking has no Anthropic signature: Anthropic would refuse the whole chat, so it stays on this PC.
    let stripped = super::relay::strip_own_thinking(&mut body);
    let counting = req.path().ends_with("/count_tokens");
    let key = pick::session_key(&body, req);
    if body.get("model").and_then(Value::as_str) != Some(MODEL) {
        let seen = (!counting).then(|| record::Chosen::passed(&key, &body));
        let out =
            if stripped { serde_json::to_vec(&body).unwrap_or_else(|_| req.body.clone()) } else { req.body.clone() };
        return (out, seen);
    }
    let decision = {
        let mut sessions = ctx.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if sessions.len() > SESSIONS_MAX {
            sessions.clear();
        }
        let session = sessions.entry(key.clone()).or_default();
        if counting { session.peek(&body) } else { session.decide(&body) }
    };
    pick::apply(&mut body, &decision);
    let Ok(out) = serde_json::to_vec(&body) else { return plain() };
    let chosen = (!counting).then(|| record::Chosen::new(&key, &decision, &req.body));
    (out, chosen)
}

/// Debug help: `WISPLY_AUTO_DUMP=<file>` writes every request head and the start of its body to that file.
fn dump(req: &Request) {
    let Ok(file) = std::env::var("WISPLY_AUTO_DUMP") else { return };
    let mut text = format!(
        "{} {}
",
        req.method, req.target
    );
    for (k, v) in &req.headers {
        let secret = ["authorization", "x-api-key", "cookie"].contains(&k.to_lowercase().as_str());
        text.push_str(&format!(
            "{k}: {}
",
            if secret { "<hidden>" } else { v }
        ));
    }
    if let Ok(Value::Object(top)) = serde_json::from_slice::<Value>(&req.body) {
        for (k, v) in &top {
            let small = v.to_string();
            let show = if small.len() < 300 { small } else { format!("<{} chars>", small.len()) };
            text.push_str(&format!(
                "body.{k} = {show}
"
            ));
        }
    }
    text.push_str(
        "-----
",
    );
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(file) {
        let _ = std::io::Write::write_all(&mut f, text.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_control_settings_undo_only_the_weiche() {
        let weiche = "http://127.0.0.1:47851";
        let settings = |base: &str, model: &str| {
            let mut s = serde_json::json!({"env": {"ANTHROPIC_BASE_URL": base, "OTHER": "x"}});
            if !model.is_empty() {
                s["model"] = model.into();
            }
            s.as_object().unwrap().clone()
        };
        assert_eq!(
            direct_settings(&settings("http://127.0.0.1:47851/", "wisply-auto"), weiche, ""),
            Some(
                serde_json::json!({"env": {"ANTHROPIC_BASE_URL": ANTHROPIC, "WISPLY_DIRECT": "1"}, "model": "sonnet"})
            )
        );
        assert_eq!(
            direct_settings(&settings(weiche, "opus"), weiche, "https://gw.example"),
            Some(serde_json::json!({"env": {"ANTHROPIC_BASE_URL": "https://gw.example", "WISPLY_DIRECT": "1"}}))
        );
        assert_eq!(direct_settings(&settings("https://gw.example", "wisply-auto"), weiche, ""), None);
        assert_eq!(direct_settings(&serde_json::Map::new(), weiche, ""), None);
    }

    #[test]
    fn the_normal_home_is_mine_even_with_wisply_home_set() {
        let user = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).unwrap();
        let normal = std::path::PathBuf::from(user).join(".wisply");
        assert!(is_default_home(&normal));
        assert!(!is_default_home(&std::env::temp_dir().join("lt-other-home")));
    }

    #[test]
    fn embers_thinking_never_goes_to_anthropic() {
        let ctx = Ctx {
            home: std::env::temp_dir().join("lt-auto-strip"),
            upstream: String::new(),
            record: record::Mode::Off,
            sessions: Mutex::new(HashMap::new()),
        };
        let ember = serde_json::json!({"type": "thinking", "thinking": "t", "signature": "wisply-relay"});
        let claude = serde_json::json!({"type": "thinking", "thinking": "", "signature": "EqQBCgIYAh"});
        let body = serde_json::json!({"model": "claude-opus-5-5", "messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": [ember, {"type": "text", "text": "a"}]},
            {"role": "user", "content": "go on"},
            {"role": "assistant", "content": [claude.clone(), {"type": "text", "text": "b"}]}
        ]});
        let req = http::Request {
            method: "POST".into(),
            target: "/v1/messages".into(),
            headers: Vec::new(),
            body: serde_json::to_vec(&body).unwrap(),
        };
        let (out, _) = route(&ctx, &req);
        let sent: Value = serde_json::from_slice(&out).unwrap();
        assert_eq!(sent["messages"][1]["content"], serde_json::json!([{"type": "text", "text": "a"}]));
        assert_eq!(sent["messages"][3]["content"][0], claude, "Claude's own thinking stays");
        let plain = http::Request { body: br#"{"model":"claude-opus-5-5","messages":[]}"#.to_vec(), ..req };
        assert_eq!(route(&ctx, &plain).0, plain.body, "nothing to take out: the bytes go on as they came");
    }

    /// `AUTO_TEST_PORT=47852 cargo test serve_here -- --ignored`: runs the Weiche in the foreground for a manual try.
    #[test]
    #[ignore]
    fn serve_here() {
        let port: u16 = std::env::var("AUTO_TEST_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(47852);
        let home = std::env::temp_dir().join("lt-auto-serve");
        let ctx = Arc::new(Ctx {
            home,
            upstream: "https://api.anthropic.com".into(),
            record: record::Mode::Full,
            sessions: Mutex::new(HashMap::new()),
        });
        let listener = TcpListener::bind(("127.0.0.1", port)).unwrap();
        serve(&listener, &ctx);
    }
}
