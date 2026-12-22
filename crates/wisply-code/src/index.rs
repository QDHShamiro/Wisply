use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, UNIX_EPOCH};

use rusqlite::{Connection, params};
use tree_sitter::Parser;
use tree_sitter_language_pack::{PackConfig, configure, download, get_language};

use super::docs::{extract_text, is_text};
use super::extract::extract;
use super::find::Lex;
use super::words::bag;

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
];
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
const MAX_BYTES: u64 = 600_000;
const RETRY: Duration = Duration::from_secs(600);
const DOWNLOAD_PAUSE: Duration = Duration::from_secs(1);
const LIST_TTL: Duration = Duration::from_secs(3);
/// From this many changed files on, git is asked which of them hold a text the map already knows.
const ASK_GIT: usize = 30;
/// After a checkpoint the log file of a map shrinks back to this size.
const WAL_KEEP: i64 = 1_048_576;
const SCHEMA: &str = "
create table if not exists files(path text primary key, mtime real, lang text, lines integer);
create table if not exists symbols(id integer primary key, path text, name text, low text, kind text, line integer,
  end_line integer, parent text, sig text, bag text default '');
create index if not exists symbols_low on symbols(low);
create index if not exists symbols_path on symbols(path);
create table if not exists refs(path text, name text, low text, line integer, caller text);
create index if not exists refs_low on refs(low);
create index if not exists refs_path on refs(path);
create table if not exists vecs(id integer primary key, v blob);
create table if not exists meta(k text primary key, v text);
";
const BAG_VERSION: &str = "1";
const BAG_LINES: i64 = 40;

static FAILED: LazyLock<Mutex<HashMap<String, Instant>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Index {
    pub root: PathBuf,
    pub db: Connection,
    pub left: usize,
    listed: Option<(Instant, Vec<String>)>,
    pub(crate) lex: Option<Lex>,
}

pub fn lang_of(path: &str) -> Option<&'static str> {
    let (stem, ext) = path.rsplit_once('.')?;
    let ext = ext.to_lowercase();
    let lang = LANGS.iter().find(|(e, _)| *e == ext).map(|(_, l)| *l)?;
    let file = stem.rsplit(['/', '\\']).next().unwrap_or(stem).to_lowercase();
    (lang != "markdown" || !HISTORY.contains(&file.as_str())).then_some(lang)
}

