use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

use super::model::{Row, Status};

pub const GRACE_S: i64 = 120;
const STALE_S: i64 = 3600;
const DAY_S: i64 = 86_400;
/// A limit of Claude lasts a week at most.
const LONGEST_S: i64 = 8 * DAY_S;
const FILE: &str = "guard.json";
const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];

static RESET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)resets?\s+(?:on\s+)?(?:([a-z]{3,9})\.?\s+(\d{1,2}),?\s+)?(?:at\s+)?(\d{1,2})(?::(\d{2}))?\s*(am|pm)?",
    )
    .expect("reset")
});
static EPOCH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)limit reached\s*\|\s*(\d{10})\b").expect("epoch"));

#[derive(Debug, PartialEq)]
pub enum Reset {
    Local(i64),
    Utc(i64),
}

pub fn parse_reset(text: &str, now: [u32; 6]) -> Option<Reset> {
    if let Some(m) = EPOCH.captures(text) {
        return m[1].parse().ok().map(Reset::Utc);
    }
    let m = RESET.captures(text)?;
    let mut hour: u32 = m[3].parse().ok()?;
    let minute: u32 = m.get(4).map_or(Some(0), |x| x.as_str().parse().ok())?;
    match m.get(5).map(|x| x.as_str().to_lowercase()).as_deref() {
        Some("am") if hour == 12 => hour = 0,
        Some("pm") if hour < 12 => hour += 12,
        _ => {}
    }
    if hour > 23 || minute > 59 {
        return None;
    }
    let stamp = |y: u32, mo: u32, d: u32| format!("{y:04}-{mo:02}-{d:02} {hour:02}:{minute:02}:00");
    let [year, month, day, h, mi, s] = now;
    let now_local = wisply_core::stamp_secs(&format!("{year:04}-{month:02}-{day:02} {h:02}:{mi:02}:{s:02}"))?;
    if let (Some(name), Some(d)) = (m.get(1), m.get(2)) {
        let key = name.as_str().to_lowercase();
        let mo = MONTHS.iter().position(|x| key.starts_with(x))? as u32 + 1;
        let d: u32 = d.as_str().parse().ok()?;
        let at = wisply_core::stamp_secs(&stamp(year, mo, d))?;
        let at = if at < now_local - DAY_S { wisply_core::stamp_secs(&stamp(year + 1, mo, d))? } else { at };
        return Some(Reset::Local(at));
    }
    let at = wisply_core::stamp_secs(&stamp(year, month, day))?;
    Some(Reset::Local(if at <= now_local { at + DAY_S } else { at }))
}

