use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::setup::claude_env;

const DIR: &str = "lean";
const FILE: &str = "state.json";
const VERSION: u64 = 1;
const LIST: &str = "[]";

#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub group: &'static str,
    /// Keys from the top. `["permissions", "deny[]", "Workflow"]` is the entry `Workflow` of a list.
    pub path: Vec<String>,
    pub after: Value,
    pub why: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Applied {
    pub group: String,
    pub file: String,
    pub path: Vec<String>,
    pub before: Value,
    pub after: Value,
    pub made: u64,
    pub at: u64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    pub applied: Vec<Applied>,
    pub texts: Option<(u64, String)>,
    pub baseline: Value,
    pub next_measure_at: u64,
    pub line: String,
    pub line_shown: bool,
    /// Groups the user took back with `lean undo`: Wisply does not do them again by itself.
    pub declined: Vec<String>,
}

pub fn dir(home: &Path) -> PathBuf {
    home.join(DIR)
}

pub fn file(home: &Path) -> PathBuf {
    dir(home).join(FILE)
}

fn text(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or("").to_string()
}

fn number(v: &Value, key: &str) -> u64 {
    v.get(key).and_then(Value::as_u64).unwrap_or(0)
}

fn applied(v: &Value) -> Option<Applied> {
    let path = v.get("path")?.as_array()?.iter().map(|p| p.as_str().map(str::to_string)).collect::<Option<_>>()?;
    Some(Applied {
        group: text(v, "group"),
        file: text(v, "file"),
        path,
        before: v.get("before").cloned().unwrap_or(Value::Null),
        after: v.get("after").cloned().unwrap_or(Value::Null),
        made: number(v, "made"),
        at: number(v, "at"),
    })
}

impl State {
    pub fn load(home: &Path) -> Self {
        let stored = fs::read_to_string(file(home)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let Some(v) = stored.filter(|v| number(v, "version") == VERSION) else { return State::default() };
        let texts = v.get("texts").filter(|t| t.is_object()).map(|t| (number(t, "at"), text(t, "dir")));
        State {
            applied: v.get("applied").and_then(Value::as_array).into_iter().flatten().filter_map(applied).collect(),
            texts,
            baseline: v.get("baseline").cloned().unwrap_or(Value::Null),
            next_measure_at: number(&v, "next_measure_at"),
            line: text(&v, "line"),
            line_shown: v.get("line_shown").and_then(Value::as_bool).unwrap_or(false),
            declined: v
                .get("declined")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|g| g.as_str().map(str::to_string))
                .collect(),
        }
    }

    pub fn save(&self, home: &Path) -> Result<(), String> {
        let applied: Vec<Value> = self
            .applied
            .iter()
            .map(|a| {
                json!({"group": a.group, "file": a.file, "path": a.path, "before": a.before, "after": a.after, "made": a.made, "at": a.at})
            })
            .collect();
        let body = json!({
            "version": VERSION,
            "applied": applied,
            "texts": self.texts.as_ref().map(|(at, dir)| json!({"at": at, "dir": dir})),
            "baseline": self.baseline,
            "next_measure_at": self.next_measure_at,
            "line": self.line,
            "line_shown": self.line_shown,
            "declined": self.declined,
        });
        let file = file(home);
        let pretty = serde_json::to_string_pretty(&body).map_err(|e| e.to_string())?;
        wisply_core::save(&file, pretty).map_err(|e| format!("{}: {e}", file.display()))
    }

    pub fn touched(&self) -> bool {
        !self.applied.is_empty() || !self.baseline.is_null() || self.texts.is_some()
    }
}

fn plain(key: &str) -> &str {
    key.strip_suffix(LIST).unwrap_or(key)
}

pub fn get<'a>(map: &'a Map<String, Value>, path: &[String]) -> Option<&'a Value> {
    let (first, rest) = path.split_first()?;
    rest.iter().try_fold(map.get(plain(first))?, |node, key| match node {
        Value::Array(entries) => entries.iter().find(|entry| *entry == key),
        _ => node.get(plain(key)),
    })
}

fn set(map: &mut Map<String, Value>, path: &[String], value: Value) -> Result<u64, String> {
    let Some((last, parents)) = path.split_last() else { return Err("empty settings path".to_string()) };
    let mut made = 0;
    let mut node = map;
    for key in parents {
        let name = plain(key);
        let list = name.len() < key.len();
        if !node.contains_key(name) {
            node.insert(name.to_string(), if list { json!([]) } else { json!({}) });
            made += 1;
        }
        node = match node.get_mut(name) {
            Some(Value::Object(inner)) if !list => inner,
            Some(Value::Array(entries)) if list => {
                entries.push(value);
                return Ok(made);
            }
            _ => return Err(format!("{name} is not {}, left alone", if list { "a list" } else { "an object" })),
        };
    }
    node.insert(last.clone(), value);
    Ok(made)
}

