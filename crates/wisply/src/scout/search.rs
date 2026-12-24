//! The scout's own search over the project's code. A hit counts for the whole function around it, the functions
//! are ranked by how rare the words are that hit them, and the best ones go to the helper as numbered lines. So
//! the helper needs no tools: it reads, names what else it wants to see, and answers.

pub mod block;
mod brief;
mod called;
mod calls;
mod intro;
mod meant;
mod names;
#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, LazyLock, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use regex::{Regex, RegexBuilder};

use block::Span;
pub use brief::by_name;
pub use calls::Line;

/// Code, and the files a program is set up with.
const CODE: &str = " rs py pyi js mjs cjs ts mts tsx jsx java kt kts go c h cc cpp cxx hpp hh cs fs vb lua luau php rb \
                    swift m mm scala groovy dart vue svelte astro sh bash zsh fish ps1 psm1 bat cmd pl r jl hs ml ex \
                    exs erl clj nim zig v sol gd glsl hlsl wgsl shader proto graphql tf nix cmake gradle toml yml \
                    yaml sql ";
/// Files of a build that have no ending.
const PLAIN: &str = " makefile dockerfile justfile jenkinsfile rakefile gemfile ";
/// Pages, styles and data: searched up to `DATA_BYTES`, above that it is generated.
const DATA: &str = " html css scss json properties ini xml ";
const CODE_BYTES: u64 = 1_500_000;
const DATA_BYTES: u64 = 100_000;
/// So much text stays in memory while a question is answered.
const KEPT_BYTES: usize = 64_000_000;
/// A longer line is generated or packed.
const LINE_BYTES: usize = 400;
/// The folders of something that is no git repo are listed for so long, and one pass over the files takes so long.
const LIST_TIME: Duration = Duration::from_secs(2);
const SCAN_TIME: Duration = Duration::from_secs(5);
const THREADS: usize = 4;
const HITS_MAX: usize = 2000;
const WORDS_MAX: usize = 16;
pub const LINES_MAX: usize = 14;

/// Room of one reply to the helper, and of the first one, in characters.
const ROOM: usize = 24_000;
const FIRST_ROOM: usize = 9_000;
const NAMES_ROOM: usize = 9_000;
/// Room for the list of all files; more of them are only counted by folder.
const FILES_ROOM: usize = 4_000;
const SHOWN_MAX: usize = 24;
/// Functions the words of the question hit, shown as code and by name: beside a code map, and without one.
const BESIDE: (usize, usize) = (2, 12);
const ALONE: (usize, usize) = (5, 24);
/// Functions shown by name that hold the words the helper expects in the code.
const WRITTEN: usize = 12;
/// Languages of the project the helper is told, and the part of the files one of them needs, in percent.
const LANGUAGES: (usize, usize) = (4, 8);
/// Definitions shown of a file that is named after a word of the question.
const NAMESAKE_LINES: usize = 14;
/// Functions of one file that may stand before the best of the other files.
const PER_FILE: (usize, usize) = (3, 5);
const SHOWN_CHARS: usize = 180;
/// A function with fewer lines is shown whole.
const WHOLE: usize = 40;
const LONG_BLOCK: usize = 120;
const HEADER_LINES: usize = 30;

/// Words of a question that say nothing about the code, English and German.
const STOP: &str = " the and for how does what when where which who why are was were has have had not with without into \
from that this these those then than can could should would will its it is in on of to a an by at as or be do did done \
one two all any each per via out off over under own same new right now there their they them you your only also just \
get gets got use uses used using make makes made work works working way after before between during until while more \
most less code file files function where's der die das den dem des ein eine einer eines einem einen und oder nicht mit \
ohne von vom zum zur aus bei für über unter wie wo was wann wer warum welche welcher welches wird werden wurde ist \
sind war hat haben kann auf in im an am als auch nur noch schon dann wenn ob dass es er sie man nach vor bis seine \
seinen seiner ihre sich so entscheidet passiert gemacht genau ";
const ENDINGS: [&str; 13] = ["ations", "ation", "ings", "ing", "ies", "ied", "ers", "er", "ed", "es", "s", "e", "ly"];

static TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(^|/)(tests?|benches|examples?|fixtures?)(/|\.)|_tests?\.|\.test\.|\.spec\.|Tests?\.\w+$")
        .expect("test file pattern")
});
static RANGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([\w./\\@+-]+\.\w+):(\d+)(?:-(\d+))?$").expect("range pattern"));
static CONSTANT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b[A-Z][A-Z0-9_]{2,}\b").expect("name pattern"));

/// One thing a search looks for: the start of a word in a text made plain, or a pattern in the text as it is.
enum Want {
    Word(String),
    Pattern(Regex),
}

impl Want {
    /// A pattern the helper wrote. One this engine does not read is searched by its longest plain name.
    fn pattern(text: &str) -> Option<Self> {
        let build = |p: &str| RegexBuilder::new(p).case_insensitive(true).multi_line(true).build().ok();
        let rx = build(text).or_else(|| {
            let names = text.split(|c: char| !c.is_alphanumeric() && c != '_');
            build(names.filter(|n| n.len() > 2).max_by_key(|n| n.len())?)
        })?;
        (!rx.is_match("")).then_some(Self::Pattern(rx))
    }

    fn hits(&self, text: &str) -> Vec<usize> {
        match self {
            Self::Word(word) => {
                let starts = |at: usize| !text[..at].chars().next_back().is_some_and(char::is_alphabetic);
                text.match_indices(word.as_str()).map(|(at, _)| at).filter(|at| starts(*at)).take(HITS_MAX).collect()
            }
            Self::Pattern(rx) => {
                let first = |m: regex::Match| m.start() + m.as_str().len() - m.as_str().trim_start().len();
                rx.find_iter(text).map(first).take(HITS_MAX).collect()
            }
        }
    }

    fn is_in(&self, text: &str) -> bool {
        match self {
            Self::Word(_) => !self.hits(text).is_empty(),
            Self::Pattern(rx) => rx.is_match(text),
        }
    }
}

/// A function with its hits; the sets are bits, one per `Want`.
struct Part {
    span: Span,
    hit: u32,
    head: u32,
    lines: Vec<usize>,
    test: bool,
}

struct Hits {
    file: usize,
    any: u32,
    /// What hits the path or the comment at the top of the file.
    top: u32,
    parts: Vec<Part>,
}

struct Ranked {
    file: usize,
    span: Span,
    lines: Vec<usize>,
    kinds: u32,
}

/// What the words of a question hit.
#[derive(Default)]
pub struct Found {
    words: Vec<String>,
    ranked: Vec<Ranked>,
}

/// A piece of code as the helper sees it.
struct Shown {
    file: usize,
    span: Span,
    text: String,
}

#[derive(Clone)]
pub struct Search {
    root: PathBuf,
    pub files: Vec<String>,
    texts: Arc<Texts>,
    read: HashMap<usize, Vec<String>>,
    seen: HashSet<(usize, Span)>,
    /// Room that is left in this message for the functions the shown ones call.
    room: usize,
}

/// `aBc` as `a_bc`, so every part of a name starts a word.
fn plain(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    let mut before = ' ';
    for c in text.chars() {
        if c.is_ascii_uppercase() && (before.is_ascii_lowercase() || before.is_ascii_digit()) {
            out.push('_');
        }
        if c.is_ascii() {
            out.push(c.to_ascii_lowercase())
        } else {
            out.extend(c.to_lowercase())
        }
        before = c;
    }
    out
}

fn stem(word: &str) -> &str {
    let short = |end: &&str| word.strip_suffix(*end).filter(|rest| rest.chars().count() >= 4);
    ENDINGS.iter().find_map(short).unwrap_or(word)
}

/// What a question says about the code: its words without endings, the filling words left out.
fn words(question: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in plain(question).split(|c: char| !c.is_alphanumeric()) {
        let word = word.trim_start_matches(|c: char| c.is_ascii_digit());
        let short = stem(word);
        let known = is_common(word) || out.iter().any(|w| w == short);
        if word.chars().count() >= 3 && !known {
            out.push(short.to_string());
        }
    }
    out.truncate(WORDS_MAX);
    out
}