pub fn reset_utc(text: &str, now: [u32; 6]) -> Option<i64> {
    match parse_reset(text, now)? {
        Reset::Utc(at) => Some(at),
        Reset::Local(at) => Some(wisply_core::local_to_utc(at)),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Waiting {
    pub id: String,
    pub sid: String,
    pub dir: String,
    pub resumed: bool,
    pub since: i64,
    /// Whose limit it is, and when that ends.
    pub account: String,
    pub at: i64,
    /// Another account was tried for it already.
    pub tried: bool,
}

#[derive(Debug, PartialEq)]
pub struct Change {
    pub id: String,
    pub old: Option<Status>,
    pub new: Status,
}

#[derive(Default, Debug)]
pub struct Guard {
    pub waiting: Vec<Waiting>,
    /// The accounts at their limit, and until when.
    pub full: BTreeMap<String, i64>,
    pub last: BTreeMap<String, Status>,
}

impl Guard {
    pub fn load(home: &Path) -> Guard {
        let v: Value = fs::read_to_string(home.join("agents").join(FILE))
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or(Value::Null);
        let text = |x: &Value, k: &str| x[k].as_str().unwrap_or("").to_string();
        // Before there was more than one account, one time counted for all.
        let all = v["reset_at"].as_i64().unwrap_or(0);
        Guard {
            waiting: v["waiting"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|w| Waiting {
                    id: text(w, "id"),
                    sid: text(w, "sid"),
                    dir: text(w, "dir"),
                    resumed: w["resumed"].as_bool().unwrap_or(false),
                    since: w["since"].as_i64().unwrap_or(i64::MAX),
                    account: text(w, "account"),
                    at: w["at"].as_i64().unwrap_or(all),
                    tried: w["tried"].as_bool().unwrap_or(false),
                })
                .collect(),
            full: v["full"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, at)| Some((k.clone(), at.as_i64()?)))
                .collect(),
            last: v["last"]
                .as_object()
                .into_iter()
                .flatten()
                .filter_map(|(k, s)| Some((k.clone(), Status::parse(s.as_str()?)?)))
                .collect(),
        }
    }

    pub fn save(&self, home: &Path) {
        let dir = home.join("agents");
        let waiting: Vec<Value> = self
            .waiting
            .iter()
            .map(|w| {
                json!({"id": w.id, "sid": w.sid, "dir": w.dir, "resumed": w.resumed, "since": w.since,
                    "account": w.account, "at": w.at, "tried": w.tried})
            })
            .collect();
        let last: serde_json::Map<String, Value> =
            self.last.iter().map(|(k, s)| (k.clone(), json!(s.word()))).collect();
        let body = json!({"reset_at": self.reset_at(), "waiting": waiting, "full": self.full, "last": last});
        let _ = fs::create_dir_all(&dir);
        let _ = wisply_core::save(dir.join(FILE), body.to_string());
    }

    pub fn observe(&mut self, rows: &[Row], now: i64) -> Vec<Change> {
        let first = self.last.is_empty();
        self.waiting.retain(|w| w.at <= now + LONGEST_S);
        self.full.retain(|_, until| *until > now && *until <= now + LONGEST_S);
        let mut changes = Vec::new();
        for row in rows {
            let old = self.last.get(&row.id).copied();
            if old != Some(row.status) {
                if old.is_some() || !first {
                    changes.push(Change { id: row.id.clone(), old, new: row.status });
                }
                self.last.insert(row.id.clone(), row.status);
            }
            if row.status != Status::Limit || !row.background {
                continue;
            }
            let at = row.reset_at.unwrap_or(0);
            let ran = match self.waiting.iter().find(|w| w.id == row.id) {
                Some(w) => (w.resumed || w.account != row.account) && row.since > w.since && at > now,
                None => old == Some(Status::Running) || (old.is_none() && at > now - STALE_S),
            };
            if ran {
                self.waiting.retain(|w| w.id != row.id);
                self.waiting.push(Waiting {
                    id: row.id.clone(),
                    sid: row.sid.clone(),
                    dir: row.dir.clone(),
                    resumed: false,
                    since: row.since,
                    account: row.account.clone(),
                    at,
                    tried: false,
                });
                let until = self.full.entry(row.account.clone()).or_default();
                *until = (*until).max(at);
            }
        }
        let live: Vec<&str> = rows.iter().filter(|r| r.status == Status::Limit).map(|r| r.id.as_str()).collect();
        self.waiting.retain(|w| live.contains(&w.id.as_str()));
        self.last.retain(|id, _| rows.iter().any(|r| &r.id == id));
        changes
    }

    /// When the limit of an account ends: the last one its sessions wait for. 0 when none waits or nobody knows.
    fn ends(&self, account: &str) -> i64 {
        self.waiting.iter().filter(|w| !w.resumed && w.account == account).map(|w| w.at).max().unwrap_or(0)
    }

    /// When the first sessions go on. 0 when none waits.
    pub fn reset_at(&self) -> i64 {
        let ends = self.waiting.iter().filter(|w| !w.resumed).map(|w| self.ends(&w.account));
        ends.filter(|at| *at > 0).min().unwrap_or(0)
    }

    pub fn due(&mut self, now: i64, playing: bool) -> Vec<Waiting> {
        if playing {
            return Vec::new();
        }
        let ends: BTreeMap<String, i64> =
            self.waiting.iter().map(|w| (w.account.clone(), self.ends(&w.account))).collect();
        let over = |w: &Waiting| ends.get(&w.account).is_some_and(|at| *at > 0 && now >= at + GRACE_S);
        let mut out: Vec<Waiting> = Vec::new();
        for w in self.waiting.iter_mut().filter(|w| !w.resumed && over(w)) {
            w.resumed = true;
            if !out.iter().any(|o| o.sid == w.sid) {
                out.push(w.clone());
            }
        }
        out
    }

    pub fn hit(&self) -> bool {
        self.waiting.iter().any(|w| !w.resumed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: [u32; 6] = [2026, 11, 2, 1, 0, 0];

    fn local(stamp: &str) -> Option<Reset> {
        wisply_core::stamp_secs(stamp).map(Reset::Local)
    }

    #[test]
    fn reset_times_in_all_known_shapes() {
        let cases = [
            ("You've hit your session limit · resets 3:40am (Europe/Berlin)", "2026-11-02 03:40:00"),
            ("hit your limit · resets 12:05am", "2026-11-03 00:05:00"),
            ("usage limit · resets 3pm", "2026-11-02 15:00:00"),
            ("weekly limit · resets Nov 5, 3pm (Europe/Berlin)", "2026-11-05 15:00:00"),
            ("weekly limit · resets Jan 2 at 9am", "2027-01-02 09:00:00"),
            ("limit · resets 12pm", "2026-11-02 12:00:00"),
        ];
        for (text, want) in cases {
            assert_eq!(parse_reset(text, NOW), local(want), "{text}");
        }
        assert_eq!(parse_reset("Claude AI usage limit reached|1730000000", NOW), Some(Reset::Utc(1_730_000_000)));
        assert_eq!(parse_reset("resets 25:00", NOW), None);
        assert_eq!(parse_reset("nothing here", NOW), None);
    }

    #[test]
    fn a_limit_that_would_last_a_year_is_dropped_and_starts_nothing() {
        let at = 10_000 + 300 * DAY_S;
        let (account, tried) = (String::new(), false);
        let old =
            Waiting { id: "a".into(), sid: "s".into(), dir: "d".into(), resumed: false, since: 1, account, at, tried };
        let mut g = Guard { waiting: vec![old], full: BTreeMap::from([(String::new(), at)]), ..Guard::default() };
        g.last.insert("a".into(), Status::Limit);
        g.observe(&[row("a", Status::Limit, Some(900))], 10_000);
        assert_eq!(g.reset_at(), 0);
        assert!(g.full.is_empty() && g.waiting.is_empty() && g.due(20_000, false).is_empty());
    }

    fn row(id: &str, status: Status, reset: Option<i64>) -> Row {
        Row {
            id: id.into(),
            sid: format!("sid-{id}"),
            ai: String::new(),
            account: String::new(),
            name: "n".into(),
            dir: "d".into(),
            dir_short: "d".into(),
            background: true,
            status,
            since: 0,
            last_line: String::new(),
            tokens: 0,
            cost: 0.0,
            context: 0,
            model: String::new(),
            effort: String::new(),
            ultracode: false,
            reset_at: reset,
        }
    }

    #[test]
    fn a_running_session_that_hits_the_limit_is_resumed_exactly_once_after_reset() {
        let mut g = Guard::default();
        g.observe(&[row("a", Status::Running, None), row("b", Status::Done, None)], 1000);
        let ch = g.observe(&[row("a", Status::Limit, Some(5000)), row("b", Status::Done, None)], 2000);
        assert_eq!(ch, vec![Change { id: "a".into(), old: Some(Status::Running), new: Status::Limit }]);
        assert!(g.hit());
        assert!(g.due(5000 + GRACE_S - 1, false).is_empty());
        assert!(g.due(5000 + GRACE_S, true).is_empty());
        let go = g.due(5000 + GRACE_S, false);
        assert_eq!(go.len(), 1);
        assert_eq!(go[0].sid, "sid-a");
        assert!(g.due(9000, false).is_empty());
        g.observe(&[row("a", Status::Limit, Some(5000))], 9000);
        assert!(g.due(9000, false).is_empty());
        assert!(!g.hit());
    }

    #[test]
    fn a_resumed_session_that_hits_the_next_limit_is_resumed_again() {
        let at = |status, since, reset| Row { since, ..row("a", status, reset) };
        for seen_running in [true, false] {
            let mut g = Guard::default();
            g.observe(&[at(Status::Running, 900, None)], 1000);
            g.observe(&[at(Status::Limit, 1900, Some(5000))], 2000);
            assert_eq!(g.due(5000 + GRACE_S, false).len(), 1);
            g.observe(&[at(Status::Limit, 1900, Some(91_400))], 5130);
            assert!(!g.hit(), "the old message is not a new limit");
            if seen_running {
                g.observe(&[at(Status::Running, 1900, None)], 5200);
            }
            g.observe(&[at(Status::Limit, 6000, Some(20_000))], 6010);
            assert!(g.hit() && g.reset_at() == 20_000, "{seen_running} {g:?}");
            assert_eq!(g.due(20_000 + GRACE_S, false).len(), 1);
            assert!(g.due(30_000, false).is_empty());
        }
    }

    #[test]
    fn each_account_has_its_own_reset() {
        let of = |id: &str, account: &str, status, reset| Row { account: account.into(), ..row(id, status, reset) };
        let mut g = Guard::default();
        g.observe(&[of("a", "", Status::Running, None), of("b", "work", Status::Running, None)], 1000);
        g.observe(&[of("a", "", Status::Limit, Some(90_000)), of("b", "work", Status::Limit, Some(5000))], 2000);
        assert_eq!((g.reset_at(), g.full[""], g.full["work"]), (5000, 90_000, 5000));
        let ids = |due: Vec<Waiting>| due.into_iter().map(|w| w.id).collect::<Vec<_>>();
        assert_eq!(ids(g.due(5000 + GRACE_S, false)), ["b"], "the other account still waits");
        assert_eq!(g.reset_at(), 90_000);
        assert_eq!(ids(g.due(90_000 + GRACE_S, false)), ["a"]);
    }

    #[test]
    fn a_session_that_changed_its_account_counts_again_at_the_next_limit() {
        let of = |account: &str, since, reset| Row {
            account: account.into(),
            since,
            ..row("a", Status::Limit, Some(reset))
        };
        let mut g = Guard::default();
        g.observe(&[row("a", Status::Running, None)], 1000);
        g.observe(&[of("", 1900, 90_000)], 2000);
        g.observe(&[of("work", 1900, 90_000)], 2100);
        assert!(!g.full.contains_key("work"), "the old message is not a limit of the new account");
        g.observe(&[of("work", 2200, 50_000)], 2300);
        assert_eq!((g.full["work"], g.reset_at()), (50_000, 50_000));
    }

    #[test]
    fn one_session_in_two_rows_is_resumed_once_and_an_old_file_wakes_nobody() {
        let mut g = Guard::default();
        let twin = |status, reset| [row("a", status, reset), Row { sid: "sid-a".into(), ..row("b", status, reset) }];
        g.observe(&twin(Status::Running, None), 1000);
        g.observe(&twin(Status::Limit, Some(5000)), 2000);
        assert_eq!(g.due(5000 + GRACE_S, false).len(), 1);
        let dir = std::env::temp_dir().join(format!("wisply-agents-old-{}", std::process::id()));
        fs::create_dir_all(dir.join("agents")).unwrap();
        let old = r#"{"reset_at": 0, "waiting": [{"id": "a", "sid": "s", "dir": "d", "resumed": true}], "last": {"a": "limit"}}"#;
        fs::write(dir.join("agents").join(FILE), old).unwrap();
        let mut back = Guard::load(&dir);
        back.observe(&[Row { since: 6000, ..row("a", Status::Limit, Some(20_000)) }], 6010);
        assert!(!back.hit());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn sessions_that_never_ran_and_stale_limits_are_left_alone() {
        let mut g = Guard::default();
        g.observe(&[row("a", Status::Done, None)], 1000);
        g.observe(&[row("a", Status::Done, None), row("new", Status::Done, None)], 2000);
        g.observe(&[row("old", Status::Limit, Some(100)), row("a", Status::Done, None)], 100_000);
        assert!(g.waiting.is_empty());
        assert!(g.due(1_000_000, false).is_empty());
    }

    #[test]
    fn a_limit_seen_after_a_daemon_restart_still_counts_when_the_reset_is_near() {
        let mut g = Guard::default();
        g.observe(&[row("x", Status::Done, None)], 1000);
        g.observe(&[row("x", Status::Done, None), row("a", Status::Limit, Some(9000))], 2000);
        assert_eq!(g.waiting.len(), 1);
    }

    #[test]
    fn manual_resume_drops_the_wait_and_state_survives_a_restart() {
        let mut g = Guard::default();
        g.observe(&[row("a", Status::Running, None)], 1000);
        g.observe(&[row("a", Status::Limit, Some(5000))], 2000);
        let dir = std::env::temp_dir().join(format!("wisply-agents-guard-{}", std::process::id()));
        g.save(&dir);
        let mut back = Guard::load(&dir);
        assert_eq!(back.waiting, g.waiting);
        assert_eq!((back.reset_at(), &back.full), (5000, &g.full));
        back.observe(&[row("a", Status::Running, None)], 3000);
        assert!(back.waiting.is_empty() && back.reset_at() == 0);
        let _ = fs::remove_dir_all(&dir);
    }
}
