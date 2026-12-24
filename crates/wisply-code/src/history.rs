//! What the commits of a project say about its code. A commit tells in plain words what it does and shows where, so
//! its words belong to the names and files it changed: a question often uses the same ones.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::LazyLock;

use regex::Regex;
use rusqlite::{Connection, params};

use super::index::{Index, git, grown};
use super::repo::Repo;
use super::words::{stem, words_of};

const MOST_COMMITS: usize = 2000;
/// A commit over more files is a big move or a format run and says little about each of them.
const MOST_FILES: usize = 25;
const MOST_NAMES: usize = 40;
/// Shorter lines, like a lone brace, stand everywhere.
const SHORTEST_LINE: usize = 12;
/// A name this long holds half of its file.
const LONG_NAME: i64 = 400;
const TITLE_WORDS: usize = 40;
const TEXT_WORDS: usize = 60;
/// A word of the text below the title against one of the title.
const TEXT: f32 = 0.4;
/// So many names or files of one commit count in full, more of them share.
const FULL_NAMES: f32 = 12.0;
const FULL_FILES: f32 = 6.0;
/// A file with this part of the changed lines counts in full.
const FULL_SHARE: f32 = 0.25;
/// So many commits are saved together.
const SAVE: usize = 100;
const SHOW: &[&str] = &["log", "--no-walk=unsorted", "--stdin", "--relative", "--no-color", "--no-show-signature"];
const LINES: &[&str] = &[
    "--no-notes",
    "--no-ext-diff",
    "--no-textconv",
    "--ignore-submodules",
    "--src-prefix=a/",
    "--dst-prefix=b/",
    "-M",
    "-U0",
    "-p",
    "--format=%x01%H%n%s%n%b%x03",
];

/// What stands before the title by the habit of many projects: `fix(web): `.
static KIND: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\w+(?:\([^)]*\))?!?:\s*").expect("kind"));

#[derive(Debug, Default, PartialEq)]
struct Commit {
    hash: String,
    title: String,
    text: String,
    /// Each changed file with its new lines, without the short ones.
    files: Vec<(String, Vec<String>)>,
}

#[derive(PartialEq)]
enum Part {
    Title,
    Text,
    Head,
    Lines,
}

/// Hands over one commit after the other until `each` has enough.
fn commits(mut text: impl BufRead, mut each: impl FnMut(Commit) -> bool) {
    let (mut now, mut part, mut row) = (None::<Commit>, Part::Head, Vec::new());
    loop {
        row.clear();
        let more = text.read_until(b'\n', &mut row).is_ok_and(|n| n > 0);
        let line = String::from_utf8_lossy(&row);
        let line = line.trim_end_matches(['\n', '\r']);
        let next = line.strip_prefix('\u{1}');
        if !more || next.is_some() {
            if now.take().is_some_and(|done| !each(done)) || !more {
                return;
            }
            now = next.map(|hash| Commit { hash: hash.to_string(), ..Commit::default() });
            part = Part::Title;
            continue;
        }
        let Some(commit) = now.as_mut() else { continue };
        match part {
            Part::Title => (commit.title, part) = (line.to_string(), Part::Text),
            Part::Text => {
                let (said, end) = line.split_once('\u{3}').map_or((line, false), |(said, _)| (said, true));
                // Who signed a commit says nothing about the code.
                if !said.to_lowercase().contains("-by: ") {
                    commit.text.push_str(said);
                    commit.text.push('\n');
                }
                if end {
                    part = Part::Head;
                }
            }
            _ if line.starts_with("diff --git ") => part = Part::Head,
            Part::Head => {
                if let Some(path) = line.strip_prefix("+++ b/") {
                    commit.files.push((path.trim_end().to_string(), Vec::new()));
                } else if line.starts_with("@@") {
                    part = Part::Lines;
                }
            }
            Part::Lines => {
                let new = line.strip_prefix('+').map(str::trim).filter(|l| l.len() >= SHORTEST_LINE);
                if let (Some(new), Some((_, lines))) = (new, commit.files.last_mut()) {
                    lines.push(new.to_string());
                }
            }
        }
    }
}

/// A file as it is now: where each of its lines stands first, and its names with their lines.
#[derive(Default)]
struct Now {
    lines: HashMap<String, i64>,
    names: Vec<(String, i64, i64)>,
}

