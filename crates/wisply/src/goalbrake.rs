use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use serde_json::{Value, json};

const START: u64 = 300;
const EVERY: u64 = 100;
const CHUNK: u64 = 4 * 1024 * 1024;
const KEEP_FOR: Duration = Duration::from_secs(7 * 86_400);
const GOAL_MARK: &str = "\"goal_status\"";
const USAGE_MARK: &str = "\"usage\"";

#[derive(Default, Debug, PartialEq)]
struct Tally {
    offset: u64,
    requests: u64,
    last_id: String,
    goal: bool,
    told: u64,
    context: u64,
    read: u64,
}

impl Tally {
    fn load(file: &Path) -> Self {
        let Some(v) = fs::read(file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else {
            return Self::default();
        };
        let n = |k: &str| v[k].as_u64().unwrap_or(0);
        Tally {
            offset: n("offset"),
            requests: n("requests"),
            last_id: v["last_id"].as_str().unwrap_or_default().to_string(),
            goal: v["goal"].as_bool().unwrap_or(false),
            told: n("told"),
            context: n("context"),
            read: n("read"),
        }
    }

    fn save(&self, file: &Path) {
        let v = json!({
            "offset": self.offset, "requests": self.requests, "last_id": self.last_id, "goal": self.goal,
            "told": self.told, "context": self.context, "read": self.read,
        });
        if let Some(dir) = file.parent()
            && fs::create_dir_all(dir).is_ok()
        {
            let _ = fs::write(file, v.to_string());
        }
    }

    fn line(&mut self, raw: &[u8]) {
        let Ok(text) = std::str::from_utf8(raw) else { return };
        let goal = text.contains(GOAL_MARK);
        if !goal && !text.contains(USAGE_MARK) {
            return;
        }
        let Ok(row) = serde_json::from_str::<Value>(text) else { return };
        if goal && row["attachment"]["type"].as_str() == Some("goal_status") {
            self.goal = !row["attachment"]["met"].as_bool().unwrap_or(false);
            return;
        }
        let msg = &row["message"];
        let (Some(id), Some(usage)) = (msg["id"].as_str(), msg.get("usage")) else { return };
        if id == self.last_id {
            return;
        }
        let n = |k: &str| usage[k].as_u64().unwrap_or(0);
        let read = n("cache_read_input_tokens");
        self.last_id = id.to_string();
        self.requests += 1;
        self.read += read;
        self.context = n("input_tokens") + read + n("cache_creation_input_tokens");
    }

    fn catch_up(&mut self, transcript: &Path) -> Option<()> {
        let len = fs::metadata(transcript).ok()?.len();
        if len < self.offset {
            *self = Self::default();
        }
        let mut f = fs::File::open(transcript).ok()?;
        f.seek(SeekFrom::Start(self.offset)).ok()?;
        let mut buf = Vec::new();
        f.take(CHUNK).read_to_end(&mut buf).ok()?;
        let end = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
        for raw in buf[..end].split(|b| *b == b'\n').filter(|l| !l.is_empty()) {
            self.line(raw);
        }
        self.offset += end as u64;
        Some(())
    }

    fn due(&mut self) -> Option<String> {
        if !self.goal || self.requests < START || (self.told > 0 && self.requests < self.told + EVERY) {
            return None;
        }
        self.told = self.requests;
        Some(format!(
            "wisply: this /goal session has made {} requests. Each one re-reads the whole context (now ~{}k tokens, {:.1}M tokens read so far), so many small steps cost a lot. Do the rest in few large steps: one codemode script or one background build and test run instead of many small calls, no polling, no re-reading what you already know. When the goal is open-ended, finish the current piece, report what is done and what is left, and suggest the user ends the goal or starts a new session.",
            self.requests,
            self.context / 1000,
            self.read as f64 / 1e6
        ))
    }
}

fn state_dir(root: &Path) -> PathBuf {
    root.join("headroom").join("goal")
}

fn tidy(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| now.duration_since(t).ok())
            .is_some_and(|age| age > KEEP_FOR);
        if old {
            let _ = fs::remove_file(e.path());
        }
    }
}

