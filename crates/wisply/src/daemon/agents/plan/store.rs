use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{Map, Value, json};

use super::days::{self, clock, date, parse_clock, parse_date, parse_stamp};
use super::{Event, Freq, Occ, Rule};

pub const OWN: &str = "own";
pub const TITLE_MAX: usize = 160;
pub const NOTE_MAX: usize = 1000;
pub const EVENTS_MAX: usize = 1000;

static LOCK: Mutex<()> = Mutex::new(());

pub fn locked<T>(run: impl FnOnce() -> T) -> T {
    let _g = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    run()
}

fn file(home: &Path) -> PathBuf {
    home.join("calendar.json")
}

pub fn load(home: &Path) -> Vec<Event> {
    let text = std::fs::read_to_string(file(home)).unwrap_or_default();
    let root: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    let list = root["events"].as_array().cloned().unwrap_or_default();
    list.iter().filter_map(|v| event(v, v["id"].as_str().unwrap_or("")).ok()).collect()
}

pub fn save(home: &Path, events: &[Event]) -> std::io::Result<()> {
    let list: Vec<Value> = events.iter().map(json_of).collect();
    let text = serde_json::to_string_pretty(&json!({"events": list})).unwrap_or_default();
    wisply_core::save(file(home), text)
}

pub fn safe_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'~' || b == b'-' || b == b'_')
}

pub fn new_id(events: &[Event]) -> String {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64);
    let mut n = ms & 0xffff_ffff;
    loop {
        let id = format!("{n:08x}");
        if !events.iter().any(|e| e.id == id) {
            return id;
        }
        n = n.wrapping_add(1);
    }
}

fn stamp(day: i64, minute: Option<i64>) -> String {
    match minute {
        Some(m) => format!("{} {}", date(day), clock(m)),
        None => date(day),
    }
}

pub fn json_of(e: &Event) -> Value {
    let end = match (e.from, e.to) {
        (Some(_), Some(t)) => stamp(e.end_day, Some(t)),
        (None, _) if e.end_day > e.day => date(e.end_day),
        _ => String::new(),
    };
    let (repeat, until) = match &e.rule {
        Some(r) => (r.freq.word(), r.until.map(date).unwrap_or_default()),
        None => ("none", String::new()),
    };
    json!({
        "id": e.id,
        "title": e.title,
        "note": e.note,
        "start": stamp(e.day, e.from),
        "end": end,
        "repeat": repeat,
        "until": until,
        "todo": e.todo,
    })
}

pub fn occ_json(o: &Occ) -> Value {
    json!({
        "id": o.id,
        "title": o.title,
        "note": o.note,
        "day": date(o.day),
        "from": o.from.map(clock),
        "to": o.to.map(|t| if t >= days::MINUTES { "24:00".to_string() } else { clock(t) }),
        "all_day": o.from.is_none(),
        "source": o.source,
        "repeat": o.repeat,
        "todo": o.todo,
        "editable": o.source == OWN,
    })
}

fn text(v: &Value, key: &str, max: usize) -> String {
    v[key].as_str().unwrap_or("").trim().chars().take(max).collect()
}

pub fn event(v: &Value, id: &str) -> Result<Event, &'static str> {
    let title = text(v, "title", TITLE_MAX);
    if title.is_empty() {
        return Err("title needed");
    }
    let (day, from) =
        parse_stamp(v["start"].as_str().unwrap_or("")).ok_or("start needs YYYY-MM-DD or YYYY-MM-DD HH:MM")?;
    let end = text(v, "end", 20);
    let (end_day, to) = if end.is_empty() {
        (day, None)
    } else if let Some(m) = parse_clock(&end) {
        (day, Some(m))
    } else {
        let (d, m) = parse_stamp(&end).ok_or("end needs YYYY-MM-DD HH:MM")?;
        (d, m)
    };
    if end_day < day || (end_day == day && matches!((from, to), (Some(f), Some(t)) if t <= f)) {
        return Err("end must be after start");
    }
    if from.is_none() && to.is_some() {
        return Err("a whole-day event has no end time");
    }
    let until = text(v, "until", 10);
    let until = if until.is_empty() { None } else { Some(parse_date(&until).ok_or("until needs YYYY-MM-DD")?) };
    let rule = match v["repeat"].as_str().map(str::trim).unwrap_or("none") {
        "" | "none" => None,
        word => {
            let freq = Freq::from_word(word).ok_or("repeat must be none, daily, weekly, monthly or yearly")?;
            Some(Rule { freq, interval: 1, until, count: None, byday: Vec::new(), skip: Vec::new() })
        }
    };
    Ok(Event {
        id: id.to_string(),
        title,
        note: text(v, "note", NOTE_MAX),
        day,
        from,
        end_day,
        to,
        rule,
        source: OWN.into(),
        todo: v["todo"].as_i64().filter(|n| *n > 0),
    })
}

pub fn merge(old: &Event, body: &Value) -> Result<Event, &'static str> {
    let mut all: Map<String, Value> = json_of(old).as_object().cloned().unwrap_or_default();
    if let Some(patch) = body.as_object() {
        for (k, v) in patch {
            if k != "id" && all.contains_key(k) {
                all.insert(k.clone(), v.clone());
            }
        }
    }
    event(&Value::Object(all), &old.id)
}
