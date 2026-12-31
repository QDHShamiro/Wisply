use std::fs::{self, File};
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_memory::{Condensed, READ_AT_ONCE, condense, decisive, oneline, typed_in};

pub(super) const TAIL_BYTES: u64 = 1_000_000;
const HEAD_BYTES: u64 = 400_000;
const BACK_BLOCKS: usize = 12;
const TAIL_CHARS: usize = 600_000;
const CATCH_UP: u64 = 8_000_000;
const ROUNDS: usize = 16;
const TEXT_CHARS: usize = 700;
const REQUESTS: usize = 8;
const ANSWERS: usize = 6;
const DECIDED: usize = 8;
const SAID: usize = 2;
const FILES: usize = 12;
const COMMANDS: usize = 4;
const ERRORS: usize = 2;
const LINKS: usize = 3;
const PATHS: usize = 60;
const SERVERS: usize = 10;
const CRONS: usize = 50;
const GOAL_WORDS: usize = 3;
/// Claude Code works on the newest `/goal`, so it replaces the one before.
const GOAL_COMMAND: &str = "/goal ";
const DIR: &str = "handoff";
const FILE: &str = "json";
pub(super) const NOTE: &str = "md";
const KEEP_NOTE: Duration = Duration::from_secs(172_800);
const KEEP_STATE: Duration = Duration::from_secs(1_209_600);
const USER: &str = "USER: ";
const CLAUDE: &str = "CLAUDE: ";
const ANSWER: &str = "ANSWER: ";
const EDIT: &str = "EDIT ";
const RAN: &str = "RAN ";
const ERROR: &str = "ERROR: ";
const LINK: &str = "LINK ";
const CUT_FROM: &str = " [+";
const CUT_END: &str = " chars]";

static WRITING: Mutex<()> = Mutex::new(());

/// What one session has asked, answered, decided and changed so far, read from its transcript without a model.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ledger {
    pub at: u64,
    pub title: String,
    pub first: String,
    pub goal: String,
    pub requests: Vec<String>,
    pub answers: Vec<String>,
    pub decided: Vec<String>,
    pub said: Vec<String>,
    pub files: Vec<String>,
    pub commands: Vec<String>,
    pub errors: Vec<String>,
    pub links: Vec<String>,
    /// Files and pull requests the last summary of this chat could already name.
    pub handed: Vec<String>,
    pub paths: Vec<String>,
    pub servers: Vec<String>,
    pub crons: Vec<String>,
}

fn keep(list: &mut Vec<String>, item: &str, max: usize) {
    list.retain(|have| have != item);
    list.push(item.to_string());
    if list.len() > max {
        list.drain(..list.len() - max);
    }
}

fn extend(list: &mut Vec<String>, new: &[String], max: usize) {
    list.extend(new.iter().cloned());
    if list.len() > max {
        list.drain(..list.len() - max);
    }
}

/// The words after a typed slash command; a path that only starts with a slash stays whole.
pub(super) fn without_command(said: &str) -> &str {
    match said.split_once(' ') {
        Some((head, rest)) if head.starts_with('/') && !head[1..].contains('/') => rest.trim_start(),
        _ => said,
    }
}

impl Ledger {
    fn asked(&mut self, said: &str) {
        let said = oneline(said, TEXT_CHARS);
        if said.is_empty() {
            return;
        }
        if self.first.is_empty() {
            self.first.clone_from(&said);
        }
        let words = without_command(&said);
        let open = self.goal.is_empty() || said.starts_with(GOAL_COMMAND);
        if open && words.split_whitespace().count() >= GOAL_WORDS {
            self.goal = words.to_string();
        }
        keep(&mut self.requests, &said, REQUESTS);
    }

    fn spoke(&mut self, said: &str) {
        if decisive(said) {
            keep(&mut self.decided, said, DECIDED);
        }
        keep(&mut self.said, said, SAID);
    }