fn remove(map: &mut Map<String, Value>, path: &[String], made: u64) {
    let Some((last, parents)) = path.split_last() else { return };
    let Some((first, rest)) = parents.split_first() else {
        map.shift_remove(last);
        return;
    };
    let empty = match map.get_mut(plain(first)) {
        Some(Value::Object(inner)) => {
            let mut below: Vec<String> = rest.to_vec();
            below.push(last.clone());
            remove(inner, &below, made);
            inner.is_empty()
        }
        Some(Value::Array(entries)) => {
            entries.retain(|entry| entry != last);
            entries.is_empty()
        }
        _ => return,
    };
    if empty && made as usize >= parents.len() {
        map.shift_remove(plain(first));
    }
}

pub fn shown(path: &[String]) -> String {
    path.join(".")
}

fn entry(path: &[String]) -> Option<(String, &str)> {
    let (last, parents) = path.split_last()?;
    Some((shown(parents).strip_suffix(LIST)?.to_string(), last))
}

pub fn apply(file: &Path, changes: &[Change], state: &mut State, now: u64) -> Result<Vec<String>, String> {
    let mut map = claude_env::load(file)?;
    let name = file.to_string_lossy().into_owned();
    let mut lines = Vec::new();
    let mut wrote = false;
    for change in changes {
        let before = get(&map, &change.path).cloned().unwrap_or(Value::Null);
        if before == change.after {
            continue;
        }
        let made = set(&mut map, &change.path, change.after.clone())?;
        wrote = true;
        lines.push(match entry(&change.path) {
            Some((list, name)) => format!("added {name} to {list} ({})", change.why),
            None => format!("set {} = {} ({})", shown(&change.path), change.after, change.why),
        });
        match state.applied.iter_mut().find(|a| a.file == name && a.path == change.path) {
            Some(old) => old.after = change.after.clone(),
            None => state.applied.push(Applied {
                group: change.group.to_string(),
                file: name.clone(),
                path: change.path.clone(),
                before,
                after: change.after.clone(),
                made,
                at: now,
            }),
        }
    }
    if wrote {
        claude_env::save(file, map)?;
    }
    Ok(lines)
}

