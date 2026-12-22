//! What the asker would open next: the code of the first place from disk, the lines that call it, and for a
//! question about a condition or a limit the checks those calls stand behind and the values they compare with.

use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::check::{self, Key, Place, Said};
use super::flash::{self, Def};

const CODE_LINES: usize = 40;
const CODE_CHARS: usize = 3000;
const NAMES_MAX: usize = 3;
const CALLERS_SHOWN: usize = 3;
/// A function called from more places than this is a helper; its callers say nothing about the question.
const CALLERS_MAX: usize = 10;
const CHECKS_EACH: usize = 3;
const CHECK_CHARS: usize = 180;
const CHECK_LINES: usize = 5;
/// An early exit stands within so many lines after its condition.
const EXIT_LINES: usize = 3;
const VALUES_MAX: usize = 4;

/// Words of a question whose answer is a condition or a number, not only a place.
const DECIDES: &str = "when whether if unless until why limit limits limited threshold timeout cap condition conditions \
                       decide decides decided trigger triggers triggered maximum minimum max min often many much long \
                       big large least most size wann wenn falls ob bis warum grenze limitiert schwelle bedingung \
                       bedingungen entscheidet entschieden auslöser höchstens mindestens maximal minimal oft viele \
                       vielen viel lange groß";
/// Words that carry on the block above them at the same depth.
const GO_ON: [&str; 8] = ["else", "elif", "elsif", "except", "catch", "finally", "where", "end"];

static FUNCTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^\s*(?:[\w"]+(?:\([^)]*\))?\s+)*(?:fn|def|function\*?|func|fun)\s+(?:\([^)]*\)\s*|<[^>]*>\s*)?"#,
        r"(?:[\w<>?]+[.:])?(\w+)\s*(?:[(<\[:=]|$)",
        r"|^\s*(?:(?:public|private|protected|internal|static|final|abstract|synchronized|override|async)\s+)+",
        r"(?:[\w<>\[\],.?]+\s+)*(\w+)\s*\("
    ))
    .expect("function pattern")
});
static CONDITION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(?:\}\s*)?(?:else\s+)?(?:if|elif|elsif|unless|while|when|guard|switch|match|case)\b|\belse\s*\{|=>\s*\{?$",
    )
    .expect("condition pattern")
});
static LEAVES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:return|continue|break|throw|raise|exit|bail)\b").expect("exit pattern"));
static CONSTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z][A-Z0-9_]{2,}\b").expect("constant pattern"));

/// Lines of one file as they stand on disk.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Block {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub text: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Around {
    pub code: Option<Block>,
    /// The lines that call the first place, `code` being the function they stand in.
    pub callers: Vec<Key>,
    pub callers_left: usize,
    pub checks: Vec<Key>,
}

struct Files<'a> {
    root: &'a Path,
    read: HashMap<String, Vec<String>>,
}

impl Files<'_> {
    fn lines(&mut self, path: &str) -> &[String] {
        self.read.entry(path.to_string()).or_insert_with(|| check::lines_of(self.root, path).unwrap_or_default())
    }
}

/// The question asks when, how often or from what limit, so the place that decides belongs to the answer.
pub fn asks_when(question: &str) -> bool {
    let low = question.to_lowercase();
    low.split(|c: char| !c.is_alphanumeric()).any(|word| DECIDES.split(' ').any(|d| d == word))
}

fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

/// The name of the function whose first line this is.
pub fn function(line: &str) -> Option<&str> {
    let caps = FUNCTION.captures(line)?;
    caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str())
}

fn goes_on(line: &str) -> bool {
    let text = line.trim_start();
    let word = text.split(|c: char| !c.is_alphanumeric()).next().unwrap_or_default();
    text.starts_with(['}', ')', ']', '{']) || GO_ON.contains(&word)
}

/// The last line of the block that starts at line `at`, read from the indentation.
fn block_end(lines: &[String], at: usize) -> usize {
    let base = indent(&lines[at]);
    let filled = (at + 1..lines.len()).filter(|i| !lines[*i].trim().is_empty());
    filled
        .take_while(|i| indent(&lines[*i]) > base || (indent(&lines[*i]) == base && goes_on(&lines[*i])))
        .last()
        .unwrap_or(at)
}