    pub(super) fn fold(&mut self, text: &str) {
        for line in text.lines() {
            if let Some(said) = line.strip_prefix(USER) {
                self.asked(said);
                continue;
            }
            if let Some(said) = line.strip_prefix(CLAUDE) {
                self.spoke(said);
                continue;
            }
            let lists = [
                (ANSWER, &mut self.answers, ANSWERS),
                (EDIT, &mut self.files, FILES),
                (RAN, &mut self.commands, COMMANDS),
                (ERROR, &mut self.errors, ERRORS),
                (LINK, &mut self.links, LINKS),
            ];
            let hit = lists.into_iter().find_map(|(prefix, list, max)| Some((line.strip_prefix(prefix)?, list, max)));
            if let Some((item, list, max)) = hit {
                keep(list, item, max);
                self.handed.retain(|known| known != item);
            }
        }
    }

    fn take(&mut self, part: &Condensed) {
        self.fold(&part.text);
        if !part.title.is_empty() {
            self.title.clone_from(&part.title);
        }
        extend(&mut self.paths, &part.paths, PATHS);
        extend(&mut self.servers, &part.servers, SERVERS);
        self.at = part.end;
    }

    fn read_on(&mut self, path: &Path, size: u64) {
        if size.saturating_sub(self.at) > CATCH_UP {
            self.at = tail_offset(path).unwrap_or(self.at);
        }
        for _ in 0..ROUNDS {
            let Ok(part) = condense(path, self.at, Some(TAIL_CHARS)) else { return };
            self.take(&part);
            if !part.more {
                return;
            }
        }
    }
}

fn tail_offset(path: &Path) -> std::io::Result<u64> {
    let size = fs::metadata(path)?.len();
    if size <= TAIL_BYTES {
        return Ok(0);
    }
    let mut file = BufReader::with_capacity(READ_AT_ONCE, File::open(path)?);
    file.seek(SeekFrom::Start(size - TAIL_BYTES))?;
    let mut skipped = Vec::new();
    let n = file.read_until(b'\n', &mut skipped)?;
    Ok(size - TAIL_BYTES + n as u64)
}

fn earlier(path: &Path, at: u64) -> String {
    let mut to = at;
    for _ in 0..BACK_BLOCKS {
        if to == 0 {
            break;
        }
        let from = to.saturating_sub(TAIL_BYTES);
        match typed_in(path, from, to) {
            Ok((_, last)) if !last.is_empty() => return last,
            Ok(_) => to = from,
            Err(_) => break,
        }
    }
    String::new()
}

/// A ledger from the end of the transcript alone, for a session nobody followed so far. Looks further back only when the
/// end is `worth` it.
pub(super) fn fresh(path: &Path, worth: impl FnOnce(&Condensed) -> bool) -> Option<(Ledger, Condensed)> {
    let at = tail_offset(path).unwrap_or(0);
    let tail = condense(path, at, Some(TAIL_CHARS)).ok().filter(worth)?;
    let mut ledger = Ledger::default();
    ledger.asked(&typed_in(path, 0, at.min(HEAD_BYTES)).map(|found| found.0).unwrap_or_default());
    if !tail.text.lines().any(|line| line.starts_with(USER)) {
        ledger.asked(&earlier(path, at));
    }
    ledger.take(&tail);
    Some((ledger, tail))
}

pub(super) fn named(home: &Path, sid: &str, kind: &str) -> Option<PathBuf> {
    let name: String = sid.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
    (!name.is_empty()).then(|| home.join(DIR).join(format!("{name}.{kind}")))
}

/// Removes what this folder no longer needs: hand-over notes after two days, followed sessions after two weeks.
pub(super) fn tidy(dir: &Path) {
    let now = SystemTime::now();
    for entry in fs::read_dir(dir).into_iter().flatten().flatten() {
        let keep = if entry.path().extension().is_some_and(|kind| kind == NOTE) { KEEP_NOTE } else { KEEP_STATE };
        let old =
            entry.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).unwrap_or_default() > keep);
        if old {
            let _ = fs::remove_file(entry.path());
        }
    }
}

