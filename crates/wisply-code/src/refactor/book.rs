//! The files of a project that hold a name, read and searched.

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::LazyLock;
use std::thread;

use regex::Regex;

use super::judge::{At, Owned, def};
use super::scan::{Id, Page, What, errors, scan};
use super::{Ask, No};
use crate::extract::Reader;
use crate::index::{MAX_BYTES, fetch, files, lang_of, parsers_in, reader_for};

/// Files are read by this many threads: enough for a quick answer, and the PC stays usable.
const THREADS: usize = 4;
/// Text files without a language, in which a name is only shown.
const TEXTS: &[&str] = &[
    "json",
    "jsonc",
    "txt",
    "xml",
    "properties",
    "ini",
    "cfg",
    "conf",
    "env",
    "vue",
    "svelte",
    "astro",
    "gradle",
    "graphql",
    "proto",
    "rst",
    "adoc",
    "mdx",
    "bat",
    "cmd",
    "scss",
    "less",
];
/// Languages without names a program can follow.
const NO_CODE: &[&str] = &["markdown", "yaml", "toml", "css", "html", "sql", "shell", "powershell"];
const MANIFESTS: &[&str] = &["Cargo.toml", "package.json", "pyproject.toml", "go.mod"];

static NAMED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*(?:name\s*=\s*"|"name"\s*:\s*"|module\s+)([^"\s]+)"#).expect("name"));

/// The parsers one thread uses.
#[derive(Default)]
pub struct Readers(HashMap<String, Option<Reader>>);

impl Readers {
    pub fn of(&mut self, lang: &str) -> Option<&mut Reader> {
        self.0.entry(lang.to_string()).or_insert_with(|| reader_for(lang)).as_mut()
    }

    pub fn errors(&mut self, lang: &str, text: &str) -> usize {
        self.of(lang).map_or(0, |reader| errors(reader, text))
    }
}

/// The name in a text that is no code: comments, strings, documentation.
#[derive(Debug, Clone, PartialEq)]
pub struct Mention {
    pub path: String,
    pub line: usize,
    pub start: usize,
}

pub struct Book {
    pub pages: Vec<Page>,
    /// Files without a parser that hold the name, with their text.
    pub plain: Vec<(String, String)>,
    pub owned: Owned,
    pub name: String,
    pub mentions: Vec<Mention>,
}

fn code_of(path: &str) -> Option<&'static str> {
    lang_of(path).filter(|l| !NO_CODE.contains(l))
}

fn readable(path: &str) -> bool {
    let end = path.rsplit_once('.').map_or("", |(_, e)| e);
    !path.contains(".min.")
        && (lang_of(path).is_some() || TEXTS.contains(&end) || MANIFESTS.iter().any(|m| path.ends_with(m)))
}

fn text_of(root: &Path, path: &str) -> Option<String> {
    let file = root.join(path);
    let small = fs::metadata(&file).is_ok_and(|m| m.len() <= MAX_BYTES);
    small.then(|| fs::read(&file).ok()).flatten().and_then(|raw| String::from_utf8(raw).ok())
}

/// Runs `one` for every item on a few threads and keeps their order.
fn spread<T: Sync, R: Send>(items: &[T], one: impl Fn(&T, &mut Readers) -> Option<R> + Sync) -> Vec<R> {
    let size = items.len().div_ceil(THREADS).max(1);
    thread::scope(|s| {
        let jobs: Vec<_> = items
            .chunks(size)
            .map(|chunk| {
                let one = &one;
                s.spawn(move || {
                    let mut readers = Readers::default();
                    chunk.iter().filter_map(|item| one(item, &mut readers)).collect::<Vec<R>>()
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap_or_default()).collect()
    })
}

impl Book {
    pub fn open(home: &Path, root: &Path, name: &str) -> Book {
        let all = files(root, &readable, None).unwrap_or_default();
        let names: Vec<&String> = all.iter().collect();
        let holds: Vec<(String, String)> =
            spread(&names, |path, _| text_of(root, path).filter(|t| t.contains(name)).map(|t| ((*path).clone(), t)));
        let manifests = all.iter().filter(|p| MANIFESTS.contains(&p.rsplit('/').next().unwrap_or(p)));
        let packages: Vec<String> =
            manifests.take(300).filter_map(|p| NAMED.captures(&text_of(root, p)?).map(|c| c[1].to_string())).collect();
        parsers_in(home);
        let mut wanted: Vec<&str> = holds.iter().filter_map(|(p, _)| code_of(p)).collect();
        wanted.sort_unstable();
        wanted.dedup();
        if !wanted.is_empty() {
            fetch(&wanted);
        }
        let read: Vec<Result<Page, (String, String)>> = spread(&holds, |(path, text), readers| {
            let page = code_of(path)
                .and_then(|lang| Some((lang, readers.of(lang)?)))
                .and_then(|(lang, reader)| scan(reader, path, lang, text.clone(), name));
            Some(page.ok_or_else(|| (path.clone(), text.clone())))
        });
        let owned = Owned::new(&all, &packages);
        let mut book = Book { pages: Vec::new(), plain: Vec::new(), owned, name: name.into(), mentions: Vec::new() };
        for one in read {
            match one {
                Ok(page) => book.pages.push(page),
                Err(plain) => book.plain.push(plain),
            }
        }
        book.mentions = book.find_mentions();
        book
    }

    /// Every definition of the name.
    pub fn defs(&self) -> Vec<At> {
        let count = |p: usize| self.pages[p].defs.len();
        (0..self.pages.len()).flat_map(|p| (0..count(p)).map(move |d| (p, d))).collect()
    }

    pub fn plain_text(&self, path: &str) -> Option<&String> {
        self.plain.iter().find(|(p, _)| p == path).map(|(_, text)| text)
    }

    /// Where the name stands as a word without being code.
    fn find_mentions(&self) -> Vec<Mention> {
        let part = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
        let mut out = Vec::new();
        let pages = self.pages.iter().map(|p| (&p.path, &p.text, p.ids.as_slice()));
        let plain = self.plain.iter().map(|(path, text)| (path, text, [].as_slice()));
        for (path, text, ids) in pages.chain(plain) {
            for (start, _) in text.match_indices(self.name.as_str()) {
                let end = start + self.name.len();
                let inside = text[..start].ends_with(part) || text[end..].starts_with(part);
                if !inside && !ids.iter().any(|id: &Id| id.start == start) {
                    out.push(Mention { path: path.clone(), line: line_at(text, start), start });
                }
            }
        }
        out
    }

    pub fn place(&self, at: At) -> String {
        let (page, d) = (&self.pages[at.0], def(&self.pages, at));
        let sort = match d.what {
            What::Type => "type",
            What::Module => "module",
            What::Function => "function",
            What::Method => "method",
            What::Field => "field",
            What::Value => "constant",
            What::Variable => "variable",
        };
        let dot = if d.parent.is_empty() { String::new() } else { format!("{}.", d.parent) };
        format!("{}:{} {sort} {dot}{}", page.path, d.line, self.name)
    }

    pub fn list(&self, defs: &[At]) -> String {
        const MANY: usize = 12;
        let mut lines: Vec<String> = defs.iter().take(MANY).map(|at| format!("  {}", self.place(*at))).collect();
        if defs.len() > MANY {
            lines.push(format!("  and {} more", defs.len() - MANY));
        }
        lines.join("\n")
    }
}

pub fn line_at(text: &str, at: usize) -> usize {
    text[..at].matches('\n').count() + 1
}

pub fn line_text(text: &str, at: usize) -> String {
    let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
    let to = text[at..].find('\n').map_or(text.len(), |i| at + i);
    text[from..to].trim().chars().take(110).collect()
}

/// `Type.name` as the part before and the name.
pub fn split_name(name: &str) -> (Option<&str>, &str) {
    let name = name.trim().trim_end_matches("()");
    let cut = name.rfind("::").map(|i| (i, i + 2)).max(name.rfind('.').map(|i| (i, i + 1)));
    match cut {
        Some((a, b)) if a > 0 && b < name.len() => {
            (Some(name[..a].rsplit(['.', ':']).next().unwrap_or("")), &name[b..])
        }
        _ => (None, name),
    }
}

pub fn is_word(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|c| c.is_alphabetic() || c == '_' || c == '$')
        && chars.all(|c| c.is_alphanumeric() || c == '_' || c == '$')
}

/// `src/a.rs:12` as a file and a line.
pub fn split_place(place: &str) -> (String, Option<usize>) {
    let place = place.trim().replace('\\', "/");
    let place = place.trim_start_matches("./");
    match place.rsplit_once(':').and_then(|(f, n)| Some((f.to_string(), n.parse().ok()?))) {
        Some((file, line)) => (file, Some(line)),
        None => (place.to_string(), None),
    }
}

pub fn is_file(path: &str, wanted: &str) -> bool {
    path == wanted || path.ends_with(&format!("/{wanted}")) || wanted.ends_with(&format!("/{path}"))
}

/// The definitions the caller means, before asking which of several.
pub fn pick(book: &Book, ask: &Ask) -> Result<Vec<At>, No> {
    let (parent, name) = split_name(ask.name);
    let pages = &book.pages;
    let mut all = book.defs();
    if let Some(place) = ask.file {
        let (file, line) = split_place(place);
        all.retain(|at| is_file(&pages[at.0].path, &file));
        if let Some(line) = line {
            let near = |at: &At| def(pages, *at).line == line;
            let exact: Vec<At> = all.iter().copied().filter(near).collect();
            all = if exact.is_empty() {
                let covers = |at: &At| {
                    let (d, text) = (def(pages, *at), &pages[at.0].text);
                    (line_at(text, d.start)..=line_at(text, d.end)).contains(&line)
                };
                all.into_iter()
                    .filter(covers)
                    .min_by_key(|at| def(pages, *at).end - def(pages, *at).start)
                    .into_iter()
                    .collect()
            } else {
                exact
            };
        }
    }
    if let Some(parent) = parent {
        let of: Vec<At> = all.iter().copied().filter(|at| def(pages, *at).parent == parent).collect();
        all = if of.is_empty() {
            // `store.load`: the function of that file.
            let stem = |at: &At| pages[at.0].path.rsplit('/').next().and_then(|f| f.split('.').next()) == Some(parent);
            all.into_iter().filter(|at| def(pages, *at).parent.is_empty() && stem(at)).collect()
        } else {
            of
        };
    } else if all.iter().any(|at| def(pages, *at).what != What::Variable) {
        all.retain(|at| def(pages, *at).what != What::Variable);
        // A bare name means the type, `Dog.Dog` its constructor.
        if all.iter().any(|at| def(pages, *at).what == What::Type) {
            all.retain(|at| !def(pages, *at).maker);
        }
    }
    if !all.is_empty() {
        return Ok(all);
    }
    let there = book.defs();
    let of = parent.map_or(String::new(), |p| format!(" in {p}"));
    let at = ask.file.map_or(String::new(), |f| format!(" at {f}"));
    if there.is_empty() {
        let used: usize = pages.iter().map(|p| p.ids.len()).sum();
        let seen = if used > 0 { format!(", only {used} uses of it") } else { String::new() };
        return Err(No::new(
            format!("no definition of {name} in this project's code{seen}"),
            format!("wisply code {name}"),
        ));
    }
    Err(No::new(format!("no {name}{of}{at}, but\n{}", book.list(&there)), "one of these"))
}