/// The lines above line `at` that stand no deeper than it, nearest first, each with whether it encloses `at`.
fn outward(lines: &[String], at: usize) -> impl Iterator<Item = (usize, bool)> + '_ {
    let mut depth = indent(&lines[at]);
    (0..at).rev().filter(|i| !lines[*i].trim().is_empty()).filter_map(move |i| {
        let own = indent(&lines[i]);
        let encloses = own < depth;
        if encloses {
            depth = own + usize::from(goes_on(&lines[i]));
        }
        (encloses || own == depth).then_some((i, encloses))
    })
}

/// The code of the first place, to the end of its block when the helper named only the top; nothing when it is
/// longer than `CODE_LINES`.
fn block(first: &Place, lines: &[String]) -> Option<Block> {
    let (from, to) = (first.start - 1, first.end - 1);
    let head = (from..=to).find(|i| function(&lines[*i]).is_some()).unwrap_or(from);
    let whole = block_end(lines, head).max(to);
    let to = if whole - from < CODE_LINES { whole } else { to };
    let text = lines[from..=to].join("\n").trim_end().to_string();
    let fits = to - from < CODE_LINES && text.chars().count() <= CODE_CHARS && !text.is_empty();
    fits.then(|| Block { path: first.path.clone(), start: from + 1, end: to + 1, text })
}

/// The functions the first place holds, or else the one it lies in.
fn functions(first: &Place, lines: &[String]) -> Vec<String> {
    let inside = lines[first.start - 1..first.end].iter().filter_map(|l| function(l));
    let names: Vec<String> = inside.take(NAMES_MAX).map(str::to_string).collect();
    if !names.is_empty() {
        return names;
    }
    let around = outward(lines, first.start - 1).filter(|(_, encloses)| *encloses);
    around.filter_map(|(i, _)| function(&lines[i])).take(1).map(str::to_string).collect()
}

/// The callers in a `wisply code <name>` reply, tests left out.
pub fn callers(reply: &str) -> Vec<Key> {
    let rows = reply.lines().skip_while(|l| !l.starts_with("called from")).skip(1);
    rows.filter(|l| !l.ends_with("[test]"))
        .filter_map(|l| {
            let (at, who) = l.trim().split_once(" in ").unwrap_or((l.trim(), ""));
            let (path, nums) = at.rsplit_once(':')?;
            let line = nums.split(',').next()?.parse().ok()?;
            Some(Key { path: path.to_string(), line, code: who.to_string() })
        })
        .collect()
}

/// The map knows calls only by name. When several functions share it, the call must stand in the same file or
/// name the file or type it means (`focus::put_back`, `index.refresh`).
fn meant(name: &str, defs: &[Def], home: &str, call: &Key, text: &str) -> bool {
    if defs.len() < 2 {
        return true;
    }
    let before = text.split(name).next().unwrap_or_default();
    let owner = before.strip_suffix("::").or_else(|| before.strip_suffix('.')).unwrap_or_default();
    let owner = owner.rsplit(|c: char| !c.is_alphanumeric() && c != '_').next().unwrap_or_default().to_lowercase();
    if ["", "self", "this"].contains(&owner.as_str()) {
        return call.path == home;
    }
    let mut parts = home.rsplit(['/', '.']).skip(1).filter(|p| !["mod", "index", "__init__"].contains(p));
    let types = defs.iter().filter(|d| d.path == home).map(|d| d.parent.as_str());
    parts.next().into_iter().chain(types).any(|o| o.to_lowercase() == owner)
}

/// The lines outside tests that call into the first place.
fn calls(first: &Place, files: &mut Files, map: impl Fn(&str) -> Option<String>) -> Vec<Key> {
    let mut out = Vec::new();
    for name in functions(first, files.lines(&first.path)) {
        let Some(reply) = map(&name) else { break };
        let defs = flash::defs(&reply, true);
        for call in callers(&reply) {
            let text = files.lines(&call.path).get(call.line.wrapping_sub(1)).cloned().unwrap_or_default();
            let own = (first.start..=first.end).contains(&call.line) || call.code == name;
            let other = call.path != first.path || !own;
            if other && text.contains(&name) && meant(&name, &defs, &first.path, &call, &text) {
                out.push(call);
            }
        }
    }
    out
}