pub(super) fn load(home: &Path, sid: &str) -> Option<Ledger> {
    serde_json::from_str(&fs::read_to_string(named(home, sid, FILE)?).ok()?).ok()
}

/// Seconds since the ledger of this session was written last, which is when its last reply ended.
pub(super) fn idle(home: &Path, sid: &str, now: u64) -> Option<u64> {
    let written = fs::metadata(named(home, sid, FILE)?).ok()?.modified().ok()?;
    Some(now.saturating_sub(written.duration_since(UNIX_EPOCH).ok()?.as_secs()))
}

fn whole(said: &str) -> &str {
    let kept = said.rfind(CUT_FROM).filter(|_| said.ends_with(CUT_END)).map_or(said, |at| &said[..at]);
    kept.trim().trim_end_matches(['\u{2026}', '.']).trim_end()
}

/// The prompts of the session's scheduled tasks, as the Stop hook names them.
pub(super) fn crons_in(data: &Value) -> Vec<String> {
    let rows = data.get("session_crons").and_then(Value::as_array);
    let prompt = |row: &Value| Some(whole(row.get("prompt")?.as_str()?).to_string()).filter(|p| !p.is_empty());
    rows.into_iter().flatten().filter_map(prompt).take(CRONS).collect()
}

/// Reads what the transcript gained since the last call and saves the ledger; `crons` replaces the saved ones.
pub(super) fn advance(home: &Path, sid: &str, path: &Path, crons: Option<Vec<String>>) -> Ledger {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let saved = load(home, sid);
    let Ok(size) = fs::metadata(path).map(|m| m.len()) else { return saved.unwrap_or_default() };
    let read = match saved.filter(|known| known.at <= size) {
        Some(mut known) => {
            known.read_on(path, size);
            Some(known)
        }
        None => fresh(path, |_| true).map(|found| found.0),
    };
    let Some(mut ledger) = read else { return Ledger::default() };
    if let Some(crons) = crons {
        ledger.crons = crons;
    }
    store(home, sid, &ledger);
    ledger
}

fn store(home: &Path, sid: &str, ledger: &Ledger) {
    if let (Some(file), Ok(text)) = (named(home, sid, FILE), serde_json::to_string(ledger)) {
        let _ = wisply_core::save(file, text);
        tidy(&home.join(DIR));
    }
}

