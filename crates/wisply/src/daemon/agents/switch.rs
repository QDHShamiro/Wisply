//! Another account of Claude for a session that stands at its limit: which one has room, and what the user wants then.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Map, Value, json};

use super::ais::{self, Ai};
use super::limit::Guard;
use super::model::{Row, Status};
use super::seat;
use super::usage;

/// `ask` offers it, `auto` goes on by itself, `off` waits for the reset.
pub const MODES: [&str; 3] = ["ask", "auto", "off"];
const KEY: &str = "agents_switch";
/// What it is as long as the user has said nothing.
const AUTO: &str = MODES[1];
const CLAUDE: &str = "claude";
/// An account this full is not worth the change.
const FULL: f64 = 95.0;
/// Nothing is left of such an account.
const GONE: f64 = 100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub id: String,
    pub name: String,
    /// Percent of its fullest limit. Nothing while Claude has not told it yet.
    pub used: Option<f64>,
}

impl Offer {
    fn json(&self) -> Value {
        json!({"id": self.id, "name": self.name, "used": self.used})
    }
}

pub fn mode(cfg: &Map<String, Value>) -> &'static str {
    let set = cfg.get(KEY).and_then(Value::as_str).unwrap_or("");
    if set.is_empty() {
        return AUTO;
    }
    MODES.into_iter().find(|m| *m == set).unwrap_or(MODES[0])
}

/// How full a plan is for this model. A limit of another model does not count.
fn used(plan: &Value, model: &str) -> Option<f64> {
    plan["at"].as_i64()?;
    let model = model.to_lowercase();
    let counts = |p: &&Value| {
        let one = p["key"].as_str().and_then(|k| k.strip_prefix("model "));
        one.is_none_or(|name| model.contains(&name.to_lowercase()))
    };
    let parts = plan["parts"].as_array().into_iter().flatten().filter(counts);
    Some(parts.filter_map(|p| p["used"].as_f64()).fold(0.0, f64::max))
}

/// The account with the most room out of `ready`: never the one it has, one at its limit, or the paid credits.
fn best(
    account: &str,
    model: &str,
    ready: &[Ai],
    plans: &Value,
    full: &BTreeMap<String, i64>,
    now: i64,
) -> Option<Offer> {
    let fits = |ai: &&Ai| {
        let at_limit = full.get(ai.account()).is_some_and(|until| *until > now);
        ai.of == CLAUDE && ai.id != ais::CREDITS && ai.account() != account && !at_limit
    };
    let offer = |ai: &Ai| {
        let plan = plans.as_array().into_iter().flatten().find(|p| p["ai"] == ai.id.as_str());
        Offer { id: ai.id.clone(), name: ai.name.clone(), used: plan.and_then(|p| used(p, model)) }
    };
    let room = ready.iter().filter(fits).map(offer).filter(|o| o.used.is_none_or(|u| u < FULL));
    // One nobody knows about comes last.
    room.min_by(|a, b| a.used.unwrap_or(FULL).total_cmp(&b.used.unwrap_or(FULL)))
}

/// If a session stopped at the limit of the account it still has. After a change the old message stays until the next one.
fn stands(row: &Row, full: &BTreeMap<String, i64>, now: i64) -> bool {
    row.status == Status::Limit
        && row.ai.is_empty()
        && row.account != ais::CREDITS
        && full.get(&row.account).is_some_and(|until| *until > now)
}

/// Where this session could go on now.
pub fn offer(home: &Path, row: &Row, guard: &Guard, now: i64) -> Option<Offer> {
    if !stands(row, &guard.full, now) || !(row.background || seat::sits(home, &row.sid)) {
        return None;
    }
    room(home, &row.account, &row.model, guard, now)
}

fn room(home: &Path, account: &str, model: &str, guard: &Guard, now: i64) -> Option<Offer> {
    let claude = |ai: &Ai| ai.of == CLAUDE && ai.id != ais::CREDITS;
    let ready: Vec<Ai> =
        ais::all().into_iter().filter(|ai| claude(ai) && ais::state(ai, false)["state"] == "ready").collect();
    let ids: Vec<&str> = ready.iter().map(|ai| ai.id.as_str()).collect();
    best(account, model, &ready, &usage::plans(home, &ids.join(","), false), &guard.full, now)
}

/// The account for a new session when nothing is left of this one. One nobody knows about is no better.
pub fn instead(home: &Path, account: &str, guard: &Guard, now: i64) -> Option<Offer> {
    let id = if account.is_empty() { CLAUDE } else { account };
    let plan = |plans: &Value| plans.as_array().into_iter().flatten().find(|p| p["ai"] == id).and_then(|p| used(p, ""));
    let empty = guard.full.get(account).is_some_and(|until| *until > now)
        || plan(&usage::plans(home, id, false)).is_some_and(|u| u >= GONE);
    if empty { room(home, account, "", guard, now).filter(|o| o.used.is_some()) } else { None }
}

