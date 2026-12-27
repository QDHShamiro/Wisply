//! Ends background sessions nobody wrote to for a week, and agents a day after their answer: each keeps a process and
//! its memory. The talk stays, `claude attach <id>` brings it back, and a pinned session is never touched.

use std::collections::HashSet;
use std::path::Path;

use serde_json::{Map, Value};

use super::model::{Row, Status};

const DAYS: &str = "agents_end_days";
const DAY_S: i64 = 86_400;
/// An agent gave its answer to the session that started it: nobody goes on with it later.
const AGENT_DAYS: i64 = 1;
const PINS: [&str; 2] = ["jobs", "pins.json"];

/// After how many quiet days a session ends; 0 keeps all of them.
pub fn days(cfg: &Map<String, Value>) -> i64 {
    cfg.get(DAYS).and_then(Value::as_i64).unwrap_or(0).max(0)
}

fn texts(v: &Value, out: &mut HashSet<String>) {
    match v {
        Value::String(s) => {
            out.insert(s.clone());
        }
        Value::Array(all) => all.iter().for_each(|x| texts(x, out)),
        Value::Object(all) => {
            for (k, x) in all {
                out.insert(k.clone());
                texts(x, out);
            }
        }
        _ => {}
    }
}

/// The names in the list of pinned sessions, nothing when it is there and cannot be read: then no session is ended.
pub fn pinned(claude: &Path) -> Option<HashSet<String>> {
    let path = PINS.iter().fold(claude.to_path_buf(), |dir, part| dir.join(part));
    if !path.exists() {
        return Some(HashSet::new());
    }
    let mut out = HashSet::new();
    texts(&serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?, &mut out);
    Some(out)
}

/// What is known of the sessions besides the list.
#[derive(Default)]
pub struct Known {
    /// The talks a process has open and does nothing with.
    pub idle: HashSet<String>,
    /// The sessions another one started.
    pub agents: HashSet<String>,
    pub pins: HashSet<String>,
}

/// The session that is quiet the longest, past the limit and not pinned or tried before.
pub fn overdue<'a>(rows: &'a [Row], at: i64, days: i64, known: &Known, tried: &HashSet<String>) -> Option<&'a Row> {
    if days == 0 {
        return None;
    }
    let done = |r: &Row| r.status == Status::Done && known.idle.contains(&r.sid);
    let limit = |r: &Row| if done(r) && known.agents.contains(&r.id) { AGENT_DAYS.min(days) } else { days };
    rows.iter()
        .filter(|r| r.background && (done(r) || [Status::Waiting, Status::Error].contains(&r.status)))
        .filter(|r| r.since > 0 && at - r.since >= limit(r) * DAY_S)
        .filter(|r| !known.pins.contains(&r.id) && !known.pins.contains(&r.sid) && !tried.contains(&r.id))
        .min_by_key(|r| r.since)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn row(id: &str, status: Status, quiet_days: i64) -> Row {
        Row {
            id: id.into(),
            sid: format!("sid-{id}"),
            ai: String::new(),
            account: String::new(),
            name: String::new(),
            dir: String::new(),
            dir_short: String::new(),
            background: true,
            status,
            since: 100 * DAY_S - quiet_days * DAY_S,
            last_line: String::new(),
            tokens: 0,
            cost: 0.0,
            context: 0,
            model: String::new(),
            effort: String::new(),
            ultracode: false,
            reset_at: None,
        }
    }

    #[test]
    fn the_longest_quiet_session_ends_first_and_pinned_or_running_ones_stay() {
        let at = 100 * DAY_S;
        let mut window = row("window", Status::Waiting, 40);
        window.background = false;
        let rows = [
            row("new", Status::Waiting, 6),
            row("old", Status::Waiting, 8),
            row("older", Status::Error, 20),
            row("pin", Status::Waiting, 30),
            row("busy", Status::Running, 30),
            row("limit", Status::Limit, 30),
            window,
        ];
        let set = |ids: &[&str]| ids.iter().map(|i| (*i).to_string()).collect::<HashSet<_>>();
        let next = |days, pins: &[&str], tried: &[&str]| {
            let known = Known { pins: set(pins), ..Known::default() };
            overdue(&rows, at, days, &known, &set(tried)).map(|r| r.id.clone())
        };
        assert_eq!(next(7, &["sid-pin"], &[]).as_deref(), Some("older"));
        assert_eq!(next(7, &["pin"], &["older"]).as_deref(), Some("old"));
        assert_eq!(next(7, &["pin"], &["older", "old"]), None);
        assert_eq!(next(0, &[], &[]), None, "0 days keeps all");
    }

    #[test]
    fn a_done_session_ends_only_while_a_process_is_left_and_an_agent_after_a_day() {
        let rows = [
            row("agent", Status::Done, 2),
            row("fresh", Status::Done, 0),
            row("own", Status::Done, 5),
            row("ended", Status::Done, 30),
        ];
        let set = |ids: &[&str]| ids.iter().map(|i| (*i).to_string()).collect::<HashSet<_>>();
        let known = Known {
            idle: set(&["sid-agent", "sid-fresh", "sid-own"]),
            agents: set(&["agent", "fresh", "ended"]),
            ..Known::default()
        };
        let next = |days, tried: &[&str]| overdue(&rows, 100 * DAY_S, days, &known, &set(tried)).map(|r| r.id.clone());
        assert_eq!(next(7, &[]).as_deref(), Some("agent"));
        assert_eq!(next(7, &["agent"]), None, "a session of the user has the whole week");
        assert_eq!(next(5, &["agent"]).as_deref(), Some("own"));
        assert_eq!(next(0, &[]), None);
    }

    #[test]
    fn the_pins_are_read_in_any_shape_and_a_broken_list_ends_nothing() {
        let home = std::env::temp_dir().join(format!("lt-quiet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!(pinned(&home), Some(HashSet::new()), "no list, nothing pinned");
        std::fs::create_dir_all(home.join("jobs")).unwrap();
        let file = home.join("jobs").join("pins.json");
        for shape in [json!(["ab12"]), json!([{"id": "ab12"}]), json!({"ab12": true})] {
            std::fs::write(&file, shape.to_string()).unwrap();
            assert!(pinned(&home).unwrap().contains("ab12"), "{shape}");
        }
        std::fs::write(&file, "[\"ab").unwrap();
        assert_eq!(pinned(&home), None);
        let cfg = json!({"agents_end_days": 7});
        assert_eq!((days(cfg.as_object().unwrap()), days(&Map::new())), (7, 0));
        let _ = std::fs::remove_dir_all(&home);
    }
}
