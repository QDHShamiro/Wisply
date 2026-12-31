use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::mpsc::channel;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::{Connection, Transaction, params};
use tree_sitter_language_pack::{PackConfig, configure, download, get_language};

use super::docs::is_text;
use super::extract::Reader;
use super::find::Lex;
use super::read::{Got, Named, Pace, Page, Todo, by_folder, read};
use super::repo::{self, Repo};

const LANGS: &[(&str, &str)] = &[
    ("java", "java"),
    ("py", "python"),
    ("rs", "rust"),
    ("ts", "typescript"),
    ("tsx", "tsx"),
    ("js", "javascript"),
    ("mjs", "javascript"),
    ("cjs", "javascript"),
    ("jsx", "javascript"),
    ("cs", "csharp"),
    ("go", "go"),
    ("kt", "kotlin"),
    ("kts", "kotlin"),
    ("cpp", "cpp"),
    ("cc", "cpp"),
    ("hpp", "cpp"),
    ("h", "c"),
    ("c", "c"),
    ("php", "php"),
    ("rb", "ruby"),
    ("lua", "lua"),
    ("swift", "swift"),
    ("scala", "scala"),
    ("dart", "dart"),
    ("md", "markdown"),
    ("markdown", "markdown"),
    ("sql", "sql"),
    ("yml", "yaml"),
    ("yaml", "yaml"),
    ("toml", "toml"),
    ("sh", "shell"),
    ("bash", "shell"),
    ("ps1", "powershell"),
    ("psm1", "powershell"),
    ("css", "css"),
    ("html", "html"),
    ("htm", "html"),
];
/// Lists of versions a program writes, like `pnpm-lock.yaml`.
const LOCKS: &str = "-lock";
/// Release notes repeat the same few headings (Added, Fixed) hundreds of times and are not docs to look things up in.
const HISTORY: &[&str] = &["changelog", "changes", "history", "news", "releases"];
const SKIP_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "build",
    "out",
    "dist",
    ".gradle",
    ".idea",
    "venv",
    ".venv",
    "__pycache__",
    ".next",
    ".graphify",
    "vendor",
    "bin",
    "obj",
];
const OUTPUT_DIRS: &[&str] = &["target", "build", "out", "dist", "bin", "obj"];
pub(crate) const MAX_BYTES: u64 = 600_000;
/// So many files a folder without git gives a map; a project has some thousands.
const MOST_LOOSE: usize = 20_000;
const RETRY: Duration = Duration::from_secs(600);
const DOWNLOAD_PAUSE: Duration = Duration::from_secs(1);
/// So often a long reading saves what it has.
const SAVE: Duration = Duration::from_millis(500);
const LOOSE: &[&str] = &["-o", "--exclude-standard"];
/// From this many changed files on, git is asked which of them hold a text the map already knows.
const ASK_GIT: usize = 30;
/// After a checkpoint the log file of a map shrinks back to this size.
const WAL_KEEP: i64 = 1_048_576;
pub(crate) const SCHEMA: &str = "
create table if not exists files(path text primary key, mtime real, lang text, lines integer, head text default '');
create table if not exists symbols(id integer primary key, path text, name text, low text, kind text, line integer,
  end_line integer, parent text, sig text, bag text default '', doc text default '', vec blob);
create index if not exists symbols_low on symbols(low);
create index if not exists symbols_path on symbols(path);
create table if not exists refs(path text, name text, low text, line integer, caller text);
create index if not exists refs_low on refs(low);
create index if not exists refs_path on refs(path);
create table if not exists commits(hash text primary key, title text default '', text text default '',
  names text default '', files text default '');
create table if not exists meta(k text primary key, v text);
drop table if exists vecs;
";
/// Counts up when a file gives other words than before, so every map reads its files once more.
const BAG_VERSION: &str = "3";

static FAILED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The time and the git blob of each file in a map.
type Have = HashMap<String, (f64, String)>;

pub struct Index {
    pub root: PathBuf,
    pub db: Connection,
    /// So many files are not in the map because there is no parser for them.
    pub left: usize,
    lex: Option<(i64, Lex)>,
}

