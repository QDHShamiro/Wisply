//! Full-text search over the kept outputs: `wisply more --search "words"`.
//! The index (SQLite FTS5, one table with Porter stemming for words, one trigram table for
//! paths, names and parts of words) is brought up to date when a search runs, never in the
//! hook. Hits from both tables are merged by reciprocal rank.

use rusqlite::{Connection, params};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const CHUNK_BYTES: usize = 4096;
const CHUNK_LINES: usize = 40;
const FETCH: usize = 300;
const RRF_K: f64 = 60.0;
const HITS: usize = 6;
const HIT_LINES: usize = 6;
const LINE_CHARS: usize = 240;
const OUT_CHARS: usize = 4000;
const WIDEN_UNDER: usize = 3;
const SCHEMA: i64 = 1;

/// `wisply more --search "words"` (or `-s`) with the scope flags.
pub fn wanted(args: &[String]) -> bool {
    args.iter().any(|a| a == "--search" || a == "-s" || a.starts_with("--search="))
}

/// Runs `wisply more --search "words" [--all|--session|--project]`; other words count too.
pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let mut scope = Scope::Project;
    let mut query: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--search" | "-s" => query.extend(it.next().cloned()),
            "--all" => scope = Scope::All,
            "--session" => scope = Scope::Session,
            "--project" => scope = Scope::Project,
            _ if a.starts_with("--search=") => query.push(a["--search=".len()..].to_string()),
            _ if a.starts_with("--") => {}
            _ => query.push(a.clone()),
        }
    }
    let here = std::env::current_dir().map(|d| project(&d)).unwrap_or_default();
    let sid = std::env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    match search(&crate::kept::state(home), &query.join(" "), scope, &here, &sid) {
        Ok(text) => {
            println!("{}", wisply_memory::scrub(&text));
            ExitCode::SUCCESS
        }
        Err(why) => {
            println!("err: {why} -> try: wisply more --search \"words\" [--all|--session]");
            ExitCode::from(1)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scope {
    Project,
    Session,
    All,
}

#[derive(Clone, Default)]
struct Meta {
    t: u64,
    sid: String,
    cwd: String,
    tool: String,
    what: String,
}

struct Hit {
    id: i64,
    r: String,
    line: i64,
    last: i64,
}

fn open(state: &Path) -> rusqlite::Result<Connection> {
    let _ = fs::create_dir_all(state);
    let db = Connection::open(state.join("index.db"))?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.pragma_update(None, "journal_mode", "WAL")?;
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    if version != SCHEMA {
        db.execute_batch(
            "drop table if exists src; drop table if exists chunk; drop table if exists words; drop table if exists grams;",
        )?;
    }
    db.execute_batch(
        "create table if not exists src(ref text primary key, t integer, sid text, cwd text, tool text, what text);
         create table if not exists chunk(id integer primary key, ref text not null, line integer, last integer);
         create index if not exists chunk_ref on chunk(ref);
         create virtual table if not exists words using fts5(body, tokenize='porter unicode61');
         create virtual table if not exists grams using fts5(body, tokenize='trigram');",
    )?;
    db.pragma_update(None, "user_version", SCHEMA)?;
    Ok(db)
}

/// Ref -> who made it, from both log files (the newest entry of a ref wins).
fn metas(state: &Path) -> HashMap<String, Meta> {
    let mut out = HashMap::new();
    for name in ["log.1.jsonl", "log.jsonl"] {
        let text = fs::read_to_string(state.join(name)).unwrap_or_default();
        for line in text.lines().filter(|l| l.contains("\"ref\"") && l.contains("\"act\":\"cut\"")) {
            let Ok(v) = serde_json::from_str::<Value>(line) else { continue };
            let Some(r) = v["ref"].as_str() else { continue };
            let s = |k: &str| v[k].as_str().unwrap_or_default().to_string();
            out.insert(
                r.to_string(),
                Meta {
                    t: v["t"].as_u64().unwrap_or(0),
                    sid: s("sid"),
                    cwd: s("cwd"),
                    tool: s("tool"),
                    what: s("what"),
                },
            );
        }
    }
    out
}

fn on_disk(out: &Path) -> HashMap<String, PathBuf> {
    let Ok(dir) = fs::read_dir(out) else { return HashMap::new() };
    dir.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let r = name.strip_suffix(".txt").filter(|r| r.starts_with("hr-") && r.len() == 13)?.to_string();
            Some((r, e.path()))
        })
        .collect()
}

