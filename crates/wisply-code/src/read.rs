//! Reads the files of a project with several threads: they read and parse, the thread that asked writes the map.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread;
use std::time::Duration;

use super::comments;
use super::docs::{PART, extract_text, is_text};
use super::extract::{CONST, Def, Reader, Ref, extract};
use super::index::{MAX_BYTES, Times, reader_for};
use super::model::{self, DIMS, Sum};
use super::words::{bag, split_ident, usual};

const MOST_THREADS: usize = 8;
/// So many files of one folder go to one thread at once: their neighbors lie next to them on a disk.
const CHUNK: usize = 16;
/// So many read files may wait for the one thread that writes.
const QUEUE: usize = 64;
/// So far the threads read ahead of the file that is written next: one slow file must not pile up all others.
const AHEAD: usize = 512;
const BAG_LINES: i64 = 40;
/// So many lines of a name go into its direction.
const WAY_LINES: i64 = 60;

/// How hard a reading works: its threads, and what each of them does first, like lowering its own priority.
#[derive(Clone, Copy)]
pub struct Pace {
    pub threads: usize,
    pub begin: fn(),
}

impl Default for Pace {
    fn default() -> Self {
        let cores = thread::available_parallelism().map_or(2, usize::from);
        Pace { threads: (cores * 2 / 3).clamp(1, MOST_THREADS), begin: || () }
    }
}

/// A file to read; without a time nobody looked at it yet.
pub struct Todo {
    pub rel: String,
    pub lang: &'static str,
    pub mtime: Option<f64>,
}

/// A name with the words of its body and of the comment above it, and what all of that is about.
pub struct Named {
    pub def: Def,
    pub bag: String,
    pub doc: String,
    pub way: Vec<u8>,
}

/// What a file holds.
pub struct Page {
    pub mtime: f64,
    pub lines: i64,
    /// The words of the comment at its top.
    pub head: String,
    pub defs: Vec<Named>,
    pub refs: Vec<Ref>,
}

pub enum Got {
    Page(Page),
    NoParser,
    /// Gone, too big or not readable.
    Nothing,
}

struct Job<'a> {
    root: &'a Path,
    todo: &'a [Todo],
    chunks: Vec<Range<usize>>,
    next: AtomicUsize,
    /// The file that is written next.
    written: AtomicUsize,
}

/// Lets every waiting thread go on when the writing ends, however it does.
struct Free<'a>(&'a AtomicUsize);

impl Drop for Free<'_> {
    fn drop(&mut self) {
        self.0.store(usize::MAX - AHEAD, Ordering::Relaxed);
    }
}

fn dir(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(dir, _)| dir)
}

/// Sorts files folder by folder, the way the threads take them.
pub fn by_folder(todo: &mut [Todo]) {
    todo.sort_by(|a, b| (dir(&a.rel), &a.rel).cmp(&(dir(&b.rel), &b.rel)));
}

fn chunks(todo: &[Todo]) -> Vec<Range<usize>> {
    let mut all: Vec<Range<usize>> = Vec::new();
    for (i, t) in todo.iter().enumerate() {
        match all.last_mut() {
            Some(c) if c.len() < CHUNK && dir(&todo[c.start].rel) == dir(&t.rel) => c.end = i + 1,
            _ => all.push(i..i + 1),
        }
    }
    all
}

/// The words of a path or a name as a person reads them: `readView` is `read view`.
pub fn spoken(text: &str) -> String {
    let mut words = Vec::new();
    for run in text.split(|c: char| !(c.is_alphanumeric() || c == '_')) {
        split_ident(run, &mut words);
    }
    words.join(" ")
}

/// What the names of a file are about. Many of them share lines, so each line is looked up once.
struct Ways<'a> {
    rows: Vec<&'a str>,
    path: Sum,
    known: HashMap<usize, Sum>,
}

