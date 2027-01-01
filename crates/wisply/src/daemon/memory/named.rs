//! What a request names, looked up before the AI starts: every line with a name from the code, the telling lines of a
//! long log, the fields of a data file, the text of a short source file. The AI asks for the same things first
//! otherwise, and each of its steps reads the whole chat again. In 14 small tasks, twice each, Haiku needed 1.8 steps
//! with it and 5.4 without, 77 % fewer tokens and half the time, and was right 28 of 28 times instead of 27.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::Instant;

use regex::Regex;
use serde_json::Value;
use wisply_code::Uses;
use wisply_memory::{oneline, scrub, scrub_code};

use super::super::grep::files::{near, posix, rel};
use crate::pyramid::words::question;

const FILES: usize = 3;
const NAMES: usize = 3;
/// A name with more lines than this is told as a number for each file.
const LINES: usize = 30;
const LINE_CHARS: usize = 100;
/// Characters shown before a name far back in a line.
const BEFORE: usize = 30;
const FILES_SHOWN: usize = 12;
/// A bigger project is not read through for a name, the answer would not be complete.
const PROJECT_FILES: usize = 6000;
const PROJECT_FILE_MOST: u64 = 400_000;
const WORKERS: usize = 4;
const FILE_MOST: u64 = 8_000_000;
/// Up to this size a log or a table is read faster than described.
const LOG_FROM: u64 = 8000;
const LOG_CHARS: usize = 3000;
const TABLE_FROM: u64 = 3000;
const FIELDS: usize = 12;
/// A field with so few different values gets each of them with how often it is there.
const VALUES: usize = 12;
const VALUE_CHARS: usize = 40;
/// Only for a question. Before a change the AI reads the file once more, in 18 runs that cost a fifth more.
const SOURCE_CHARS: u64 = 8000;
const CHARS_PER_TOKEN: u64 = 4;
const LOGS: [&str; 3] = ["log", "txt", "out"];
const TABLES: [&str; 2] = ["csv", "tsv"];

/// A file name with its folders, as far as one is written; in quotes it may hold spaces.
static FILE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["`]([^"`\n]{1,300}\.[A-Za-z]\w{0,5})["`]|((?:[A-Za-z]:)?[\w./\\-]*[\w-]\.[A-Za-z]\w{0,5})"#)
        .expect("file pattern")
});
/// Names only code has: with an underline or a capital in the middle, before brackets, or marked as code.
static NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b([A-Za-z]\w*?_\w+|[a-z]+[A-Z]\w+)\b|\b([A-Za-z_]\w{3,})\(\)|`([A-Za-z_]\w{3,})`")
        .expect("name pattern")
});
/// The values of such a field are nobody's business.
static PRIVATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("(?i)pass|secret|token|key|auth|mail|phone|iban").expect("field pattern"));

/// Asks what code gives for certain values. With the code beside such a question Sonnet guessed the answer from the name
/// of the function in 14 of 80 tries, whatever the hint next to it said, and in none of 16 when it read the file itself.
static GIVES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\W*(?:what|which|how\s+(?:much|many)|was|welche[srnm]?|wie\s*viele?)\b.*\b(?:returns?|gives?|outputs?|prints?|results?|yields?|comes?\s+out|ergibt|liefert|zurück|heraus|raus|ergebnis|ausgabe)\b",
    )
    .expect("result pattern")
});
static VALUES_NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)(?:^|[^\w.])\d|\b(?:for|with|when|if|given|für|bei|mit|wenn)\b").expect("value pattern")
});

/// The files and the names a request holds, and its other words.
#[derive(Debug, Default)]
pub(super) struct Asked {
    files: Vec<PathBuf>,
    names: Vec<String>,
    words: String,
    question: bool,
    /// The answer has to be worked out from the code, so the AI reads it itself.
    pub(super) worked_out: bool,
}

