use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use wisply_memory::{oneline, project_of_work};

use super::ledger::{self, Ledger, NOTE};

const DECISION_CHARS: usize = 200;
const DECISIONS: usize = 6;
const ERROR_CHARS: usize = 160;
const TODOS: usize = 8;
const QUESTION_CHARS: usize = 60;
const FILES_SHORT: usize = 6;
const HARD_CAP: usize = 5_000;
const FRESH: Duration = Duration::from_secs(120);
const CLEAR_SLOT: &str = "clear-";
const HEAD: &str = "Wisply handoff from your transcript, written before the compact:";
const CLEAR_HEAD: &str = "Wisply handoff from the transcript of the session before /clear:";
const ROTATE_HEAD: &str =
    "Wisply handoff, written for a session rotation from the transcript of the session before (no model):";
const TITLE: &str = "Session title: ";
const GOAL: &str = "Goal: ";
const LATEST: &str = "Latest request: ";
const PROJECT: &str = "Project: ";
const PROJECT_FROM: &str = " (from the files this session touched)";
const DECIDED: &str = "Decisions and findings:";
const GOAL_LINES: [&str; 2] = [GOAL, LATEST];
const GOAL_QUERY: usize = 600;

/// After a compact the model's own summary stands above the handoff, so progress talk, errors, commands and the list
/// of earlier requests stay out. After a clear nothing stands above it, but every later request reads it again.
#[derive(Clone, Copy, PartialEq)]
enum Next {
    Summary,
    Cleared,
    Nothing,
}

/// How much of each part a handoff keeps.
struct Room {
    goal: usize,
    latest: usize,
    requests: usize,
    request: usize,
    answers: usize,
    answer: usize,
    decisions: usize,
    decision: usize,
    stands: usize,
    errors: usize,
    error: usize,
    files: usize,
    commands: usize,
    command: usize,
}

const ALL: Room = Room {
    goal: 260,
    latest: 260,
    requests: 4,
    request: 140,
    answers: 5,
    answer: 220,
    decisions: DECISIONS,
    decision: DECISION_CHARS,
    stands: usize::MAX,
    errors: usize::MAX,
    error: ERROR_CHARS,
    files: usize::MAX,
    commands: usize::MAX,
    command: DECISION_CHARS,
};
const AFTER_CLEAR: Room = Room {
    goal: 180,
    latest: 200,
    requests: 1,
    request: 100,
    answers: 2,
    answer: 100,
    decisions: 3,
    decision: 150,
    stands: 2,
    errors: 2,
    error: 100,
    files: FILES_SHORT,
    commands: 3,
    command: 100,
};
const AFTER_SUMMARY: Room = Room { goal: 120, latest: 160, requests: 0, answers: 1, answer: 80, ..ALL };

pub struct Early {
    pub title: String,
    pub body: String,
    pub paths: Vec<String>,
    pub servers: Vec<String>,
}

fn newest(items: &[String], n: usize) -> &[String] {
    &items[items.len().saturating_sub(n)..]
}

fn bullets(head: &str, items: &[String], width: usize, out: &mut Vec<String>) {
    if items.is_empty() {
        return;
    }
    out.push(head.to_string());
    out.extend(items.iter().map(|i| format!("  - {}", oneline(i, width))));
}

fn line(head: &str, said: &str, width: usize, out: &mut Vec<String>) {
    if !said.is_empty() {
        out.push(format!("{head}{}", oneline(said, width)));
    }
}

/// "question -> answer" with each half cut on its own: a long question must not push the answer out.
fn answered(said: &str, width: usize) -> String {
    match said.split_once(" -> ") {
        Some((asked, answer)) => format!("{} -> {}", oneline(asked, QUESTION_CHARS), oneline(answer, width)),
        None => oneline(said, width),
    }
}

fn compose(told: &Ledger, todos: &[String], next: Next) -> String {
    let room = match next {
        Next::Summary => AFTER_SUMMARY,
        Next::Cleared => AFTER_CLEAR,
        Next::Nothing => ALL,
    };
    let latest = told.requests.last().map_or("", String::as_str);
    let known = [&told.goal, &told.title, &told.first].into_iter().find(|s| !s.is_empty());
    let goal = known.map_or("", String::as_str);
    let is_goal = |said: &str| ledger::without_command(said) == goal;
    let between: Vec<String> = told.requests.iter().filter(|r| !is_goal(r) && r.as_str() != latest).cloned().collect();
    let decided = newest(&told.decided, room.decisions);
    let stands: Vec<String> = told.said.iter().filter(|said| !told.decided.contains(said)).cloned().collect();
    let answers: Vec<String> = newest(&told.answers, room.answers).iter().map(|a| answered(a, room.answer)).collect();
    let mut out = vec![HEAD.to_string()];
    if next == Next::Nothing && told.title != goal {
        line(TITLE, &told.title, room.goal, &mut out);
    }
    line(GOAL, goal, room.goal, &mut out);
    bullets("Requests since then:", newest(&between, room.requests), room.request, &mut out);
    if !is_goal(latest) {
        line(LATEST, latest, room.latest, &mut out);
    }
    bullets("Your answers to questions:", &answers, QUESTION_CHARS + room.answer + 4, &mut out);
    let fresh = |list: &[String]| -> Vec<String> {
        list.iter().filter(|one| next != Next::Summary || !told.handed.contains(one)).cloned().collect()
    };
    if next == Next::Summary {
        bullets("Changed files:", newest(&fresh(&told.files), FILES_SHORT), DECISION_CHARS, &mut out);
    } else {
        bullets(DECIDED, decided, room.decision, &mut out);
        bullets("Where it stands:", newest(&stands, room.stands), room.decision, &mut out);
        bullets("Last errors:", newest(&told.errors, room.errors), room.error, &mut out);
        bullets("Changed files:", newest(&told.files, room.files), DECISION_CHARS, &mut out);
        bullets("Commands run:", newest(&told.commands, room.commands), room.command, &mut out);
    }
    bullets("Pull requests:", &fresh(&told.links), DECISION_CHARS, &mut out);
    bullets("Open to-dos:", &todos[..todos.len().min(TODOS)], DECISION_CHARS, &mut out);
    if out.len() == 1 {
        return String::new();
    }
    let text = out.join("\n");
    if text.chars().count() <= HARD_CAP { text } else { text.chars().take(HARD_CAP).collect() }
}

