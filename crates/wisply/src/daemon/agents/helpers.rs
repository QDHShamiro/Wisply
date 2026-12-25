//! The agents Claude starts itself inside a session. They are no sessions: Claude Code only leaves their talk and what
//! they are for next to the talk of the session.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use super::board::now;
use super::model::Status;
use super::transcript::path_of;

const MARK: &str = "agent-";
const META: &str = ".meta.json";
/// So many of one session are listed, the newest first.
const MAX: usize = 40;
/// A step can take this long without a word in the talk, as long as the session itself works.
const STEP_S: i64 = 1200;
const QUIET_S: i64 = 90;
const TAIL: u64 = 64 << 10;

type Known = HashMap<String, (PathBuf, Option<Value>)>;

/// Where the talks of the helpers lie that were listed, and what they are for once they are done.
static KNOWN: LazyLock<Mutex<Known>> = LazyLock::new(Mutex::default);

/// If this names a helper, not a session.
pub fn is(id: &str) -> bool {
    id.starts_with(MARK)
}

pub fn path(id: &str) -> Option<PathBuf> {
    KNOWN.lock().unwrap_or_else(PoisonError::into_inner).get(id).map(|(p, _)| p.clone())
}

fn metas(dir: &Path) -> Vec<PathBuf> {
    let list =
        |dir: &Path| -> Vec<PathBuf> { fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).collect() };
    let flows = list(&dir.join("workflows")).into_iter().flat_map(|d| list(&d));
    let own = |p: &PathBuf| p.file_name().and_then(|n| n.to_str()).is_some_and(|n| is(n) && n.ends_with(META));
    list(dir).into_iter().chain(flows).filter(own).collect()
}

/// If the last line of the talk ends it.
fn ended(talk: &Path) -> bool {
    let tail = || {
        let mut file = File::open(talk).ok()?;
        let len = file.metadata().ok()?.len();
        file.seek(SeekFrom::Start(len.saturating_sub(TAIL))).ok()?;
        let mut raw = Vec::new();
        file.read_to_end(&mut raw).ok()?;
        let line = raw.split(|b| *b == b'\n').rfind(|l| !l.is_empty())?;
        serde_json::from_slice::<Value>(line).ok()
    };
    tail().is_some_and(|e| e["toolEndsTurn"] == true || e["message"]["stop_reason"] == "end_turn")
}

fn helper(meta: &Path, busy: bool) -> Option<Value> {
    let id = meta.file_name()?.to_str()?.strip_suffix(META)?.to_string();
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((_, Some(done))) = known.get(&id) {
        return Some(done.clone());
    }
    let talk = meta.with_file_name(format!("{id}.jsonl"));
    let m: Value = serde_json::from_str(&fs::read_to_string(meta).ok()?).ok()?;
    let written = fs::metadata(&talk).ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
    let written = i64::try_from(written).ok()?;
    let quiet = now() - written;
    let over = m["finished"] == true || m["stoppedByUser"] == true;
    let runs = !over && quiet < if busy { STEP_S } else { QUIET_S } && !ended(&talk);
    let kind = m["workflowPhase"].as_str().or(m["agentType"].as_str()).unwrap_or("");
    let v = json!({
        "id": id, "sid": id, "name": m["description"], "kind": kind, "model": m["model"].as_str().unwrap_or(""),
        "effort": m["effort"].as_str().unwrap_or(""), "since": written,
        "status": if runs { Status::Running } else { Status::Done }.word(),
    });
    // One that was only quiet can go on.
    known.insert(id, (talk, over.then(|| v.clone())));
    Some(v)
}

/// The helpers of a session, the newest first. `busy` says if the session works.
pub fn of(sid: &str, busy: bool) -> Vec<Value> {
    path_of(sid).map(|talk| listed(&talk.with_extension("").join("subagents"), busy)).unwrap_or_default()
}

fn listed(dir: &Path, busy: bool) -> Vec<Value> {
    let mut all: Vec<Value> = metas(dir).iter().filter_map(|m| helper(m, busy)).collect();
    all.sort_by_key(|v| std::cmp::Reverse((v["status"] == Status::Running.word(), v["since"].as_i64())));
    all.truncate(MAX);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn helpers_are_listed_with_what_they_do() {
        let dir = std::env::temp_dir().join(format!("wisply-helpers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let flow = dir.join("workflows").join("wf_1");
        fs::create_dir_all(&flow).unwrap();
        let put = |dir: &Path, id: &str, meta: Value, last: Value| {
            fs::write(dir.join(format!("{id}.meta.json")), meta.to_string()).unwrap();
            fs::write(dir.join(format!("{id}.jsonl")), format!("{{}}\n{last}\n")).unwrap();
        };
        let step = json!({"type": "assistant", "message": {"stop_reason": "tool_use"}});
        put(&dir, "agent-t1", json!({"agentType": "Explore", "description": "look around"}), step.clone());
        put(&dir, "agent-t2", json!({"description": "over", "finished": true}), step);
        let end = json!({"message": {"stop_reason": "end_turn"}});
        put(&flow, "agent-t3", json!({"description": "fix", "workflowPhase": "Fix"}), end);
        fs::write(dir.join("notes.txt"), "x").unwrap();
        let all = listed(&dir, true);
        assert_eq!(all.len(), 3);
        assert_eq!(
            (&all[0]["id"], &all[0]["kind"], &all[0]["status"]),
            (&json!("agent-t1"), &json!("Explore"), &json!("running"))
        );
        assert!(all[1..].iter().all(|v| v["status"] == "done"));
        assert!(all.iter().any(|v| v["kind"] == "Fix"));
        assert_eq!(path("agent-t3"), Some(flow.join("agent-t3.jsonl")));
        assert!(path("agent-none").is_none() && listed(&dir.join("none"), true).is_empty());
        fs::remove_dir_all(dir).unwrap();
    }
}
