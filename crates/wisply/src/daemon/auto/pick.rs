//! Which model and which effort a request of `wisply-auto` gets.
//!
//! Rules first, no model asked: how hard the new message reads, how the last tool calls went, how big the context
//! is. A switch of model throws the prompt cache away, so inside one task the model stays unless the work asks for
//! another one (it keeps failing, or it got easy) and the switch costs less than it brings.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::super::price;
use super::http::Request;

pub const OPUS: &str = "claude-opus-5-5";
pub const SONNET: &str = "claude-sonnet-5-5";
pub const HAIKU: &str = "claude-haiku-5-5";

const HARD_WORDS: &[&str] = &[
    "root cause",
    "ursache",
    "race condition",
    "deadlock",
    "thread",
    "concurren",
    "security",
    "sicherheit",
    "vulnerab",
    "architect",
    "architektur",
    "refactor",
    "migrat",
    "data loss",
    "datenverlust",
    "memory leak",
    "korrupt",
    "corrupt",
    "perfekt",
    "from scratch",
    "komplett neu",
    "design ",
    "benchmark",
    "reverse",
    "obfusc",
    "proxy",
    "protocol",
    "performance",
    "optimier",
    "parallel",
    "crypt",
    "verschlüssel",
    "exploit",
    "algorithm",
    "compiler",
    "parser",
    "flaky",
    "intermittent",
    "sporadisch",
    "manchmal",
];
const EASY_WORDS: &[&str] = &[
    "typo",
    "umbenenn",
    "rename",
    "commit",
    "push",
    "git status",
    "zeig",
    "show me",
    "liste",
    "list ",
    "was ist",
    "what is",
    "erklär",
    "explain",
    "ja",
    "ok",
    "weiter",
    "continue",
    "mach das",
    "öffne",
    "open ",
    "wie lange",
    "wie weit",
    "how long",
    "fortschritt",
    "progress",
];
/// A message made only of these words says "go on" to the task before it, so the task keeps its level.
const GO_WORDS: &[&str] = &[
    "ja", "jo", "jep", "yes", "yep", "sure", "ok", "okay", "los", "weiter", "continue", "go", "on", "mach", "mache",
    "macht", "mal", "einfach", "bitte", "please", "und", "gut", "passt", "alles", "klar", "so", "dann", "das", "doch",
    "schnell", "jetzt", "next", "do", "it", "that", "genau", "richtig", "super", "danke", "fertig",
];
/// The highest level: Opus with xhigh. Max effort is never chosen.
pub const TOP: u8 = 5;
/// Until when (Unix seconds) nothing goes to Haiku: Anthropic was busy on it or refused a request there.
static HAIKU_REST_UNTIL: AtomicU64 = AtomicU64::new(0);
/// Haiku takes less context than Sonnet and Opus; above this estimate it is not chosen.
const HAIKU_CTX_MAX: u64 = 120_000;

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Sends nothing to Haiku for `secs` seconds.
pub fn rest_haiku(secs: u64) {
    HAIKU_REST_UNTIL.fetch_max(unix_now() + secs, Ordering::SeqCst);
}

fn haiku_resting() -> bool {
    unix_now() < HAIKU_REST_UNTIL.load(Ordering::SeqCst)
}

/// Context above this many tokens makes a switch of model expensive.
const SWITCH_CTX_MAX: u64 = 60_000;
/// Failed tool calls in a row after which the work moves up one step.
const FAILS_UP: u32 = 2;

#[derive(Clone, Debug, PartialEq)]
pub struct Decision {
    pub model: &'static str,
    pub effort: Option<&'static str>,
    pub level: u8,
    pub ctx_tokens: u64,
    pub fresh: bool,
    pub switched: bool,
    pub why: String,
}

#[derive(Default)]
pub struct Session {
    model: Option<&'static str>,
    level: u8,
    fails: u32,
    requests: u32,
}

/// What a request tells us before we decide.
#[derive(Debug, Default, PartialEq)]
pub struct Look {
    pub fresh: bool,
    pub prompt: String,
    pub failed: u32,
    pub ctx_tokens: u64,
}

fn blocks(content: &Value) -> Vec<&Value> {
    match content {
        Value::Array(items) => items.iter().collect(),
        _ => Vec::new(),
    }
}