fn slug(root: &Path) -> String {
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
        if !map_file(home, root).exists() {
            seed(home, root);
        }
        Index::at(home, root)
    }

    fn at(home: &Path, root: &Path) -> rusqlite::Result<Index> {
        let dir = home.join("code");
        let _ = fs::create_dir_all(&dir);
        let db = Connection::open(map_file(home, root))?;
        db.busy_timeout(Duration::from_secs(15))?;
        db.pragma_update(None, "journal_mode", "wal")?;
        db.pragma_update(None, "journal_size_limit", WAL_KEEP)?;
        db.execute_batch(SCHEMA)?;
        let _ = db.execute("alter table symbols add column bag text default ''", []);
        let _ = db.execute("alter table files add column blob text default ''", []);
        let version: Option<String> = db.query_row("select v from meta where k = 'bag'", [], |r| r.get(0)).ok();
        if version.as_deref() != Some(BAG_VERSION) {
            db.execute("delete from files", [])?;
            db.execute("insert or replace into meta(k, v) values ('bag', ?1)", [BAG_VERSION])?;
        }
        let _ = configure(&PackConfig { cache_dir: Some(dir.join("parsers")), ..PackConfig::default() });
        Ok(Index { root: root.to_path_buf(), db, left: 0, listed: None, lex: None })
    }

    pub fn refresh(&mut self, budget: Option<Duration>) -> rusqlite::Result<usize> {
        let have = self.have()?;
        let files = match &self.listed {
            Some((at, names)) if at.elapsed() < LIST_TTL => names.clone(),
            _ => {
                let names = listing(&self.root);
                self.listed = Some((Instant::now(), names.clone()));
                names
            }
        };
        let mut todo = Vec::new();
        let mut seen = HashSet::new();
        let mut times = Times::new(&self.root);
        for rel in files {
            let Some(lang) = lang_of(&rel) else { continue };
            let Some((mtime, size)) = times.of(&rel) else { continue };
            seen.insert(rel.clone());
            if have.get(&rel).is_some_and(|(t, _)| *t == mtime) || size > MAX_BYTES {
                continue;
            }
            todo.push((rel, lang, mtime));
        }
        let blobs = if todo.len() >= ASK_GIT { clean_blobs(&self.root) } else { HashMap::new() };
        let known = |rel: &String| blobs.get(rel).is_some_and(|b| have.get(rel).is_some_and(|(_, old)| old == b));
        let (same, todo): (Vec<_>, Vec<_>) = todo.into_iter().partition(|(rel, _, _)| known(rel));
        let wanted: Vec<&str> = todo
            .iter()
            .map(|(_, l, _)| *l)
            .filter(|l| !is_text(l) && lock(&FAILED).get(*l).is_none_or(|at| at.elapsed() >= RETRY))
            .collect::<HashSet<_>>()
            .into_iter()
            .collect();
        if !wanted.is_empty() {
            fetch(&wanted);
        }
        let mut parsers: HashMap<&str, Option<Parser>> = HashMap::new();
        let (start, mut changed) = (Instant::now(), 0);
        self.left = 0;
        let tx = self.db.transaction()?;
        for (rel, _, mtime) in &same {
            tx.execute("update files set mtime = ?2 where path = ?1", params![rel, mtime])?;
        }
        for (rel, lang, mtime) in &todo {
            if budget.is_some_and(|b| start.elapsed() > b) {
                self.left += 1;
                continue;
            }
            let parser =
                if is_text(lang) { None } else { parsers.entry(*lang).or_insert_with(|| parser_for(lang)).as_mut() };
            if parser.is_none() && !is_text(lang) {
                self.left += 1;
                continue;
            }
            let Ok(data) = fs::read(self.root.join(rel)) else { continue };
            let (defs, refs) = match parser {
                Some(parser) => extract(parser, &data),
                None => extract_text(lang, &data),
            };
            tx.execute("delete from vecs where id in (select id from symbols where path = ?1)", [rel])?;
            tx.execute("delete from symbols where path = ?1", [rel])?;
            tx.execute("delete from refs where path = ?1", [rel])?;
            let text = String::from_utf8_lossy(&data);
            let starts: Vec<usize> = std::iter::once(0).chain(text.match_indices('\n').map(|(i, _)| i + 1)).collect();
            for d in &defs {
                let from = starts.get((d.line - 1).max(0) as usize).copied().unwrap_or(text.len());
                let to = starts.get((d.end.min(d.line - 1 + BAG_LINES)).max(0) as usize).copied().unwrap_or(text.len());
                let words = bag(text.get(from..to).unwrap_or(""));
                tx.execute(
                    "insert into symbols(path, name, low, kind, line, end_line, parent, sig, bag) values (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![rel, d.name, d.name.to_lowercase(), d.kind, d.line, d.end, d.parent, d.sig, words],
                )?;
            }
            for r in &refs {
                tx.execute(
                    "insert into refs(path, name, low, line, caller) values (?1, ?2, ?3, ?4, ?5)",
                    params![rel, r.name, r.name.to_lowercase(), r.line, r.caller],
                )?;
            }
            let lines = data.iter().filter(|b| **b == b'\n').count() as i64 + 1;
            tx.execute(
                "insert or replace into files(path, mtime, lang, lines, blob) values (?1, ?2, ?3, ?4, ?5)",
                params![rel, mtime, lang, lines, blobs.get(rel).map_or("", String::as_str)],
            )?;
            changed += 1;
        }
        let gone: Vec<&String> = have.keys().filter(|p| !seen.contains(*p)).collect();
        for p in &gone {
            tx.execute("delete from vecs where id in (select id from symbols where path = ?1)", [p])?;
            for table in ["files", "symbols", "refs"] {
                tx.execute(&format!("delete from {table} where path = ?1"), [p])?;
            }
        }
        tx.commit()?;
        if changed + gone.len() > 0 {
            self.lex = None;
        }
        Ok(changed + gone.len())
    }

    /// The time and the git blob each file had when it was read.
    fn have(&self) -> rusqlite::Result<HashMap<String, (f64, String)>> {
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
struct Times<'a> {
    root: &'a Path,
    dirs: HashMap<String, HashMap<String, (f64, u64)>>,
}

