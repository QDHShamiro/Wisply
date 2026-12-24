//! Where the time of a slow web command went, for `log.jsonl`: the browser reports its own steps, but only a call that
//! took long is worth the room in the log.

use std::time::Duration;

use serde_json::{Map, Value};

const SLOW: Duration = Duration::from_secs(3);

/// `find` is the time until a browser was connected, `ask` the time until it answered. What the browser did not spend
/// itself is `line`: the way there and back, and an extension that first had to wake up.
pub fn of(find: Duration, ask: Duration, reply: Option<&Map<String, Value>>) -> Vec<(String, u64)> {
    if find + ask < SLOW {
        return Vec::new();
    }
    let ms = |d: Duration| u64::try_from(d.as_millis()).unwrap_or(u64::MAX);
    let mut steps = vec![("find".to_string(), ms(find))];
    match reply.and_then(|m| m.get("extMs")).and_then(Value::as_f64) {
        Some(own) => steps.push(("line".into(), ms(ask).saturating_sub(own as u64))),
        None => steps.push(("ask".into(), ms(ask))),
    }
    let said = reply.and_then(|m| m.get("steps")).and_then(Value::as_str).unwrap_or_default();
    steps.extend(said.split(", ").filter_map(|step| {
        let (name, took) = step.rsplit_once(' ')?;
        Some((name.to_string(), took.parse().ok()?))
    }));
    steps.retain(|(_, took)| *took > 0);
    steps
}

/// A command can ask the browser more than once.
pub fn add(all: &mut Vec<(String, u64)>, more: Vec<(String, u64)>) {
    for (name, took) in more {
        match all.iter_mut().find(|(known, _)| *known == name) {
            Some((_, sum)) => *sum += took,
            None => all.push((name, took)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn took(find: u64, ask: u64, reply: &Value) -> Vec<(String, u64)> {
        of(Duration::from_millis(find), Duration::from_millis(ask), reply.as_object())
    }

    #[test]
    fn a_slow_page_says_which_step_took_the_time() {
        let reply = json!({"ok": true, "extMs": 34_010.6, "steps": "tab 30000, attach 0, load 4000, snap 10"});
        let want = [("find", 2000), ("line", 990), ("tab", 30_000), ("load", 4000), ("snap", 10)];
        assert_eq!(took(2000, 35_000, &reply), want.map(|(name, ms)| (name.to_string(), ms)));
    }

    #[test]
    fn a_quick_page_stays_out_and_a_silent_browser_has_only_the_wait() {
        assert!(took(10, 1200, &json!({"extMs": 1100, "steps": "tab 40, load 900"})).is_empty());
        assert_eq!(of(Duration::ZERO, Duration::from_secs(35), None), [("ask".to_string(), 35_000)]);
        let mut all = took(0, 4000, &json!({"steps": "what is this, load x"}));
        assert_eq!(all, [("ask".to_string(), 4000)]);
        add(&mut all, vec![("ask".into(), 500), ("load".into(), 7)]);
        assert_eq!(all, [("ask".to_string(), 4500), ("load".to_string(), 7)]);
    }
}
