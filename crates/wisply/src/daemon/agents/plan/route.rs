use serde_json::{Value, json};

use super::super::api::{Api, Reply, fail};
use super::days::{clock, date, parse_clock, parse_date, today};
use super::rule::between;
use super::slots::free;
use super::store::{self, EVENTS_MAX};
use super::{Event, Occ, feeds};
use crate::daemon::config;

const RANGE_MAX: i64 = 93;
const RANGE_DEFAULT: i64 = 30;
const LEAST: i64 = 30;
const HOURS: (i64, i64) = (8 * 60, 22 * 60);
const PLAN_MINUTES: i64 = 60;
const PLAN_MAX: i64 = 12 * 60;

fn arg<'a>(query: &'a str, key: &str) -> Option<&'a str> {
    query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('='))
}

fn json_body(body: &[u8]) -> Option<Value> {
    serde_json::from_slice::<Value>(body).ok().filter(Value::is_object)
}

pub fn hours(text: &str) -> (i64, i64) {
    let Some((a, b)) = text.split_once('-') else { return HOURS };
    match (parse_clock(a), parse_clock(b)) {
        (Some(from), Some(to)) if to > from => (from, to),
        _ => HOURS,
    }
}

fn everything(api: &Api, lo: i64, hi: i64) -> Vec<Occ> {
    let mut events = store::load(&api.home);
    events.extend(feeds::load_feeds(&api.home));
    between(&events, lo, hi)
}

fn list(api: &Api, query: &str) -> Reply {
    let (now, _) = today();
    let from = arg(query, "from").map_or(Some(now), parse_date);
    let to = arg(query, "to").map_or(from.map(|f| f + RANGE_DEFAULT), parse_date);
    let (Some(from), Some(to)) = (from, to) else { return fail(400, "from and to need YYYY-MM-DD") };
    if to < from || to - from > RANGE_MAX {
        return fail(400, "range is 1 to 93 days");
    }
    let items: Vec<Value> = everything(api, from, to).iter().map(store::occ_json).collect();
    Reply::Json(200, json!({"from": date(from), "to": date(to), "today": date(now), "items": items}))
}

fn plan(api: &Api, query: &str) -> Reply {
    let (now, minute) = today();
    let Some(day) = arg(query, "day").map_or(Some(now), parse_date) else { return fail(400, "day needs YYYY-MM-DD") };
    let window = hours(&config::text(&config::load(&api.home), "plan_hours"));
    let items = everything(api, day, day);
    let slots: Vec<Value> = free(&items, window, LEAST, (day == now).then_some(minute))
        .iter()
        .map(|(a, b)| json!({"from": clock(*a), "to": clock(*b), "minutes": b - a}))
        .collect();
    let planned: Vec<i64> = store::load(&api.home).iter().filter_map(|e| e.todo).collect();
    let todos: Vec<Value> = api
        .backend
        .todos()
        .into_iter()
        .map(|mut t| {
            t["planned"] = json!(t["id"].as_i64().is_some_and(|id| planned.contains(&id)));
            t
        })
        .collect();
    Reply::Json(
        200,
        json!({
            "day": date(day),
            "today": date(now),
            "now": (day == now).then(|| clock(minute)),
            "hours": {"from": clock(window.0), "to": clock(window.1)},
            "items": items.iter().map(store::occ_json).collect::<Vec<_>>(),
            "free": slots,
            "todos": todos,
        }),
    )
}

fn create(api: &Api, body: &[u8]) -> Reply {
    let Some(v) = json_body(body) else { return fail(400, "json needed") };
    store::locked(|| {
        let mut own = store::load(&api.home);
        if own.len() >= EVENTS_MAX {
            return fail(409, "too many events");
        }
        let id = store::new_id(&own);
        let ev = match store::event(&v, &id) {
            Ok(ev) => ev,
            Err(why) => return fail(400, why),
        };
        own.push(ev.clone());
        saved(api, &own, 201, &ev)
    })
}

fn saved(api: &Api, own: &[Event], code: u16, ev: &Event) -> Reply {
    match store::save(&api.home, own) {
        Ok(()) => Reply::Json(code, store::json_of(ev)),
        Err(_) => fail(500, "could not save"),
    }
}

fn own_one(api: &Api, id: &str, run: impl FnOnce(Vec<Event>, usize) -> Reply) -> Reply {
    if !store::safe_id(id) {
        return fail(404, "not found");
    }
    let own = store::load(&api.home);
    match own.iter().position(|e| e.id == id) {
        Some(at) => run(own, at),
        None if id.contains('~') => fail(403, "read-only feed event"),
        None => fail(404, "not found"),
    }
}

fn update(api: &Api, id: &str, body: &[u8]) -> Reply {
    let Some(v) = json_body(body) else { return fail(400, "json needed") };
    store::locked(|| {
        own_one(api, id, |mut own, at| match store::merge(&own[at], &v) {
            Ok(ev) => {
                own[at] = ev.clone();
                saved(api, &own, 200, &ev)
            }
            Err(why) => fail(400, why),
        })
    })
}

fn remove(api: &Api, id: &str) -> Reply {
    store::locked(|| {
        own_one(api, id, |mut own, at| {
            own.remove(at);
            match store::save(&api.home, &own) {
                Ok(()) => Reply::Json(200, json!({})),
                Err(_) => fail(500, "could not save"),
            }
        })
    })
}

fn put_todo(api: &Api, body: &[u8]) -> Reply {
    let Some(v) = json_body(body) else { return fail(400, "json needed") };
    let (Some(id), Some(day), Some(from)) =
        (v["todo"].as_i64(), v["day"].as_str().and_then(parse_date), v["from"].as_str().and_then(parse_clock))
    else {
        return fail(400, "todo, day and from needed");
    };
    let minutes = v["minutes"].as_i64().unwrap_or(PLAN_MINUTES).clamp(5, PLAN_MAX);
    let Some(task) = api
        .backend
        .todos()
        .iter()
        .find(|t| t["id"].as_i64() == Some(id))
        .map(|t| t["task"].as_str().unwrap_or("").to_string())
    else {
        return fail(404, "no such todo");
    };
    let end = from + minutes;
    if end > 24 * 60 {
        return fail(400, "ends after midnight");
    }
    let made = json!({"title": task, "start": format!("{} {}", date(day), clock(from)), "end": clock(end), "todo": id});
    create(api, made.to_string().as_bytes())
}

pub fn route(api: &Api, method: &str, parts: &[&str], query: &str, body: &[u8]) -> Option<Reply> {
    Some(match (method, parts) {
        ("GET", ["v1", "cal"]) => list(api, query),
        ("POST", ["v1", "cal"]) => create(api, body),
        ("POST", ["v1", "cal", id]) => update(api, id, body),
        ("DELETE", ["v1", "cal", id]) | ("POST", ["v1", "cal", id, "delete"]) => remove(api, id),
        ("GET", ["v1", "plan"]) => plan(api, query),
        ("POST", ["v1", "plan", "todo"]) => put_todo(api, body),
        _ => return None,
    })
}