impl Asked {
    pub(super) fn of(prompt: &str, cwd: &Path, root: Option<&Path>) -> Asked {
        let mut asked = Asked::default();
        let mut words = String::with_capacity(prompt.len());
        let mut last = 0;
        for hit in FILE.captures_iter(prompt) {
            let Some(said) = hit.get(1).or_else(|| hit.get(2)) else { continue };
            let found = std::iter::once(cwd).chain(root).map(|dir| dir.join(said.as_str())).find(|p| p.is_file());
            if let Some(path) = found {
                words.push_str(&prompt[last..said.start()]);
                last = said.end();
                if asked.files.len() < FILES && !asked.files.contains(&path) {
                    asked.files.push(path);
                }
            }
        }
        words.push_str(&prompt[last..]);
        for hit in NAME.captures_iter(&words) {
            let name = hit.iter().skip(1).flatten().next().map(|m| m.as_str().to_string());
            if let Some(name) = name.filter(|n| asked.names.len() < NAMES && !asked.names.contains(n)) {
                asked.names.push(name);
            }
        }
        asked.question = question(prompt);
        asked.worked_out = asked.question && GIVES.is_match(&words) && VALUES_NAMED.is_match(&words);
        asked.words = words;
        asked
    }

    pub(super) fn nothing(&self) -> bool {
        self.files.is_empty() && self.names.is_empty()
    }

    pub(super) fn names_file(&self) -> bool {
        !self.files.is_empty()
    }
}

/// Tells everything that can be looked up until then, one thing after the other. What is not complete is left out.
/// A question about a name also gets the function around each use of it, as `within` knows it.
pub(super) fn look(
    asked: &Asked,
    cwd: &Path,
    root: Option<&Path>,
    until: Instant,
    within: impl Fn(&str) -> Uses,
    mut tell: impl FnMut(String),
) {
    for path in &asked.files {
        if Instant::now() >= until {
            return;
        }
        file(path, &rel(path, cwd).unwrap_or_else(|| posix(path)), asked).into_iter().for_each(&mut tell);
    }
    if let Some(root) = root.filter(|_| !asked.names.is_empty() && !asked.worked_out) {
        let from = if root == cwd { String::new() } else { format!("(paths from {})\n", root.display()) };
        let uses = |name: &str| if asked.question { within(name) } else { Uses::new() };
        lines_with(&asked.names, root, until, uses).into_iter().for_each(|text| tell(from.clone() + &text));
    }
}

type Hit = (usize, usize, String);

fn word_at(line: &str, name: &str) -> bool {
    let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    line.match_indices(name)
        .any(|(at, _)| !part(line[..at].chars().next_back()) && !part(line[at + name.len()..].chars().next()))
}

/// The start of a line, or the part around the name when that stands further back.
fn cut(line: &str, name: &str) -> String {
    let at = line.find(name).unwrap_or(0);
    if at + name.len() <= LINE_CHARS {
        return oneline(&scrub_code(line), LINE_CHARS);
    }
    let from = line[..at].char_indices().rev().nth(BEFORE).map_or(0, |(i, _)| i);
    format!("...{}", oneline(&scrub_code(&line[from..]), LINE_CHARS))
}

/// The text of a file, also one in an older encoding. Nothing for a picture or a program.
fn readable(raw: Vec<u8>) -> Option<String> {
    let wide = raw.starts_with(b"\xff\xfe") || raw.starts_with(b"\xfe\xff");
    if !wide && raw.contains(&0) {
        return None;
    }
    if wide {
        return Some(wisply_squeeze::decode(&raw));
    }
    Some(String::from_utf8(raw).unwrap_or_else(|e| wisply_squeeze::decode(e.as_bytes())))
}

/// Every line of the project that holds one of the names.
fn lines_with(names: &[String], root: &Path, until: Instant, uses: impl Fn(&str) -> Uses) -> Vec<String> {
    let files = near(root, PROJECT_FILES);
    if files.len() >= PROJECT_FILES {
        return Vec::new();
    }
    let found: Mutex<Vec<Vec<Hit>>> = Mutex::new(vec![Vec::new(); names.len()]);
    let (next, late, big) = (AtomicUsize::new(0), AtomicBool::new(false), AtomicBool::new(false));
    thread::scope(|scope| {
        for _ in 0..WORKERS {
            scope.spawn(|| {
                loop {
                    let at = next.fetch_add(1, Ordering::Relaxed);
                    let Some(file) = files.get(at) else { return };
                    if Instant::now() >= until {
                        late.store(true, Ordering::Relaxed);
                        return;
                    }
                    let path = root.join(file);
                    if fs::metadata(&path).is_ok_and(|m| m.len() > PROJECT_FILE_MOST) {
                        big.store(true, Ordering::Relaxed);
                        continue;
                    }
                    let Some(text) = fs::read(&path).ok().and_then(readable) else { continue };
                    for (i, name) in names.iter().enumerate().filter(|(_, name)| text.contains(name.as_str())) {
                        let hits = text.lines().enumerate().filter(|(_, line)| word_at(line, name));
                        let hits: Vec<Hit> = hits.map(|(n, line)| (at, n + 1, cut(line.trim(), name))).collect();
                        found.lock().unwrap_or_else(PoisonError::into_inner)[i].extend(hits);
                    }
                }
            });
        }
    });
    if late.into_inner() {
        return Vec::new();
    }
    let found = found.into_inner().unwrap_or_else(PoisonError::into_inner);
    let told = names.iter().zip(found).filter(|(_, hits)| !hits.is_empty());
    let whole = !big.into_inner();
    told.map(|(name, hits)| told_lines(name, hits, &files, whole, &uses)).collect()
}

