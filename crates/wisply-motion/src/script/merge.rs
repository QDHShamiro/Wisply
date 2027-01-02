//! Three-way merge of project files: what the script changed wins, what
//! only a person changed since the last build stays.

use anyhow::Result;
use motion_core::Project;
use serde_json::{Map, Value};

/// Merges `now` (edited by hand since `base`) into `new` (the next build).
/// Returns the project and the number of kept edits.
pub fn merge(base: &Project, now: &Project, new: &Project) -> Result<(Project, usize)> {
    let mut kept = 0;
    let v = value(
        Some(&serde_json::to_value(base)?),
        Some(&serde_json::to_value(now)?),
        Some(&serde_json::to_value(new)?),
        &mut kept,
    );
    let text = v.unwrap_or(Value::Null).to_string();
    Ok((Project::from_json(&text)?, kept))
}

fn value(base: Option<&Value>, now: Option<&Value>, new: Option<&Value>, kept: &mut usize) -> Option<Value> {
    if now == base || now == new {
        return new.cloned();
    }
    if new == base {
        *kept += 1;
        return now.cloned();
    }
    match (base, now, new) {
        (_, Some(Value::Object(now)), Some(Value::Object(new))) => {
            let none = Map::new();
            let base = base.and_then(Value::as_object).unwrap_or(&none);
            let mut out = Map::new();
            for k in new.keys().chain(now.keys().filter(|k| !new.contains_key(*k))) {
                if let Some(v) = value(base.get(k), now.get(k), new.get(k), kept) {
                    out.insert(k.clone(), v);
                }
            }
            Some(Value::Object(out))
        }
        (_, Some(Value::Array(now)), Some(Value::Array(new))) if named(now) && named(new) => {
            let base = base.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let find = |list: &[Value], id: &Value| list.iter().find(|v| v["id"] == *id).cloned();
            let mut out = Vec::new();
            let fresh = now.iter().filter(|v| find(new, &v["id"]).is_none());
            for v in new.iter().chain(fresh) {
                let id = &v["id"];
                let (b, n, w) = (find(base, id), find(now, id), find(new, id));
                out.extend(value(b.as_ref(), n.as_ref(), w.as_ref(), kept));
            }
            Some(Value::Array(out))
        }
        _ => new.cloned(),
    }
}

fn named(list: &[Value]) -> bool {
    list.iter().all(|v| v.get("id").is_some())
}

#[cfg(test)]
mod tests {
    use super::*;
    use motion_core::{Anim, Clip};

    fn project(clips: &[(&str, f64, f64)]) -> Project {
        let mut p = Project::default();
        for (id, start, x) in clips {
            let mut c = Clip::new(*start, 1.0);
            c.id = (*id).into();
            c.color = Some("#ffffff".into());
            c.transform.x = Anim::Const(*x);
            p.tracks[0].clips.push(c);
        }
        p
    }

    #[test]
    fn edits_by_hand_stay_and_script_changes_come_in() {
        let base = project(&[("a", 0.0, 0.0), ("b", 1.0, 0.0), ("c", 2.0, 0.0)]);
        let now = project(&[("a", 0.0, 50.0), ("b", 1.0, 0.0), ("mine", 5.0, 0.0)]);
        let new = project(&[("a", 0.5, 0.0), ("b", 1.0, 9.0), ("c", 2.0, 0.0)]);
        let (p, kept) = merge(&base, &now, &new).unwrap();
        let a = p.clip("a").unwrap();
        assert_eq!((a.start, a.transform.x.at(0.0)), (0.5, 50.0));
        assert_eq!(p.clip("b").unwrap().transform.x.at(0.0), 9.0);
        assert!(p.clip("c").is_none(), "deleted by hand stays deleted");
        assert!(p.clip("mine").is_some());
        assert_eq!(kept, 3);
    }
}