/// Puts the offers into the list for the window.
pub fn mark(home: &Path, cfg: &Map<String, Value>, rows: &[Row], list: &mut Value, now: i64) {
    if mode(cfg) == "off" || !rows.iter().any(|r| r.status == Status::Limit) {
        return;
    }
    let guard = Guard::load(home);
    for v in list.as_array_mut().into_iter().flatten() {
        let row = rows.iter().find(|r| v["id"] == r.id.as_str());
        if let Some(offer) = row.and_then(|r| offer(home, r, &guard, now)) {
            v["offer"] = offer.json();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::agents::api::fake;

    fn ai(id: &str, of: &str) -> Ai {
        let speaks = ais::Speaks::Claude;
        let none = String::new;
        Ai {
            id: id.into(),
            of: of.into(),
            name: id.to_uppercase(),
            exe: none(),
            args: vec![],
            env: vec![],
            speaks,
            check: vec![],
            login: none(),
            install: none(),
            update: none(),
            site: none(),
            own: false,
        }
    }

    fn plan(id: &str, day: i64, week: i64) -> Value {
        json!({"ai": id, "at": 5, "parts": [{"key": "day", "used": day}, {"key": "week", "used": week}]})
    }

    fn pick(row: &Row, plans: &Value, full: &[(&str, i64)]) -> Option<String> {
        let ready = [
            ai("claude", "claude"),
            ai("work", "claude"),
            ai("home", "claude"),
            ai(ais::CREDITS, "claude"),
            ai("codex", "codex"),
        ];
        let full = full.iter().map(|(id, at)| ((*id).to_string(), *at)).collect();
        best(&row.account, &row.model, &ready, plans, &full, 100).map(|o| o.id)
    }

    #[test]
    fn the_account_with_the_most_room_is_offered_and_never_the_credits() {
        let row = fake::row("a", Status::Limit);
        let plans = json!([plan("claude", 100, 40), plan("work", 10, 80), plan("home", 60, 20)]);
        assert_eq!(pick(&row, &plans, &[("", 900)]).as_deref(), Some("home"), "its fullest limit counts");
        assert_eq!(pick(&row, &plans, &[("home", 900)]).as_deref(), Some("work"));
        assert_eq!(pick(&row, &plans, &[("home", 90), ("work", 900)]).as_deref(), Some("home"), "that limit is over");
        let full = json!([plan("work", 97, 1), plan("home", 1, 100)]);
        assert_eq!(pick(&row, &full, &[]), None, "nothing is left but the credits");
        let back = Row { account: "work".into(), ..row };
        assert_eq!(pick(&back, &json!([plan("claude", 1, 1)]), &[]).as_deref(), Some("claude"));
    }

    #[test]
    fn an_account_nobody_knows_about_comes_last_and_another_model_does_not_count() {
        let row = fake::row("a", Status::Limit);
        let unknown = json!({"ai": "home", "at": null, "parts": []});
        assert_eq!(pick(&row, &json!([plan("work", 90, 90), unknown]), &[]).as_deref(), Some("work"));
        assert_eq!(pick(&row, &json!([plan("work", 99, 90), unknown]), &[]).as_deref(), Some("home"));
        let of = |name: &str| json!({"at": 5, "parts": [{"key": "day", "used": 5}, {"key": format!("model {name}"), "used": 99}]});
        assert_eq!((used(&of("Fable"), "sonnet-5-5"), used(&of("Sonnet"), "sonnet-5-5")), (Some(5.0), Some(99.0)));
    }

    #[test]
    fn a_session_that_already_changed_gets_no_offer() {
        let full = BTreeMap::from([(String::new(), 900)]);
        let row = fake::row("a", Status::Limit);
        assert!(stands(&row, &full, 100) && !stands(&row, &full, 900));
        assert!(!stands(&Row { account: "work".into(), ..row.clone() }, &full, 100));
        assert!(!stands(&Row { ai: "codex".into(), ..row.clone() }, &full, 100));
        assert!(!stands(&Row { status: Status::Done, ..row }, &full, 100));
    }

    #[test]
    fn it_changes_by_itself_and_an_unknown_word_asks() {
        let cfg = |v: &str| Map::from_iter([(KEY.to_string(), json!(v))]);
        assert_eq!((mode(&Map::new()), mode(&cfg("auto")), mode(&cfg("x"))), ("auto", "auto", "ask"));
        assert_eq!((mode(&cfg("")), mode(&cfg("off"))), ("auto", "off"));
    }
}