fn told_lines(name: &str, mut hits: Vec<Hit>, files: &[String], whole: bool, uses: &impl Fn(&str) -> Uses) -> String {
    hits.sort_unstable();
    let mut of_file: Vec<(usize, usize)> = Vec::new();
    for (file, ..) in &hits {
        match of_file.last_mut().filter(|(last, _)| last == file) {
            Some((_, much)) => *much += 1,
            None => of_file.push((*file, 1)),
        }
    }
    if hits.len() <= LINES {
        let around = uses(name);
        let row = |(file, n, line): &Hit| {
            let path = &files[*file];
            match around.get(&(path.clone(), *n as i64)) {
                Some(function) => format!("{path}:{n} in {function}: {line}"),
                None => format!("{path}:{n} {line}"),
            }
        };
        let lines: Vec<String> = hits.iter().map(row).collect();
        return format!(
            "Every line with {name} ({} in {} files, {}):\n{}",
            hits.len(),
            of_file.len(),
            if whole { "complete" } else { "files over 400 KB left out" },
            lines.join("\n")
        );
    }
    let all = of_file.len();
    of_file.sort_by_key(|(file, much)| (std::cmp::Reverse(*much), *file));
    let most: Vec<String> =
        of_file.iter().take(FILES_SHOWN).map(|(file, much)| format!("{} {much}", files[*file])).collect();
    let rest = if all > FILES_SHOWN { format!(" and {} more files", all - FILES_SHOWN) } else { String::new() };
    format!("{name} is in {} lines of {all} files: {}{rest}", hits.len(), most.join(", "))
}

fn file(path: &Path, shown: &str, asked: &Asked) -> Option<String> {
    let size = fs::metadata(path).ok()?.len();
    if size > FILE_MOST {
        return None;
    }
    let end = path.extension()?.to_str()?.to_lowercase();
    let read = || fs::read(path).ok().map(|raw| wisply_squeeze::decode(&raw));
    if end == "json" && size >= TABLE_FROM {
        let (rows, inside) = records(serde_json::from_str(&read()?).ok()?)?;
        table(&rows, shown, size, &inside)
    } else if TABLES.contains(&end.as_str()) && size >= TABLE_FROM {
        table(&separated(&read()?), shown, size, "")
    } else if LOGS.contains(&end.as_str()) && size >= LOG_FROM {
        log(&read()?, shown, size, &asked.words)
    } else if asked.question && !asked.worked_out && size <= SOURCE_CHARS && wisply_code::is_code(shown) {
        Some(format!("{shown}, as it is now:\n{}", scrub_code(read()?.trim_end())))
    } else {
        None
    }
}

fn log(text: &str, shown: &str, size: u64, words: &str) -> Option<String> {
    let short = wisply_squeeze::squeeze(text)?;
    let body = wisply_squeeze::focus(&short.body, words, LOG_CHARS).map_or(short.body, |f| f.body);
    let mut chars = 0;
    let lines: Vec<&str> = body
        .lines()
        .take_while(|line| {
            chars += line.len() + 1;
            chars <= LOG_CHARS * wisply_squeeze::FOCUS_FROM
        })
        .collect();
    Some(format!(
        "{shown}: {} lines, about {} tokens, do not read it whole. The lines that matter:\n{}",
        short.lines_in,
        size / CHARS_PER_TOKEN,
        scrub(&lines.join("\n"))
    ))
}

