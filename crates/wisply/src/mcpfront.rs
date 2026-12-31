//! `wisply mcp --plugin`, which every Claude Code chat starts: the small program answers what is asked at the start and
//! starts wisply-full only at the first tool call. That call and everything after it goes on to wisply-full unchanged.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

use serde_json::{Value, json};

use crate::hello;

pub fn run(full: &Path) -> ExitCode {
    let mut input = io::stdin().lock();
    let Some(first) = answer(&mut input, &mut io::stdout().lock()) else { return ExitCode::SUCCESS };
    let Ok(mut child) = Command::new(full).args(["mcp", "--plugin"]).stdin(Stdio::piped()).spawn() else {
        eprintln!("err: cannot start {} -> try: wisply setup", full.display());
        return ExitCode::from(127);
    };
    if let Some(mut pipe) = child.stdin.take()
        && pipe.write_all(&first).is_ok()
    {
        let _ = io::copy(&mut input, &mut pipe);
    }
    let code = child.wait().ok().and_then(|s| s.code());
    ExitCode::from(code.and_then(|c| u8::try_from(c).ok()).unwrap_or(1))
}

/// Answers line by line; returns the first line that needs wisply-full, or `None` when the client is gone.
fn answer(input: &mut impl BufRead, out: &mut impl Write) -> Option<Vec<u8>> {
    loop {
        let mut line = Vec::new();
        if input.read_until(b'\n', &mut line).ok()? == 0 {
            return None;
        }
        if line.trim_ascii().is_empty() {
            continue;
        }
        let Ok(msg @ Value::Object(_)) = serde_json::from_slice::<Value>(&line) else { return Some(line) };
        let Some(id) = msg.get("id").filter(|v| !v.is_null()) else { continue };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params").cloned().unwrap_or_else(|| json!({}));
        let Some(reply) = hello::plain(id, method, &params, || hello::PLUGIN_INSTRUCTIONS.to_string()) else {
            return Some(line);
        };
        out.write_all(format!("{reply}\n").as_bytes()).and_then(|()| out.flush()).ok()?;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(lines: &str) -> (Option<String>, Vec<Value>, String) {
        let (mut input, mut out) = (lines.as_bytes(), Vec::new());
        let left = answer(&mut input, &mut out).map(|l| String::from_utf8(l).unwrap());
        let said = String::from_utf8(out).unwrap().lines().map(|l| serde_json::from_str(l).unwrap()).collect();
        (left, said, String::from_utf8(input.to_vec()).unwrap())
    }

    #[test]
    fn the_start_of_a_chat_needs_no_big_program() {
        let start = concat!(
            r#"{"jsonrpc":"2.0","id":0,"method":"initialize","params":{"protocolVersion":"2025-11-25"}}"#,
            "\n",
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            "\n\n",
            r#"{"jsonrpc":"2.0","id":"b","method":"tools/list"}"#,
            "\n"
        );
        let (left, said, _) = ask(start);
        assert_eq!((left, said.len()), (None, 2));
        assert_eq!((&said[0]["id"], &said[0]["result"]["protocolVersion"]), (&json!(0), &json!("2025-11-25")));
        assert_eq!(said[0]["result"]["instructions"], hello::PLUGIN_INSTRUCTIONS);
        let names: Vec<&str> =
            said[1]["result"]["tools"].as_array().unwrap().iter().filter_map(|t| t["name"].as_str()).collect();
        assert_eq!((names, &said[1]["id"]), (vec!["wisply", "forge"], &json!("b")));
    }

    #[test]
    fn a_tool_call_and_all_after_it_go_on_untouched() {
        let ping = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
        for other in [
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"wisply","arguments":{"cmd":"snap"}}}"#,
            r#"[{"jsonrpc":"2.0","id":3,"method":"ping"}]"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"no/such"}"#,
            "not json",
        ] {
            let (left, said, rest) = ask(&format!("{ping}\n{other}\n{ping}\n"));
            assert_eq!((left.as_deref(), said.len()), (Some(format!("{other}\n").as_str()), 1), "{other}");
            assert_eq!(rest, format!("{ping}\n"));
        }
    }
}