pub fn lang_of(path: &str) -> Option<&'static str> {
    let (stem, ext) = path.rsplit_once('.')?;
    let ext = ext.to_lowercase();
    let lang = LANGS.iter().find(|(e, _)| *e == ext).map(|(_, l)| *l)?;
    let file = stem.rsplit(['/', '\\']).next().unwrap_or(stem).to_lowercase();
    let noise = match lang {
        "markdown" => HISTORY.contains(&file.as_str()),
        "yaml" => file.ends_with(LOCKS),
        _ => false,
    };
    (!noise).then_some(lang)
}

/// Where the parsers of the languages are kept.
pub(crate) fn parsers_in(home: &Path) {
    let dir = home.join("code").join("parsers");
    let _ = configure(&PackConfig { cache_dir: Some(dir), ..PackConfig::default() });
}

pub(crate) fn slug(root: &Path) -> String {
    let name: String = root
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { '_' })
        .take(40)
        .collect();
    let key = root.to_string_lossy().to_lowercase();
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{name}-{:08x}", hash >> 32)
}

impl Index {
    /// Opens the map of a project. A new one starts as a copy of the map of another worktree of the same repo.
    pub fn open(home: &Path, root: &Path) -> rusqlite::Result<Index> {
        // A whole drive is no project: its map would take gigabytes.
        if root.parent().is_none() {
            return Err(rusqlite::Error::InvalidPath(root.to_path_buf()));
        }
        let map = map_file(home, root);
        if !map.exists() {
            seed(home, root);
        }
        crate::tidy::mark(&map);
        Index::at(home, root)
    }

    fn at(home: &Path, root: &Path) -> rusqlite::Result<Index> {
        let dir = home.join("code");
        let _ = fs::create_dir_all(&dir);
        let db = Connection::open(map_file(home, root))?;
        db.busy_timeout(Duration::from_secs(15))?;
        db.pragma_update(None, "journal_mode", "wal")?;
        db.pragma_update(None, "journal_size_limit", WAL_KEEP)?;
        // Without a wait for the disk at every save: after a power cut the map only misses its last files.
        db.pragma_update(None, "synchronous", "normal")?;
        db.execute_batch(SCHEMA)?;
        let _ = db.execute("alter table symbols add column bag text default ''", []);
        let _ = db.execute("alter table symbols add column doc text default ''", []);
        let _ = db.execute("alter table symbols add column vec blob", []);
        let _ = db.execute("alter table files add column blob text default ''", []);
        let _ = db.execute("alter table files add column head text default ''", []);
        let version: Option<String> = db.query_row("select v from meta where k = 'bag'", [], |r| r.get(0)).ok();
        if version.as_deref() != Some(BAG_VERSION) {
            db.execute("delete from files", [])?;
            // They name what the files held.
            db.execute("delete from commits", [])?;
            db.execute("delete from meta where k = 'learned'", [])?;
            db.execute("insert or replace into meta(k, v) values ('bag', ?1)", [BAG_VERSION])?;
        }
        let (path, stored) =
            (root.to_string_lossy(), db.query_row("select v from meta where k = 'root'", [], |r| r.get(0)));
        if stored.ok().is_none_or(|v: String| v != path) {
            db.execute("insert or replace into meta(k, v) values ('root', ?1)", [path.as_ref()])?;
        }
        parsers_in(home);
        Ok(Index { root: root.to_path_buf(), db, left: 0, lex: None })
    }

    /// Brings the map up to date and says how many files changed.
    pub fn refresh(&mut self) -> rusqlite::Result<usize> {
        self.refresh_at(Pace::default, |_, _| ())
    }

