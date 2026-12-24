use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::scan::{Compaction, Listed, Req, Session};

const FILE: &str = "scan-cache.json";
const VERSION: u64 = 5;

pub type Stamp = (u64, u64);

pub struct Cache {
    path: Option<PathBuf>,
    entries: Map<String, Value>,
    dirty: bool,
}

fn counts(map: &BTreeMap<String, u64>) -> Value {
    Value::Object(map.iter().map(|(k, v)| (k.clone(), json!(v))).collect())
}

fn read_counts(v: Option<&Value>) -> BTreeMap<String, u64> {
    let pairs = v.and_then(Value::as_object).into_iter().flatten();
    pairs.filter_map(|(k, n)| Some((k.clone(), n.as_u64()?))).collect()
}

fn encode(s: &Session) -> Value {
    let reqs: Vec<Value> = s
        .reqs
        .iter()
        .map(|r| json!([r.t, r.ctx, r.read, r.w5, r.w1h, r.inp, r.out, r.think, r.family, r.effort, r.compacted]))
        .collect();
    let listing: Vec<Value> = s.listing.iter().map(|l| json!([l.name, l.chars, l.described])).collect();
    let compactions: Vec<Value> =
        s.compactions.iter().map(|c| json!([c.auto, c.pre, c.ctx, c.read, c.summary, c.family, c.skills])).collect();
    let models: Map<String, Value> = s.models.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    json!({
        "reqs": reqs,
        "listing": listing,
        "skills": counts(&s.skills_used),
        "servers": counts(&s.servers_used),
        "tools": counts(&s.tools_used),
        "chars": counts(&s.server_chars),
        "tool_chars": counts(&s.tool_chars),
        "kinds": counts(&s.kinds_used),
        "kind_chars": counts(&s.kind_chars),
        "headless": s.headless,
        "models": models,
        "compactions": compactions,
    })
}

fn at(list: &[Value], i: usize) -> Option<u64> {
    list.get(i)?.as_u64()
}

fn index(list: &[Value], i: usize) -> Option<usize> {
    usize::try_from(at(list, i)?).ok()
}

fn req(v: &Value) -> Option<Req> {
    let l = v.as_array()?;
    Some(Req {
        t: at(l, 0)?,
        ctx: at(l, 1)?,
        read: at(l, 2)?,
        w5: at(l, 3)?,
        w1h: at(l, 4)?,
        inp: at(l, 5)?,
        out: at(l, 6)?,
        think: at(l, 7)?,
        family: index(l, 8)?,
        effort: index(l, 9)?,
        compacted: l.get(10)?.as_bool()?,
    })
}

fn listed(v: &Value) -> Option<Listed> {
    let l = v.as_array()?;
    Some(Listed { name: l.first()?.as_str()?.to_string(), chars: at(l, 1)?, described: l.get(2)?.as_bool()? })
}

fn compaction(v: &Value) -> Option<Compaction> {
    let l = v.as_array()?;
    let skill = |s: &Value| Some((s.get(0)?.as_str()?.to_string(), s.get(1)?.as_u64()?));
    Some(Compaction {
        auto: l.first()?.as_bool()?,
        pre: at(l, 1)?,
        ctx: at(l, 2)?,
        read: at(l, 3)?,
        summary: at(l, 4)?,
        family: index(l, 5)?,
        skills: l.get(6)?.as_array()?.iter().map(skill).collect::<Option<_>>()?,
    })
}

fn decode(v: &Value) -> Option<Session> {
    let list = |key: &str| v.get(key).and_then(Value::as_array);
    let models = v.get("models")?.as_object()?;
    Some(Session {
        secs: 0,
        reqs: list("reqs")?.iter().map(req).collect::<Option<_>>()?,
        listing: list("listing")?.iter().map(listed).collect::<Option<_>>()?,
        skills_used: read_counts(v.get("skills")),
        servers_used: read_counts(v.get("servers")),
        tools_used: read_counts(v.get("tools")),
        server_chars: read_counts(v.get("chars")),
        tool_chars: read_counts(v.get("tool_chars")),
        kinds_used: read_counts(v.get("kinds")),
        kind_chars: read_counts(v.get("kind_chars")),
        headless: v.get("headless")?.as_bool()?,
        models: models.iter().filter_map(|(k, m)| Some((k.clone(), m.as_str()?.to_string()))).collect(),
        compactions: list("compactions")?.iter().map(compaction).collect::<Option<_>>()?,
        helpers: Vec::new(),
    })
}