/// The condition that starts at line `at`, up to its opening brace or colon, and its last line.
fn condition(lines: &[String], at: usize) -> (String, usize) {
    let to = (at + CHECK_LINES).min(lines.len()) - 1;
    let last = (at..=to).find(|i| lines[*i].trim_end().ends_with(['{', '}', ':', ';'])).unwrap_or(at);
    let text = lines[at..=last].iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
    (check::cut(&text, CHECK_CHARS), last)
}

/// The conditions line `at` stands behind in its function: the ones around it and the early exits before it.
pub fn checks(lines: &[String], at: usize) -> Vec<(usize, String)> {
    let mut found = Vec::new();
    for (i, encloses) in outward(lines, at) {
        if encloses && function(&lines[i]).is_some() {
            break;
        }
        if !CONDITION.is_match(&lines[i]) {
            continue;
        }
        let (text, last) = condition(lines, i);
        let end = block_end(lines, i).min(last + EXIT_LINES);
        if encloses || lines[i..=end].iter().any(|l| LEAVES.is_match(l)) {
            found.push((i + 1, text));
        }
        if found.len() == CHECKS_EACH {
            break;
        }
    }
    found.reverse();
    found
}

/// The line that gives a constant its value.
pub fn value_line(lines: &[String], name: &str) -> Option<usize> {
    lines.iter().position(|line| {
        let Some((before, after)) = line.split_once(name) else { return false };
        let after = after.trim_start();
        let sets = after.starts_with('=') && !after.starts_with("==") && !after.starts_with("=>");
        let typed = after.starts_with(':') && after.contains('=');
        let plain = before.chars().all(|c| c.is_alphanumeric() || " _()<>[]\t".contains(c));
        let whole = !before.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        plain && whole && (sets || typed)
    })
}

/// The lines that set the constants of the shown conditions and code, from the files the answer names.
fn values(said: &Said, files: &mut Files) -> Vec<Key> {
    let texts = said.around.checks.iter().map(|k| k.code.as_str());
    let texts = texts.chain(said.around.code.as_ref().map(|b| b.text.as_str()));
    let mut names: Vec<&str> = Vec::new();
    for name in texts.flat_map(|t| CONSTANT.find_iter(t)).map(|m| m.as_str()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    let paths = said.files();
    let set = names.iter().filter_map(|name| {
        paths.iter().find_map(|path| {
            let lines = files.lines(path);
            let i = value_line(lines, name)?;
            Some(Key { path: path.clone(), line: i + 1, code: check::cut(&lines[i], CHECK_CHARS) })
        })
    });
    set.filter(|k| !said.shows(k)).take(VALUES_MAX).collect()
}

/// Every call with the conditions before it.
fn conditions(said: &Said, files: &mut Files) -> Vec<Key> {
    let mut out: Vec<Key> = Vec::new();
    for call in &said.around.callers {
        let lines = files.lines(&call.path);
        let own = (call.line, check::cut(&lines[call.line - 1], CHECK_CHARS));
        for (line, code) in checks(lines, call.line - 1).into_iter().chain([own]) {
            let key = Key { path: call.path.clone(), line, code };
            if !out.contains(&key) && !said.shows(&key) {
                out.push(key);
            }
        }
    }
    out
}

/// Adds the code of the first place, its callers and, when the question asks for a condition, what decides about
/// them. `map` answers a name like `wisply code <name>` does, or not at all.
pub fn add(said: &mut Said, question: &str, root: &Path, map: impl Fn(&str) -> Option<String>) {
    let Some(first) = said.places.first().cloned() else { return };
    let mut files = Files { root, read: HashMap::new() };
    let lines = files.lines(&first.path);
    if first.end > lines.len() {
        return;
    }
    said.around.code = block(&first, lines);
    let mut calls = calls(&first, &mut files, map);
    if calls.len() <= CALLERS_MAX {
        said.around.callers_left = calls.len().saturating_sub(CALLERS_SHOWN);
        calls.truncate(CALLERS_SHOWN);
        said.around.callers = calls;
    }
    let mut keys = std::mem::take(&mut said.keys);
    if asks_when(question) {
        said.around.checks = conditions(said, &mut files);
        keys.splice(0..0, values(said, &mut files));
    }
    for key in keys {
        let twice = said.keys.iter().any(|k| k.path == key.path && k.line == key.line);
        if !twice && !said.shows(&key) && said.keys.len() < check::KEYS_MAX {
            said.keys.push(key);
        }
    }
}