impl<'a> Times<'a> {
    fn new(root: &'a Path) -> Times<'a> {
        Times { root, dirs: HashMap::new() }
    }

    fn of(&mut self, rel: &str) -> Option<(f64, u64)> {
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
fn fetch(wanted: &[&str]) {
    if download(wanted).is_err() {
        std::thread::sleep(DOWNLOAD_PAUSE);
        let _ = download(wanted);
    }
}

fn parser_for(lang: &str) -> Option<Parser> {
    if lock(&FAILED).get(lang).is_some_and(|at| at.elapsed() < RETRY) {
        return None;
    }
    let Ok(language) = get_language(lang) else {
        lock(&FAILED).insert(lang.to_string(), Instant::now());
        return None;
    };
    let mut p = Parser::new();
    p.set_language(&language).ok()?;
    Some(p)
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotePath=false", "-C"]).arg(root).args(args);
    cmd.env("GIT_OPTIONAL_LOCKS", "0").stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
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

fn git_files(root: &Path, args: &[&str], skip: &[&str]) -> Option<Vec<String>> {
    let names = git(root, &[&["ls-files", "-z"], args, &["."]].concat())?;
    Some(
        names
            .split('\0')
            .filter(|n| !n.is_empty() && lang_of(n).is_some())
            .filter(|n| {
                let parts: Vec<&str> = n.split('/').collect();
                !parts[..parts.len() - 1].iter().any(|p| skip.contains(p))
            })
            .map(String::from)
            .collect(),
    )
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().into_owned();
        if path.is_dir() {
            if !SKIP_DIRS.contains(&name.as_str()) && !name.starts_with('.') {
                walk(root, &path, found);
            }
        } else if lang_of(&name).is_some()
            && let Ok(rel) = path.strip_prefix(root)
        {
            found.push(rel.to_string_lossy().replace('\\', "/"));
        }
    }
}

pub fn listing(root: &Path) -> Vec<String> {
    let kept: Vec<&str> = SKIP_DIRS.iter().filter(|d| !OUTPUT_DIRS.contains(d)).copied().collect();
    let tracked = git_files(root, &["-c"], &kept);
    let loose = git_files(root, &["-o", "--exclude-standard"], SKIP_DIRS);
    if let (Some(mut a), Some(b)) = (tracked, loose) {
        a.extend(b);
        return a;
    }
    let mut found = Vec::new();
    walk(root, root, &mut found);
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn languages_and_slugs_read_like_2x() {
        assert_eq!(lang_of("src/Main.java"), Some("java"));
        assert_eq!(lang_of("a/b.TSX"), Some("tsx"));
        assert_eq!(lang_of("README.md"), Some("markdown"));
        assert_eq!((lang_of("docs/CHANGELOG.md"), lang_of("db/schema.SQL")), (None, Some("sql")));
        let s = slug(Path::new("E:/plugins/My Plugin"));
        assert!(s.starts_with("My_Plugin-") && s.len() == "My_Plugin-".len() + 8, "{s}");
    }

    fn run(dir: &Path, args: &[&str]) {
        let who = [
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "core.autocrlf=false",
            "-c",
            "commit.gpgsign=false",
        ];
        let out = Command::new("git").arg("-C").arg(dir).args(who).args(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {}", String::from_utf8_lossy(&out.stderr));
    }

    /// The temp folder as git writes it: some computers hand out a short name (`RUNNER~1`) or a link (`/var`).
    fn temp() -> PathBuf {
        let real = fs::canonicalize(std::env::temp_dir()).unwrap();
        PathBuf::from(real.to_string_lossy().trim_start_matches(r"\\?\"))
    }

    #[test]
    fn a_new_worktree_starts_with_the_map_of_its_sibling() {
        let base = temp().join(format!("wisply-code-seed-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (home, main, tree) = (base.join("home"), base.join("main"), base.join("tree"));
        fs::create_dir_all(main.join("docs")).unwrap();
        let count = ASK_GIT + 5;
        for n in 0..count {
            fs::write(main.join(format!("docs/p{n}.md")), format!("# Page {n}\n\nText {n}\n")).unwrap();
        }
        run(&main, &["init", "-q"]);
        run(&main, &["add", "."]);
        run(&main, &["commit", "-qm", "one"]);
        let mut first = Index::open(&home, &main).unwrap();
        assert_eq!(first.refresh(None).unwrap(), count);
        drop(first);

        run(&main, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", "side"]);
        fs::write(tree.join("docs/p1.md"), "# Other page\n\nNew text\n").unwrap();
        fs::remove_file(tree.join("docs/p2.md")).unwrap();
        let mut second = Index::open(&home, &tree).unwrap();
        assert_eq!(second.have().unwrap().len(), count, "copied");
        let changed = second.refresh(None).unwrap();
        assert_eq!(changed, 2, "only the edited file and the lost one");
        let names = |i: &Index, name: &str| -> i64 {
            i.db.query_row("select count(*) from symbols where name = ?1", [name], |r| r.get(0)).unwrap()
        };
        assert_eq!((names(&second, "Other page"), names(&second, "Page 1"), names(&second, "Page 2")), (1, 0, 0));
        assert_eq!(names(&second, "Page 7"), 1);
        assert_eq!(second.refresh(None).unwrap(), 0);
        let first = Index::open(&home, &main).unwrap();
        assert_eq!((names(&first, "Page 1"), names(&first, "Other page")), (1, 0), "the sibling keeps its own map");
        drop((first, second));
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn docs_and_sql_are_mapped_without_any_parser_download() {
        let base = std::env::temp_dir().join(format!("wisply-code-docs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("proj");
        fs::create_dir_all(root.join("db")).unwrap();
        fs::write(
            root.join("README.md"),
            "# Shop
## Saving the balance
The balance is kept in accounts.
",
        )
        .unwrap();
        fs::write(
            root.join("CHANGELOG.md"),
            "## Added
- things
",
        )
        .unwrap();
        fs::write(
            root.join("db/schema.sql"),
            "create table accounts(id integer, balance real);
",
        )
        .unwrap();
        let mut index = Index::open(&base.join("home"), &root).unwrap();
        index.refresh(None).unwrap();
        let rows: Vec<(String, String, String)> = index
            .db
            .prepare(
                "select s.name, s.kind, f.lang from symbols s join files f on f.path = s.path order by s.line, s.name",
            )
            .unwrap()
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        let left = index.left;
        let found = index.by_name("saving balance", "none").unwrap();
        drop(index);
        let _ = fs::remove_dir_all(&base);
        let names: Vec<&str> = rows.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, ["Shop", "accounts", "Saving the balance"], "{rows:?}");
        assert_eq!((rows[1].1.as_str(), rows[1].2.as_str(), left), ("table", "sql", 0));
        assert!(found.contains("Saving the balance"), "{found}");
    }

    #[test]
    fn a_file_whose_parser_failed_is_read_again_later() {
        let base = std::env::temp_dir().join(format!("wisply-code-noparser-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("proj");
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("a.kt"), "fun main() {}\n").unwrap();
        lock(&FAILED).insert("kotlin".into(), Instant::now());
        let mut index = Index::open(&base.join("home"), &root).unwrap();
        index.refresh(None).unwrap();
        let stored: i64 = index.db.query_row("select count(*) from files", [], |r| r.get(0)).unwrap();
        let left = index.left;
        lock(&FAILED).remove("kotlin");
        drop(index);
        let _ = fs::remove_dir_all(&base);
        assert_eq!((stored, left), (0, 1), "a file without symbols must stay unread and be counted as left");
    }
}