    /// The same at a given pace. `told` hears how many files are read and how many are still to read: before the
    /// first one, each time a part of them is saved (from then on others see it) and after the last one.
    pub fn refresh_at(
        &mut self,
        pace: impl Fn() -> Pace,
        mut told: impl FnMut(usize, usize),
    ) -> rusqlite::Result<usize> {
        let have = self.have()?;
        self.left = 0;
        let mut changed = 0;
        let mut seen = HashSet::new();
        let (root, code) = (self.root.clone(), |name: &str| lang_of(name).is_some());
        // Walking a big project that was not open for long takes a slow disk many seconds, git's own list none.
        let loose = std::thread::spawn({
            let root = root.clone();
            move || loose(&root, &code, None)
        });
        let tracked = tracked(&root, &code);
        let mut git = tracked.is_some() && root.join(".git").exists();
        if let Some(files) = tracked {
            git |= !files.is_empty();
            changed += self.part(files, &have, &mut seen, &pace, &mut told)?;
        }
        let rest = match loose.join().ok().flatten() {
            Some(files) if git || !files.is_empty() => files,
            _ => {
                let mut found = Vec::new();
                walk(&root, &root, &code, None, &mut found);
                found.truncate(MOST_LOOSE);
                found
            }
        };
        changed += self.part(rest, &have, &mut seen, &pace, &mut told)?;
        let gone: Vec<&String> = have.keys().filter(|p| !seen.contains(*p)).collect();
        if !gone.is_empty() {
            let tx = self.db.transaction()?;
            for p in &gone {
                forget(&tx, p)?;
                tx.execute("delete from files where path = ?1", [p])?;
            }
            grown(&tx)?;
            tx.commit()?;
        }
        if have.is_empty() && changed >= ASK_GIT {
            self.name_blobs()?;
        }
        Ok(changed + gone.len())
    }

    /// Reads those of the given files that changed since the map read them.
    fn part(
        &mut self,
        files: Vec<String>,
        have: &Have,
        seen: &mut HashSet<String>,
        pace: &dyn Fn() -> Pace,
        told: &mut dyn FnMut(usize, usize),
    ) -> rusqlite::Result<usize> {
        let mut todo = Vec::new();
        let mut times = Times::new(&self.root);
        for rel in files {
            let Some(lang) = lang_of(&rel) else { continue };
            if seen.contains(&rel) {
                continue;
            }
            // The threads look at the times of a new map themselves: on a cold disk that is half of the work.
            let mut mtime = None;
            if !have.is_empty() {
                let Some((at, size)) = times.of(&rel) else { continue };
                if have.get(&rel).is_some_and(|(t, _)| *t == at) || size > MAX_BYTES {
                    seen.insert(rel);
                    continue;
                }
                mtime = Some(at);
            }
            seen.insert(rel.clone());
            todo.push(Todo { rel, lang, mtime });
        }
        let old = |t: &Todo| have.get(&t.rel).map(|(_, blob)| blob).filter(|b| !b.is_empty());
        let blobs = if todo.iter().filter(|t| old(t).is_some()).count() >= ASK_GIT {
            clean_blobs(&self.root)
        } else {
            HashMap::new()
        };
        let known = |t: &Todo| old(t).is_some_and(|b| blobs.get(&t.rel) == Some(b));
        let (same, mut todo): (Vec<_>, Vec<_>) = todo.into_iter().partition(known);
        if !same.is_empty() {
            let tx = self.db.transaction()?;
            for t in &same {
                tx.execute("update files set mtime = ?2 where path = ?1", params![t.rel, t.mtime])?;
            }
            tx.commit()?;
        }
        if todo.is_empty() {
            return Ok(0);
        }
        by_folder(&mut todo);
        let langs: HashSet<&str> = todo.iter().map(|t| t.lang).filter(|l| !is_text(l)).collect();
        let wanted: Vec<&str> =
            langs.into_iter().filter(|l| lock(&FAILED).get(*l).is_none_or(|at| at.elapsed() >= RETRY)).collect();
        told(0, todo.len());
        if !wanted.is_empty() {
            // A parser that this computer does not have yet comes over the network: the reading begins after that.
            fetch(&wanted);
            told(0, todo.len());
        }
        let (mut changed, mut left, mut saved, mut new) = (0, 0, Instant::now(), false);
        let (root, db) = (self.root.clone(), &self.db);
        let mut tx = Some(db.unchecked_transaction()?);
        read(&root, &todo, pace(), |i, got| -> rusqlite::Result<()> {
            let rel = &todo[i].rel;
            match got {
                Got::Page(page) => {
                    write(db, rel, todo[i].lang, &page, blobs.get(rel).map_or("", String::as_str))?;
                    (changed, new) = (changed + 1, true);
                }
                Got::NoParser => left += 1,
                Got::Nothing => {}
            }
            if saved.elapsed() >= SAVE {
                save(tx.take(), new)?;
                told(i + 1, todo.len() - i - 1);
                tx = Some(db.unchecked_transaction()?);
                (saved, new) = (Instant::now(), false);
            }
            Ok(())
        })?;
        save(tx.take(), new)?;
        told(todo.len(), 0);
        self.left += left;
        Ok(changed)
    }