type Row = Vec<(String, Value)>;

/// The objects of a list, or of the only list inside an object, with its name.
fn records(all: Value) -> Option<(Vec<Row>, String)> {
    let (list, inside) = match all {
        Value::Array(list) => (list, String::new()),
        Value::Object(map) => {
            let mut lists = map.into_iter().filter(|(_, v)| v.as_array().is_some_and(|a| a.len() > 1));
            let (name, list) = lists.next().filter(|_| lists.next().is_none())?;
            let Value::Array(list) = list else { return None };
            (list, format!(" in \"{name}\""))
        }
        _ => return None,
    };
    let rows: Vec<Row> = list
        .into_iter()
        .map(|row| if let Value::Object(map) = row { map.into_iter().collect() } else { Vec::new() })
        .collect();
    rows.first().is_some_and(|row| !row.is_empty()).then_some((rows, inside))
}

/// The rows of a table with its first line as names. The separator is the one the first line holds most.
fn separated(text: &str) -> Vec<Row> {
    let first = text.lines().next().unwrap_or_default();
    let sep = [',', ';', '\t'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(',');
    let (mut rows, mut row, mut cell, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            c if c == sep && !quoted => row.push(std::mem::take(&mut cell)),
            '\n' if !quoted => {
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
            }
            '\r' if !quoted => {}
            c => cell.push(c),
        }
    }
    if !cell.is_empty() || !row.is_empty() {
        row.push(cell);
        rows.push(row);
    }
    let mut rows = rows.into_iter();
    let Some(names) = rows.next() else { return Vec::new() };
    rows.filter(|row| row.len() > 1 || row.first().is_some_and(|c| !c.is_empty()))
        .map(|row| names.iter().cloned().zip(row.into_iter().map(Value::String)).collect())
        .collect()
}

fn plain(value: &Value) -> String {
    match value {
        Value::String(s) => oneline(s, VALUE_CHARS),
        Value::Object(map) => format!("{{{}}}", oneline(&map.keys().cloned().collect::<Vec<_>>().join(", "), 80)),
        Value::Array(_) => "a list".into(),
        other => other.to_string(),
    }
}

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| value.as_str()?.trim().parse().ok()).filter(|n| n.is_finite())
}

fn field(name: &str, rows: &[Row]) -> String {
    let values: Vec<&Value> = rows.iter().filter_map(|row| row.iter().find(|(n, _)| n == name)).map(|f| &f.1).collect();
    let gaps =
        if values.len() < rows.len() { format!(" (missing {}x)", rows.len() - values.len()) } else { String::new() };
    if PRIVATE.is_match(name) {
        return format!("{name}: text{gaps}");
    }
    let mut much: HashMap<String, usize> = HashMap::new();
    for value in &values {
        if much.len() > VALUES {
            break;
        }
        *much.entry(plain(value)).or_default() += 1;
    }
    if much.len() <= VALUES {
        let mut much: Vec<(String, usize)> = much.into_iter().collect();
        much.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let each: Vec<String> = much.into_iter().map(|(value, n)| format!("{value} ({n}x)")).collect();
        return format!("{name}: {}{gaps}", each.join(" | "));
    }
    let numbers: Vec<f64> = values.iter().filter_map(|v| number(v)).collect();
    if numbers.len() == values.len() {
        let (low, high) = numbers.iter().fold((f64::MAX, f64::MIN), |(l, h), n| (l.min(*n), h.max(*n)));
        return format!("{name}: number, {low} to {high}{gaps}");
    }
    let different = values.iter().map(|v| v.to_string()).collect::<HashSet<_>>().len();
    format!("{name}: {} ... ({different} different){gaps}", plain(values[0]))
}