impl<'a> Ways<'a> {
    fn new(path: &str, rows: Vec<&'a str>) -> Ways<'a> {
        let mut sum = [0.0; DIMS];
        // Folders every file of a project shares say nothing about one of them.
        let own = path.rsplit_once('.').map_or(path, |(stem, _)| stem).replace("crates/", "").replace("/src/", " ");
        model::add(&spoken(&own), &mut sum);
        Ways { rows, path: sum, known: HashMap::new() }
    }

    fn of(&mut self, def: &Def, doc: &str) -> Vec<u8> {
        let mut sum = self.path;
        model::add(&spoken(&def.name), &mut sum);
        model::add(doc, &mut sum);
        let first = usize::try_from(def.line - 1).unwrap_or(0);
        let lines = if def.kind == CONST { 1 } else { (def.end - def.line + 1).clamp(0, WAY_LINES) };
        for (at, row) in self.rows.iter().enumerate().skip(first).take(lines as usize) {
            let line = self.known.entry(at).or_insert_with(|| {
                let mut line = [0.0; DIMS];
                model::add(row, &mut line);
                line
            });
            sum.iter_mut().zip(line).for_each(|(s, l)| *s += *l);
        }
        model::packed(&sum)
    }
}

fn page(path: &str, lang: &str, reader: Option<&mut Reader>, data: &[u8], mtime: f64) -> Page {
    let file = path.rsplit('/').next().unwrap_or(path);
    let (defs, refs) = match reader {
        Some(reader) => extract(reader, data),
        None => extract_text(lang, file.rsplit_once('.').map_or(file, |(stem, _)| stem), data),
    };
    let text = String::from_utf8_lossy(data);
    let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
    let start = |line: i64| starts.get(line.max(0) as usize).copied().unwrap_or(text.len());
    let lines = |d: &Def, most: i64| text.get(start(d.line - 1)..start(d.end.min(d.line - 1 + most))).unwrap_or("");
    // A list of words would answer every question.
    let words = |d: &Def| match d.kind.as_str() {
        CONST => String::new(),
        PART => usual(lines(d, i64::MAX / 2)),
        _ => bag(lines(d, BAG_LINES)),
    };
    // In Markdown the marks of a comment are headings and lists.
    let rows: Vec<&str> = if lang == "markdown" { Vec::new() } else { text.lines().collect() };
    let mut ways = Ways::new(path, text.lines().collect());
    let defs = defs.into_iter().map(|def| {
        let doc = match lang {
            "python" => comments::python(&rows, def.line, def.end),
            _ => comments::above(&rows, def.line),
        };
        Named { bag: words(&def), way: ways.of(&def, &doc), doc, def }
    });
    let (defs, head) = (defs.collect(), comments::top(&rows));
    Page { mtime, lines: data.iter().filter(|b| **b == b'\n').count() as i64 + 1, head, defs, refs }
}

fn look(root: &Path, t: &Todo, times: &mut Times, readers: &mut HashMap<&'static str, Option<Reader>>) -> Got {
    let mtime = match t.mtime {
        Some(at) => at,
        None => match times.of(&t.rel) {
            Some((at, size)) if size <= MAX_BYTES => at,
            _ => return Got::Nothing,
        },
    };
    let reader =
        if is_text(t.lang) { None } else { readers.entry(t.lang).or_insert_with(|| reader_for(t.lang)).as_mut() };
    if reader.is_none() && !is_text(t.lang) {
        return Got::NoParser;
    }
    let Ok(data) = fs::read(root.join(&t.rel)) else { return Got::Nothing };
    Got::Page(page(&t.rel, t.lang, reader, &data, mtime))
}

fn work(job: &Job, out: &SyncSender<(usize, Got)>) {
    let mut readers = HashMap::new();
    let mut times = Times::new(job.root);
    while let Some(chunk) = job.chunks.get(job.next.fetch_add(1, Ordering::Relaxed)) {
        for i in chunk.clone() {
            while i >= job.written.load(Ordering::Relaxed) + AHEAD {
                thread::sleep(Duration::from_millis(2));
            }
            if out.send((i, look(job.root, &job.todo[i], &mut times, &mut readers))).is_err() {
                return;
            }
        }
    }
}

/// Hands every file over in the order of the list, no matter which thread was first.
fn in_order<E>(
    rx: Receiver<(usize, Got)>,
    written: &AtomicUsize,
    mut write: impl FnMut(usize, Got) -> Result<(), E>,
) -> Result<(), E> {
    let _free = Free(written);
    let (mut early, mut next) = (BTreeMap::new(), 0);
    for (i, got) in rx {
        early.insert(i, got);
        while let Some(got) = early.remove(&next) {
            write(next, got)?;
            next += 1;
            written.store(next, Ordering::Relaxed);
        }
    }
    Ok(())
}

pub fn read<E>(
    root: &Path,
    todo: &[Todo],
    pace: Pace,
    write: impl FnMut(usize, Got) -> Result<(), E>,
) -> Result<(), E> {
    let job = Job { root, todo, chunks: chunks(todo), next: AtomicUsize::new(0), written: AtomicUsize::new(0) };
    let (tx, rx) = sync_channel(QUEUE);
    thread::scope(|s| {
        for _ in 0..pace.threads.clamp(1, job.chunks.len().max(1)) {
            let (tx, job) = (tx.clone(), &job);
            s.spawn(move || {
                (pace.begin)();
                work(job, &tx);
            });
        }
        drop(tx);
        in_order(rx, &job.written, write)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn todo(names: &[&str]) -> Vec<Todo> {
        names.iter().map(|n| Todo { rel: n.to_string(), lang: "markdown", mtime: Some(1.0) }).collect()
    }

    #[test]
    fn files_go_out_folder_by_folder_in_small_parts() {
        let mut all = todo(&["a/z.md", "a/b/c.md", "a/a.md", "top.md"]);
        by_folder(&mut all);
        assert_eq!(all.iter().map(|t| t.rel.as_str()).collect::<Vec<_>>(), ["top.md", "a/a.md", "a/z.md", "a/b/c.md"]);
        assert_eq!(chunks(&all), [0..1, 1..3, 3..4]);
        let many: Vec<String> = (0..CHUNK + 3).map(|n| format!("d/{n:03}.md")).collect();
        let many = todo(&many.iter().map(String::as_str).collect::<Vec<_>>());
        assert_eq!(chunks(&many), [0..CHUNK, CHUNK..CHUNK + 3]);
        assert!(chunks(&[]).is_empty());
    }

    #[test]
    fn every_file_is_handed_over_once_and_in_order() {
        let dir = std::env::temp_dir().join(format!("wisply-read-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let names: Vec<String> = (0..AHEAD + 200).map(|n| format!("p{n:03}.md")).collect();
        for n in names.iter().filter(|n| *n != "p007.md") {
            fs::write(dir.join(n), format!("# {n}\n\ntext\n")).unwrap();
        }
        let list = todo(&names.iter().map(String::as_str).collect::<Vec<_>>());
        let mut seen = Vec::new();
        let pace = Pace { threads: 6, begin: || () };
        read(&dir, &list, pace, |i, got| -> Result<(), ()> {
            seen.push((i, matches!(&got, Got::Page(p) if p.defs[0].def.name == names[i] && p.lines == 4)));
            Ok(())
        })
        .unwrap();
        let stopped = read(&dir, &list, pace, |i, _| if i == 3 { Err(i) } else { Ok(()) });
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(seen, (0..AHEAD + 200).map(|i| (i, i != 7)).collect::<Vec<_>>());
        assert_eq!(stopped, Err(3), "a failed write ends the reading and no thread hangs");
    }
}