/// Brings the index in line with the files on disk. Returns how many outputs it added.
fn sync(db: &mut Connection, state: &Path) -> rusqlite::Result<usize> {
    let disk = on_disk(&state.join("out"));
    let known: HashSet<String> = {
        let mut q = db.prepare("select ref from src")?;
        q.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<_>>()?
    };
    let gone: Vec<&String> = known.iter().filter(|r| !disk.contains_key(*r)).collect();
    let fresh: Vec<(&String, &PathBuf)> = disk.iter().filter(|(r, _)| !known.contains(*r)).collect();
    if gone.is_empty() && fresh.is_empty() {
        return Ok(0);
    }
    let metas = if fresh.is_empty() { HashMap::new() } else { metas(state) };
    let tx = db.transaction()?;
    for r in gone {
        tx.execute("delete from words where rowid in (select id from chunk where ref = ?1)", [r])?;
        tx.execute("delete from grams where rowid in (select id from chunk where ref = ?1)", [r])?;
        tx.execute("delete from chunk where ref = ?1", [r])?;
        tx.execute("delete from src where ref = ?1", [r])?;
    }
    for (r, path) in &fresh {
        let raw = fs::read(path).unwrap_or_default();
        let text = String::from_utf8_lossy(&raw);
        let m = metas.get(*r).cloned().unwrap_or_else(|| Meta { t: modified_ms(path), ..Meta::default() });
        tx.execute(
            "insert or replace into src(ref, t, sid, cwd, tool, what) values (?1, ?2, ?3, ?4, ?5, ?6)",
            params![r, m.t as i64, m.sid, flat(&m.cwd), m.tool, m.what],
        )?;
        for (line, last, body) in chunks(&text) {
            tx.execute("insert into chunk(ref, line, last) values (?1, ?2, ?3)", params![r, line as i64, last as i64])?;
            let id = tx.last_insert_rowid();
            tx.execute("insert into words(rowid, body) values (?1, ?2)", params![id, body])?;
            tx.execute("insert into grams(rowid, body) values (?1, ?2)", params![id, body])?;
        }
    }
    tx.commit()?;
    Ok(fresh.len())
}

fn modified_ms(path: &Path) -> u64 {
    fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_millis() as u64)
}

/// Pieces of at most 4 KB / 40 lines (first line, last line, text). A piece ends early at a
/// blank line or before a heading once it holds half its size, so sections stay together.
pub fn chunks(text: &str) -> Vec<(usize, usize, String)> {
    let mut out = Vec::new();
    let (mut start, mut body, mut n) = (1usize, String::new(), 0usize);
    for (i, line) in text.lines().enumerate() {
        let heading = line.starts_with('#') || line.starts_with("diff --git") || line.starts_with("==>");
        let half = body.len() >= CHUNK_BYTES / 2 || n >= CHUNK_LINES / 2;
        if n > 0 && (body.len() + line.len() > CHUNK_BYTES || n >= CHUNK_LINES || (heading && half)) {
            out.push((start, start + n - 1, std::mem::take(&mut body)));
            (start, n) = (i + 1, 0);
        }
        let line = if line.len() > CHUNK_BYTES { cut_bytes(line, CHUNK_BYTES) } else { line };
        body.push_str(line);
        body.push('\n');
        n += 1;
        if line.trim().is_empty() && half {
            out.push((start, start + n - 1, std::mem::take(&mut body)));
            (start, n) = (i + 2, 0);
        }
    }
    if n > 0 && !body.trim().is_empty() {
        out.push((start, start + n - 1, body));
    }
    out
}

fn cut_bytes(s: &str, max: usize) -> &str {
    let mut end = max.min(s.len());
    while !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

/// Search words: letters, digits and `_`, two or more characters, each once.
pub fn words(query: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    query
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 2 && seen.insert(w.clone()))
        .collect()
}