/// Files under the session's own folder are named from there: whoever reads this works in that folder.
pub fn from_folder(text: &str, cwd: &str) -> String {
    let root = cwd.trim_end_matches(['/', '\\']);
    if root.is_empty() {
        return text.to_string();
    }
    text.replace(&format!("  - {root}/"), "  - ").replace(&format!("  - {root}\\"), "  - ")
}

pub fn from_transcript(path: &Path, todos: &[String]) -> String {
    ledger::fresh(path).map(|(told, _)| compose(&told, todos, Next::Nothing)).unwrap_or_default()
}

pub fn for_rotation(path: &Path) -> String {
    from_transcript(path, &[]).replacen(HEAD, ROTATE_HEAD, 1)
}

pub fn for_compact(home: &Path, sid: &str, path: &Path, here: &str, todos: impl FnOnce(&str) -> Vec<String>) -> String {
    let told = ledger::advance(home, sid, path, None);
    let found = if here.is_empty() { project_of_work(&told.paths, &told.servers) } else { String::new() };
    let project = if here.is_empty() { found.as_str() } else { here };
    let text = compose(&told, &todos(project), Next::Summary);
    match text.split_once('\n') {
        Some((head, rest)) if !found.is_empty() => format!("{head}\n{PROJECT}{found}{PROJECT_FROM}\n{rest}"),
        _ => text,
    }
}

pub fn project_in(text: &str) -> Option<String> {
    text.lines().find_map(|l| l.strip_prefix(PROJECT)?.strip_suffix(PROJECT_FROM)).map(String::from)
}

/// The goal and the latest request a hand-over names.
pub fn asked_in(text: &str) -> Vec<&str> {
    text.lines().filter_map(|line| GOAL_LINES.iter().find_map(|head| line.strip_prefix(head))).collect()
}

pub fn goal_in(text: &str) -> String {
    let mut section = "";
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines() {
        if let Some(said) = GOAL_LINES.iter().find_map(|p| line.strip_prefix(p)) {
            out.push(said);
        } else if let Some(item) = line.strip_prefix("  - ") {
            if section == DECIDED {
                out.push(item);
            }
        } else {
            section = line;
        }
    }
    oneline(&out.join(" "), GOAL_QUERY)
}

pub fn early(path: &Path, min_chars: usize, min_users: usize) -> Option<Early> {
    let (told, tail) = ledger::fresh(path)?;
    if tail.text.chars().count() < min_chars || (tail.users < min_users && tail.edits == 0) {
        return None;
    }
    let text = compose(&told, &[], Next::Nothing);
    let mut body: Vec<&str> = text.lines().skip(1).collect();
    if let Some(at) = body.iter().position(|l| l.starts_with(LATEST)) {
        let line = body.remove(at);
        body.insert(0, line);
    }
    Some(Early { title: tail.title, body: body.join("\n"), paths: tail.paths, servers: tail.servers })
        .filter(|e| !e.body.is_empty())
}

fn file_of(home: &Path, sid: &str) -> Option<PathBuf> {
    ledger::named(home, sid, NOTE)
}

pub fn save(home: &Path, sid: &str, text: &str) {
    let Some(file) = file_of(home, sid) else { return };
    if text.is_empty() {
        let _ = fs::remove_file(&file);
        return;
    }
    if let Some(dir) = file.parent() {
        let _ = fs::create_dir_all(dir);
        ledger::tidy(dir);
    }
    let _ = fs::write(&file, text);
}

pub fn take(home: &Path, sid: &str) -> Option<String> {
    let file = file_of(home, sid)?;
    let text = fs::read_to_string(&file).ok()?;
    let _ = fs::remove_file(&file);
    Some(text).filter(|t| !t.trim().is_empty())
}

fn slot(cwd: &str) -> String {
    let mut hash = DefaultHasher::new();
    cwd.replace('\\', "/").trim_end_matches('/').to_lowercase().hash(&mut hash);
    format!("{CLEAR_SLOT}{:016x}", hash.finish())
}

pub fn save_cleared(home: &Path, cwd: &str, sid: &str, transcript: &Path) {
    let told = compose(&ledger::advance(home, sid, transcript, None), &[], Next::Cleared);
    save(home, &slot(cwd), &from_folder(&told, cwd).replacen(HEAD, CLEAR_HEAD, 1));
}

pub fn take_cleared(home: &Path, cwd: &str) -> Option<String> {
    let name = slot(cwd);
    let fresh = file_of(home, &name)
        .and_then(|file| fs::metadata(file).ok())
        .and_then(|meta| meta.modified().ok())
        .is_some_and(|at| SystemTime::now().duration_since(at).unwrap_or_default() <= FRESH);
    take(home, &name).filter(|_| fresh)
}

#[cfg(test)]
#[path = "handoff_tests.rs"]
mod tests;