fn now(root: &Path, db: &Connection, path: &str) -> rusqlite::Result<Now> {
    let raw = fs::read(root.join(path)).unwrap_or_default();
    let mut lines = HashMap::new();
    for (i, line) in String::from_utf8_lossy(&raw).lines().map(str::trim).enumerate() {
        if line.len() >= SHORTEST_LINE && !lines.contains_key(line) {
            lines.insert(line.to_string(), i as i64 + 1);
        }
    }
    let sql = "select name, line, end_line from symbols where path = ?1 and end_line - line < ?2 order by id";
    let mut q = db.prepare_cached(sql)?;
    let names = q.query_map(params![path, LONG_NAME], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
    Ok(Now { lines, names: names.collect::<Result<_, _>>()? })
}

/// The names whose lines came with a commit and are still there, those with the most of them first.
fn touched(commit: &Commit, files: &HashMap<String, Now>) -> Vec<(String, String)> {
    let mut all: Vec<(usize, &str, &str)> = Vec::new();
    for (path, new) in &commit.files {
        let Some(now) = files.get(path) else { continue };
        let still: HashSet<i64> = new.iter().filter_map(|l| now.lines.get(l).copied()).collect();
        for (name, from, to) in now.names.iter().filter(|_| !still.is_empty()) {
            let count = still.iter().filter(|l| (*from..=*to).contains(l)).count();
            if count > 0 && !all.iter().any(|(_, p, n)| p == path && n == name) {
                all.push((count, path, name));
            }
        }
    }
    all.sort_by_key(|(count, ..)| Reverse(*count));
    all.truncate(MOST_NAMES);
    all.into_iter().map(|(_, path, name)| (path.to_string(), name.to_string())).collect()
}

/// Runs git behind everything else and tells it the commits.
fn show(root: &Path, more: &[&str], hashes: &[&str]) -> Option<Child> {
    let mut cmd = wisply_core::git();
    cmd.args(["-c", "core.quotePath=false", "-C"]).arg(root).args(SHOW).args(more);
    cmd.env("GIT_OPTIONAL_LOCKS", "0").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW_BELOW_NORMAL: u32 = 0x0800_4000;
        cmd.creation_flags(NO_WINDOW_BELOW_NORMAL);
    }
    let mut child = cmd.spawn().ok()?;
    // Git reads all of them before it answers.
    let told = child.stdin.take()?.write_all((hashes.join("\n") + "\n").as_bytes());
    if told.is_err() {
        let _ = child.kill();
        let _ = child.wait();
        return None;
    }
    Some(child)
}

/// Those of the commits that changed some files of the map, but not too many.
fn telling<'a>(root: &Path, hashes: &[&'a str], mapped: &HashSet<String>) -> Option<Vec<&'a str>> {
    let out = show(root, &["--name-only", "--format=%x01%H"], hashes)?.wait_with_output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let count = |files: &str| files.lines().filter(|f| mapped.contains(*f)).count();
    let few: HashSet<&str> = text
        .split('\u{1}')
        .filter_map(|c| c.split_once('\n'))
        .filter(|(_, files)| (1..=MOST_FILES).contains(&count(files)))
        .map(|(hash, _)| hash)
        .collect();
    out.status.success().then(|| hashes.iter().copied().filter(|h| few.contains(h)).collect())
}

fn keep(db: &Connection, commit: &Commit, files: &HashMap<String, Now>) -> rusqlite::Result<()> {
    let title = words_of(&KIND.replace(&commit.title, ""), TITLE_WORDS).join(" ");
    let text = words_of(&commit.text, TEXT_WORDS).join(" ");
    let rows = |all: Vec<String>| all.join("\n");
    let names = rows(touched(commit, files).into_iter().map(|(path, name)| format!("{path}\t{name}")).collect());
    let mine = commit.files.iter().filter(|(path, _)| files.contains_key(path));
    let changed = rows(mine.map(|(path, new)| format!("{path}\t{}", new.len().max(1))).collect());
    db.prepare_cached("insert or replace into commits(hash, title, text, names, files) values (?1, ?2, ?3, ?4, ?5)")?
        .execute(params![commit.hash, title, text, names, changed])
        .map(|_| ())
}

