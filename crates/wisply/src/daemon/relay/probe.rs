//! `wisply ember test`: how fast Ember answers on this PC and whether it calls a tool, held against the goals
//! (first answer of a fresh chat under 30 s, about 10 words per second).

use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::super::{config, game};
use super::{ember, state};

const GOAL_FIRST_S: f64 = 30.0;
const GOAL_WORDS_S: f64 = 10.0;
/// English text has about 0.75 words per token.
const WORDS_PER_TOKEN: f64 = 0.75;
/// A fresh Claude Code request after Ember's slimming: system prompt, tools and the first files.
const FRESH_TOKENS: f64 = 15_000.0;
const PROMPT_TOKENS: usize = 4_000;
const ANSWER_TOKENS: u64 = 200;
const WAIT: Duration = Duration::from_secs(600);

fn post(url: &str, body: &Value) -> Result<Value, String> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(WAIT)).build().into();
    let mut resp = agent.post(url).send_json(body).map_err(|e| format!("the local model did not answer ({e})"))?;
    resp.body_mut().read_json::<Value>().map_err(|e| format!("the local model sent no JSON ({e})"))
}

/// Code-like text of about `tokens` tokens; the stamp in front keeps a cached prompt from making it look fast.
fn filler(tokens: usize) -> String {
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let mut text = format!("// run {stamp}\n");
    // A line of this code is about 18 tokens.
    for i in 0..tokens / 18 {
        text.push_str(&format!("fn step_{i}(x: u64) -> u64 {{ x.wrapping_mul({}) ^ {} }}\n", i * 7 + 3, i * 13 + 1));
    }
    text
}

fn timing(reply: &Value, key: &str) -> f64 {
    reply["timings"][key].as_f64().unwrap_or(0.0)
}

fn mark(ok: bool) -> &'static str {
    if ok { "yes" } else { "no" }
}

fn read_file_tool() -> Value {
    let params = json!({"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]});
    let function =
        json!({"name": "read_file", "description": "Reads a text file and returns its content.", "parameters": params});
    json!([{"type": "function", "function": function}])
}

/// The tool-call check: the model must answer with a call of `read_file` for the named file.
fn calls_the_tool(reply: &Value) -> bool {
    let call = &reply["choices"][0]["message"]["tool_calls"][0]["function"];
    call["name"] == "read_file" && call["arguments"].as_str().is_some_and(|a| a.contains("notes.txt"))
}

pub fn run(home: &Path) -> Result<String, String> {
    let playing = game::running();
    if !playing.is_empty() && !state::local_ok() {
        return Err(format!("{playing} runs: the test loads the model and the game would lag; test after playing"));
    }
    let cfg = config::load(home);
    let url = ember::local_url(&cfg);
    let started = Instant::now();
    ember::ensure(home)?;
    let load_s = started.elapsed().as_secs_f64();
    ember::begin();
    let result = measure(&url, load_s);
    ember::end();
    result
}

fn measure(url: &str, load_s: f64) -> Result<String, String> {
    let off = json!({"reasoning_effort": "off"});
    let prompt = json!({
        "messages": [
            {"role": "system", "content": filler(PROMPT_TOKENS)},
            {"role": "user", "content": "Write a Rust function that returns the larger of two u64 values. Code only."}
        ],
        "max_tokens": ANSWER_TOKENS,
        "chat_template_kwargs": off,
    });
    let reply = post(url, &prompt)?;
    let (read_tps, write_tps) = (timing(&reply, "prompt_per_second"), timing(&reply, "predicted_per_second"));
    if read_tps <= 0.0 || write_tps <= 0.0 {
        return Err("the server sent no timings (is it llama.cpp's llama-server?)".into());
    }
    let tool = json!({
        "messages": [{"role": "user", "content": "Read the file notes.txt and tell me what it says."}],
        "tools": read_file_tool(),
        "max_tokens": 300,
        "chat_template_kwargs": off,
    });
    let tool_ok = post(url, &tool).is_ok_and(|r| calls_the_tool(&r));
    Ok(report(load_s, read_tps, write_tps, tool_ok))
}

fn report(load_s: f64, read_tps: f64, write_tps: f64, tool_ok: bool) -> String {
    let fresh_s = FRESH_TOKENS / read_tps;
    let words = write_tps * WORDS_PER_TOKEN;
    let load = if load_s >= 1.0 { format!("loaded in {load_s:.0} s, ") } else { String::new() };
    format!(
        "ember test: {load}reads {read_tps:.0} tokens/s, writes {write_tps:.1} tokens/s (about {words:.1} words/s), tool call {}\n\
         a fresh Claude Code chat (about {} tokens) answers after about {fresh_s:.0} s; later turns reuse the cache\n\
         goals: first answer under {GOAL_FIRST_S:.0} s {} | about {GOAL_WORDS_S:.0} words/s {} | tool calls {}",
        if tool_ok { "ok" } else { "missing" },
        FRESH_TOKENS as u64,
        mark(fresh_s <= GOAL_FIRST_S),
        mark(words >= GOAL_WORDS_S * 0.9),
        mark(tool_ok),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_holds_the_numbers_against_the_goals() {
        let text = report(0.2, 600.0, 14.0, true);
        assert!(text.contains("reads 600 tokens/s, writes 14.0 tokens/s (about 10.5 words/s), tool call ok"), "{text}");
        assert!(text.contains("answers after about 25 s"), "{text}");
        assert!(text.contains("under 30 s yes | about 10 words/s yes | tool calls yes"), "{text}");
        assert!(!text.contains("loaded in"), "a server that was up already did not load");
        let slow = report(95.0, 185.0, 9.0, false);
        assert!(slow.contains("loaded in 95 s") && slow.contains("under 30 s no") && slow.contains("tool calls no"));
    }

    #[test]
    fn a_tool_call_must_name_the_tool_and_the_file() {
        let call = |name: &str, args: &str| {
            let message = json!({"tool_calls": [{"function": {"name": name, "arguments": args}}]});
            json!({"choices": [{"message": message}]})
        };
        assert!(calls_the_tool(&call("read_file", "{\"path\":\"notes.txt\"}")));
        assert!(!calls_the_tool(&call("read_file", "{\"path\":\"other.txt\"}")));
        assert!(!calls_the_tool(&call("write_file", "{\"path\":\"notes.txt\"}")));
        assert!(!calls_the_tool(&json!({"choices": [{"message": {"content": "notes.txt says hi"}}]})));
    }

    #[test]
    fn the_filler_is_about_the_asked_size_and_never_the_same() {
        let (a, b) = (filler(4_000), filler(4_000));
        assert!((12_000..20_000).contains(&a.len()), "{}", a.len());
        assert_ne!(a.lines().next(), b.lines().next(), "each run starts with its own stamp");
    }
}