    /// The words of all symbols, built again after the map grew.
    pub(crate) fn lex(&mut self) -> rusqlite::Result<&Lex> {
        let at = self
            .db
            .query_row("select v from meta where k = 'grown'", [], |r| r.get(0))
            .map_or(0, |v: String| v.parse().unwrap_or(0));
        // The old words leave the memory before the new ones come.
        let kept = self.lex.take().filter(|(built, _)| *built == at);
        let lex = match kept {
            Some((_, lex)) => lex,
            None => Lex::build(&self.db)?,
        };
        Ok(&self.lex.insert((at, lex)).1)
    }

    /// Not one file is in the map.
    pub fn is_empty(&self) -> rusqlite::Result<bool> {
        self.db.query_row("select not exists (select 1 from files)", [], |r| r.get(0))
    }

    /// The time and the git blob each file had when it was read.
    fn have(&self) -> rusqlite::Result<Have> {
        let mut q = self.db.prepare("select path, mtime, coalesce(blob, '') from files")?;
        q.query_map([], |r| Ok((r.get(0)?, (r.get(1)?, r.get(2)?))))?.collect()
    }

    /// Notes the git blob of every file that is still as the map read it, so a copy knows them by their text.
    fn name_blobs(&mut self) -> rusqlite::Result<()> {
        let blobs = clean_blobs(&self.root);
        let mut times = Times::new(&self.root);
        let have = self.have()?;
        let tx = self.db.transaction()?;
        for (rel, (mtime, old)) in &have {
            if let Some(blob) = blobs.get(rel)
                && blob != old
                && times.of(rel).is_some_and(|(t, _)| t == *mtime)
            {
                tx.execute("update files set blob = ?2 where path = ?1", params![rel, blob])?;
            }
        }
        tx.commit()
    }
}

/// Drops what the map holds of a file, but not that it was read.
fn forget(db: &Connection, rel: &str) -> rusqlite::Result<()> {
    db.prepare_cached("delete from symbols where path = ?1")?.execute([rel])?;
    db.prepare_cached("delete from refs where path = ?1")?.execute([rel])?;
    Ok(())
}

fn write(db: &Connection, rel: &str, lang: &str, page: &Page, blob: &str) -> rusqlite::Result<()> {
    forget(db, rel)?;
    let mut symbol = db.prepare_cached(
        "insert into symbols(path, name, low, kind, line, end_line, parent, sig, bag, doc, vec)
         values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )?;
    for Named { def: d, bag, doc, way } in &page.defs {
        symbol.execute(params![
            rel,
            d.name,
            d.name.to_lowercase(),
            d.kind,
            d.line,
            d.end,
            d.parent,
            d.sig,
            bag,
            doc,
            way
        ])?;
    }
    let mut call = db.prepare_cached("insert into refs(path, name, low, line, caller) values (?1, ?2, ?3, ?4, ?5)")?;
    for r in &page.refs {
        call.execute(params![rel, r.name, r.name.to_lowercase(), r.line, r.caller])?;
    }
    db.prepare_cached(
        "insert or replace into files(path, mtime, lang, lines, blob, head) values (?1, ?2, ?3, ?4, ?5, ?6)",
    )?
    .execute(params![rel, page.mtime, lang, page.lines, blob, page.head])?;
    Ok(())
}

/// Counts that the symbols changed, so whoever holds words of them builds them again.
pub(crate) fn grown(db: &Connection) -> rusqlite::Result<()> {
    let sql = "insert into meta(k, v) values ('grown', 1) on conflict(k) do update set v = v + 1";
    db.prepare_cached(sql)?.execute([]).map(|_| ())
}

fn save(tx: Option<Transaction>, new: bool) -> rusqlite::Result<()> {
    let Some(tx) = tx else { return Ok(()) };
    if new {
        grown(&tx)?;
    }
    tx.commit()
}

/// Whether a project has a map, even one that is not whole yet.
pub fn mapped(home: &Path, root: &Path) -> bool {
    map_file(home, root).exists()
}

fn map_file(home: &Path, root: &Path) -> PathBuf {
    home.join("code").join(format!("{}.db", slug(root)))
}