/// Too common to be the name of something.
pub fn is_common(word: &str) -> bool {
    STOP.contains(&format!(" {word} "))
}

/// The words, calls and literals the helper expects in the code, as they stand there; of `fs::remove_file` the last
/// part too, because the code may name it without its module.
fn code_words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut add = |word: &str, least: usize| {
        let known = out.iter().any(|w| w.eq_ignore_ascii_case(word));
        if word.chars().count() >= least && word.contains(char::is_alphanumeric) && !known {
            out.push(word.to_string());
        }
    };
    let marks = |c: char| "`,;()\"'{}<>".contains(c);
    let words: Vec<&str> = text.split_whitespace().map(|w| w.trim_matches(marks)).collect();
    words.iter().for_each(|word| add(word, 3));
    let parts = words.iter().flat_map(|word| word.split([':', '.', '('])).map(|part| part.trim_matches(marks));
    parts.for_each(|part| add(part, 4));
    out.truncate(WORDS_MAX);
    out
}

fn is_code(name: &str) -> bool {
    let name = name.rsplit('/').next().unwrap_or(name).to_lowercase();
    match name.rsplit_once('.') {
        Some((_, end)) => CODE.contains(&format!(" {end} ")),
        None => PLAIN.contains(&format!(" {name} ")),
    }
}

/// The file is searched: code, or data that somebody wrote by hand.
fn wanted(name: &str) -> bool {
    let data = name.rsplit_once('.').is_some_and(|(_, end)| DATA.contains(&format!(" {} ", end.to_lowercase())));
    let made = [".min.", "package-lock.", "pnpm-lock."].iter().any(|part| name.contains(part));
    !made && (data || is_code(name))
}

fn read(root: &Path, name: &str) -> Option<String> {
    let most = if is_code(name) { CODE_BYTES } else { DATA_BYTES };
    let mut raw = Vec::new();
    File::open(root.join(name)).ok()?.take(most + 1).read_to_end(&mut raw).ok()?;
    let fits = raw.len() as u64 <= most && !raw.contains(&0);
    fits.then(|| String::from_utf8_lossy(&raw).into_owned())
}

/// The texts of the files, each read from the disk once: a question goes over all of them several times.
struct Texts {
    kept: Vec<OnceLock<Option<String>>>,
    bytes: AtomicUsize,
}

impl Texts {
    fn new(files: usize) -> Self {
        Self { kept: std::iter::repeat_with(OnceLock::new).take(files).collect(), bytes: AtomicUsize::new(0) }
    }

    fn with<T>(&self, file: usize, root: &Path, path: &str, work: impl FnOnce(&str) -> Option<T>) -> Option<T> {
        if let Some(text) = self.kept[file].get() {
            return text.as_deref().and_then(work);
        }
        let text = read(root, path);
        let bytes = text.as_ref().map_or(0, String::len);
        if self.bytes.fetch_add(bytes, Ordering::Relaxed) + bytes > KEPT_BYTES {
            return text.as_deref().and_then(work);
        }
        self.kept[file].get_or_init(|| text).as_deref().and_then(work)
    }
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_string).collect()
}

/// The comment a file starts with.
fn header(text: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for line in text.lines().take(HEADER_LINES).map(str::trim).filter(|l| !l.is_empty()) {
        let marked = ["//", "#", "/*", "*", "\"\"\""].iter().any(|m| line.starts_with(m));
        let inside = out.first().is_some_and(|l| l.starts_with("\"\"\"")) && out.len() < 12;
        if !marked && !inside {
            break;
        }
        out.push(line);
    }
    out.join("\n")
}

fn bit(i: usize) -> u32 {
    1 << i.min(31)
}

