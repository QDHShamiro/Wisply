//! What the Weiche writes down about each request of `wisply-auto`, for the savings report and for benchmarks.
//!
//! One line per request in `<home>/auto/requests.jsonl`. It stays on this PC. `full` also keeps the text of each new
//! task so it can be played again later; `numbers` keeps no text; `off` writes nothing.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use super::super::price;
use super::forward::Usage;
use super::pick::{self, Decision};

const PROMPT_MAX: usize = 20_000;
pub const FILE: &str = "requests.jsonl";
/// One small file per session with the newest choice, read by the status line.
const LAST_DIR: &str = "last";
const LAST_KEEP: Duration = Duration::from_secs(2 * 86_400);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    Numbers,
    Full,
}

impl Mode {
    pub fn of(word: &str) -> Mode {
        match word.trim().to_lowercase().as_str() {
            "off" | "no" | "false" => Mode::Off,
            "numbers" | "numbers-only" => Mode::Numbers,
            _ => Mode::Full,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Chosen {
    pub session: String,
    pub decision: Decision,
    pub prompt: String,
    /// The model the request was sent to and its effort: chosen by the Weiche (`routed`) or just as Claude asked.
    pub model: String,
    pub effort: Option<String>,
    pub routed: bool,
}

impl Chosen {
    pub fn new(session: &str, decision: &Decision, raw: &[u8]) -> Chosen {
        let prompt = if decision.fresh {
            serde_json::from_slice::<Value>(raw).map(|b| pick::look(&b).prompt).unwrap_or_default()
        } else {
            String::new()
        };
        Chosen {
            session: session.to_string(),
            decision: decision.clone(),
            prompt,
            model: decision.model.to_string(),
            effort: decision.effort.map(String::from),
            routed: true,
        }
    }

    /// A request that goes on as Claude sent it: written down all the same, so real tasks can be played again later.
    pub fn passed(session: &str, body: &Value) -> Chosen {
        let look = pick::look(body);
        let decision = Decision {
            model: "",
            effort: None,
            level: 0,
            ctx_tokens: look.ctx_tokens,
            fresh: look.fresh,
            switched: false,
            why: "not routed".into(),
        };
        Chosen {
            session: session.to_string(),
            decision,
            prompt: if look.fresh { look.prompt } else { String::new() },
            model: body["model"].as_str().unwrap_or("").to_string(),
            effort: body.pointer("/output_config/effort").and_then(Value::as_str).map(String::from),
            routed: false,
        }
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn dollars(model: &str, u: &Usage) -> f64 {
    price::cost(model, u.input as i64, u.cache_write as i64, u.cache_read as i64, u.output as i64)
}

/// The line for one finished request.
pub fn line(mode: Mode, c: &Chosen, status: u16, u: &Usage, took: Duration) -> Option<Value> {
    if mode == Mode::Off {
        return None;
    }
    let d = &c.decision;
    let mut row = json!({
        "at": now(),
        "session": c.session,
        "status": status,
        "model": if u.model.is_empty() { c.model.as_str() } else { u.model.as_str() },
        "asked": c.model,
        "routed": c.routed,
        "effort": c.effort,
        "level": d.level,
        "fresh": d.fresh,
        "switched": d.switched,
        "why": d.why,
        "ctx_tokens": d.ctx_tokens,
        "input": u.input,
        "output": u.output,
        "cache_read": u.cache_read,
        "cache_write": u.cache_write,
        "cost": dollars(if u.model.is_empty() { &c.model } else { &u.model }, u),
        "cost_if_opus": dollars(pick::OPUS, u),
        "cost_if_sonnet": dollars(pick::SONNET, u),
        "ms": took.as_millis() as u64,
    });
    if mode == Mode::Full && !c.prompt.is_empty() {
        row["prompt"] = json!(c.prompt.chars().take(PROMPT_MAX).collect::<String>());
    }
    Some(row)
}

fn safe(session: &str) -> String {
    let name: String =
        session.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').take(80).collect();
    if name.is_empty() { "none".into() } else { name }
}

pub fn last_file(home: &Path, session: &str) -> PathBuf {
    home.join("auto").join(LAST_DIR).join(format!("{}.json", safe(session)))
}

fn tidy(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let old = entry.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
        if old.is_some_and(|age| age > LAST_KEEP) {
            let _ = fs::remove_file(entry.path());
        }
    }
}

/// Writes down what the newest request of a session was sent to, so the status line can show it. No task text.
pub fn last(home: &Path, mode: Mode, c: &Chosen) {
    let file = last_file(home, &c.session);
    let Some(dir) = file.parent() else { return };
    if !file.exists() {
        tidy(dir);
    }
    if fs::create_dir_all(dir).is_err() {
        return;
    }
    let mut row = json!({"at": now(), "model": c.model, "effort": c.effort, "level": c.decision.level});
    if mode != Mode::Off {
        row["why"] = json!(c.decision.why);
    }
    let _ = fs::write(&file, row.to_string());
}

/// The newest choice for a session, if the Weiche routed one.
pub fn read_last(home: &Path, session: &str) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(last_file(home, session)).ok()?).ok()
}

pub fn finish(home: &Path, mode: Mode, c: &Chosen, status: u16, u: &Usage, took: Duration) {
    let Some(row) = line(mode, c, status, u, took) else { return };
    let dir = home.join("auto");
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(dir.join(FILE)) {
        let _ = writeln!(file, "{row}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen() -> Chosen {
        let d = Decision {
            model: pick::SONNET,
            effort: Some("high"),
            level: 2,
            ctx_tokens: 1000,
            fresh: true,
            switched: false,
            why: "12 words".into(),
        };
        let body = json!({"messages": [{"role": "user", "content": "fix the config"}]}).to_string();
        Chosen::new("s1", &d, body.as_bytes())
    }

    fn used() -> Usage {
        Usage { model: pick::SONNET.into(), input: 1000, output: 500, cache_read: 0, cache_write: 0 }
    }

    #[test]
    fn full_keeps_the_task_text_numbers_do_not_and_off_writes_nothing() {
        let c = chosen();
        let full = line(Mode::Full, &c, 200, &used(), Duration::from_millis(5)).unwrap();
        assert_eq!(full["prompt"], "fix the config");
        let numbers = line(Mode::Numbers, &c, 200, &used(), Duration::from_millis(5)).unwrap();
        assert!(numbers.get("prompt").is_none() && numbers["model"] == pick::SONNET);
        assert!(line(Mode::Off, &c, 200, &used(), Duration::from_millis(5)).is_none());
    }

    #[test]
    fn the_same_tokens_are_priced_on_opus_too() {
        let row = line(Mode::Numbers, &chosen(), 200, &used(), Duration::ZERO).unwrap();
        let (own, opus) = (row["cost"].as_f64().unwrap(), row["cost_if_opus"].as_f64().unwrap());
        assert!(own > 0.0 && opus > own);
    }

    #[test]
    fn the_newest_choice_is_kept_per_session_for_the_status_line() {
        let dir = std::env::temp_dir().join(format!("lt-auto-last-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        last(&dir, Mode::Full, &chosen());
        let seen = read_last(&dir, "s1").unwrap();
        assert_eq!((seen["model"].as_str(), seen["effort"].as_str()), (Some(pick::SONNET), Some("high")));
        assert_eq!(seen["why"], "12 words");
        last(&dir, Mode::Off, &chosen());
        assert!(read_last(&dir, "s1").unwrap().get("why").is_none());
        assert!(read_last(&dir, "other").is_none());
        assert_eq!(last_file(&dir, "../x\\y").file_name().unwrap(), "xy.json");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_line_goes_to_the_file() {
        let dir = std::env::temp_dir().join(format!("lt-auto-rec-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        finish(&dir, Mode::Full, &chosen(), 200, &used(), Duration::ZERO);
        let text = fs::read_to_string(dir.join("auto").join(FILE)).unwrap();
        assert_eq!(text.lines().count(), 1);
        assert!(serde_json::from_str::<Value>(text.trim()).is_ok());
        let _ = fs::remove_dir_all(&dir);
    }
}