pub fn undo(state: &mut State, groups: &[String]) -> Result<Vec<String>, String> {
    let wanted = |a: &Applied| groups.is_empty() || groups.contains(&a.group);
    let mut files: Vec<String> = state.applied.iter().filter(|a| wanted(a)).map(|a| a.file.clone()).collect();
    files.sort();
    files.dedup();
    let mut lines = Vec::new();
    for name in files {
        let file = PathBuf::from(&name);
        let mut map = claude_env::load(&file)?;
        let mut wrote = false;
        for a in state.applied.iter().rev().filter(|a| a.file == name && wanted(a)) {
            let entry = entry(&a.path);
            if get(&map, &a.path) != Some(&a.after) {
                lines.push(match entry {
                    Some((list, name)) => format!("{name} is no longer in {list}, nothing to undo"),
                    None => format!("kept {}, you changed it since", shown(&a.path)),
                });
                continue;
            }
            if a.before.is_null() {
                remove(&mut map, &a.path, a.made);
                lines.push(match entry {
                    Some((list, name)) => format!("removed {name} from {list}"),
                    None => format!("removed {}", shown(&a.path)),
                });
            } else {
                set(&mut map, &a.path, a.before.clone())?;
                lines.push(format!("put {} back to {}", shown(&a.path), a.before));
            }
            wrote = true;
        }
        if wrote {
            claude_env::save(&file, map)?;
        }
    }
    state.applied.retain(|a| !wanted(a));
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(path: &[&str], after: Value) -> Change {
        Change {
            group: "skills",
            path: path.iter().map(|p| (*p).to_string()).collect(),
            after,
            why: "idle".to_string(),
        }
    }

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-lean-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn apply_writes_only_its_keys_and_undo_puts_the_file_back() {
        let dir = scratch("state");
        let file = dir.join("settings.json");
        let original = "{\n  \"env\": {\n    \"KEEP\": \"1\",\n    \"WINDOW\": \"200000\"\n  },\n  \"skillOverrides\": {\n    \"a\": \"off\"\n  }\n}\n";
        fs::write(&file, original).unwrap();
        let changes = [
            change(&["skillOverrides", "loop"], json!("name-only")),
            change(&["skillOverrides", "a"], json!("off")),
            change(&["env", "WINDOW"], json!("160000")),
            change(&["modelSettings", "claude-sonnet-5-5", "effortLevel"], json!("medium")),
        ];
        let mut state = State::default();
        let lines = apply(&file, &changes, &mut state, 7).unwrap();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[0], "set skillOverrides.loop = \"name-only\" (idle)");
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["env"]["KEEP"], "1");
        assert_eq!(map["env"]["WINDOW"], "160000");
        assert_eq!(map["modelSettings"]["claude-sonnet-5-5"]["effortLevel"], "medium");
        assert_eq!(
            (state.applied.len(), state.applied[2].made, state.applied[1].before.clone()),
            (3, 2, json!("200000"))
        );
        state.save(&dir).unwrap();
        let mut again = State::load(&dir);
        assert_eq!(again, state);
        assert!(again.touched() && !State::default().touched());
        assert!(apply(&file, &changes, &mut again, 8).unwrap().is_empty());
        assert_eq!(undo(&mut again, &[]).unwrap().len(), 3);
        assert_eq!(fs::read_to_string(&file).unwrap(), original);
        assert!(again.applied.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn undo_keeps_what_the_user_changed_and_can_take_one_group() {
        let dir = scratch("undo");
        let file = dir.join("settings.json");
        let mut state = State::default();
        let mut window = change(&["autoCompactWindow"], json!(160_000));
        window.group = "compact";
        apply(&file, &[change(&["skillOverrides", "loop"], json!("name-only")), window], &mut state, 1).unwrap();
        fs::write(&file, "{\"skillOverrides\":{\"loop\":\"off\"},\"autoCompactWindow\":160000}").unwrap();
        assert_eq!(undo(&mut state, &["compact".to_string()]).unwrap(), ["removed autoCompactWindow"]);
        assert_eq!(state.applied.len(), 1);
        assert_eq!(undo(&mut state, &[]).unwrap(), ["kept skillOverrides.loop, you changed it since"]);
        assert_eq!(claude_env::load(&file).unwrap()["skillOverrides"]["loop"], "off");
        fs::write(&file, "{\"modelSettings\":{\"other\":{\"effortLevel\":\"high\"}}}").unwrap();
        let effort = change(&["modelSettings", "claude-sonnet-5-5", "effortLevel"], json!("medium"));
        apply(&file, &[effort], &mut state, 2).unwrap();
        assert_eq!(state.applied[0].made, 1);
        assert_eq!(undo(&mut state, &[]).unwrap(), ["removed modelSettings.claude-sonnet-5-5.effortLevel"]);
        assert_eq!(claude_env::load(&file).unwrap()["modelSettings"], json!({"other": {"effortLevel": "high"}}));
        fs::write(&file, "[]").unwrap();
        assert!(apply(&file, &[change(&["a"], json!(1))], &mut state, 2).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn entries_of_a_list_are_added_and_only_those_come_out_again() {
        let dir = scratch("list");
        let file = dir.join("settings.json");
        let deny = |name: &str| change(&["permissions", "deny[]", name], json!(name));
        let both = [deny("Workflow"), deny("Read(.env)"), deny("ListAgents")];
        let original = "{\n  \"permissions\": {\n    \"deny\": [\n      \"Read(.env)\"\n    ]\n  }\n}\n";
        fs::write(&file, original).unwrap();
        let mut state = State::default();
        let lines = apply(&file, &both, &mut state, 1).unwrap();
        assert_eq!(lines, ["added Workflow to permissions.deny (idle)", "added ListAgents to permissions.deny (idle)"]);
        let map = claude_env::load(&file).unwrap();
        assert_eq!(map["permissions"]["deny"], json!(["Read(.env)", "Workflow", "ListAgents"]));
        assert!(apply(&file, &both, &mut state, 2).unwrap().is_empty());
        let lines = undo(&mut state, &[]).unwrap();
        assert_eq!(lines, ["removed ListAgents from permissions.deny", "removed Workflow from permissions.deny"]);
        assert_eq!(fs::read_to_string(&file).unwrap(), original);

        fs::write(&file, "{}\n").unwrap();
        apply(&file, &both, &mut state, 3).unwrap();
        assert_eq!(state.applied.iter().map(|a| a.made).collect::<Vec<_>>(), [2, 0, 0]);
        undo(&mut state, &[]).unwrap();
        assert_eq!(fs::read_to_string(&file).unwrap(), "{}\n");

        apply(&file, &both[..1], &mut state, 4).unwrap();
        fs::write(&file, r#"{"permissions":{"deny":["WebFetch"]}}"#).unwrap();
        assert_eq!(undo(&mut state, &[]).unwrap(), ["Workflow is no longer in permissions.deny, nothing to undo"]);
        assert_eq!(claude_env::load(&file).unwrap()["permissions"]["deny"], json!(["WebFetch"]));
        fs::write(&file, r#"{"permissions":{"deny":"all"}}"#).unwrap();
        assert_eq!(apply(&file, &both, &mut state, 5).unwrap_err(), "deny is not a list, left alone");
        let _ = fs::remove_dir_all(&dir);
    }
}