fn quoted(w: &str) -> String {
    format!("\"{}\"", w.replace('"', "\"\""))
}

fn ranked(db: &Connection, table: &str, query: &str) -> rusqlite::Result<Vec<i64>> {
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let sql = format!("select rowid from {table} where {table} match ?1 order by rank limit {FETCH}");
    let mut q = db.prepare(&sql)?;
    q.query_map([query], |r| r.get(0))?.collect()
}

fn fused(db: &Connection, query: &str) -> rusqlite::Result<Vec<(i64, f64)>> {
    let ws = words(query);
    let word_q = ws.iter().map(|w| quoted(w)).collect::<Vec<_>>().join(" OR ");
    let mut grams: Vec<String> = ws.iter().filter(|w| w.chars().count() >= 3).map(|w| quoted(w)).collect();
    let phrase = query.trim();
    if phrase.chars().count() >= 3 && phrase.contains(|c: char| !(c.is_alphanumeric() || c == ' ')) {
        grams.push(quoted(phrase));
    }
    let mut score: HashMap<i64, f64> = HashMap::new();
    for ids in [ranked(db, "words", &word_q)?, ranked(db, "grams", &grams.join(" OR "))?] {
        for (rank, id) in ids.into_iter().enumerate() {
            *score.entry(id).or_default() += 1.0 / (RRF_K + rank as f64 + 1.0);
        }
    }
    let mut all: Vec<(i64, f64)> = score.into_iter().collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then(b.0.cmp(&a.0)));
    Ok(all)
}

/// The project folder of a working folder: the nearest folder with `.git`, else itself.
pub fn project(cwd: &Path) -> String {
    flat(&cwd.ancestors().find(|p| p.join(".git").exists()).unwrap_or(cwd).to_string_lossy())
}

fn flat(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

fn in_scope(meta: &Meta, scope: Scope, here: &str, sid: &str) -> bool {
    match scope {
        Scope::All => true,
        Scope::Session => !sid.is_empty() && meta.sid == sid,
        Scope::Project => !meta.cwd.is_empty() && (meta.cwd == here || meta.cwd.starts_with(&format!("{here}/"))),
    }
}

fn src_metas(db: &Connection) -> rusqlite::Result<HashMap<String, Meta>> {
    let mut q = db.prepare("select ref, t, sid, cwd, tool, what from src")?;
    let rows = q.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            Meta { t: r.get::<_, i64>(1)? as u64, sid: r.get(2)?, cwd: r.get(3)?, tool: r.get(4)?, what: r.get(5)? },
        ))
    })?;
    rows.collect()
}

