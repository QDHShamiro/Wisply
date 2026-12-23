use std::process;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Map, Value, json};
use wisply_proto::{Conn, Link};

use crate::cmds;
use crate::page::{Browser, Ev, lock};

const BOOT_WAIT: Duration = Duration::from_secs(10);
const IDLE_EXIT: Duration = Duration::from_secs(300);
const IDLE_TICK: Duration = Duration::from_secs(5);
const REST_TICK: Duration = Duration::from_secs(2);

fn connect(b: &Browser) -> Option<Link> {
    let end = Instant::now() + BOOT_WAIT;
    loop {
        match Link::connect(&b.home) {
            Ok(link) => return Some(link),
            Err(Conn::Busy | Conn::Missing) if Instant::now() < end => thread::sleep(Duration::from_millis(40)),
            Err(_) => return None,
        }
    }
}

fn hello(b: &Browser, token: &str) -> Value {
    let epoch = SystemTime::now().duration_since(UNIX_EPOCH).map_or(1, |d| d.as_millis() as u64);
    json!({
        "type": "hello",
        "token": token,
        "brand": b.brand,
        "browserVersion": if b.is_safari() { b.version.clone() } else { wry::webview_version().unwrap_or_default() },
        "origin": "wisply-browser",
        "hostpid": process::id(),
        "focused": false,
        "epoch": epoch,
    })
}

fn answer(b: &Arc<Browser>, msg: Map<String, Value>) {
    let Some(cmd) = msg.get("cmd").and_then(Value::as_str).map(str::to_string) else { return };
    let id = msg.get("id").cloned().filter(|v| !v.is_null());
    let mut args = msg.get("args").and_then(Value::as_object).cloned().unwrap_or_default();
    if let Some(group) = msg.get("group").filter(|g| g.is_string()) {
        args.insert("group".into(), group.clone());
    }
    let tab = msg.get("tab").and_then(Value::as_str).map(str::to_string);
    let t0 = Instant::now();
    b.busy.fetch_add(1, SeqCst);
    b.touch();
    let res = cmds::run(b, &cmd, &Value::Object(args), tab.as_deref());
    b.touch();
    b.busy.fetch_sub(1, SeqCst);
    let Some(id) = id else { return };
    let reply = match res {
        Ok(Value::Object(mut out)) => {
            out.insert("id".into(), id);
            out.insert("ok".into(), json!(true));
            out.insert("extMs".into(), json!(t0.elapsed().as_secs_f64() * 1000.0));
            Value::Object(out)
        }
        Ok(other) => json!({"id": id, "ok": true, "out": other}),
        Err(error) => json!({"id": id, "ok": false, "error": error}),
    };
    b.post(&reply);
}

fn serve(b: &Arc<Browser>) {
    let Some(token) = wisply_proto::key_token(&b.home) else { return };
    let Some(link) = connect(b) else { return };
    if link.send(hello(b, &token).to_string().as_bytes()).is_err() {
        return;
    }
    let link = Arc::new(link);
    b.set_link(Arc::clone(&link));
    while let Ok(raw) = link.recv() {
        let Ok(Value::Object(msg)) = serde_json::from_slice::<Value>(&raw) else { continue };
        let b = Arc::clone(b);
        thread::spawn(move || answer(&b, msg));
    }
}

fn idle(b: &Arc<Browser>) {
    loop {
        thread::sleep(IDLE_TICK);
        let quiet = lock(&b.last).elapsed() > IDLE_EXIT;
        // In Safari the user sees Wisply's tabs: they stay until the session that opened them ends.
        let seen = b.is_safari() && b.tabs().iter().any(|t| lock(&t.group).is_some());
        if quiet && !seen && b.busy.load(SeqCst) == 0 && !b.shown.load(SeqCst) {
            b.send(Ev::Quit);
            thread::sleep(Duration::from_secs(3));
            process::exit(0);
        }
    }
}

fn rest(b: &Arc<Browser>) {
    let mut settling = false;
    loop {
        thread::sleep(REST_TICK);
        let rested = b.fit() | b.rest();
        if settling && !rested {
            trim();
        }
        settling = rested;
    }
}

fn trim() {
    #[cfg(windows)]
    crate::trim::tree();
}

pub fn start(b: Arc<Browser>) {
    let (watch, calm) = (Arc::clone(&b), Arc::clone(&b));
    thread::spawn(move || idle(&watch));
    thread::spawn(move || rest(&calm));
    thread::spawn(move || {
        serve(&b);
        b.send(Ev::Quit);
        thread::sleep(Duration::from_secs(3));
        process::exit(0);
    });
}