fn strip_reminders(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("<system-reminder>") {
        out.push_str(&rest[..a]);
        match rest[a..].find("</system-reminder>") {
            Some(b) => rest = &rest[a + b + "</system-reminder>".len()..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

pub fn look(body: &Value) -> Look {
    let messages = body.get("messages").and_then(Value::as_array).cloned().unwrap_or_default();
    let chars = body.to_string().len() as u64;
    let mut look = Look { ctx_tokens: chars * 2 / 7, ..Look::default() };
    let Some(last) = messages.iter().rev().find(|m| m["role"] == "user") else { return look };
    let content = &last["content"];
    let mut text = String::new();
    let mut results = 0;
    match content {
        Value::String(s) => text.push_str(&strip_reminders(s)),
        other => {
            for block in blocks(other) {
                match block["type"].as_str() {
                    Some("text") => text.push_str(&strip_reminders(block["text"].as_str().unwrap_or(""))),
                    Some("tool_result") => {
                        results += 1;
                        if block["is_error"] == true {
                            look.failed += 1;
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    look.prompt = text.trim().to_string();
    look.fresh = results == 0 || !look.prompt.is_empty();
    look
}

/// Is the message only a "yes, go on"?
pub fn go_ahead(prompt: &str) -> bool {
    let low = prompt.to_lowercase();
    let words: Vec<&str> = low
        .split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .collect();
    !words.is_empty() && words.len() <= 8 && words.iter().all(|w| GO_WORDS.contains(w))
}

/// 0 trivial, 1 simple, 2 normal, 3 demanding, 4 hard, 5 very hard.
pub fn level_of(prompt: &str) -> (u8, String) {
    let low = prompt.to_lowercase();
    let hard: Vec<&str> = HARD_WORDS.iter().copied().filter(|w| low.contains(w)).collect();
    let words = low.split_whitespace().count();
    let easy = EASY_WORDS.iter().any(|w| {
        let w = w.trim();
        words <= 6 && low.split_whitespace().any(|x| x.trim_matches(|c: char| !c.is_alphanumeric()) == w)
            || (w.len() > 3 && low.contains(w) && words <= 14)
    });
    let why_question = ["warum", "wieso", "weshalb", "why"].iter().any(|w| low.contains(w));
    let easy = easy || (prompt.trim_end().ends_with('?') && words <= 10 && !why_question);
    let chars = prompt.chars().count();
    let mut score: i32 = 2;
    score += hard.len().min(3) as i32;
    if chars > 1500 {
        score += 1;
    }
    if chars > 5000 {
        score += 1;
    }
    if hard.is_empty() {
        if easy {
            score -= 1;
        }
        if words <= 3 {
            score -= 1;
        }
    }
    let level = score.clamp(0, i32::from(TOP)) as u8;
    let why = if hard.is_empty() {
        format!("{words} words")
    } else {
        format!("{words} words, hard: {}", hard.iter().take(3).copied().collect::<Vec<_>>().join(", "))
    };
    (level, why)
}

/// Model and effort per level. The effort is what the model gets when it stays on for a level that is not its own
/// (Haiku takes none). Never "max": it costs many times more and rarely helps.
fn plan(level: u8, haiku: bool) -> (&'static str, &'static str) {
    match level {
        0 if haiku => (HAIKU, "low"),
        0 | 1 => (SONNET, "low"),
        2 => (SONNET, "medium"),
        3 => (SONNET, "high"),
        4 => (OPUS, "high"),
        _ => (OPUS, "xhigh"),
    }
}

fn rate(model: &str) -> f64 {
    price::input_rate(model).unwrap_or(3.0)
}

impl Session {
    pub fn peek(&self, body: &Value) -> Decision {
        let mut copy = Session { model: self.model, level: self.level, fails: self.fails, requests: self.requests };
        copy.decide(body)
    }

    pub fn decide(&mut self, body: &Value) -> Decision {
        self.decide_at(body, haiku_resting())
    }

    fn decide_at(&mut self, body: &Value, haiku_rests: bool) -> Decision {
        let seen = look(body);
        self.requests += 1;
        let mut why = String::new();
        let mut level = self.level.max(1);
        if seen.fresh && !seen.prompt.is_empty() {
            if self.model.is_some() && go_ahead(&seen.prompt) {
                level = self.level;
                why = "go-ahead: the task goes on at its level".into();
            } else {
                let (l, w) = level_of(&seen.prompt);
                level = l;
                why = w;
            }
            self.fails = 0;
        } else if self.model.is_none() {
            level = 2;
            why = "no task text yet".into();
        }
        if seen.failed > 0 {
            self.fails += seen.failed;
        } else if !seen.fresh {
            self.fails = self.fails.saturating_sub(1);
        }
        let base = level;
        let steps = (self.fails / FAILS_UP) as u8;
        if steps > 0 && level < TOP {
            level = level.saturating_add(steps).min(TOP);
            why = format!("{why}, {} failed tool calls: {steps} step up", self.fails);
        }
        let haiku = !haiku_rests && seen.ctx_tokens <= HAIKU_CTX_MAX;
        let (mut model, effort) = plan(level, haiku);
        let wanted = model;
        let mut switched = false;
        if let Some(now) = self.model.filter(|m| *m != model) {
            let up = rate(model) > rate(now);
            let cheap = seen.ctx_tokens <= SWITCH_CTX_MAX;
            let must = up && (level >= 4 || self.fails >= FAILS_UP);
            let boundary = seen.fresh && !seen.prompt.is_empty();
            let gone = now == HAIKU && !haiku;
            if must || gone || (boundary && cheap) {
                switched = true;
            } else {
                model = now;
                why = format!(
                    "{why}, stays on {} (a switch would drop the cache of {}k tokens)",
                    short(now),
                    seen.ctx_tokens / 1000
                );
            }
        }
        let effort = if model == HAIKU { None } else { Some(effort) };
        self.model = Some(model);
        self.level = base;
        let _ = wanted;
        Decision {
            model,
            effort,
            level,
            ctx_tokens: seen.ctx_tokens,
            fresh: seen.fresh && !seen.prompt.is_empty(),
            switched,
            why,
        }
    }
}

pub fn short(model: &str) -> &str {
    ["opus", "sonnet", "haiku"].into_iter().find(|k| model.contains(k)).unwrap_or(model)
}

/// A key that stays the same for the whole Claude Code session.
pub fn session_key(body: &Value, req: &Request) -> String {
    for name in ["x-claude-code-session-id", "x-session-id"] {
        if let Some(id) = req.header(name) {
            return id.to_string();
        }
    }
    if let Some(id) = body.pointer("/metadata/user_id").and_then(Value::as_str) {
        return id.to_string();
    }
    let first =
        body["messages"].as_array().and_then(|m| m.first()).map(|m| m["content"].to_string()).unwrap_or_default();
    format!("h{:x}", fnv(first.as_bytes()))
}

fn fnv(data: &[u8]) -> u64 {
    data.iter().fold(0xcbf29ce484222325, |h, b| (h ^ u64::from(*b)).wrapping_mul(0x100000001b3))
}

/// Writes the choice into the request body.
pub fn apply(body: &mut Value, d: &Decision) {
    body["model"] = json!(d.model);
    let Some(obj) = body.as_object_mut() else { return };
    match d.effort {
        Some(level) => {
            let config = obj.entry("output_config").or_insert_with(|| json!({}));
            if let Some(c) = config.as_object_mut() {
                c.insert("effort".into(), json!(level));
            }
        }
        None => {
            if let Some(c) = obj.get_mut("output_config").and_then(Value::as_object_mut) {
                c.remove("effort");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str) -> Value {
        json!({"model": "wisply-auto", "messages": [{"role": "user", "content": [{"type": "text", "text": text}]}]})
    }

    fn after_tool(error: bool) -> Value {
        json!({"model": "wisply-auto", "messages": [
            {"role": "user", "content": [{"type": "text", "text": "fix the thread deadlock"}]},
            {"role": "assistant", "content": [{"type": "tool_use", "id": "t", "name": "Bash", "input": {}}]},
            {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "t", "is_error": error, "content": "x"}]}
        ]})
    }

    #[test]
    fn small_chat_is_cheap_and_hard_work_gets_opus() {
        let mut s = Session::default();
        let d = s.decide(&ask("commit"));
        assert_eq!((d.model, d.effort), (HAIKU, None));
        let mut s = Session::default();
        let d = s.decide(&ask("find the root cause of the deadlock between the two threads in the pool"));
        assert_eq!((d.model, d.effort), (OPUS, Some("xhigh")));
        let mut s = Session::default();
        let d = s.decide(&ask("add a field to the config and show it in the status line"));
        assert_eq!(d.model, SONNET);
    }

    #[test]
    fn reminders_do_not_count_as_the_task() {
        let body = ask("<system-reminder>root cause deadlock security architecture</system-reminder>ok");
        assert_eq!(look(&body).prompt, "ok");
    }

    #[test]
    fn tool_results_continue_the_task_and_failures_move_it_up() {
        let mut s = Session::default();
        s.decide(&ask("add a field to the config and show it in the status line"));
        let d = s.decide(&after_tool(false));
        assert_eq!((d.model, d.fresh), (SONNET, false));
        s.decide(&after_tool(true));
        let d = s.decide(&after_tool(true));
        assert_eq!((d.level, d.model, d.effort), (3, SONNET, Some("high")));
        s.decide(&after_tool(true));
        let d = s.decide(&after_tool(true));
        assert_eq!((d.level, d.model, d.effort), (4, OPUS, Some("high")));
        assert!(d.switched);
    }

    #[test]
    fn a_big_context_stays_on_its_model_when_the_task_gets_easier() {
        let mut s = Session::default();
        s.decide(&ask("find the root cause of the deadlock between the two threads in the pool"));
        let mut big = ask("commit");
        big["system"] = json!("x".repeat(400_000));
        let d = s.decide(&big);
        assert_eq!((d.model, d.effort), (OPUS, Some("low")));
        assert!(d.why.contains("stays on opus"), "{}", d.why);
        let d = s.decide(&ask("commit"));
        assert_eq!(d.model, HAIKU);
        assert!(d.switched);
    }

    #[test]
    fn simple_work_gets_low_effort_and_the_steps_in_between_fit() {
        let first = |text: &str| {
            let d = Session::default().decide(&ask(text));
            (d.model, d.effort)
        };
        assert_eq!(first("commit and push the changes"), (SONNET, Some("low")));
        assert_eq!(first("refactor the config loader into two files"), (SONNET, Some("high")));
        assert_eq!(first("fix the race condition in the thread pool"), (OPUS, Some("high")));
    }

    #[test]
    fn max_effort_is_never_chosen() {
        for level in 0..=20 {
            assert_ne!(plan(level, true).1, "max");
        }
        let mut s = Session::default();
        s.decide(&ask("find the root cause of the deadlock and the data loss, a security problem, from scratch"));
        for _ in 0..12 {
            let d = s.decide(&after_tool(true));
            assert_ne!(d.effort, Some("max"));
            assert!(d.level <= TOP);
        }
        let mut body = ask("x".repeat(9000).as_str());
        body["output_config"] = json!({"effort": "max"});
        let d = Session::default().decide(&body);
        apply(&mut body, &d);
        assert_ne!(body["output_config"]["effort"], "max");
    }

    #[test]
    fn haiku_takes_small_things_but_not_a_big_context_and_not_while_it_rests() {
        let first = |text: &str| {
            let d = Session::default().decide_at(&ask(text), false);
            (d.model, d.effort)
        };
        assert_eq!(first("wie lange noch"), (HAIKU, None));
        assert_eq!(first("git status"), (HAIKU, None));
        assert_eq!(first("wie mache ich das an?"), (SONNET, Some("low")));
        assert_eq!(first("warum crasht der server beim start?").1, Some("medium"));
        let mut big = ask("commit");
        big["system"] = json!("x".repeat(500_000));
        assert_eq!(Session::default().decide_at(&big, false).model, SONNET);
        assert_eq!(Session::default().decide_at(&ask("commit"), true).model, SONNET);
        let mut s = Session::default();
        assert_eq!(s.decide_at(&ask("commit"), false).model, HAIKU);
        let d = s.decide_at(&after_tool(false), true);
        assert_eq!(d.model, SONNET, "a resting Haiku hands the task on: {}", d.why);
    }

    #[test]
    fn a_go_ahead_keeps_the_level_of_the_task() {
        let mut s = Session::default();
        s.decide(&ask("find the root cause of the deadlock between the two threads in the pool"));
        let d = s.decide(&ask("ja los, mach das einfach"));
        assert_eq!((d.model, d.effort), (OPUS, Some("xhigh")));
        assert!(d.why.contains("go-ahead"), "{}", d.why);
        assert!(go_ahead("Ok, weiter!") && !go_ahead("ja, aber nimm Postgres"));
    }

    #[test]
    fn the_choice_lands_in_the_body() {
        let mut body = ask("commit");
        body["output_config"] = json!({"effort": "xhigh", "format": 1});
        let mut s = Session::default();
        let d = s.decide(&body);
        apply(&mut body, &d);
        assert_eq!(body["model"], HAIKU);
        assert_eq!(body["output_config"], json!({"format": 1}));
        let mut body = ask("find the root cause of the deadlock between the two threads in the pool");
        let d = Session::default().decide(&body);
        apply(&mut body, &d);
        assert_eq!(body["output_config"]["effort"], "xhigh");
    }
}