impl Index {
    /// Reads the commits the map does not know yet and says how many said something. `go_on` is asked before each
    /// one; what is left then comes the next time.
    pub fn learn(&mut self, go_on: impl Fn() -> bool) -> rusqlite::Result<usize> {
        let head = Repo::of(&self.root).and_then(|repo| repo.head());
        let learned: Option<String> =
            self.db.query_row("select v from meta where k = 'learned'", [], |r| r.get(0)).ok();
        if head.is_some() && head == learned {
            return Ok(0);
        }
        let most = MOST_COMMITS.to_string();
        let mut args = vec!["rev-list", "--no-merges", "-n", &most, "HEAD"];
        if !self.root.join(".git").exists() {
            args.extend(["--", "."]);
        }
        let Some(all) = git(&self.root, &args) else { return Ok(0) };
        let read = |db: &Connection, sql: &str| -> rusqlite::Result<HashSet<String>> {
            db.prepare(sql)?.query_map([], |r| r.get(0))?.collect()
        };
        let known = read(&self.db, "select hash from commits")?;
        let new: Vec<&str> = all.lines().filter(|h| !known.contains(*h)).collect();
        if new.is_empty() {
            if let Some(head) = head {
                self.db.execute("insert or replace into meta(k, v) values ('learned', ?1)", [head])?;
            }
            return Ok(0);
        }
        let mapped = read(&self.db, "select path from files")?;
        let Some(telling) = telling(&self.root, &new, &mapped) else { return Ok(0) };
        let spoken: HashSet<&str> = telling.iter().copied().collect();
        let tx = self.db.transaction()?;
        for hash in new.iter().filter(|h| !spoken.contains(*h)) {
            tx.execute("insert or ignore into commits(hash) values (?1)", [hash])?;
        }
        if known.len() > 2 * MOST_COMMITS {
            let current: HashSet<&str> = all.lines().collect();
            for hash in known.iter().filter(|h| !current.contains(h.as_str())) {
                tx.execute("delete from commits where hash = ?1", [hash])?;
            }
        }
        tx.commit()?;
        if telling.is_empty() {
            return Ok(0);
        }
        self.read_commits(&telling, &mapped, go_on)
    }

    fn read_commits(
        &mut self,
        hashes: &[&str],
        mapped: &HashSet<String>,
        go_on: impl Fn() -> bool,
    ) -> rusqlite::Result<usize> {
        let Some(mut git) = show(&self.root, LINES, hashes) else { return Ok(0) };
        let Some(out) = git.stdout.take() else { return Ok(0) };
        let (mut files, mut read): (HashMap<String, Now>, _) = (HashMap::new(), 0);
        let mut tx = Some(self.db.unchecked_transaction()?);
        let mut failed = None;
        commits(BufReader::new(out), |commit| {
            let mut one = || -> rusqlite::Result<()> {
                for (path, _) in commit.files.iter().filter(|(path, _)| mapped.contains(path)) {
                    if !files.contains_key(path) {
                        files.insert(path.clone(), now(&self.root, &self.db, path)?);
                    }
                }
                keep(&self.db, &commit, &files)?;
                read += 1;
                if read % SAVE == 0 {
                    // A question in between already uses them, and nobody else waits long to write.
                    if let Some(tx) = tx.take() {
                        grown(&tx)?;
                        tx.commit()?;
                    }
                    files.clear();
                    tx = Some(self.db.unchecked_transaction()?);
                }
                Ok(())
            };
            failed = one().err();
            failed.is_none() && go_on()
        });
        let _ = git.kill();
        let _ = git.wait();
        if let Some(e) = failed {
            return Err(e);
        }
        if let Some(tx) = tx.take() {
            grown(&tx)?;
            tx.commit()?;
        }
        Ok(read)
    }
}

/// The entries of a map a commit changed, each with how much of the commit is about it (0 to 1).
type Shares = Vec<Vec<(u32, f32)>>;

/// The commits of a map, ready to be asked.
#[derive(Default)]
pub struct Past {
    words: HashMap<String, Vec<(u32, f32)>>,
    pub names: Shares,
    pub files: Shares,
}