/// Remembers what a summary was told, so the next one names only what came after it.
pub(super) fn handed_over(home: &Path, sid: &str) {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let Some(mut told) = load(home, sid) else { return };
    told.handed = told.files.iter().chain(&told.links).cloned().collect();
    store(home, sid, &told);
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use serde_json::json;

    use super::*;

    fn home(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-ledger-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn user(text: &str) -> String {
        json!({"type": "user", "message": {"content": text}}).to_string()
    }

    fn said(text: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "text", "text": text}]}}).to_string()
    }

    fn edit(path: &str) -> String {
        json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": "Edit", "input": {"file_path": path}}]}})
            .to_string()
    }

    fn answer(asked: &str, given: &str) -> String {
        json!({"type": "user", "message": {"content": [{"type": "tool_result", "tool_use_id": "t1", "content": "ok"}]},
            "toolUseResult": {"questions": [{"question": asked}], "answers": {asked: given}}})
        .to_string()
    }

    fn append(path: &Path, rows: &[String]) {
        let mut file = File::options().create(true).append(true).open(path).unwrap();
        file.write_all((rows.join("\n") + "\n").as_bytes()).unwrap();
    }

    #[test]
    fn a_session_is_followed_reply_by_reply_and_nothing_is_read_twice() {
        let dir = home("follow");
        let path = dir.join("t.jsonl");
        append(
            &path,
            &[
                user("/one-time-model"),
                user("Move the export job to the new queue so reports stop timing out"),
                answer("Which queue?", "The new worker queue"),
                said("Root cause: the export job holds the lock while it renders, so I chose a separate worker queue."),
                edit("/work/reports/src/export.rs"),
            ],
        );
        let first = advance(&dir, "s-1", &path, Some(vec!["Mirror update: read the board".to_string()]));
        assert_eq!(first.at, fs::metadata(&path).unwrap().len());
        assert_eq!(first.first, "/one-time-model");
        assert_eq!(first.goal, "Move the export job to the new queue so reports stop timing out");
        assert_eq!(first.answers, ["Which queue? -> The new worker queue"]);
        assert_eq!(
            (first.decided.len(), first.files.as_slice()),
            (1, ["/work/reports/src/export.rs".to_string()].as_slice())
        );
        append(
            &path,
            &[
                user("keep the old endpoint working for one release"),
                said("Shipped as https://github.com/o/r/pull/12 and merged it after the checks went green."),
                json!({"type": "ai-title", "aiTitle": "Export queue"}).to_string(),
            ],
        );
        let second = advance(&dir, "s-1", &path, None);
        assert_eq!(second.goal, first.goal);
        assert_eq!(second.requests.len(), 3);
        assert_eq!(second.requests.last().map(String::as_str), Some("keep the old endpoint working for one release"));
        assert_eq!((second.answers.len(), second.decided.len(), second.said.len()), (1, 1, 2));
        assert_eq!(second.links, ["https://github.com/o/r/pull/12"]);
        assert_eq!((second.title.as_str(), second.crons.len()), ("Export queue", 1));
        assert_eq!(load(&dir, "s-1").as_ref(), Some(&second));
        assert_eq!(advance(&dir, "s-1", &path, None), second);
        fs::write(&path, user("Start over with the importer please") + "\n").unwrap();
        let again = advance(&dir, "s-1", &path, None);
        assert_eq!((again.goal.as_str(), again.answers.len()), ("Start over with the importer please", 0));
        assert_eq!(load(&dir, "../x"), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn lists_roll_and_a_repeat_moves_to_the_end() {
        let mut ledger = Ledger::default();
        let edits: Vec<String> = (0..20).map(|n| format!("EDIT /work/f{n}.rs")).collect();
        ledger.fold(&(edits.join("\n") + "\nEDIT /work/f12.rs\nUSER: hi\nUSER: /effort high\nUSER: next"));
        assert_eq!(ledger.files.len(), FILES);
        assert_eq!(ledger.files.last().map(String::as_str), Some("/work/f12.rs"));
        assert_eq!(ledger.files.iter().filter(|f| f.as_str() == "/work/f12.rs").count(), 1);
        assert_eq!((ledger.first.as_str(), ledger.goal.as_str(), ledger.requests.len()), ("hi", "", 3));
        ledger.fold("USER: /grill-me build the best feature");
        assert_eq!(ledger.goal, "build the best feature");
        assert_eq!(without_command("/work/x.rs is broken"), "/work/x.rs is broken");
        ledger.fold("USER: /goal make every report load in a second\nUSER: /goal clear\nUSER: /compact keep the plan of the export");
        assert_eq!(ledger.goal, "make every report load in a second");
    }

    #[test]
    fn a_transcript_that_cannot_be_read_keeps_the_saved_ledger() {
        let dir = home("gone");
        let path = dir.join("t.jsonl");
        append(&path, &[user("Move the export job to the new queue")]);
        let saved = advance(&dir, "s-1", &path, None);
        fs::remove_file(&path).unwrap();
        assert_eq!(advance(&dir, "s-1", &path, Some(vec!["never saved".to_string()])), saved);
        assert_eq!(load(&dir, "s-1").as_ref(), Some(&saved));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn scheduled_prompts_are_read_from_the_stop_input_without_the_cut_mark() {
        let data = json!({"session_crons": [
            {"id": "a", "prompt": "Mirror update: read the board\u{2026} [+2400 chars]"},
            {"id": "b", "prompt": "  check the deploy  "},
            {"id": "c", "prompt": ""},
            {"id": "d"}]});
        assert_eq!(crons_in(&data), ["Mirror update: read the board", "check the deploy"]);
        assert!(crons_in(&json!({})).is_empty());
    }
}
