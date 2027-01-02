//! MCP server over stdio (JSON-RPC 2.0, one message per line). Every CLI
//! command is a tool with the same arguments. `frame` and `sheet` also
//! return the picture, so the agent can see its edit. `render` tells how far
//! it is and stops when the client cancels it.

use std::io::{self, BufRead, Write};
use std::panic::AssertUnwindSafe;
use std::sync::{Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

use anyhow::Result;
use base64::Engine;
use serde_json::{Value, json};

const VERSIONS: &[&str] = &["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"];

const INSTRUCTIONS: &str = "Wisply Motion edits videos through a project file (*.motion.json). \
Times are seconds. Media paths are relative to the project folder. Work loop: \
1) `new` with the media (or `info` on an existing project) - `info` is a short \
text view, read it instead of the JSON. 2) Edit with the small tools (split, trim, \
cut, text, shape, effect, transition) or many ops at once with `apply`. Smart helpers: \
silence, transcribe + cut-words, captions, reframe (vertical), beats, beatcut, \
look, social (all-in-one). 3) Check with `sheet` (one image of the whole edit) or \
`frame` before rendering. 4) `render`. Every edit can be undone with `undo`.";

/// Requests that the client no longer wants.
static CANCELLED: Mutex<Vec<Value>> = Mutex::new(Vec::new());

fn is_cancelled(id: &Value) -> bool {
    let list = CANCELLED.lock().unwrap_or_else(PoisonError::into_inner);
    list.contains(id)
}

pub fn serve() -> Result<()> {
    for line in listen() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(msg) => handle(&msg),
            Err(e) => Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(r) = reply {
            send(&r)?;
        }
    }
    Ok(())
}