impl Past {
    /// `file` knows the number of a path, `names` those of a name in a file.
    pub fn load<'a>(
        db: &Connection,
        file: impl Fn(&str) -> Option<u32>,
        names: impl Fn(u32, &str) -> &'a [u32],
    ) -> rusqlite::Result<Past> {
        let mut past = Past::default();
        let mut q = db.prepare("select title, text, names, files from commits where files <> '' order by rowid")?;
        let mut rows = q.query([])?;
        while let Some(r) = rows.next()? {
            let (title, text): (String, String) = (r.get(0)?, r.get(1)?);
            let (named, changed): (String, String) = (r.get(2)?, r.get(3)?);
            let mut words: HashMap<String, f32> = text.split(' ').map(|w| (stem(w), TEXT)).collect();
            words.extend(title.split(' ').map(|w| (stem(w), 1.0)));
            words.remove("");
            let at = past.names.len() as u32;
            for (word, much) in words {
                past.words.entry(word).or_default().push((at, much));
            }
            let named: Vec<(&str, &str)> = named.lines().filter_map(|l| l.split_once('\t')).collect();
            let share = (FULL_NAMES / named.len().max(1) as f32).min(1.0);
            let found = named.iter().filter_map(|(path, name)| Some((file(path)?, *name)));
            past.names.push(found.flat_map(|(at, name)| names(at, name)).map(|at| (*at, share)).collect());
            let changed: Vec<(&str, f32)> = changed
                .lines()
                .filter_map(|l| l.split_once('\t'))
                .filter_map(|(p, n)| Some((p, n.parse().ok()?)))
                .collect();
            let all: f32 = changed.iter().map(|(_, n)| n).sum::<f32>() * FULL_SHARE;
            let share = (FULL_FILES / changed.len().max(1) as f32).min(1.0);
            let found = changed.iter().filter_map(|(path, n)| Some((file(path)?, (n / all).min(1.0) * share)));
            past.files.push(found.collect());
        }
        Ok(past)
    }

    /// The commits that say a word.
    pub fn saying(&self, word: &str) -> &[(u32, f32)] {
        self.words.get(word).map_or(&[], Vec::as_slice)
    }
}

/// Adds up how much some commits are about each entry of a map.
pub struct Tally {
    sum: Vec<f32>,
    touched: Vec<u32>,
}

impl Tally {
    pub fn new(entries: usize) -> Tally {
        Tally { sum: vec![0.0; entries], touched: Vec::new() }
    }

    pub fn count(&mut self, commits: &[(u32, f32)], shares: &Shares) {
        for (commit, much) in commits {
            for (at, share) in &shares[*commit as usize] {
                if self.sum[*at as usize] == 0.0 {
                    self.touched.push(*at);
                }
                self.sum[*at as usize] += much * share;
            }
        }
    }

    /// How many entries were counted.
    pub fn met(&self) -> usize {
        self.touched.len()
    }

    /// Hands every entry over with how sure it is (0 to 1), and is empty again.
    pub fn take(&mut self, mut each: impl FnMut(u32, f32)) {
        for at in self.touched.drain(..) {
            let sum = std::mem::take(&mut self.sum[at as usize]);
            each(at, sum / (sum + 1.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_log_is_read_commit_by_commit() {
        let log = "\u{1}aa\nfix(web): keep the cookie\nIt was lost.\n\nSigned-off-by: A <a@b.c>\n\u{3}\n\n\
                   diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n+++ b/src/a.rs\n\
                   @@ -1 +1,3 @@ fn x\n-old line that went away\n+let cookie = jar.keep();\n+}\n+++ b/not/a/file.rs\n\
                   @@ -9 +9 @@\n+second place of the file\n\
                   diff --git a/gone.rs b/gone.rs\n--- a/gone.rs\n+++ /dev/null\n@@ -1 +0,0 @@\n-was here a long time\n\
                   \u{1}bb\nsecond\n\u{3}\n";
        let mut all = Vec::new();
        commits(log.as_bytes(), |c| {
            all.push(c);
            true
        });
        assert_eq!((all.len(), all[0].hash.as_str(), all[1].title.as_str()), (2, "aa", "second"));
        assert_eq!((all[0].title.as_str(), all[0].text.trim()), ("fix(web): keep the cookie", "It was lost."));
        let lines = ["let cookie = jar.keep();", "++ b/not/a/file.rs", "second place of the file"].map(String::from);
        assert_eq!(all[0].files, [("src/a.rs".to_string(), lines.to_vec())]);
        let mut count = 0;
        commits(log.as_bytes(), |_| {
            count += 1;
            false
        });
        assert_eq!(count, 1, "it stops when it is told to");
    }

    #[test]
    fn many_commits_say_more_than_one_and_a_tally_starts_empty_again() {
        let shares: Shares = vec![vec![(0, 1.0), (2, 0.5)], vec![(2, 1.0)]];
        let mut tally = Tally::new(3);
        tally.count(&[(0, 1.0), (1, 1.0)], &shares);
        assert_eq!(tally.met(), 2);
        let mut got = Vec::new();
        tally.take(|at, sure| got.push((at, sure)));
        assert_eq!(got, [(0, 0.5), (2, 0.6)]);
        assert_eq!(tally.met(), 0);
        tally.count(&[(1, 0.0)], &shares);
        tally.take(|_, sure| assert_eq!(sure, 0.0));
    }
}