pub fn hint(root: &Path, event: &Value) -> Option<String> {
    if event["hook_event_name"].as_str() != Some("PreToolUse") {
        return None;
    }
    let sid = event["session_id"].as_str().filter(|s| !s.is_empty())?;
    let transcript = event["transcript_path"].as_str().filter(|p| !p.is_empty()).map(Path::new)?;
    let dir = state_dir(root);
    let file = dir.join(format!("{:016x}.json", crate::hook::fnv(&[sid])));
    let fresh = !file.exists();
    let mut t = Tally::load(&file);
    t.catch_up(transcript)?;
    let text = t.due();
    t.save(&file);
    if fresh {
        tidy(&dir);
    }
    let text = text?;
    Some(json!({"hookSpecificOutput": {"hookEventName": "PreToolUse", "additionalContext": text}}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-goalbrake-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn request(n: u64) -> String {
        let usage = r#"{"input_tokens": 3, "cache_read_input_tokens": 100000, "cache_creation_input_tokens": 2000}"#;
        let line = format!(r#"{{"type": "assistant", "message": {{"id": "msg_{n}", "usage": {usage}}}}}"#);
        format!("{line}\n{line}\n")
    }

    fn event(transcript: &Path) -> Value {
        json!({"hook_event_name": "PreToolUse", "session_id": "s-goal", "transcript_path": transcript.to_string_lossy(), "tool_name": "Bash"})
    }

    #[test]
    fn a_long_goal_session_is_told_at_300_and_then_every_100_requests() {
        let root = home("goal");
        let transcript = root.join("t.jsonl");
        let mut text = String::from(
            r#"{"type": "attachment", "attachment": {"type": "goal_status", "met": false, "condition": "x"}}"#,
        );
        text.push('\n');
        text.extend((0..299).map(request));
        fs::write(&transcript, &text).unwrap();
        assert_eq!(hint(&root, &event(&transcript)), None);
        text.push_str(&request(299));
        fs::write(&transcript, &text).unwrap();
        let told = hint(&root, &event(&transcript)).unwrap();
        let said: Value = serde_json::from_str(&told).unwrap();
        let said = said["hookSpecificOutput"]["additionalContext"].as_str().unwrap();
        assert!(said.contains("300 requests") && said.contains("~102k tokens") && said.contains("30.0M"), "{said}");
        text.extend((300..399).map(request));
        fs::write(&transcript, &text).unwrap();
        assert_eq!(hint(&root, &event(&transcript)), None);
        text.push_str(&request(399));
        fs::write(&transcript, &text).unwrap();
        assert!(hint(&root, &event(&transcript)).unwrap().contains("400 requests"));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_session_without_a_goal_or_with_a_met_goal_stays_quiet() {
        let root = home("quiet");
        let transcript = root.join("t.jsonl");
        let text: String = (0..450).map(request).collect();
        fs::write(&transcript, &text).unwrap();
        assert_eq!(hint(&root, &event(&transcript)), None);
        let met = r#"{"type": "attachment", "attachment": {"type": "goal_status", "met": true}}"#;
        fs::write(&transcript, format!("{text}{met}\n{}", request(450))).unwrap();
        assert_eq!(hint(&root, &event(&transcript)), None);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_half_written_line_waits_for_the_next_call() {
        let mut t = Tally::default();
        let root = home("half");
        let transcript = root.join("t.jsonl");
        let full = request(1);
        fs::write(&transcript, &full[..full.len() / 3]).unwrap();
        t.catch_up(&transcript).unwrap();
        assert_eq!((t.requests, t.offset), (0, 0));
        fs::write(&transcript, &full).unwrap();
        t.catch_up(&transcript).unwrap();
        assert_eq!((t.requests, t.offset), (1, full.len() as u64));
        let _ = fs::remove_dir_all(&root);
    }
}
