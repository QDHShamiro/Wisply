//! The code map before any AI: a short "where is X" question about one name that the map defines exactly
//! once is answered from the map; for every other question the names the map knows become hints for the
//! helper.

use std::fs;
use std::path::Path;
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use super::check::{Key, Place, Said};

const WORDS_MAX: usize = 8;
const NAMES_MAX: usize = 3;
const EXACT_MAX: usize = 10;
/// The helper sorts out what does not fit, so it gets the names of more files than an answer of the map has.
const NEAR_FILES: &str = "32";
/// For all look-ups of one step together. It is longer than the daemon waits for a map it still reads, or an answer
/// that is on its way is lost; a map that takes longer goes on without the asker.
const MAP_WAIT: Duration = Duration::from_millis(3500);
/// The same after a look-up that brought nothing: the map is most likely still being built.
const SHORT_WAIT: Duration = Duration::from_millis(1000);
const WHERE: [&str; 12] = [
    "where",
    "wo",
    "defined",
    "definition",
    "declared",
    "located",
    "locate",
    "find",
    "finde",
    "zeig",
    "definiert",
    "liegt",
];
const WHERE_PHRASES: [&str; 2] = ["which file", "welche datei"];
/// Words that may stand around the name in a question the map answers alone; any other word (called,
/// used, callers, sends) asks more than where the name is defined.
const PLAIN: &str = "is ist are sind the a an der die das den me mir i ich can do does s which welche welcher file \
                     datei in of von has hat contains defines declares implemented implementiert zeige lives fn \
                     function funktion struct type typ const enum trait method methode class klasse module modul";

/// One definition line of `wisply code`: `  path:line kind name[ in parent]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Def {
    pub path: String,
    pub line: usize,
    pub kind: String,
    pub name: String,
    pub parent: String,
}

/// What the code map said about the question: per name its exact definitions, and the names that share
/// words with the question.
#[derive(Debug, Default)]
pub struct Map {
    pub exact: Vec<(String, Vec<Def>)>,
    pub near: Vec<String>,
}

fn camel(word: &str) -> bool {
    word.as_bytes().windows(2).any(|p| p[0].is_ascii_lowercase() && p[1].is_ascii_uppercase())
}

fn code_like(word: &str) -> bool {
    let ok = word.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':')
        && word.chars().next().is_some_and(|c| c.is_alphabetic() || c == '_')
        && word.trim_matches(['_', ':']).chars().count() >= 3;
    ok && (word.contains('_') || word.contains("::") || camel(word))
}

/// The names in a question, as `(parent, name)`: words in backticks, `snake_case`, `camelCase` and
/// `Type::item`.
pub fn names(question: &str) -> Vec<(String, String)> {
    let mut words: Vec<String> = question
        .split('`')
        .enumerate()
        .filter(|(i, _)| i % 2 == 1)
        .map(|(_, part)| part.trim().trim_end_matches("()").to_string())
        .filter(|w| w.chars().count() >= 2 && w.chars().all(|c| c.is_alphanumeric() || c == '_' || c == ':'))
        .collect();
    for word in question.split('`').step_by(2).flat_map(str::split_whitespace) {
        let word = word.trim_matches(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':')).trim_end_matches(':');
        let word = word.strip_suffix("()").unwrap_or(word);
        if code_like(word) {
            words.push(word.to_string());
        }
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for word in words.iter().filter(|w| !w.is_empty()) {
        let (parent, name) = word.rsplit_once("::").unwrap_or(("", word));
        let parent = parent.rsplit("::").next().unwrap_or_default();
        let pair = (parent.to_string(), name.to_string());
        if !name.is_empty() && !out.iter().any(|(_, n)| n == name) {
            out.push(pair);
        }
    }
    out
}

/// A question that asks where something is, not how it works.
pub fn asks_where(question: &str) -> bool {
    let low = question.to_lowercase();
    WHERE_PHRASES.iter().any(|p| low.contains(p))
        || low.split(|c: char| !c.is_alphanumeric()).any(|word| WHERE.contains(&word))
}

/// Every word besides the name is a "where" word or a filler, so the question asks for the definition
/// and nothing else: "where is `retry` called" needs the helper.
fn only_where(question: &str, parent: &str, name: &str) -> bool {
    let (parent, name) = (parent.to_lowercase(), name.to_lowercase());
    let low = question.to_lowercase();
    let words = low.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == ':'));
    words.map(|w| w.trim_matches(':')).filter(|w| !w.is_empty()).all(|w| {
        let item = w.rsplit("::").next().unwrap_or(w);
        WHERE.contains(&w) || PLAIN.split(' ').any(|p| p == w) || item == name || w == parent
    })
}