/// Copies the newest map of another worktree of the same repo; without one the map starts empty.
fn seed(home: &Path, root: &Path) {
    let when = |p: &PathBuf| fs::metadata(map_file(home, p)).and_then(|m| m.modified()).ok();
    let near = worktrees(root).into_iter().filter(|p| slug(p) != slug(root) && p.is_dir());
    let Some((_, from)) = near.filter_map(|p| Some((when(&p)?, p))).max() else { return };
    let to = map_file(home, root);
    let part = to.with_extension(format!("part{}", std::process::id()));
    let _ = fs::remove_file(&part);
    let copied = Index::at(home, &from).and_then(|mut index| {
        index.name_blobs()?;
        index.db.execute("vacuum into ?1", [part.to_string_lossy().as_ref()])
    });
    if copied.is_err() || to.exists() || fs::rename(&part, &to).is_err() {
        let _ = fs::remove_file(&part);
    }
}

/// Size and time of files, read folder by folder: one listing instead of one look per file.
pub(crate) struct Times<'a> {
    root: &'a Path,
    dirs: HashMap<String, HashMap<String, (f64, u64)>>,
}

impl<'a> Times<'a> {
    pub fn new(root: &'a Path) -> Times<'a> {
        Times { root, dirs: HashMap::new() }
    }

    pub fn of(&mut self, rel: &str) -> Option<(f64, u64)> {
        let (dir, name) = rel.rsplit_once('/').unwrap_or(("", rel));
        if !self.dirs.contains_key(dir) {
            self.dirs.insert(dir.to_string(), times_in(&self.root.join(dir)));
        }
        self.dirs.get(dir)?.get(name).copied()
    }
}

fn times_in(dir: &Path) -> HashMap<String, (f64, u64)> {
    let Ok(entries) = fs::read_dir(dir) else { return HashMap::new() };
    let one = |e: fs::DirEntry| {
        let link = e.file_type().ok()?.is_symlink();
        let meta = if link { fs::metadata(e.path()) } else { e.metadata() }.ok().filter(fs::Metadata::is_file)?;
        let time = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
        Some((e.file_name().to_string_lossy().into_owned(), (time.map_or(0.0, |d| d.as_secs_f64()), meta.len())))
    };
    entries.flatten().filter_map(one).collect()
}

/// A failed download blocks a language for `RETRY`, so one network blip must not count: try once more first.
pub(crate) fn fetch(wanted: &[&str]) {
    if download(wanted).is_err() {
        std::thread::sleep(DOWNLOAD_PAUSE);
        let _ = download(wanted);
    }
}

pub(crate) fn reader_for(lang: &str) -> Option<Reader> {
    if lock(&FAILED).get(lang).is_some_and(|at| at.elapsed() < RETRY) {
        return None;
    }
    let Ok(language) = get_language(lang) else {
        lock(&FAILED).insert(lang.to_string(), Instant::now());
        return None;
    };
    Reader::new(&language)
}

pub(crate) fn git(root: &Path, args: &[&str]) -> Option<String> {
    git_by(root, args, None)
}

/// What git prints; nothing when it is not done by `until`.
fn git_by(root: &Path, args: &[&str], until: Option<Instant>) -> Option<String> {
    let mut cmd = wisply_core::git();
    cmd.args(["-c", "core.quotePath=false", "-C"]).arg(root).args(args);
    cmd.env("GIT_OPTIONAL_LOCKS", "0").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let Some(until) = until else {
        let out = cmd.output().ok().filter(|o| o.status.success())?;
        return Some(String::from_utf8_lossy(&out.stdout).into_owned());
    };
    let mut child = cmd.stdout(Stdio::piped()).spawn().ok()?;
    let mut out = child.stdout.take()?;
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = out.read_to_end(&mut text);
        let _ = tx.send(text);
    });
    let text = rx.recv_timeout(until.saturating_duration_since(Instant::now())).ok();
    if text.is_none() {
        let _ = child.kill();
    }
    let done = child.wait().is_ok_and(|s| s.success());
    text.filter(|_| done).map(|t| String::from_utf8_lossy(&t).into_owned())
}