/// The hits of one file, put together by function.
fn hits_in(file: usize, path: &str, text: &str, wants: &[Want], words: bool) -> Option<Hits> {
    let flat = if words { plain(text) } else { String::new() };
    let searched = if words { flat.as_str() } else { text };
    let top = format!("{}\n{}", header(searched), if words { plain(path) } else { path.to_string() });
    let top = wants.iter().enumerate().filter(|(_, w)| w.is_in(&top)).fold(0, |bits, (i, _)| bits | bit(i));
    let starts: Vec<usize> = std::iter::once(0).chain(searched.match_indices('\n').map(|(at, _)| at + 1)).collect();
    let mut any = 0;
    let mut by_line: BTreeMap<usize, u32> = BTreeMap::new();
    for (i, want) in wants.iter().enumerate() {
        for at in want.hits(searched) {
            any |= bit(i);
            let line = starts.partition_point(|s| *s <= at) - 1;
            let end = starts.get(line + 1).copied().unwrap_or(searched.len());
            if end - starts[line] <= LINE_BYTES {
                *by_line.entry(line).or_default() |= bit(i);
            }
        }
    }
    if any == 0 {
        return None;
    }
    let lines = lines_of(text);
    let flat: Vec<&str> = searched.lines().collect();
    let mut parts: BTreeMap<Span, Part> = BTreeMap::new();
    for (line, bits) in by_line.into_iter().filter(|(line, _)| *line < lines.len()) {
        let span = block::around(&lines, line);
        let part = parts.entry(span).or_insert_with(|| {
            let head = span.head.and_then(|h| flat.get(h)).map_or(0, |head| {
                wants.iter().enumerate().filter(|(_, w)| w.is_in(head)).fold(0, |bits, (i, _)| bits | bit(i))
            });
            let near = &lines[span.start..=span.end.min(span.start + 6)];
            let test = near.iter().any(|l| l.contains("#[test]") || l.trim_start().starts_with("@Test"));
            Part { span, hit: 0, head, lines: Vec::new(), test }
        });
        part.hit |= bits;
        part.lines.push(line);
    }
    Some(Hits { file, any, top, parts: parts.into_values().collect() })
}

fn has_part(path: &str, name: &str) -> bool {
    let path = path.to_lowercase();
    let stem = path.rsplit_once('.').map_or(path.as_str(), |(stem, _)| stem);
    let ends = |text: &str| text == name || text.strip_suffix(name).is_some_and(|rest| rest.ends_with('/'));
    ends(&path) || ends(stem) || format!("/{path}").contains(&format!("/{name}/"))
}

fn cut(text: &str, max: usize) -> &str {
    text.char_indices().nth(max).map_or(text, |(at, _)| &text[..at])
}

impl Search {
    /// Searches the folder `within` below `root` (`src/`, or empty for all of it). Nothing when there are no code
    /// files, or when `root` is no project and its folders go on for too long.
    pub fn new(root: &Path, within: &str) -> Option<Self> {
        let mut files = wisply_code::files(&root.join(within), &wanted, Some(Instant::now() + LIST_TIME))?;
        files.iter_mut().for_each(|f| f.insert_str(0, within));
        // Without git the disk gives them in any order; equal hits would change places from run to run.
        files.sort_unstable();
        let code = files.iter().any(|f| is_code(f));
        let texts = Arc::new(Texts::new(files.len()));
        code.then(|| Self {
            root: root.to_path_buf(),
            files,
            texts,
            read: HashMap::new(),
            seen: HashSet::new(),
            room: called::ROOM,
        })
    }

    /// The files by folder without tests; only the folders with their number of files when that gets too long.
    pub fn names(&self) -> String {
        let mut folders: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for path in self.files.iter().filter(|p| !TEST.is_match(p) && !format!("/{p}").contains("/assets/")) {
            let (folder, name) = path.rsplit_once('/').unwrap_or((".", path));
            folders.entry(folder).or_default().push(name);
        }
        let all: Vec<String> = folders.iter().map(|(folder, names)| format!("{folder}: {}", names.join(" "))).collect();
        let all = all.join("\n");
        if all.chars().count() <= FILES_ROOM {
            return all;
        }
        let few: Vec<String> = folders.iter().map(|(folder, names)| format!("{folder} ({})", names.len())).collect();
        cut(&few.join("\n"), FILES_ROOM).to_string()
    }

