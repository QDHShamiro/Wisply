//! From the single findings to one number. Every area counts by how much it matters; what cannot be measured on a
//! computer is left out, and the rest is stretched to 100. What the user wants to stay as it is costs nothing, so
//! everybody can reach 100.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::super::Level;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Works,
    Apps,
    Files,
    Hooks,
    Tokens,
    Models,
    Space,
}

/// Name and weight. What makes everything else useless counts most.
pub const AREAS: [(Area, &str, f64); 7] = [
    (Area::Works, "works", 25.0),
    (Area::Apps, "apps", 20.0),
    (Area::Files, "files", 15.0),
    (Area::Hooks, "hooks", 10.0),
    (Area::Tokens, "tokens", 15.0),
    (Area::Models, "models", 10.0),
    (Area::Space, "space", 5.0),
];

/// Who can put it right.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Nothing to do.
    None,
    /// Wisply does it by itself: it can be undone and takes nothing away.
    Safe,
    /// Wisply does it after a yes.
    Ask,
    /// Only the user can; the text says how.
    Hand,
}

impl Act {
    fn word(self) -> &'static str {
        match self {
            Act::None => "none",
            Act::Safe => "safe",
            Act::Ask => "ask",
            Act::Hand => "hand",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Item {
    pub key: String,
    pub area: Area,
    pub level: Level,
    /// What is so, in plain words.
    pub say: String,
    /// What the repair does, or what the user has to do.
    pub fix: String,
    pub act: Act,
}

impl Item {
    pub fn fine(key: impl Into<String>, area: Area, say: impl Into<String>) -> Item {
        Item { key: key.into(), area, level: Level::Ok, say: say.into(), fix: String::new(), act: Act::None }
    }

    pub fn warn(key: impl Into<String>, area: Area, say: impl Into<String>, act: Act, fix: impl Into<String>) -> Item {
        Item { key: key.into(), area, level: Level::Warn, say: say.into(), fix: fix.into(), act }
    }

    pub fn fail(self) -> Item {
        Item { level: Level::Fail, ..self }
    }

    pub fn open(&self, no: &BTreeSet<String>) -> bool {
        self.level != Level::Ok && !no.contains(&self.key)
    }
}

fn worth(item: &Item, no: &BTreeSet<String>) -> f64 {
    match item.level {
        _ if !item.open(no) => 1.0,
        Level::Warn => 0.5,
        _ => 0.0,
    }
}

/// How well an area does, from 0 to 1. None: nothing in it could be measured.
fn share(items: &[Item], no: &BTreeSet<String>, area: Area) -> Option<f64> {
    let all: Vec<f64> = items.iter().filter(|i| i.area == area).map(|i| worth(i, no)).collect();
    (!all.is_empty()).then(|| all.iter().sum::<f64>() / all.len() as f64)
}

/// 100 only when nothing is open.
pub fn total(items: &[Item], no: &BTreeSet<String>) -> u32 {
    if !items.iter().any(|i| i.open(no)) {
        return 100;
    }
    let parts: Vec<(f64, f64)> =
        AREAS.iter().filter_map(|(area, _, weight)| Some((share(items, no, *area)? * weight, *weight))).collect();
    let (got, of) = parts.iter().fold((0.0, 0.0), |(a, b), (got, of)| (a + got, b + of));
    ((100.0 * got / of) as u32).min(99)
}

fn level_word(level: Level) -> &'static str {
    match level {
        Level::Ok => "ok",
        Level::Warn => "warn",
        Level::Fail => "fail",
    }
}

/// The result as the window and `setup-check.json` hold it.
pub fn result(items: &[Item], no: &BTreeSet<String>) -> Value {
    let areas = AREAS.iter().map(|(area, name, weight)| {
        json!({"area": name, "of": weight, "points": share(items, no, *area).map(|s| (s * weight * 10.0).round() / 10.0)})
    });
    let rows = items.iter().map(|i| {
        let area = AREAS.iter().find(|(area, ..)| *area == i.area).map_or("", |(_, name, _)| name);
        json!({
            "key": i.key, "area": area, "level": level_word(i.level), "say": i.say, "fix": i.fix, "act": i.act.word(),
            "left": i.level != Level::Ok && no.contains(&i.key),
        })
    });
    json!({
        "points": total(items, no), "areas": areas.collect::<Vec<_>>(), "items": rows.collect::<Vec<_>>(),
    })
}

/// The findings of a kept result.
pub fn items(result: &Value) -> Vec<Item> {
    let text = |v: &Value, key: &str| v[key].as_str().unwrap_or("").to_string();
    let one = |v: &Value| {
        let (area, ..) = AREAS.iter().find(|(_, name, _)| v["area"] == *name)?;
        let level = [Level::Ok, Level::Warn, Level::Fail].into_iter().find(|l| v["level"] == level_word(*l))?;
        let act = [Act::None, Act::Safe, Act::Ask, Act::Hand].into_iter().find(|a| v["act"] == a.word())?;
        Some(Item { key: text(v, "key"), area: *area, level, say: text(v, "say"), fix: text(v, "fix"), act })
    };
    result["items"].as_array().into_iter().flatten().filter_map(one).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(list: &[&str]) -> BTreeSet<String> {
        list.iter().map(|k| (*k).to_string()).collect()
    }

    #[test]
    fn all_fine_is_100_and_every_open_thing_costs_points() {
        let fine = |area| Item::fine("a", area, "good");
        let mut items: Vec<Item> = AREAS.iter().map(|(area, ..)| fine(*area)).collect();
        assert_eq!(total(&items, &keys(&[])), 100);
        items.push(Item::warn("space", Area::Space, "full", Act::Ask, "deletes"));
        assert_eq!(total(&items, &keys(&[])), 98, "a quarter of the 5 points");
        items.push(Item::warn("app:x", Area::Apps, "out", Act::Ask, "adds").fail());
        assert_eq!(total(&items, &keys(&[])), 88);
        assert_eq!(total(&items, &keys(&["space", "app:x"])), 100, "wanted that way");
        assert_eq!(total(&items, &keys(&["app:x"])), 98);
    }

    #[test]
    fn what_cannot_be_measured_is_left_out_and_never_makes_100_with_something_open() {
        let works = Item::warn("browser", Area::Works, "none", Act::Hand, "open it").fail();
        assert_eq!(total(&[works.clone(), Item::fine("s", Area::Space, "room")], &keys(&[])), 16);
        assert_eq!(total(&[], &keys(&[])), 100);
        let mut many: Vec<Item> = (0..400).map(|n| Item::fine(n.to_string(), Area::Space, "x")).collect();
        many.push(Item::warn("w", Area::Space, "y", Act::Ask, "z"));
        assert_eq!(total(&many, &keys(&[])), 99);
        let all = result(std::slice::from_ref(&works), &keys(&["browser"]));
        assert_eq!((items(&all), items(&Value::Null)), (vec![works], vec![]));
        assert_eq!((&all["points"], &all["areas"][0]["points"]), (&json!(100), &json!(25.0)));
        assert_eq!((&all["areas"][1]["points"], &all["items"][0]["left"]), (&Value::Null, &json!(true)));
        assert_eq!((&all["items"][0]["area"], &all["items"][0]["act"]), (&json!("works"), &json!("hand")));
    }
}