/// What the fields of a table hold, so that one script can count in it.
fn table(rows: &[Row], shown: &str, size: u64, inside: &str) -> Option<String> {
    // A field that only some rows have, like an error, is easily the one the request is about.
    let mut seen = HashSet::new();
    let names: Vec<&str> = rows.iter().flatten().map(|(name, _)| name.as_str()).filter(|n| seen.insert(*n)).collect();
    if names.is_empty() {
        return None;
    }
    let fields: Vec<String> = names.iter().take(FIELDS).map(|name| field(name, rows)).collect();
    let rest = if names.len() > FIELDS { format!("; {} more fields", names.len() - FIELDS) } else { String::new() };
    Some(format!(
        "{shown}: {} rows{inside}, about {} tokens, do not read it whole, count or add up with one script. Fields: {}{rest}",
        rows.len(),
        size / CHARS_PER_TOKEN,
        scrub(&fields.join("; "))
    ))
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn folder(tag: &str, files: &[(&str, String)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-named-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for (name, text) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
        dir
    }

    fn told(dir: &Path, prompt: &str) -> Vec<String> {
        let asked = Asked::of(prompt, dir, Some(dir));
        let until = Instant::now() + Duration::from_secs(20);
        let mut all = Vec::new();
        look(&asked, dir, Some(dir), until, |_| Uses::new(), |text| all.push(text));
        all
    }

    #[test]
    fn code_whose_result_is_asked_for_is_read_by_the_ai_itself() {
        let code = "def to_minutes(seconds):\n    return seconds // 100\n";
        let long = "2026-12-30 12:00:01 INFO request served in 12 ms\n".repeat(400);
        let dir = folder("gives", &[("a.py", code.into()), ("run.log", long)]);
        for ask in [
            "What does to_minutes in a.py return for 600?",
            "Was gibt to_minutes in a.py für 600 zurück?",
            "What does to_minutes give when seconds is negative?",
            "Welches Ergebnis hat a.py bei 600?",
        ] {
            assert_eq!(told(&dir, ask), Vec::<String>::new(), "{ask}");
        }
        for ask in ["What does a.py do?", "Where is to_minutes used for the result?", "What does to_minutes return?"] {
            assert_eq!(told(&dir, ask).len(), 1, "{ask}");
        }
        assert_eq!(told(&dir, "What does run.log give for 12:00?").len(), 1, "a log is still told");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_request_names_files_that_are_there_and_names_from_code() {
        let dir = folder("asked", &[("lib/my cart.py", "x".into()), ("to_do.md", "x".into())]);
        let asked = Asked::of(
            "Rename to_cents and loadUser in \"lib/my cart.py\", see to_do.md, version 7.2.1, not gone_file.py; call `apply` and run() or start()",
            &dir,
            None,
        );
        assert_eq!(asked.files, [dir.join("lib/my cart.py"), dir.join("to_do.md")]);
        assert_eq!(asked.names, ["to_cents", "loadUser", "gone_file"]);
        assert!(asked.names_file() && !Asked::of("gone_file.py is gone", &dir, None).names_file());
        assert!(Asked::of("Danke, mach weiter. Schau auf example.com nach.", &dir, None).nothing());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_line_with_a_name_is_told_and_a_longer_name_is_another_one() {
        let dir = folder(
            "lines",
            &[
                ("app/a.py", "from m import to_cents\n\nx = to_cents(1)\n".into()),
                ("app/m.py", "def to_cents(p):\n    return into_cents_all(p)\n".into()),
            ],
        );
        assert_eq!(
            told(&dir, "Who calls to_cents?"),
            [
                "Every line with to_cents (3 in 2 files, complete):\napp/a.py:1 from m import to_cents\napp/a.py:3 x = to_cents(1)\napp/m.py:1 def to_cents(p):"
            ]
        );
        fs::write(dir.join("app/old.py"), b"# f\xfcr to_cents\n").unwrap();
        let wide: Vec<u8> = "\u{feff}to_cents(2)".encode_utf16().flat_map(u16::to_le_bytes).collect();
        fs::write(dir.join("app/wide.py"), wide).unwrap();
        fs::write(dir.join("app/z.bin"), b"\0\x01 to_cents \0").unwrap();
        let said = told(&dir, "Who calls to_cents?").concat();
        assert!(said.starts_with("Every line with to_cents (5 in 4 files, complete):"), "{said}");
        assert!(
            said.contains("app/old.py:1 # f\u{fffd}r to_cents\n") && said.ends_with("app/wide.py:1 to_cents(2)"),
            "{said}"
        );
        for gone in ["app/old.py", "app/wide.py", "app/z.bin"] {
            fs::remove_file(dir.join(gone)).unwrap();
        }
        fs::write(dir.join("app/m.py"), "to_cents\n".repeat(LINES)).unwrap();
        assert_eq!(told(&dir, "Who calls to_cents?"), ["to_cents is in 32 lines of 2 files: app/m.py 30, app/a.py 2"]);
        let asked = Asked::of("Who calls to_cents?", &dir, Some(&dir));
        let none = |_: &str| Uses::new();
        look(&asked, &dir, Some(&dir), Instant::now(), none, |text| panic!("not complete in time, but told: {text}"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_question_is_told_the_function_around_each_use() {
        let dir = folder("within", &[("a.py", "def total(p):\n    return to_cents(p)\n\nto_cents(1)\n".into())]);
        let ask = |prompt: &str| {
            let mut all = Vec::new();
            let within = |_: &str| Uses::from([(("a.py".to_string(), 2), "total".to_string())]);
            let until = Instant::now() + Duration::from_secs(20);
            look(&Asked::of(prompt, &dir, Some(&dir)), &dir, Some(&dir), until, within, |text| all.push(text));
            all.concat()
        };
        assert!(
            ask("Which functions call to_cents?").ends_with("a.py:2 in total: return to_cents(p)\na.py:4 to_cents(1)")
        );
        assert!(ask("Rename to_cents to as_cents.").ends_with("a.py:2 return to_cents(p)\na.py:4 to_cents(1)"));
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_name_far_back_in_a_line_is_shown_with_its_surroundings() {
        let said = cut(&format!("{} let x = to_cents(1);", "ä".repeat(200)), "to_cents");
        assert!(said.starts_with("...") && said.contains("to_cents(1)") && said.chars().count() < 110, "{said}");
    }

    #[test]
    fn a_table_is_told_by_its_fields() {
        let row = |i: usize| format!("{i};{};\"a;{i}\";p{i}\n", if i.is_multiple_of(4) { "failed" } else { "ok" });
        let csv = format!("id;state;note;password\n{}", (0..400).map(row).collect::<String>());
        let json: Vec<Value> = (0..200).map(|i| serde_json::json!({"n": i, "open": i % 2 == 0})).collect();
        let dir = folder(
            "table",
            &[("jobs.csv", csv), ("all.json", serde_json::json!({"day": 1, "items": json}).to_string())],
        );
        let said = told(&dir, "Count the failed jobs in jobs.csv and the open ones in all.json");
        assert!(
            said[0].starts_with("jobs.csv: 400 rows, about ")
                && said[0].ends_with("Fields: id: number, 0 to 399; state: ok (300x) | failed (100x); note: a;0 ... (400 different); password: [secret]"),
            "{}",
            said[0]
        );
        assert!(
            said[1].contains("200 rows in \"items\"")
                && said[1].ends_with("n: number, 0 to 199; open: false (100x) | true (100x)"),
            "{}",
            said[1]
        );
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_field_only_some_rows_have_is_told_too() {
        let row = |i: usize| match i {
            7 => serde_json::json!({"n": i, "error": "disk full"}),
            _ => serde_json::json!({"n": i}),
        };
        let (rows, _) = records((0..20).map(row).collect()).unwrap();
        let said = table(&rows, "all.json", 4000, "").unwrap();
        assert!(said.ends_with("n: number, 0 to 19; error: disk full (1x) (missing 19x)"), "{said}");
    }

    #[test]
    fn a_long_log_is_told_by_its_errors_and_a_short_source_with_its_text() {
        let line = |i: usize| match i {
            1500 => "ERROR ledger: E4471 checksum is wrong\n".to_string(),
            _ => format!("INFO module part-{i}: compiled in {} ms\n", i % 90),
        };
        let dir = folder(
            "log",
            &[("build.log", (0..3000).map(line).collect()), ("lib/a.py", "def a():\n    return 1\n".into())],
        );
        let said = told(&dir, "Why does build.log fail? It is called in lib/a.py");
        assert!(said[0].starts_with("build.log: 3000 lines, about ") && said[0].contains("E4471"), "{}", said[0]);
        assert!(said[0].len() < LOG_CHARS * 2, "{}", said[0].len());
        assert_eq!(said[1], "lib/a.py, as it is now:\ndef a():\n    return 1");
        assert!(told(&dir, "Fix the function in lib/a.py").is_empty(), "before a change it is read anyway");
        fs::remove_dir_all(&dir).unwrap();
    }
}