fn hits(
    db: &Connection,
    query: &str,
    metas: &HashMap<String, Meta>,
    keep: impl Fn(&Meta) -> bool,
) -> rusqlite::Result<Vec<Hit>> {
    let mut out = Vec::new();
    let mut per_ref: HashMap<String, usize> = HashMap::new();
    let mut q = db.prepare("select ref, line, last from chunk where id = ?1")?;
    for (id, _) in fused(db, query)? {
        let (r, line, last): (String, i64, i64) = q.query_row([id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?;
        if !metas.get(&r).is_some_and(&keep) {
            continue;
        }
        let n = per_ref.entry(r.clone()).or_default();
        if *n >= 2 {
            continue;
        }
        *n += 1;
        out.push(Hit { id, r, line, last });
        if out.len() == HITS {
            break;
        }
    }
    Ok(out)
}

fn ago(t: u64, now: u64) -> String {
    let s = now.saturating_sub(t) / 1000;
    match s {
        _ if t == 0 => "?".into(),
        0..120 => "just now".into(),
        120..7200 => format!("{} min ago", s / 60),
        7200..172_800 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

fn shown_lines(body: &str, first: i64, ws: &[String]) -> Vec<String> {
    let stem = |w: &String| w.chars().take(w.chars().count().saturating_sub(3).max(4)).collect::<String>();
    let stems: Vec<String> = ws.iter().map(stem).collect();
    let all: Vec<(i64, &str)> = body.lines().enumerate().map(|(i, l)| (first + i as i64, l)).collect();
    let mut picked: Vec<&(i64, &str)> = all
        .iter()
        .filter(|(_, l)| {
            let l = l.to_lowercase();
            stems.iter().any(|s| l.contains(s.as_str()))
        })
        .collect();
    if picked.is_empty() {
        picked = all.iter().filter(|(_, l)| !l.trim().is_empty()).take(3).collect();
    }
    picked
        .into_iter()
        .take(HIT_LINES)
        .map(|(n, l)| {
            let l = l.trim_end();
            let l = if l.chars().count() > LINE_CHARS {
                format!("{}...", l.chars().take(LINE_CHARS).collect::<String>())
            } else {
                l.to_string()
            };
            format!("  {n}: {l}")
        })
        .collect()
}

/// Runs a search and renders it. `here` is the project folder, `sid` the session.
pub fn search(state: &Path, query: &str, scope: Scope, here: &str, sid: &str) -> Result<String, String> {
    if words(query).is_empty() && query.trim().chars().count() < 3 {
        return Err("give at least one word with 2+ letters".into());
    }
    let mut db = open(state).map_err(|e| format!("cannot open the search index ({e})"))?;
    sync(&mut db, state).map_err(|e| format!("cannot update the search index ({e})"))?;
    let metas = src_metas(&db).map_err(|e| e.to_string())?;
    let run = |scope: Scope| hits(&db, query, &metas, |m| in_scope(m, scope, here, sid)).map_err(|e| e.to_string());
    let (scope, sid_missing) =
        if scope == Scope::Session && sid.is_empty() { (Scope::Project, true) } else { (scope, false) };
    let mut found = run(scope)?;
    let mut widened = false;
    if found.len() < WIDEN_UNDER && scope != Scope::All {
        let more = run(Scope::All)?;
        widened = more.len() > found.len();
        if widened {
            found = more;
        }
    }
    let place = match (scope, widened) {
        (_, true) | (Scope::All, _) => "all kept outputs",
        (Scope::Session, false) => "this session",
        (Scope::Project, false) => "this project",
    };
    let mut lines: Vec<String> = Vec::new();
    if sid_missing {
        lines.push("! no session id here, searched the project instead".into());
    }
    if found.is_empty() {
        lines.push(format!("no kept output has \"{}\" ({} outputs searched)", query.trim(), metas.len()));
        return Ok(lines.join("\n"));
    }
    let widened_note = if widened { ", the project had too few" } else { "" };
    lines.push(format!("{} hits for \"{}\" in {place}{widened_note}:", found.len(), query.trim()));
    let ws = words(query);
    let now = crate::kept::unix_ms();
    let mut body_q = db.prepare("select body from words where rowid = ?1").map_err(|e| e.to_string())?;
    for h in &found {
        let m = &metas[&h.r];
        let body: String = body_q.query_row([h.id], |r| r.get(0)).unwrap_or_default();
        let label = if m.what.is_empty() { String::new() } else { format!(" {}", m.what) };
        let tool = if m.tool.is_empty() { "?" } else { m.tool.as_str() };
        lines.push(format!("{} L{}-{} · {tool}:{label} · {}", h.r, h.line, h.last, ago(m.t, now)));
        lines.extend(shown_lines(&body, h.line, &ws));
        if lines.iter().map(|l| l.len() + 1).sum::<usize>() > OUT_CHARS {
            break;
        }
    }
    let first = &found[0];
    lines.push(format!("open one: wisply more {} --lines {}-{}", first.r, first.line, first.last));
    Ok(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lt-index-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("out")).unwrap();
        dir
    }

    fn kept(dir: &Path, r: &str, sid: &str, cwd: &str, what: &str, text: &str) {
        fs::write(dir.join("out").join(format!("{r}.txt")), text).unwrap();
        let row = json!({"t": crate::kept::unix_ms(), "sid": sid, "tool": "Bash", "act": "cut", "ref": r, "cwd": cwd, "what": what});
        let mut log = fs::read_to_string(dir.join("log.jsonl")).unwrap_or_default();
        log.push_str(&format!("{row}\n"));
        fs::write(dir.join("log.jsonl"), log).unwrap();
    }

    fn filler(n: usize) -> String {
        (0..n).map(|i| format!("[INFO] step {i} done")).collect::<Vec<_>>().join("\n")
    }

    #[test]
    fn chunks_cover_every_line_once() {
        let text = format!("# A\n{}\n\n# B\n{}", filler(50), filler(90));
        let parts = chunks(&text);
        let total = text.lines().count();
        assert_eq!(parts.first().unwrap().0, 1);
        assert_eq!(parts.last().unwrap().1, total);
        for w in parts.windows(2) {
            assert_eq!(w[0].1 + 1, w[1].0, "gap or overlap in {:?}", (w[0].0, w[0].1, w[1].0));
        }
        assert!(parts.iter().all(|p| p.2.len() <= CHUNK_BYTES + 1 && p.1 - p.0 < CHUNK_LINES));
        assert!(chunks("").is_empty());
        assert!(chunks(&"é".repeat(5000))[0].2.len() <= CHUNK_BYTES + 1);
    }

    #[test]
    fn finds_words_stems_and_paths_in_the_right_scope() {
        let dir = scratch("find");
        let mut log = filler(300);
        log.push_str("\nerror[E0425]: cannot find value `gateway` in src/shop/pay.rs:12\n");
        log.push_str(&filler(100));
        kept(&dir, "hr-aaaaaaaaaa", "s1", "e:/proj/shop", "cargo build", &log);
        kept(
            &dir,
            "hr-bbbbbbbbbb",
            "s2",
            "e:/other",
            "npm test",
            &format!("{}\nThe payment failed twice\n", filler(200)),
        );
        let here = "e:/proj/shop";
        let out = search(&dir, "gateway", Scope::Project, here, "s1").unwrap();
        assert!(out.starts_with("1 hits for \"gateway\" in all kept outputs") || out.contains("this project"), "{out}");
        assert!(out.contains("hr-aaaaaaaaaa L") && out.contains("cannot find value `gateway`"), "{out}");
        let path = search(&dir, "shop/pay.rs", Scope::All, here, "").unwrap();
        assert!(path.contains("hr-aaaaaaaaaa"), "{path}");
        let stem = search(&dir, "payments failing", Scope::All, here, "").unwrap();
        assert!(stem.contains("hr-bbbbbbbbbb") && stem.contains("payment failed"), "{stem}");
        let none = search(&dir, "zebra", Scope::All, here, "").unwrap();
        assert!(none.starts_with("no kept output has \"zebra\""), "{none}");
        fs::remove_file(dir.join("out/hr-bbbbbbbbbb.txt")).unwrap();
        let gone = search(&dir, "payment", Scope::All, here, "").unwrap();
        assert!(!gone.contains("hr-bbbbbbbbbb"), "{gone}");
        assert!(search(&dir, "x", Scope::All, here, "").is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn project_scope_widens_when_it_finds_too_little() {
        let dir = scratch("widen");
        kept(&dir, "hr-cccccccccc", "s1", "e:/a", "x", &format!("{}\nunique marker here\n", filler(50)));
        let out = search(&dir, "unique marker", Scope::Project, "e:/b", "").unwrap();
        assert!(out.contains("in all kept outputs, the project had too few"), "{out}");
        let session = search(&dir, "unique marker", Scope::Session, "e:/a", "").unwrap();
        assert!(session.starts_with("! no session id here"), "{session}");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn scope_rules() {
        let m = Meta { sid: "s".into(), cwd: "e:/proj/sub".into(), ..Meta::default() };
        assert!(in_scope(&m, Scope::Project, "e:/proj", ""));
        assert!(!in_scope(&m, Scope::Project, "e:/pro", ""));
        assert!(in_scope(&m, Scope::Session, "", "s") && !in_scope(&m, Scope::Session, "", ""));
        assert_eq!(words("Fix the E0425 in shop_core, a b"), ["fix", "the", "e0425", "in", "shop_core"]);
    }
}