impl Cache {
    pub fn open(dir: Option<&Path>) -> Self {
        let path = dir.map(|d| d.join(FILE));
        let stored = path
            .as_ref()
            .and_then(|p| fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str::<Map<String, Value>>(&t).ok())
            .filter(|v| v.get("version").and_then(Value::as_u64) == Some(VERSION));
        // The file has megabytes: its entries are moved out, not copied.
        let entries = match stored.and_then(|mut v| v.remove("files")) {
            Some(Value::Object(files)) => files,
            _ => Map::new(),
        };
        Cache { path, entries, dirty: false }
    }

    pub fn get(&self, file: &Path, (secs, len): Stamp) -> Option<Session> {
        let entry = self.entries.get(file.to_string_lossy().as_ref())?;
        if entry.get("secs")?.as_u64()? != secs || entry.get("len")?.as_u64()? != len {
            return None;
        }
        decode(entry.get("data")?)
    }

    pub fn put(&mut self, file: &Path, (secs, len): Stamp, one: &Session) {
        let entry = json!({"secs": secs, "len": len, "data": encode(one)});
        self.entries.insert(file.to_string_lossy().into_owned(), entry);
        self.dirty = true;
    }

    pub fn keep_only(&mut self, files: &[PathBuf]) {
        let keep: HashSet<String> = files.iter().map(|f| f.to_string_lossy().into_owned()).collect();
        let before = self.entries.len();
        self.entries.retain(|k, _| keep.contains(k));
        self.dirty |= self.entries.len() != before;
    }

    pub fn save(&self) {
        let Some(path) = self.path.as_ref().filter(|_| self.dirty) else { return };
        let body = json!({"version": VERSION, "files": self.entries});
        let _ = wisply_core::save(path, body.to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stamp(path: &Path) -> Option<Stamp> {
        wisply_core::stamp_of(&fs::metadata(path).ok()?)
    }

    #[test]
    fn a_session_survives_the_cache_and_a_changed_file_is_read_again() {
        let dir = std::env::temp_dir().join(format!("wisply-lean-cache-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.jsonl");
        fs::write(&file, "x").unwrap();
        let one = Session {
            secs: 0,
            reqs: vec![Req {
                t: 5,
                ctx: 9,
                read: 4,
                w5: 1,
                w1h: 2,
                inp: 2,
                out: 3,
                think: 1,
                family: 1,
                effort: 5,
                compacted: true,
            }],
            listing: vec![Listed { name: "loop".into(), chars: 7, described: false }],
            skills_used: BTreeMap::from([("git-flow".to_string(), 2)]),
            servers_used: BTreeMap::from([("iris".to_string(), 1)]),
            tools_used: BTreeMap::from([("Bash".to_string(), 7)]),
            server_chars: BTreeMap::from([("iris".to_string(), 23)]),
            tool_chars: BTreeMap::from([("Bash".to_string(), 6_387)]),
            kinds_used: BTreeMap::from([("Explore".to_string(), 3)]),
            kind_chars: BTreeMap::from([("Plan".to_string(), 440)]),
            headless: true,
            models: BTreeMap::from([("sonnet".to_string(), "claude-sonnet-5-5".to_string())]),
            compactions: vec![Compaction {
                auto: true,
                pre: 168_000,
                ctx: 80_000,
                read: 20_000,
                summary: 4_500,
                family: 1,
                skills: vec![("feature-god".to_string(), 8_000)],
            }],
            helpers: Vec::new(),
        };
        let mut cache = Cache::open(Some(&dir));
        let first = stamp(&file).unwrap();
        assert!(cache.get(&file, first).is_none());
        cache.put(&file, first, &one);
        cache.save();
        let again = Cache::open(Some(&dir));
        assert_eq!(again.get(&file, first), Some(one));
        fs::write(&file, "longer").unwrap();
        assert!(again.get(&file, stamp(&file).unwrap()).is_none());
        let mut cache = Cache::open(Some(&dir));
        cache.keep_only(&[]);
        cache.save();
        assert!(Cache::open(Some(&dir)).entries.is_empty());
        let _ = fs::remove_dir_all(&dir);
    }
}
