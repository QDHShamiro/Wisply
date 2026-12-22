//! The function around a line, read from the indentation alone, so it works in every language without a parser.

use std::sync::LazyLock;

use regex::Regex;

/// How far a comment may stand above what it describes.
const COMMENT_LINES: usize = 14;
/// Comments and attributes above a function that belong to it.
const ABOVE: usize = 6;
/// A piece of code outside of functions: so many lines before and after the hit, up to an empty line.
const PIECE: (usize, usize) = (8, 12);

const MODIFIERS: &str = concat!(
    r#"(?:(?:pub(?:\([a-z: ]+\))?|export|default|declare|async|unsafe|static|public|private|protected|internal|"#,
    r#"final|abstract|override|virtual|sealed|partial|open|inline|data|suspend|companion|synchronized|local|"#,
    r#"extern(?: "C")?)\s+)*"#
);

/// A line that defines something with a body or a name others use.
static DEFINES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(
        r"^\s*{MODIFIERS}(?:(?:class|struct|enum|trait|impl|interface|mod|namespace|type|object|record|module)\b|macro_rules!)"
    ))
    .expect("definition pattern")
});
/// `fn`, `def`, `function` and the like after their modifiers.
static KEYWORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(&format!(r"^\s*{MODIFIERS}(?:const\s+(?:async\s+|unsafe\s+)*)?(?:fn|def|function\*?|func|fun)\b"))
        .expect("function pattern")
});
/// `const name = (a) => {` and `name: async (a) => {`.
static ASSIGNED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^\s*(?:(?:export\s+)?(?:default\s+)?(?:const|let|var)\s+\w+[^=]*=|(?:module\.)?exports\.\w+\s*=|",
        r#"["']?[\w$-]+["']?\s*:)\s*(?:async\s*)?(?:function\b|\(\s*$|\([^)]*\)[^=;]*=>|\w+\s*=>)"#
    ))
    .expect("assigned function pattern")
});
/// `int name(int a) {`, `void Foo::name(` and `name(a, b) {`: the languages without a word for functions.
static TYPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^\s*((?:[\w$]+(?:::|\.)?)+(?:<[^()]*>)?[\[\]*&?]*)",
        r"(?:\s+[\w$<>\[\],.:*&?]+)*?\s+[*&]*(?:[\w$]+::)*~?[\w$]+\s*\([^;=]*$",
        r"|^\s*(?:(?:static|async|get|set)\s+)*[*#]?([\w$]+)\s*\([^;=]*\)\s*\{\s*$"
    ))
    .expect("typed function pattern")
});
/// The name after `fn`, `def` and the like, or after words like `public static`.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"^\s*(?:[\w"]+(?:\([^)]*\))?\s+)*(?:fn|def|function\*?|func|fun)\s+(?:\([^)]*\)\s*|<[^>]*>\s*)?"#,
        r"(?:[\w<>?]+[.:])?(\w+)\s*(?:[(<\[:=]|$)",
        r"|^\s*(?:(?:public|private|protected|internal|static|final|abstract|synchronized|override|async)\s+)+",
        r"(?:[\w<>\[\],.?]+\s+)*(\w+)\s*\("
    ))
    .expect("function pattern")
});
/// Words that start a statement, never a function.
const STATEMENTS: &str = "return if else elif unless until for foreach while switch match case catch new throw throws \
                          await yield go defer assert not and or in print raise del delete using with let do break \
                          where impl dyn use pub synchronized lock";
/// `const NAME = 3`, `static final int NAME = 3`, `NAME: u32 = 3`, `#define NAME 3`.
static VALUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"^\s*(?:#\s*define\s+([A-Z][A-Z0-9_]{2,})\b|(?:(?:pub(?:\([a-z: ]+\))?|export|public|private|protected|",
        r"internal|static|final|const|readonly|constexpr|let|var|val|local)\s+)*(?:[\w<>\[\],.?]+\s+)?",
        r"[*&]?([A-Z][A-Z0-9_]{2,})\b\s*(?::[^=]+)?=(?:[^=>]|$))"
    ))
    .expect("constant pattern")
});

/// Lines `start` to `end` counted from 0, both included. `head` is the line that names the function, nothing for
/// code outside of one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Span {
    pub start: usize,
    pub end: usize,
    pub head: Option<usize>,
}

pub fn indent(line: &str) -> usize {
    line.len() - line.trim_start().len()
}

