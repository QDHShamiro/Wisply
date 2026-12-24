//! The helper's answer as checked places: paths made relative to the project, every file must exist inside
//! it, every key line must be in its file (near the line the helper named, or once anywhere in the file),
//! and whatever fails is dropped and counted instead of shown.

use std::cell::OnceCell;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

use super::around::Around;
use super::search::Search;

pub const PLACES_MAX: usize = 6;
pub const KEYS_MAX: usize = 8;
/// The whole reply, footer included, stays under this; only the code of the first place comes on top.
pub const OUT_CHARS: usize = 2500;
const ANSWER_CHARS: usize = 500;
const WHAT_CHARS: usize = 100;
const CODE_CHARS: usize = 180;
const MISSING_CHARS: usize = 300;
/// Left out places that are still named, the rest only counts.
const MORE_NAMED: usize = 6;
/// How far a key line may sit from the line the helper named.
const NEAR: usize = 2;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Place {
    pub path: String,
    pub start: usize,
    pub end: usize,
    pub what: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Key {
    pub path: String,
    pub line: usize,
    pub code: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Said {
    pub answer: String,
    pub places: Vec<Place>,
    pub keys: Vec<Key>,
    pub missing: String,
    /// Places and key lines that did not hold up against the files.
    pub dropped: usize,
    /// Places over `PLACES_MAX`, as `path:lines`.
    pub more: Vec<String>,
    pub around: Around,
}

impl Said {
    /// Worth keeping: it names places and says nothing is missing.
    pub fn whole(&self) -> bool {
        !self.places.is_empty() && self.missing.is_empty()
    }

    /// Every file the answer names, once each.
    pub fn files(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let lines = self.keys.iter().chain(&self.around.callers).map(|k| &k.path);
        for path in self.places.iter().map(|p| &p.path).chain(lines) {
            if !out.contains(path) {
                out.push(path.clone());
            }
        }
        out
    }

    /// The code or the conditions of the reply hold this line already.
    pub fn shows(&self, key: &Key) -> bool {
        let code = self.around.code.as_ref();
        code.is_some_and(|b| b.path == key.path && (b.start..=b.end).contains(&key.line))
            || self.around.checks.iter().any(|k| k.path == key.path && k.line == key.line)
    }
}

pub fn cut(text: &str, max: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= max {
        return text.to_string();
    }
    let mut out: String = text.chars().take(max.saturating_sub(3)).collect();
    out.push_str("...");
    out
}

/// A line without list marks, bold stars and heading hashes.
fn bare(line: &str) -> &str {
    let mut text = line.trim();
    loop {
        let next = text.trim_start_matches(['*', '#', '>']).trim_start();
        let next = next.strip_prefix("- ").unwrap_or(next).trim_start();
        if next == text {
            return text;
        }
        text = next;
    }
}

fn header(line: &str) -> Option<(&'static str, String)> {
    let line = bare(line);
    for (name, word) in [("answer", "ANSWER"), ("places", "PLACES"), ("keys", "KEY LINES"), ("missing", "MISSING")] {
        let Some(head) = line.get(..word.len()) else { continue };
        if !head.eq_ignore_ascii_case(word) {
            continue;
        }
        let rest = line[word.len()..].trim_start_matches('*').trim_start();
        if let Some(rest) = rest.strip_prefix(':') {
            return Some((name, rest.trim_start_matches('*').trim().to_string()));
        }
    }
    None
}

/// `none`, `-`, `none (a note)` and the like say that nothing is missing; `none of the callers` does not.
fn nothing(text: &str) -> bool {
    let low = text.trim().trim_start_matches(['(', '-', '*', '_']).trim_start().to_lowercase();
    let word: String = low.chars().take_while(|c| c.is_alphanumeric() || *c == '/').collect();
    let rest = low[word.len()..].trim_start();
    let empty = ["", "none", "nothing", "n/a", "na", "nichts", "keine", "no"].contains(&word.as_str());
    empty && (rest.is_empty() || rest.starts_with(['(', ')', '.', ',', ';', ':', '-', '*', '_', '\u{2014}']))
}

/// The project-relative form of a path the helper wrote, if it stays inside the project.
fn inside(raw: &str, root: &Path) -> Option<String> {
    let mut path = raw.trim().trim_matches(['`', '"', '\'', '*']).replace('\\', "/");
    let base = root.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_string();
    let msys = base
        .split_once(":/")
        .filter(|(drive, _)| drive.len() == 1)
        .map(|(drive, rest)| format!("/{}/{rest}", drive.to_lowercase()));
    for prefix in std::iter::once(&base).chain(msys.as_ref()) {
        let head = path.get(..prefix.len()).filter(|h| h.eq_ignore_ascii_case(prefix));
        if head.is_some() && path[prefix.len()..].starts_with('/') {
            path = path[prefix.len() + 1..].to_string();
            break;
        }
    }
    while let Some(rest) = path.strip_prefix("./") {
        path = rest.to_string();
    }
    let outside = path.is_empty()
        || path.starts_with('/')
        || path.contains(':')
        || path.split('/').any(|part| part == "..")
        || Path::new(&path).is_absolute();
    (!outside).then_some(path)
}

/// The same for a file that exists.
pub fn rel(raw: &str, root: &Path) -> Option<String> {
    inside(raw, root).filter(|path| root.join(path).is_file())
}

/// A path the helper shortened (`scout/check.rs`), when exactly one project file ends with it, or exactly one of those
/// the helper has seen.
fn by_end(raw: &str, root: &Path, files: &[String], search: Option<&Search>) -> Option<String> {
    let end = format!("/{}", inside(raw, root)?);
    let only = |hits: &[&String]| if let [hit] = hits { Some((*hit).clone()) } else { None };
    let mut hits: Vec<&String> = files.iter().filter(|f| f.ends_with(&end) && root.join(f).is_file()).collect();
    only(&hits).or_else(|| {
        hits.retain(|hit| search.is_some_and(|search| search.shown(hit)));
        only(&hits)
    })
}

/// The code files of the project; none outside one, where the folder can be a whole drive.
fn project_files(root: &Path) -> Vec<String> {
    wisply_memory::root_of(root).map(|_| wisply_code::listing(root)).unwrap_or_default()
}

pub fn lines_of(root: &Path, path: &str) -> Option<Vec<String>> {
    let raw = fs::read(root.join(path)).ok()?;
    Some(String::from_utf8_lossy(&raw).lines().map(str::to_string).collect())
}

/// `path:12-30  what` or `path:12  what`.
fn place(line: &str) -> Option<(String, usize, usize, String)> {
    let text = bare(line);
    let (head, what) = match text.find(char::is_whitespace) {
        Some(at) => (&text[..at], text[at..].trim()),
        None => (text, ""),
    };
    let head = head.trim_matches('`');
    let (path, lines) = head.rsplit_once(':')?;
    let (a, b) = lines.split_once('-').unwrap_or((lines, lines));
    let (start, end) = (a.trim().parse::<usize>().ok()?, b.trim().parse::<usize>().ok()?);
    let what = what.trim_start_matches(['-', ':', '—']).trim();
    Some((path.to_string(), start, end, what.to_string()))
}

/// `path:15: code`, also `path:15 code`, and `path:15` alone from a helper that saw numbered lines.
fn key(line: &str) -> Option<(String, usize, String)> {
    let text = bare(line).trim_start_matches('`');
    let mut from = 0;
    while let Some(at) = text[from..].find(':').map(|i| i + from) {
        let digits: String = text[at + 1..].chars().take_while(char::is_ascii_digit).collect();
        let after = &text[at + 1 + digits.len()..];
        // Of a range only its first line counts, whatever is said about it.
        let range = after.strip_prefix('-').is_some_and(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
        let after = if range { "" } else { after };
        let parted = after.is_empty() || after.starts_with([':', '`']) || after.starts_with(char::is_whitespace);
        if !digits.is_empty() && parted {
            let path = text[..at].trim_matches('`').to_string();
            let code = after.trim_start_matches(':').trim().trim_matches('`').trim();
            return Some((path, digits.parse().ok()?, code.to_string()));
        }
        from = at + 1;
    }
    None
}

/// `12, 40` from a helper that names only the lines of its places.
fn numbers(line: &str) -> Option<Vec<usize>> {
    let parts = bare(line).split([',', ';', ' ', '`', '[', ']']).filter(|part| !part.is_empty());
    let all: Option<Vec<usize>> = parts.map(|part| part.split('-').next()?.parse().ok()).collect();
    all.filter(|all| !all.is_empty())
}

/// The file of such a line: that of the first place, or of the only other one whose range holds it.
fn holder(places: &[Place], line: usize) -> Option<String> {
    let mut holding = places.iter().enumerate().filter(|(_, p)| (p.start..=p.end).contains(&line));
    let (at, place) = holding.next()?;
    (at == 0 || holding.next().is_none()).then(|| place.path.clone())
}

/// The line a number names, when there is something on it.
fn filled(lines: &[String], at: usize) -> Option<usize> {
    let i = at.checked_sub(1)?;
    lines.get(i).filter(|l| !l.trim().is_empty()).map(|_| i)
}

/// The answer as the helper wrote it, before any file is looked at. Text without any of the headers is
/// kept whole as the answer, so a helper that ignored the shape still says something.
pub fn parse(text: &str) -> (Said, Vec<String>, Vec<String>) {
    let mut said = Said::default();
    let (mut places, mut keys) = (Vec::new(), Vec::new());
    let mut part = "";
    let mut shaped = false;
    for line in text.lines() {
        if line.trim().is_empty() || line.trim() == "```" || line.trim().starts_with("```") {
            continue;
        }
        if let Some((name, rest)) = header(line) {
            part = name;
            shaped = true;
            match name {
                "answer" => said.answer = rest,
                "missing" => said.missing = rest,
                "places" if !rest.is_empty() => places.push(rest),
                "keys" if !rest.is_empty() => keys.push(rest),
                _ => {}
            }
            continue;
        }
        match part {
            "answer" => {
                said.answer.push(' ');
                said.answer.push_str(line.trim());
            }
            "missing" => {
                said.missing.push(' ');
                said.missing.push_str(line.trim());
            }
            "places" => places.push(line.to_string()),
            "keys" => keys.push(line.to_string()),
            _ => {}
        }
    }
    said.answer = if shaped { said.answer.trim().to_string() } else { norm(text) };
    said.missing = if nothing(&said.missing) { String::new() } else { said.missing.trim().to_string() };
    (said, places, keys)
}

fn norm(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// The line the helper quoted, as an index into `lines`: near the named line first, else the one place in
/// the file where it stands. A quote that ends in `...` only has to start the line.
pub fn find_line(lines: &[String], said: usize, code: &str) -> Option<usize> {
    let want = norm(code.trim_end_matches('…').trim_end_matches("..."));
    if want.len() < 3 {
        return None;
    }
    let cut = want.len() != norm(code).len();
    let fits = |i: usize| {
        let have = norm(&lines[i]);
        have == want || (cut && have.starts_with(&want))
    };
    let named = said.saturating_sub(1);
    let near = (0..=NEAR).flat_map(|d| [named.checked_sub(d), named.checked_add(d)]).flatten();
    if let Some(i) = near.filter(|i| *i < lines.len()).find(|i| fits(*i)) {
        return Some(i);
    }
    let mut all = (0..lines.len()).filter(|i| fits(*i));
    let first = all.next()?;
    all.next().is_none().then_some(first)
}

/// Checks the parsed places and key lines against the files under `root`.
pub fn verify(text: &str, root: &Path, search: Option<&Search>) -> Said {
    let (mut said, places, keys) = parse(text);
    let mut files: HashMap<String, Option<Vec<String>>> = HashMap::new();
    let mut read = |path: &str| -> Option<Vec<String>> {
        files.entry(path.to_string()).or_insert_with(|| lines_of(root, path)).clone()
    };
    let all: OnceCell<Vec<String>> = OnceCell::new();
    let files = || search.map_or_else(|| project_files(root), |search| search.files.clone());
    let locate = |raw: &str| rel(raw, root).or_else(|| by_end(raw, root, all.get_or_init(files), search));
    for line in places {
        let Some((raw, start, end, what)) = place(&line) else { continue };
        let checked = locate(&raw).and_then(|path| {
            let count = read(&path)?.len();
            let start = start.max(1);
            (start <= count).then(|| Place {
                path,
                start,
                end: end.max(start).min(count),
                what: cut(&what, WHAT_CHARS),
            })
        });
        match checked {
            Some(p) if said.places.iter().any(|o| o.path == p.path && o.start == p.start && o.end == p.end) => {}
            Some(p) if said.places.len() < PLACES_MAX => said.places.push(p),
            Some(p) if !said.more.contains(&at(&p)) => said.more.push(at(&p)),
            Some(_) => {}
            None => said.dropped += 1,
        }
    }
    let mut named: Vec<(Option<String>, usize, String)> = Vec::new();
    for line in keys {
        match numbers(&line) {
            Some(all) => named.extend(all.into_iter().map(|n| (holder(&said.places, n), n, String::new()))),
            None => named.extend(key(&line).map(|(raw, at, code)| (Some(raw), at, code))),
        }
    }
    for (raw, at, code) in named {
        let checked = raw.and_then(|raw| locate(&raw)).and_then(|path| {
            let lines = read(&path)?;
            let i = if code.is_empty() { filled(&lines, at)? } else { find_line(&lines, at, &code)? };
            Some(Key { path, line: i + 1, code: cut(&lines[i], CODE_CHARS) })
        });
        match checked {
            Some(k)
                if said.keys.len() < KEYS_MAX && !said.keys.iter().any(|o| o.path == k.path && o.line == k.line) =>
            {
                said.keys.push(k);
            }
            Some(_) => {}
            None => said.dropped += 1,
        }
    }
    said
}

fn span(path: &str, start: usize, end: usize) -> String {
    if end > start { format!("{path}:{start}-{end}") } else { format!("{path}:{start}") }
}

fn at(p: &Place) -> String {
    span(&p.path, p.start, p.end)
}

fn place_line(p: &Place) -> String {
    if p.what.is_empty() { at(p) } else { format!("{}  {}", at(p), p.what) }
}

fn key_line(k: &Key) -> String {
    format!("{}:{}: {}", k.path, k.line, k.code)
}

/// `+2 more places: a.rs:3-9, b.rs:12` for the places that are not listed.
fn more_line(left: &[String]) -> Option<String> {
    let places = if left.len() == 1 { "place" } else { "places" };
    let named = left.iter().take(MORE_NAMED).cloned().collect::<Vec<_>>().join(", ");
    (!left.is_empty()).then(|| format!("+{} more {places}: {named}", left.len()))
}

/// `CALLED FROM: a.rs:12 in run, b.rs:3 in main, c.rs:40 in stop, +2 more`.
fn callers_line(around: &Around) -> Option<String> {
    let who = |k: &Key| if k.code.is_empty() { String::new() } else { format!(" in {}", k.code) };
    let mut named: Vec<String> = around.callers.iter().map(|k| format!("{}:{}{}", k.path, k.line, who(k))).collect();
    if around.callers_left > 0 {
        named.push(format!("+{} more", around.callers_left));
    }
    (!named.is_empty()).then(|| format!("CALLED FROM: {}", named.join(", ")))
}

/// One short line per place, for the memory note.
pub fn places_text(said: &Said, max: usize) -> String {
    said.places.iter().take(max).map(place_line).collect::<Vec<_>>().join("; ")
}

/// A heading with the first `n` lines, nothing for none.
fn part(name: &str, lines: &[String], n: usize) -> Vec<String> {
    if n == 0 { Vec::new() } else { std::iter::once(name.to_string()).chain(lines[..n].iter().cloned()).collect() }
}

/// The reply in the fixed shape, under `OUT_CHARS` together with `footer` but without the code block.
pub fn render(said: &Said, footer: &str) -> String {
    let places: Vec<String> = said.places.iter().map(place_line).collect();
    let checks: Vec<String> = said.around.checks.iter().map(key_line).collect();
    let keys: Vec<String> = said.keys.iter().map(key_line).collect();
    let code = said.around.code.as_ref().map(|b| format!("CODE {}:\n{}", span(&b.path, b.start, b.end), b.text));
    let build = |np: usize, nc: usize, nk: usize, code: Option<String>| {
        let left: Vec<String> = said.places[np..].iter().map(at).chain(said.more.iter().cloned()).collect();
        let mut out = vec![format!("ANSWER: {}", cut(&said.answer, ANSWER_CHARS))];
        out.extend(part("PLACES:", &places, np));
        out.extend(more_line(&left));
        out.extend(code);
        out.extend(callers_line(&said.around));
        out.extend(part("CONDITIONS THERE:", &checks, nc));
        out.extend(part("KEY LINES:", &keys, nk));
        if !said.missing.is_empty() {
            out.push(format!("MISSING: {}", cut(&said.missing, MISSING_CHARS)));
        }
        if !footer.is_empty() {
            out.push(footer.to_string());
        }
        out.join("\n")
    };
    let (mut np, mut nc, mut nk) = (places.len(), checks.len(), keys.len());
    while build(np, nc, nk, None).chars().count() > OUT_CHARS {
        match (np, nc, nk) {
            (_, _, 1..) => nk -= 1,
            (2.., ..) => np -= 1,
            (_, 1.., _) => nc -= 1,
            _ => break,
        }
    }
    build(np, nc, nk, code)
}