/// The lines of the client. A thread reads them, so that a cancel is heard
/// while a tool runs.
fn listen() -> mpsc::Receiver<io::Result<String>> {
    let (tx, lines) = mpsc::channel();
    std::thread::spawn(move || {
        for line in io::stdin().lock().lines() {
            if let Ok(line) = &line {
                note_cancel(line);
            }
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    lines
}

fn note_cancel(line: &str) {
    if let Ok(msg) = serde_json::from_str::<Value>(line)
        && msg["method"] == "notifications/cancelled"
    {
        let mut list = CANCELLED.lock().unwrap_or_else(PoisonError::into_inner);
        list.push(msg["params"]["requestId"].clone());
    }
}

fn send(msg: &Value) -> io::Result<()> {
    let mut out = io::stdout().lock();
    writeln!(out, "{msg}")?;
    out.flush()
}

/// Answers one message; notifications get no answer.
pub fn handle(msg: &Value) -> Option<Value> {
    let id = msg.get("id")?.clone();
    if is_cancelled(&id) {
        return None;
    }
    let method = msg["method"].as_str().unwrap_or("");
    let params = &msg["params"];
    let result = match method {
        "initialize" => {
            let asked = params["protocolVersion"].as_str().unwrap_or("");
            let version = VERSIONS.iter().find(|v| **v == asked).copied().unwrap_or(VERSIONS[1]);
            json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "wisply-motion", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            })
        }
        "ping" => json!({}),
        "tools/list" => json!({ "tools": crate::tools::list() }),
        "tools/call" => call(&id, params),
        _ => return Some(error(id, -32601, &format!("method not found: {method}"))),
    };
    if is_cancelled(&id) {
        return None;
    }
    Some(json!({ "jsonrpc": "2.0", "id": id, "result": result }))
}

fn call(id: &Value, params: &Value) -> Value {
    let name = params["name"].as_str().unwrap_or("").to_string();
    let args = params.get("arguments").cloned().unwrap_or(Value::Null);
    let token = &params["_meta"]["progressToken"];
    let run = std::panic::catch_unwind(AssertUnwindSafe(|| match name.as_str() {
        "render" => render(id, token, args),
        _ => crate::tools::call(&name, args),
    }));
    let (text, is_error, value) = match run {
        Ok(Ok(v)) => (
            match &v {
                Value::String(s) => s.clone(),
                v => serde_json::to_string(v).unwrap_or_default(),
            },
            false,
            Some(v),
        ),
        Ok(Err(e)) => (format!("error: {e:#}"), true, None),
        Err(_) => (format!("error: {name} crashed; the project file was not changed by the failed step"), true, None),
    };
    let mut content = vec![json!({ "type": "text", "text": text })];
    if let Some(img) = value.as_ref().filter(|_| name == "frame" || name == "sheet").and_then(image) {
        content.push(img);
    }
    json!({ "content": content, "isError": is_error })
}

/// Renders like the tool, but tells the client how far it is, and stops when
/// the client cancels.
fn render(id: &Value, token: &Value, args: Value) -> Result<Value> {
    let args = crate::tools::arguments("render", args)?;
    let mut last: Option<Instant> = None;
    let mut most = 0.0;
    crate::render::run(&args, &mut |s| {
        let p = s.progress;
        let progress = s.before as f64 + p.done as f64 / p.total.max(1) as f64;
        let due = last.is_none_or(|l| l.elapsed() >= Duration::from_secs(1));
        // It must never go back, also when a video starts over.
        if !token.is_null() && due && progress > most {
            last = Some(Instant::now());
            most = progress;
            let _ = send(&json!({
                "jsonrpc": "2.0",
                "method": "notifications/progress",
                "params": {
                    "progressToken": token,
                    "progress": progress,
                    "total": s.count,
                    "message": s.text(),
                },
            }));
        }
        !is_cancelled(id)
    })
}

/// PNG written by `frame`/`sheet` as MCP image content (skipped when huge).
fn image(v: &Value) -> Option<Value> {
    let bytes = std::fs::read(v["out"].as_str()?).ok()?;
    if bytes.len() > 4 << 20 {
        return None;
    }
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(json!({ "type": "image", "data": data, "mimeType": "image/png" }))
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "error": { "code": code, "message": message } })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_and_list() {
        let r =
            handle(&json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-06-18"}}))
                .unwrap();
        assert_eq!(r["result"]["protocolVersion"], "2025-06-18");
        assert!(handle(&json!({"jsonrpc":"2.0","method":"notifications/initialized"})).is_none());
        let r = handle(&json!({"jsonrpc":"2.0","id":2,"method":"tools/list"})).unwrap();
        assert!(r["result"]["tools"].as_array().unwrap().iter().any(|t| t["name"] == "cut-words"));
        let r = handle(&json!({"jsonrpc":"2.0","id":3,"method":"nope"})).unwrap();
        assert_eq!(r["error"]["code"], -32601);
    }

    #[test]
    fn a_cancelled_request_gets_no_answer() {
        let ping = |id: &str| handle(&json!({"jsonrpc":"2.0","id":id,"method":"ping"}));
        note_cancel(r#"{"method":"notifications/cancelled","params":{"requestId":"late"}}"#);
        note_cancel(r#"{"method":"notifications/other","params":{"requestId":"other"}}"#);
        note_cancel("no JSON");
        assert!(ping("late").is_none());
        assert!(ping("other").is_some());
    }

    #[test]
    fn tools_carry_safety_hints() {
        let tools = crate::tools::list();
        let hint = |name: &str, key: &str| {
            tools.iter().find(|t| t["name"] == name).unwrap_or_else(|| panic!("no tool {name}"))["annotations"][key]
                .as_bool()
                .unwrap()
        };
        for name in crate::tools::READ_ONLY {
            assert!(hint(name, "readOnlyHint"), "{name}");
        }
        assert!(!hint("add", "readOnlyHint"));
        assert!(!hint("delete", "destructiveHint"), "edits can be undone");
        assert!(hint("render", "destructiveHint"));
        // Downloads, links and the voices and pictures of online services.
        const ONLINE: [&str; 7] = ["setup", "sticker", "sfx", "grab", "learn", "say", "imagine"];
        for t in &tools {
            let online = ONLINE.contains(&t["name"].as_str().unwrap());
            assert_eq!(t["annotations"]["openWorldHint"], online, "{}", t["name"]);
        }
    }

    #[test]
    fn tool_errors_are_results_not_crashes() {
        let r = handle(&json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"info","arguments":{"project":"missing.motion.json"}}})).unwrap();
        assert_eq!(r["result"]["isError"], true);
        assert!(r["result"]["content"][0]["text"].as_str().unwrap().contains("not found"));
    }
}