/// The definition lines of a `wisply code <name>` reply, those under `defined:`.
pub fn defs(text: &str) -> Vec<Def> {
    let mut out = Vec::new();
    let mut inside = false;
    for line in text.lines() {
        if !line.starts_with("  ") {
            inside = line.trim() == "defined:";
            continue;
        }
        if !inside {
            continue;
        }
        let mut parts = line.split_whitespace();
        let (Some(at), Some(kind), Some(name)) = (parts.next(), parts.next(), parts.next()) else { continue };
        let Some((path, num)) = at.rsplit_once(':') else { continue };
        let Ok(line_no) = num.parse::<usize>() else { continue };
        let parent = match (parts.next(), parts.next()) {
            (Some("in"), Some(parent)) => parent.to_string(),
            _ => String::new(),
        };
        out.push(Def { path: path.to_string(), line: line_no, kind: kind.into(), name: name.into(), parent });
    }
    out
}

/// When a step that starts now stops waiting for the map.
pub fn until() -> Instant {
    Instant::now() + MAP_WAIT
}

/// The same for the step after one that found `before`.
pub fn until_after(before: &[String]) -> Instant {
    if before.is_empty() { Instant::now() + SHORT_WAIT } else { until() }
}

/// What `wisply code <words>` says, if it comes before `until`.
pub fn ask_map(home: &Path, root: &Path, words: &[&str], until: Instant) -> Option<String> {
    let left = until.saturating_duration_since(Instant::now());
    if left.is_zero() {
        return None;
    }
    let root_text = root.display().to_string();
    let argv: Vec<String> =
        ["code"].iter().chain(words).chain(&["--project", root_text.as_str()]).map(|w| w.to_string()).collect();
    let (home, root) = (home.to_path_buf(), root.to_path_buf());
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(crate::client::ask_as(&home, &argv, "", None, &root));
    });
    match rx.recv_timeout(left) {
        Ok(Ok((0, text))) => Some(text),
        _ => None,
    }
}

/// The definitions of each name, from the code map (through the daemon, which keeps it fresh).
pub fn exact(home: &Path, root: &Path, names: &[(String, String)], until: Instant) -> Map {
    let mut map = Map::default();
    for (_, name) in names.iter().take(NAMES_MAX) {
        if let Some(text) = ask_map(home, root, &[name], until) {
            map.exact.push((name.clone(), defs(&text)));
        }
    }
    map
}

/// The lines under the headline of a reply, one per file.
pub fn listed(text: &str) -> Vec<String> {
    text.lines().filter_map(|l| l.strip_prefix("  ")).map(str::to_string).collect()
}

/// The map's closest names for the whole question, one line per file, as hints for the helper.
pub fn near(home: &Path, root: &Path, question: &str, until: Instant) -> Vec<String> {
    let words: Vec<&str> = question.split_whitespace().collect();
    if words.len() < 2 {
        return Vec::new();
    }
    ask_map(home, root, &[&words.join(" "), "--max", NEAR_FILES], until).map(|text| listed(&text)).unwrap_or_default()
}

/// What the map gives the helper: up to `EXACT_MAX` exact definitions, then the closest names.
pub fn hints(map: &Map) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for def in map.exact.iter().flat_map(|(_, d)| d) {
        let within = if def.parent.is_empty() { String::new() } else { format!(" in {}", def.parent) };
        let line = format!("{}:{} {} {}{within}", def.path, def.line, def.kind, def.name);
        if !out.contains(&line) && out.len() < EXACT_MAX {
            out.push(line);
        }
    }
    out.extend(map.near.iter().cloned());
    out
}

/// A question of at most `WORDS_MAX` words that only asks where exactly one name is.
pub fn plain(question: &str, names: &[(String, String)]) -> bool {
    let [(parent, name)] = names else { return false };
    question.split_whitespace().count() <= WORDS_MAX && asks_where(question) && only_where(question, parent, name)
}

/// The answer straight from the map to a `plain` question, when the map defines the name exactly once
/// (within the named type, if any), at a line that still holds it.
pub fn answer(question: &str, names: &[(String, String)], map: &Map, root: &Path) -> Option<Said> {
    let [(parent, name)] = names else { return None };
    if !plain(question, names) {
        return None;
    }
    let (_, found) = map.exact.iter().find(|(n, _)| n == name)?;
    let fits: Vec<&Def> = found.iter().filter(|d| parent.is_empty() || d.parent.eq_ignore_ascii_case(parent)).collect();
    let [def] = fits.as_slice() else { return None };
    let path = super::check::rel(&def.path, root)?;
    let raw = fs::read(root.join(&path)).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let code = text.lines().nth(def.line.checked_sub(1)?)?.trim().to_string();
    if !code.contains(def.name.as_str()) {
        return None;
    }
    let within = if def.parent.is_empty() { String::new() } else { format!(" in {}", def.parent) };
    Some(Said {
        answer: format!("{} is a {} defined in {path} at line {}{within}.", def.name, def.kind, def.line),
        places: vec![Place {
            path: path.clone(),
            start: def.line,
            end: def.line,
            what: format!("{} {}{within}", def.kind, def.name),
        }],
        keys: vec![Key { path, line: def.line, code: code.chars().take(180).collect() }],
        ..Said::default()
    })
}