    /// The languages most of the files are written in, the first one first.
    pub fn languages(&self) -> String {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        for path in self.files.iter().filter(|path| is_code(path)) {
            if let Some(language) = wisply_code::lang_of(path).filter(|l| !["toml", "yaml", "markdown"].contains(l)) {
                *count.entry(language).or_default() += 1;
            }
        }
        let all: usize = count.values().sum();
        let mut most: Vec<(&str, usize)> = count.into_iter().filter(|(_, n)| n * 100 >= all * LANGUAGES.1).collect();
        most.sort_by_key(|(_, n)| std::cmp::Reverse(*n));
        most.iter().take(LANGUAGES.0).map(|(language, _)| *language).collect::<Vec<_>>().join(", ")
    }

    /// Runs `work` over every file on a few threads; the results keep the order of the files.
    fn scan<T: Send>(&self, work: impl Fn(usize, &str, &str) -> Option<T> + Sync) -> Vec<T> {
        let next = AtomicUsize::new(0);
        let until = Instant::now() + SCAN_TIME;
        let run = || {
            let mut out: Vec<(usize, T)> = Vec::new();
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(path) = self.files.get(i).filter(|_| Instant::now() < until) else { return out };
                let found = self.texts.with(i, &self.root, path, |text| work(i, path, text));
                out.extend(found.map(|t| (i, t)));
            }
        };
        let threads = thread::available_parallelism().map_or(1, usize::from).clamp(1, THREADS);
        let mut found: Vec<(usize, T)> = thread::scope(|s| {
            let runs: Vec<_> = (0..threads).map(|_| s.spawn(run)).collect();
            runs.into_iter().flat_map(|r| r.join().unwrap_or_default()).collect()
        });
        found.sort_by_key(|(i, _)| *i);
        found.into_iter().map(|(_, t)| t).collect()
    }

    /// The functions that hit, best first. A rare word counts more than one that stands everywhere, a hit in the
    /// line with the name more than one in the body; tests and long functions count less.
    fn rank(&self, wants: &[Want], named: &[String], words: bool) -> Vec<Ranked> {
        let found = self.scan(|i, path, text| hits_in(i, path, text, wants, words));
        let parts = || found.iter().flat_map(|f| &f.parts);
        let count = parts().count() as f64;
        let worth: Vec<f64> = (0..wants.len())
            .map(|k| parts().filter(|p| p.hit & bit(k) != 0).count())
            .map(|n| if n == 0 { 0.0 } else { (1.0 + count / n as f64).ln() })
            .collect();
        let score = |f: &Hits, p: &Part| {
            let has = |bits: u32, k: usize| bits & bit(k) != 0;
            let one = |k: usize| {
                let own = match (has(p.hit, k), has(p.head, k), has(f.any, k)) {
                    (true, true, _) => 1.6,
                    (true, false, _) => 1.0,
                    (false, _, true) => 0.25,
                    _ => 0.0,
                };
                if !has(f.top, k) {
                    return own;
                }
                f64::max(own, 0.6) + if has(p.hit, k) { 0.2 } else { 0.0 }
            };
            let path = &self.files[f.file];
            let sum: f64 = (0..wants.len()).map(|k| worth[k] * one(k)).sum();
            let test = if p.test || TEST.is_match(path) { 0.3 } else { 1.0 };
            let long = if words && p.span.end - p.span.start > LONG_BLOCK { 0.8 } else { 1.0 };
            let asked = if named.iter().any(|n| has_part(path, n)) { 1.8 } else { 1.0 };
            sum * test * long * asked
        };
        let mut all: Vec<(f64, Ranked)> = Vec::new();
        for f in &found {
            for p in &f.parts {
                let ranked = Ranked { file: f.file, span: p.span, lines: p.lines.clone(), kinds: p.hit.count_ones() };
                all.push((score(f, p), ranked));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let most = if words { PER_FILE.0 } else { PER_FILE.1 };
        let mut of_file: HashMap<usize, usize> = HashMap::new();
        let (first, late): (Vec<_>, Vec<_>) = all.into_iter().map(|(_, r)| r).partition(|r| {
            let n = of_file.entry(r.file).or_default();
            *n += 1;
            *n <= most
        });
        first.into_iter().chain(late).collect()
    }

    fn lines(&mut self, file: usize) -> &[String] {
        let (root, path, texts) = (&self.root, &self.files[file], &self.texts);
        let lines = || texts.with(file, root, path, |text| Some(lines_of(text))).unwrap_or_default();
        self.read.entry(file).or_insert_with(lines)
    }

    /// A function with line numbers: whole up to `whole` lines, else its head and `near` lines around each hit.
    fn show(&mut self, r: &Ranked, whole: usize, near: usize) -> Shown {
        let lines = self.lines(r.file);
        let Span { start, end, head } = r.span;
        let end = end.min(lines.len().saturating_sub(1));
        let keep: Vec<usize> = if end - start < whole {
            (start..=end).collect()
        } else {
            let top = start..=(head.unwrap_or(start) + 3).min(end);
            let hits =
                r.lines.iter().take(14).flat_map(|i| i.saturating_sub(near).max(start)..=(i + near + 1).min(end));
            let mut keep: Vec<usize> = top.chain(hits).collect();
            keep.sort_unstable();
            keep.dedup();
            keep
        };
        Shown { file: r.file, span: r.span, text: self.text(r.file, r.span, &keep) }
    }

    /// The kept lines of a function; the constants it uses stand before it.
    fn text(&mut self, file: usize, span: Span, keep: &[usize]) -> String {
        let path = self.files[file].clone();
        let lines = self.lines(file);
        let (start, end) = (span.start, span.end.min(lines.len().saturating_sub(1)));
        let body = numbered(lines, keep);
        let used: HashSet<&str> = CONSTANT.find_iter(&body).map(|m| m.as_str()).collect();
        let set = |line: &str| block::constant(line).is_some_and(|name| used.contains(name));
        let values: Vec<String> = lines
            .iter()
            .enumerate()
            .filter(|(i, line)| !(start..=end).contains(i) && line.contains(['=', '#']) && set(line))
            .take(8)
            .map(|(i, line)| format!("{}: {}", i + 1, cut(line.trim(), 160)))
            .collect();
        let values = if values.is_empty() { String::new() } else { format!("{}\n  …\n", values.join("\n")) };
        format!("== {path}:{}-{}\n{values}{body}", start + 1, end + 1)
    }

    /// `path:12-30  fn name(…)  — what its comment says`
    fn name_line(&mut self, r: &Ranked) -> String {
        let path = self.files[r.file].clone();
        let Span { start, end, head } = r.span;
        let lines = self.lines(r.file);
        let what = match head {
            None => lines[start..=end].iter().map(|l| l.trim()).find(|l| !l.is_empty()).unwrap_or_default().to_string(),
            Some(head) => {
                let told = ["///", "/**", "* ", "#"];
                let doc = lines[start..head]
                    .iter()
                    .map(|l| l.trim_start())
                    .find(|l| told.iter().any(|t| l.starts_with(t)) && !l.contains("#["));
                let doc = doc.map(|l| l.trim_matches(|c: char| " /#*!".contains(c))).filter(|l| !l.is_empty());
                let doc = doc.map_or(String::new(), |d| format!("  — {}", cut(d, 90)));
                format!("{}{doc}", cut(lines[head].trim().trim_end_matches('{').trim_end(), 110))
            }
        };
        format!("{path}:{}-{}  {}", start + 1, end + 1, cut(&what, 210))
    }

    /// What the words of the question hit, best first.
    pub fn find(&self, question: &str) -> Found {
        let words = words(question);
        let wants: Vec<Want> = words.iter().cloned().map(Want::Word).collect();
        let ranked = if wants.is_empty() { Vec::new() } else { self.rank(&wants, &[], true) };
        Found { words, ranked }
    }

    /// The functions that hold the words the helper expects in the code, best first.
    pub fn find_written(&self, text: &str) -> Found {
        let words = code_words(text);
        let wants: Vec<Want> = words.iter().filter_map(|word| Want::pattern(&regex::escape(word))).collect();
        let mut ranked = if wants.is_empty() { Vec::new() } else { self.rank(&wants, &[], false) };
        ranked.retain(|r| r.span.head.is_some());
        Found { words, ranked }
    }

    /// The best of them by name that were not shown yet.
    pub fn written(&mut self, found: &Found) -> String {
        let fresh = found.ranked.iter().filter(|r| !self.seen.contains(&(r.file, r.span)));
        let best: Vec<&Ranked> = fresh.take(WRITTEN).collect();
        best.into_iter().map(|r| self.name_line(r)).collect::<Vec<_>>().join("\n")
    }

    /// The best of it for the helper. Without a code map beside it that is more, with what the files define that are
    /// named after a word of the question.
    pub fn first(&mut self, found: &Found, map: bool) -> String {
        if map {
            return self.hits(found, BESIDE);
        }
        let mut out = self.hits(found, ALONE);
        for file in names::namesakes(&self.files, &found.words) {
            out.push_str("\n\n");
            out.push_str(&self.outline_of(&[file], NAMESAKE_LINES));
        }
        out
    }

    /// The best functions the words hit as code, more by name. A question that shares fewer than two words with the
    /// best of them has found nothing.
    fn hits(&mut self, found: &Found, (code, names): (usize, usize)) -> String {
        let ranked = &found.ranked;
        let best = ranked.iter().take(ALONE.0).map(|r| r.kinds).max().unwrap_or(0);
        if best < 2.min(u32::try_from(found.words.len()).unwrap_or(2)) || best == 0 {
            return "none".into();
        }
        let (mut shown, mut used) = (Vec::new(), 0);
        for r in ranked.iter().take(code) {
            let one = self.show(r, WHOLE, 2);
            let chars = one.text.chars().count();
            if used + chars <= FIRST_ROOM {
                used += chars;
                self.seen.insert((r.file, r.span));
                shown.push(one);
            }
        }
        let rest = ranked.iter().take(code + names);
        let rest: Vec<&Ranked> = rest.filter(|r| !self.seen.contains(&(r.file, r.span))).collect();
        let names: Vec<String> = rest.into_iter().map(|r| self.name_line(r)).collect();
        format!("{}\n\n== more hits, names only\n{}", self.with_called(&shown), names.join("\n"))
    }

    /// What the helper asked for: line ranges, outlines of files, and the functions its patterns hit that it has
    /// not seen yet.
    pub fn look(&mut self, asked: &[&str]) -> String {
        let (mut patterns, mut named, mut ranges) = (Vec::new(), Vec::new(), Vec::new());
        for line in asked {
            let line = line.trim_matches(|c: char| " -*`\t\"'".contains(c));
            let low = line.to_lowercase().replace('\\', "/");
            if let Some(caps) = RANGE.captures(line) {
                let (from, to) = (caps[2].parse().unwrap_or(1), caps.get(3).and_then(|m| m.as_str().parse().ok()));
                ranges.extend(self.range(&caps[1].replace('\\', "/"), from, to));
            } else if let Some(name) = low.strip_prefix("file:") {
                named.push(name.trim_matches([' ', '`', '/']).to_string());
            } else if low.contains('/') && self.is_known(low.trim_matches('/')) {
                named.push(low.trim_matches('/').to_string());
            } else if !line.is_empty() {
                patterns.extend(Want::pattern(line));
            }
        }
        named.retain(|name| !name.is_empty());
        self.seen.extend(ranges.iter().map(|shown| (shown.file, shown.span)));
        let mut used: usize = ranges.iter().map(|s: &Shown| s.text.chars().count()).sum();
        let mut out = vec![self.with_called(&ranges)];
        for name in &named {
            let text = self.outline(name);
            if !text.is_empty() && used < ROOM {
                used += text.chars().count();
                out.push(text);
            }
        }
        patterns.truncate(LINES_MAX);
        let ranked = if patterns.is_empty() { Vec::new() } else { self.rank(&patterns, &named, false) };
        let mut shown: Vec<Shown> = Vec::new();
        for r in ranked {
            if shown.len() >= SHOWN_MAX || used > ROOM {
                break;
            }
            if self.seen.contains(&(r.file, r.span)) {
                continue;
            }
            let (whole, near) = if shown.len() < 7 { (48, 4) } else { (14, 1) };
            let one = self.show(&r, whole, near);
            let chars = one.text.chars().count();
            if !shown.is_empty() && used + chars > ROOM + ROOM / 7 {
                continue;
            }
            used += chars;
            self.seen.insert((r.file, r.span));
            shown.push(one);
        }
        out.push(self.with_called(&shown));
        out.retain(|text| !text.is_empty());
        if out.is_empty() { "No hits.".into() } else { out.join("\n\n") }
    }

    /// The helper has seen code of this file.
    pub fn shown(&self, path: &str) -> bool {
        self.seen.iter().any(|(file, _)| self.files[*file] == path)
    }

    /// The text speaks of a code file of the project, and nothing of it was shown.
    pub fn unread(&self, text: &str) -> bool {
        let names =
            text.split(|c: char| !c.is_alphanumeric() && !"_-./".contains(c)).map(|name| name.trim_matches('.'));
        names.filter(|name| name.contains('.') && is_code(name)).any(|name| {
            let end = format!("/{name}");
            let mut files = (0..self.files.len()).filter(|i| self.files[*i] == name || self.files[*i].ends_with(&end));
            let read = |file: usize| self.seen.iter().any(|(seen, _)| *seen == file);
            files.next().is_some_and(|first| !read(first) && !files.any(read))
        })
    }

    fn is_known(&self, name: &str) -> bool {
        self.files.iter().any(|f| {
            let f = f.to_lowercase();
            f == name || format!("/{f}").contains(&format!("/{name}/"))
        })
    }

    /// The lines of a range the helper named, with some around a single line.
    fn range(&mut self, path: &str, from: usize, to: Option<usize>) -> Option<Shown> {
        let same = |f: &&String| f.as_str() == path || f.strip_suffix(path).is_some_and(|rest| rest.ends_with('/'));
        let file = self.files.iter().position(|f| same(&f))?;
        let name = self.files[file].clone();
        let lines = self.lines(file);
        let (from, to) = (from.max(1) - 1, to.unwrap_or(from).max(1));
        let (from, to) = if to < from + 3 { (from.saturating_sub(6), to + 30) } else { (from, to.min(from + 160)) };
        let to = to.min(lines.len());
        let keep: Vec<usize> = (from..to).collect();
        (from < to).then(|| {
            let text = format!("== {name}:{}-{to}\n{}", from + 1, numbered(lines, &keep));
            Shown { file, span: Span { start: from, end: to - 1, head: None }, text }
        })
    }

    /// The code of a place with a few lines before it, for somebody else than the helper.
    pub fn excerpt(&mut self, path: &str, start: usize, end: usize) -> Option<String> {
        let file = self.files.iter().position(|f| f == path)?;
        let lines = self.lines(file);
        let (from, to) = (start.saturating_sub(4), end.clamp(start + 3, start.max(1) + WHOLE + 20).min(lines.len()));
        (from < to).then(|| {
            let code = numbered(lines, &(from..to).collect::<Vec<_>>());
            format!("== {path}:{}-{to}\n{code}", from + 1)
        })
    }

    /// The definitions of a file, or of the files of a folder.
    fn outline(&mut self, name: &str) -> String {
        let files: Vec<usize> = (0..self.files.len()).filter(|i| has_part(&self.files[*i], name)).take(12).collect();
        self.outline_of(&files, if files.len() < 3 { 70 } else { 14 })
    }

    fn outline_of(&mut self, files: &[usize], most: usize) -> String {
        let mut out = String::new();
        for &file in files {
            let _ = writeln!(out, "== outline {}", self.files[file]);
            let lines = self.lines(file);
            let defs =
                lines.iter().enumerate().filter(|(_, l)| block::defines(l) && !l.trim_start().starts_with("mod "));
            for (i, line) in defs.take(most) {
                let _ = writeln!(out, "{}: {}", i + 1, cut(line.trim().trim_end_matches('{').trim_end(), 100));
            }
        }
        cut(&out, NAMES_ROOM).trim_end().to_string()
    }
}

/// The kept lines with their numbers, a `…` where some are left out.
fn numbered(lines: &[String], keep: &[usize]) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut last = None;
    for i in keep {
        if last.is_some_and(|l| l + 1 != *i) {
            out.push("  …".into());
        }
        out.push(format!("{}: {}", i + 1, cut(&lines[*i], SHOWN_CHARS)));
        last = Some(*i);
    }
    out.join("\n")
}