/// The other checkouts of the repo a project lies in, for a project that is the top folder of its checkout.
fn worktrees(root: &Path) -> Vec<PathBuf> {
    if !root.join(".git").exists() {
        return Vec::new();
    }
    let list = git(root, &["worktree", "list", "--porcelain"]).unwrap_or_default();
    // A map is named after the path as it was asked for, so both ways to write it count.
    let both = |p: &str| [PathBuf::from(p), PathBuf::from(p.replace('/', std::path::MAIN_SEPARATOR_STR))];
    list.lines().filter_map(|l| l.strip_prefix("worktree ")).flat_map(both).collect()
}

/// The git blob of every tracked file whose text on disk is the one in the git index.
fn clean_blobs(root: &Path) -> HashMap<String, String> {
    let Some(staged) = git(root, &["ls-files", "-s", "-z", "."]) else { return HashMap::new() };
    let Some(edited) = git(root, &["diff-files", "--name-only", "--relative", "-z"]) else { return HashMap::new() };
    let edited: HashSet<&str> = edited.split('\0').collect();
    let one = |line: &str| {
        let (head, path) = line.split_once('\t')?;
        let mut head = head.split(' ').skip(1);
        let (blob, stage) = (head.next()?, head.next()?);
        (stage == "0" && !edited.contains(path)).then(|| (path.to_string(), blob.to_string()))
    };
    staged.split('\0').filter_map(one).collect()
}

/// Which file names a listing keeps.
type Keep<'a> = &'a dyn Fn(&str) -> bool;

/// What git itself lists, for a repository that `Repo` leaves to it.
fn asked(root: &Path, args: &[&str], until: Option<Instant>) -> Option<Vec<String>> {
    if repo::outside(root) {
        return None;
    }
    let names = git_by(root, &[&["ls-files", "-z"], args, &["."]].concat(), until)?;
    Some(names.split('\0').filter(|n| !n.is_empty()).map(String::from).collect())
}

fn wanted(mut names: Vec<String>, skip: &[&str], keep: Keep) -> Vec<String> {
    names.retain(|name| {
        let folder = name.rsplit_once('/').map_or("", |(folder, _)| folder);
        keep(name) && !folder.split('/').any(|part| skip.contains(&part))
    });
    names
}

/// The files git keeps: it has their names in one file of its own, so this is quick on every disk.
fn tracked(root: &Path, keep: Keep) -> Option<Vec<String>> {
    let skip: Vec<&str> = SKIP_DIRS.iter().filter(|d| !OUTPUT_DIRS.contains(d)).copied().collect();
    let names = Repo::of(root).and_then(|repo| repo.tracked()).or_else(|| asked(root, &["-c"], None))?;
    Some(wanted(names, &skip, keep))
}

/// The files it neither keeps nor ignores: for them the folders are walked.
fn loose(root: &Path, keep: Keep, until: Option<Instant>) -> Option<Vec<String>> {
    let names = Repo::of(root).and_then(|repo| repo.loose(SKIP_DIRS, until)).or_else(|| asked(root, LOOSE, until))?;
    Some(wanted(names, SKIP_DIRS, keep))
}

/// Collects the files below `dir`; false when `until` came first.
fn walk(root: &Path, dir: &Path, keep: Keep, until: Option<Instant>, found: &mut Vec<String>) -> bool {
    let Ok(entries) = fs::read_dir(dir) else { return true };
    for entry in entries.flatten() {
        if until.is_some_and(|t| Instant::now() >= t) {
            return false;
        }
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') && !walk(root, &path, keep, until, found) {
                return false;
            }
        } else if keep(&name)
            && let Ok(rel) = path.strip_prefix(root)
        {
            found.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
    true
}

/// The files of a project that `keep` wants: from git with everything it ignores left out, else from its folders.
/// The folders are walked for the files git does not keep yet: what is not found by `until` stays out.
/// `None` when walking a folder without git took longer than that.
pub fn files(root: &Path, keep: Keep, until: Option<Instant>) -> Option<Vec<String>> {
    if let Some(mut all) = tracked(root, keep) {
        all.extend(loose(root, keep, until).unwrap_or_default());
        // Git knows no file of a folder it ignores as a whole, like one package in `node_modules`.
        if !all.is_empty() || root.join(".git").exists() {
            return Some(all);
        }
    }
    let mut found = Vec::new();
    walk(root, root, keep, until, &mut found).then_some(found)
}

pub fn listing(root: &Path) -> Vec<String> {
    files(root, &|name| lang_of(name).is_some(), None).unwrap_or_default()
}

#[cfg(test)]
mod tests;
