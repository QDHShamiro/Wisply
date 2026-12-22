//! The lines that define a function and the lines that call it, read from the text of the files. The code map knows
//! them from its syntax trees, but it reads a large folder for seconds, and the caller would wait for them.

use std::sync::LazyLock;

use regex::Regex;

use super::{Search, TEST, block, is_code, lines_of};

/// What follows a name where it is called: `(`, `::<T>(`, `<T>(` or `!(`.
static CALLED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(?:(?:::)?<[^()]*>)?\s*\(|^!\s*[(\[{]").expect("call pattern"));
/// `int name(int a);` and the like: a promise of a function that stands somewhere else.
static PROMISED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*(\w+)(?:[\s*&]+[\w$<>\[\],.:*&?]+)*\s*\([^()]*\)[\w\s]*;\s*$").expect("declaration pattern")
});
/// The type or module a line opens, and the type of a method in Go.
static OWNER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^\s*func\s+\(\s*\w*\s*\*?(\w+)|\bimpl\b(?:<[^{]*?>)?\s+(?:[^{]*?\s+for\s+)?(?:\w+::)*(\w+)|",
        r"\b(?:class|struct|enum|trait|interface|object|record|module|mod|namespace|type)\s+(\w+)"
    ))
    .expect("owner pattern")
});

static TESTED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*#\[cfg\((?:.*(?:\b(?:all|any)\(|,)\s*)?test\s*[,)]").expect("test attribute pattern")
});

/// A line that uses a name, and the function or type it stands in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub path: String,
    pub line: usize,
    pub inside: String,
}

#[derive(Debug, Default)]
pub struct Uses {
    pub defs: Vec<Line>,
    pub calls: Vec<Line>,
}

/// The text behind `name` wherever it stands as a whole word.
fn behind<'a>(line: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(name).filter_map(move |(at, _)| {
        let rest = &line[at + name.len()..];
        (!line[..at].ends_with(word) && !rest.starts_with(word)).then_some(rest)
    })
}

fn owner(lines: &[String], at: usize) -> String {
    let named = |line: &str| {
        let caps = OWNER.captures(line)?;
        caps.iter().skip(1).flatten().next().map(|m| m.as_str().to_string())
    };
    if lines[at].trim_start().starts_with("func (") {
        return named(&lines[at]).unwrap_or_default();
    }
    let mut depth = block::indent(&lines[at]);
    for line in lines[..at].iter().rev().filter(|l| !l.trim().is_empty()) {
        if block::indent(line) < depth {
            depth = block::indent(line);
            if block::opens(line) {
                return named(line).unwrap_or_default();
            }
        }
    }
    String::new()
}

/// The lines of a Rust file that only its tests have.
fn tested(lines: &[String]) -> Vec<bool> {
    let mut out = vec![false; lines.len()];
    let mut from = 0;
    while let Some(at) = lines[from..].iter().position(|l| TESTED.is_match(l)).map(|i| from + i) {
        let depth = block::indent(&lines[at]);
        let opens = lines[at..].iter().find(|l| !l.trim_start().starts_with('#')).is_some_and(|l| l.ends_with('{'));
        let closed = |line: &String| block::indent(line) == depth && line.trim() == "}";
        let end = if opens { lines[at..].iter().position(closed).map_or(lines.len(), |i| at + i + 1) } else { at + 1 };
        out[at..end].fill(true);
        from = end;
    }
    out
}

fn uses_in(path: &str, text: &str, names: &[String]) -> Option<Vec<(usize, bool, Line)>> {
    if TEST.is_match(path) || !is_code(path) || !names.iter().any(|n| text.contains(n.as_str())) {
        return None;
    }
    let lines = lines_of(text);
    let tests = tested(&lines);
    let mut found = Vec::new();
    for (i, line) in lines.iter().enumerate().filter(|(i, l)| !tests[*i] && !block::is_comment(l)) {
        for (n, name) in names.iter().enumerate().filter(|(_, name)| behind(line, name).next().is_some()) {
            let at = |inside: String| Line { path: path.to_string(), line: i + 1, inside };
            let promised = || PROMISED.captures(line).is_some_and(|caps| caps[1] != **name && !block::starts(&caps[1]));
            if block::name(line) == Some(name.as_str()) {
                found.push((n, true, at(owner(&lines, i))));
            } else if behind(line, name).any(|rest| CALLED.is_match(rest)) && !promised() {
                let head = block::around(&lines, i).head.and_then(|head| block::name(&lines[head]));
                found.push((n, false, at(head.unwrap_or_default().to_string())));
            }
        }
    }
    Some(found)
}

impl Search {
    /// Where each of `names` is defined and called, tests left out.
    pub fn uses(&self, names: &[String]) -> Vec<Uses> {
        let mut out: Vec<Uses> = names.iter().map(|_| Uses::default()).collect();
        for (n, defined, line) in self.scan(|_, path, text| uses_in(path, text, names)).into_iter().flatten() {
            let list = if defined { &mut out[n].defs } else { &mut out[n].calls };
            list.push(line);
        }
        out
    }
}