pub fn is_function(line: &str) -> bool {
    if KEYWORD.is_match(line) || ASSIGNED.is_match(line) {
        return true;
    }
    let Some(caps) = TYPED.captures(line) else { return false };
    let first = caps.get(1).or_else(|| caps.get(2)).map_or("", |m| m.as_str());
    !starts(first)
}

/// The word starts a statement.
pub fn starts(word: &str) -> bool {
    STATEMENTS.split(' ').any(|w| w == word)
}

/// The name of the function whose first line this is.
pub fn name(line: &str) -> Option<&str> {
    if let Some(caps) = NAMED.captures(line) {
        return caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str());
    }
    if !is_function(line) {
        return None;
    }
    let before = if ASSIGNED.is_match(line) { line.split(['=', ':']).next()? } else { line.split('(').next()? };
    let other = |c: char| !c.is_alphanumeric() && !"_$".contains(c);
    before.trim_end_matches(other).rsplit(other).next().filter(|name| !name.is_empty())
}

/// The line opens a type or a module.
pub fn opens(line: &str) -> bool {
    DEFINES.is_match(line)
}

/// The name of the constant this line sets.
pub fn constant(line: &str) -> Option<&str> {
    let caps = VALUE.captures(line)?;
    caps.get(1).or_else(|| caps.get(2)).map(|m| m.as_str())
}

/// The line is worth a place in an outline.
pub fn defines(line: &str) -> bool {
    DEFINES.is_match(line) || is_function(line) || constant(line).is_some()
}

pub fn is_comment(line: &str) -> bool {
    let text = line.trim_start();
    text.starts_with(['#', '*', '@']) || text.starts_with("//") || text.starts_with("/*")
}

/// The function whose lines hold line `at`, or the piece of code around it.
pub fn around(lines: &[String], at: usize) -> Span {
    let at = described(lines, at);
    let head = if is_function(&lines[at]) { Some(at) } else { enclosing(lines, at) };
    match head {
        Some(head) => function(lines, head),
        None => piece(lines, at),
    }
}

/// For a comment the definition below it, else the line itself.
fn described(lines: &[String], at: usize) -> usize {
    let comment = is_comment(&lines[at]) || lines[at].trim_start().starts_with("\"\"\"");
    if !comment || lines[at].trim_start().starts_with("#include") {
        return at;
    }
    let below = (at..lines.len()).take(COMMENT_LINES + 1).find(|i| *i > at && !is_comment(&lines[*i]));
    below.filter(|i| defines(&lines[*i])).unwrap_or(at)
}

/// The nearest function that holds line `at`; nothing when a type or a module comes first.
fn enclosing(lines: &[String], at: usize) -> Option<usize> {
    let mut depth = if lines[at].trim().is_empty() { usize::MAX } else { indent(&lines[at]) };
    for i in (0..at).rev() {
        let text = lines[i].trim_start();
        let outer = !text.is_empty() && indent(&lines[i]) < depth;
        if !outer || text.starts_with(['{', ')', '}', '#', '*']) || text.starts_with("where") || text.starts_with("//")
        {
            continue;
        }
        depth = indent(&lines[i]);
        if is_function(&lines[i]) {
            return Some(i);
        }
        if depth == 0 || DEFINES.is_match(&lines[i]) {
            return None;
        }
    }
    None
}

fn function(lines: &[String], head: usize) -> Span {
    let base = indent(&lines[head]);
    let mut end = head;
    for (i, line) in lines.iter().enumerate().skip(head + 1) {
        let text = line.trim();
        if text.is_empty() {
            continue;
        }
        let goes_on = [")", "{", "]", "where", "->"].iter().any(|s| text.starts_with(s));
        if indent(line) <= base && !goes_on {
            if text.starts_with('}') || text == "end" {
                end = i;
            }
            break;
        }
        end = i;
    }
    let start = (head.saturating_sub(ABOVE)..head).rev().take_while(|i| is_comment(&lines[*i])).last().unwrap_or(head);
    Span { start, end, head: Some(head) }
}

fn piece(lines: &[String], at: usize) -> Span {
    let filled = |i: &usize| !lines[*i].trim().is_empty();
    let start = (at.saturating_sub(PIECE.0)..at).rev().take_while(filled).last().unwrap_or(at);
    let end = (at + 1..lines.len()).take(PIECE.1).take_while(filled).last().unwrap_or(at);
    Span { start, end, head: None }
}
