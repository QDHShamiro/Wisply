use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::time::UNIX_EPOCH;

use regex::Regex;
use rusqlite::{Transaction, params};

use super::groups::{group_names, set_vault_groups};
use super::store::Store;
use super::text::{oneline, scrub};

const READ_BY: &str = "vecs_read_by";
const BODY_CHARS: usize = 12_000;
const TITLE_CHARS: usize = 200;
const SKIP: &[&str] = &[".obsidian", ".obsidian-mcp", ".trash", "templates", ".git"];
const NESTED: &str = "metadata";
const GROUP_KEYS: &[&str] = &["group", "groups"];
const INDEXES: &[&str] = &["MEMORY.md", super::projects::PROJECTS];
const KIND_DIRS: &[(&str, &str)] = &[
    ("knowledge/mistakes", "mistake"),
    ("knowledge/patterns", "pattern"),
    ("rules", "rule"),
    ("projects", "project"),
    ("sessions", "session"),
    ("eingang", "draft"),
    ("resources", "reference"),
    ("archive", "archive"),
    ("notes", "note"),
];

static FRONT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)\A---\s*\n(.*?)\n---\s*\n").expect("front pattern"));
pub(crate) static HEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?m)^#\s+(.+)$").expect("head pattern"));

pub struct Page {
    pub project: String,
    pub kind: String,
    pub title: String,
    pub body: String,
    pub groups: Vec<String>,
}

pub(crate) fn posix(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

pub(crate) fn front(text: &str) -> (HashMap<String, String>, &str) {
    let Some(m) = FRONT.captures(text) else { return (HashMap::new(), text) };
    let mut meta = HashMap::new();
    let mut parent = String::new();
    for line in m[1].lines() {
        let nested = line.starts_with([' ', '\t']);
        if let Some(item) = line.trim().strip_prefix("- ").filter(|_| nested && GROUP_KEYS.contains(&parent.as_str())) {
            let all: &mut String = meta.entry("groups".to_string()).or_default();
            all.push(',');
            all.push_str(item.trim().trim_matches(['"', '\'']));
            continue;
        }
        let Some((k, v)) = line.split_once(':') else { continue };
        let (k, v) = (k.trim().to_lowercase(), v.trim().trim_matches(['"', '\'']).to_string());
        if !nested {
            parent = if v.is_empty() { k.clone() } else { String::new() };
            meta.insert(k, v);
        } else if parent == NESTED && !k.is_empty() {
            meta.entry(k).or_insert(v);
        }
    }
    let end = m.get(0).map_or(0, |all| all.end());
    (meta, &text[end..])
}

fn kind_of(rel: &str, inbox: &str) -> String {
    let low = rel.to_lowercase();
    if low.starts_with(&format!("{inbox}/")) {
        return "draft".into();
    }
    KIND_DIRS.iter().find(|(prefix, _)| low.starts_with(&format!("{prefix}/"))).map_or("note", |(_, k)| *k).into()
}

fn project_of_rel(rel: &str, meta: &HashMap<String, String>) -> String {
    if let Some(p) = meta.get("project").filter(|p| !p.is_empty()) {
        return p.trim_matches(['[', ']']).rsplit('/').next().unwrap_or("").to_string();
    }
    let parts: Vec<&str> = rel.split('/').collect();
    if parts.len() >= 2 && ["projects", "sessions"].contains(&parts[0].to_lowercase().as_str()) {
        let name = if parts.len() == 2 {
            Path::new(parts[1]).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned())
        } else {
            parts[1].to_string()
        };
        return if name == "general" { String::new() } else { name };
    }
    String::new()
}

pub fn parse(text: &str, rel: &str, claude: bool, inbox: &str) -> Page {
    let (meta, body) = front(text);
    let stem = Path::new(rel).file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
    let given = |k: &str| meta.get(k).filter(|t| !t.is_empty()).cloned();
    let title = given("title")
        .or_else(|| given("name"))
        .or_else(|| HEAD.captures(body).map(|h| h[1].trim().to_string()))
        .unwrap_or(stem);
    if claude {
        let kind = meta.get("type").map(|t| t.trim()).filter(|t| !t.is_empty()).unwrap_or("rule").to_string();
        let body = match meta.get("description").filter(|d| !d.is_empty()) {
            Some(d) => format!("{d}\n{body}"),
            None => body.to_string(),
        };
        return Page { project: String::new(), kind, title, body, groups: groups_of(&meta) };
    }
    let groups = groups_of(&meta);
    Page { project: project_of_rel(rel, &meta), kind: kind_of(rel, inbox), title, body: body.to_string(), groups }
}

/// `group: unstable`, `groups: unstable, edits`, `groups: [a, b]` or a `- name` list below it.
fn groups_of(meta: &HashMap<String, String>) -> Vec<String> {
    let raw: Vec<&str> = GROUP_KEYS.iter().filter_map(|k| meta.get(*k)).map(String::as_str).collect();
    group_names(&raw.join(","))
}

/// A file, its path inside the folder and the time it changed.
pub(crate) type Found = (PathBuf, String, f64);

fn seconds(meta: &fs::Metadata) -> Option<f64> {
    meta.modified().ok()?.duration_since(UNIX_EPOCH).ok().map(|d| d.as_secs_f64())
}

/// The time a file changed as its folder lists it: Windows hands it out with the name, without opening the file.
fn listed(e: &fs::DirEntry) -> Option<f64> {
    if e.file_type().ok()?.is_symlink() {
        return mtime(&e.path());
    }
    e.metadata().ok().as_ref().and_then(seconds)
}

pub(crate) fn walk(dir: &Path, rel: &str, out: &mut Vec<Found>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let sub = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if !SKIP.contains(&name.to_lowercase().as_str()) {
                walk(&e.path(), &sub, out);
            }
        } else if name.to_lowercase().ends_with(".md") {
            out.extend(listed(&e).map(|t| (e.path(), sub, t)));
        }
    }
}

fn files(base: &Path, claude: bool) -> Vec<Found> {
    let mut out = Vec::new();
    if claude {
        if let Ok(entries) = fs::read_dir(base) {
            for e in entries.flatten() {
                let name = e.file_name().to_string_lossy().into_owned();
                if name.ends_with(".md") && !INDEXES.contains(&name.as_str()) && e.path().is_file() {
                    out.extend(listed(&e).map(|t| (e.path(), name, t)));
                }
            }
        }
    } else {
        walk(base, "", &mut out);
    }
    out
}

pub(crate) fn mtime(p: &Path) -> Option<f64> {
    fs::metadata(p).ok().as_ref().and_then(seconds)
}

/// Writes one file page as a note (new or in place, so its number and groups set by hand stay),
/// then the groups named at the top of the file.
fn put_page(
    tx: &Transaction,
    old: Option<i64>,
    page: &Page,
    (source, origin): (&str, &str),
    t: f64,
) -> rusqlite::Result<i64> {
    let title = oneline(&scrub(&page.title), TITLE_CHARS);
    let body: String = scrub(page.body.trim()).chars().take(BODY_CHARS).collect();
    let id = if let Some(id) = old {
        tx.execute(
            "update notes set project = ?1, kind = ?2, title = ?3, body = ?4, updated = ?5 where id = ?6",
            params![page.project, page.kind, title, body, t, id],
        )?;
        id
    } else {
        tx.execute(
            "insert into notes(project, kind, title, body, files, source, created, updated, origin) \
             values (?1, ?2, ?3, ?4, '[]', ?5, ?6, ?6, ?7)",
            params![page.project, page.kind, title, body, source, t, origin],
        )?;
        tx.last_insert_rowid()
    };
    set_vault_groups(tx, id, &page.groups)?;
    Ok(id)
}

impl Store {
    fn index_source(&mut self, source: &str, bases: &[PathBuf], claude: bool, inbox: &str) -> rusqlite::Result<usize> {
        let mut have: HashMap<String, (i64, f64)> = HashMap::new();
        {
            let mut stmt = self.db.prepare("select id, origin, updated from notes where source = ?1")?;
            let rows = stmt.query_map([source], |r| {
                Ok((
                    r.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    (r.get(0)?, r.get::<_, Option<f64>>(2)?.unwrap_or(0.0)),
                ))
            })?;
            for row in rows {
                let (origin, v) = row?;
                have.insert(origin, v);
            }
        }
        let mut seen = HashSet::new();
        let mut scanned = false;
        // Everything is read before the first write: a slow disk must not keep the database locked for a search.
        let mut fresh = Vec::new();
        for base in bases.iter().filter(|b| b.is_dir()) {
            scanned = true;
            for (p, rel, t) in files(base, claude) {
                let origin = format!("{source}:{}", posix(&p));
                seen.insert(origin.clone());
                let old = have.get(&origin).copied();
                if old.is_some_and(|(_, u)| (u - t).abs() < 1.0) {
                    continue;
                }
                let Ok(raw) = fs::read(&p) else { continue };
                let page = parse(&String::from_utf8_lossy(&raw), &rel, claude, inbox);
                fresh.push((old.map(|(id, _)| id), page, origin, t));
            }
        }
        let gone: Vec<i64> =
            have.iter().filter(|(origin, _)| scanned && !seen.contains(*origin)).map(|(_, (id, _))| *id).collect();
        let changed = fresh.len() + gone.len();
        if changed == 0 {
            return Ok(0);
        }
        let tx = self.db.transaction()?;
        for (id, page, origin, t) in &fresh {
            put_page(&tx, *id, page, (source, origin), *t)?;
        }
        for id in gone {
            tx.execute("delete from notes where id = ?1", [id])?;
        }
        tx.commit()?;
        Ok(changed)
    }

    pub fn index_vault(&mut self, vault: &Path, inbox: &str) -> rusqlite::Result<usize> {
        let inbox = inbox.trim_matches('/').to_lowercase();
        let inbox = if inbox.is_empty() { "inbox".to_string() } else { inbox };
        let t = super::store::now();
        let n = self.index_source("vault", &[vault.to_path_buf()], false, &inbox)?;
        self.db.execute(
            "insert into meta(k, v) values ('vault_indexed', ?1) on conflict(k) do update set v = excluded.v",
            [t.to_string()],
        )?;
        Ok(n)
    }

    pub fn index_claude(&mut self, dirs: &[PathBuf]) -> rusqlite::Result<usize> {
        self.index_source("claude", dirs, true, "")
    }

    pub fn index_files(&mut self, vault: &Path, inbox: &str, claude: &[PathBuf]) -> rusqlite::Result<usize> {
        Ok(self.index_vault(vault, inbox)? + self.index_claude(claude)?)
    }

    /// The model whose numbers the notes carry; `None` from the time before it was written down.
    pub fn read_by(&self) -> rusqlite::Result<Option<String>> {
        self.meta(READ_BY)
    }

    /// Another model reads the notes from now on. The numbers of two models do not compare, so with `anew` the ones
    /// that are there go, and the background gives every note new ones.
    pub fn set_read_by(&mut self, model: &str, anew: bool) -> rusqlite::Result<()> {
        if anew {
            self.db.execute("delete from vecs", [])?;
        }
        self.complete = None;
        self.set_meta(READ_BY, model)
    }

    pub fn unembedded(&mut self, limit: usize) -> rusqlite::Result<Vec<(i64, String)>> {
        // The search below reads the numbers of all notes and vectors, and this runs once a minute.
        let state = (self.vec_changes()?, self.note_count()?);
        if self.complete == Some(state) {
            return Ok(Vec::new());
        }
        let mut stmt = self.db.prepare(
            "select n.id, n.title, n.body from notes n where n.id in (select id from notes except select id from vecs) \
             order by n.source = 'user' desc, n.updated desc limit ?1",
        )?;
        let rows = stmt.query_map([limit as i64], |r| {
            let title: String = r.get::<_, Option<String>>(1)?.unwrap_or_default();
            let body: String = r.get::<_, Option<String>>(2)?.unwrap_or_default();
            Ok((r.get(0)?, format!("{title}\n{body}")))
        })?;
        let todo = rows.collect::<rusqlite::Result<Vec<_>>>()?;
        self.complete = todo.is_empty().then_some(state);
        Ok(todo)
    }
}

pub fn claude_dirs(home: &Path) -> Vec<PathBuf> {
    let base = home.join(".claude").join("projects");
    let Ok(entries) = fs::read_dir(base) else { return Vec::new() };
    entries.flatten().map(|e| e.path().join("memory")).filter(|m| m.is_dir()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vault_and_claude_files_become_notes() {
        let base = std::env::temp_dir().join(format!("ltm-vault-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let vault = base.join("Vault");
        let claude = base.join("memory");
        for dir in ["Rules", "Projects/Shop", "Inbox", ".obsidian"] {
            fs::create_dir_all(vault.join(dir)).unwrap();
        }
        fs::create_dir_all(&claude).unwrap();
        fs::write(vault.join("Rules/brave.md"), "---\ntitle: Brave only\n---\nNever Chrome.").unwrap();
        fs::write(vault.join("Projects/Shop/plan.md"), "# The plan\nShip it").unwrap();
        fs::write(vault.join("Inbox/idea.md"), "token: abcdefgh12 secret").unwrap();
        fs::write(vault.join(".obsidian/x.md"), "skip").unwrap();
        fs::write(
            claude.join("feedback_a.md"),
            "---\nname: Short answers\ndescription: keep it short\ntype: feedback\n---\nbody",
        )
        .unwrap();
        fs::write(
            claude.join("project_b.md"),
            "---\nname: Shop server\ndescription: runs on box 2\nmetadata:\n  type: project\n  name: ignored\nkind: x\n  \
             type: wrong\n---\nbody",
        )
        .unwrap();
        fs::write(claude.join("MEMORY.md"), "index").unwrap();
        fs::write(claude.join("PROJECTS.md"), "index").unwrap();
        let mut s = Store::open(&base).unwrap();
        assert_eq!(s.index_files(&vault, "Inbox", std::slice::from_ref(&claude)).unwrap(), 5);
        assert_eq!(s.index_files(&vault, "Inbox", std::slice::from_ref(&claude)).unwrap(), 0);
        let hits = s.search("brave", "", 8, None, 0.0).unwrap();
        let n = &hits[0].note;
        assert_eq!((n.kind.as_str(), n.title.as_str(), n.source.as_str()), ("rule", "Brave only", "vault"));
        assert_eq!(n.path(), Some(posix(&vault.join("Rules/brave.md"))).as_deref());
        let plan = &s.search("plan", "", 8, None, 0.0).unwrap()[0].note;
        assert_eq!((plan.project.as_str(), plan.kind.as_str(), plan.title.as_str()), ("Shop", "project", "The plan"));
        let idea = &s.search("idea secret", "", 8, None, 0.0).unwrap()[0].note;
        assert_eq!((idea.kind.as_str(), idea.title.as_str()), ("draft", "idea"));
        assert!(idea.body.contains("[secret]") && !idea.body.contains("abcdefgh12"));
        let mem = &s.search("short answers", "", 8, None, 0.0).unwrap()[0].note;
        assert_eq!(
            (mem.kind.as_str(), mem.source.as_str(), mem.body.as_str()),
            ("feedback", "claude", "keep it short\nbody")
        );
        let nested = &s.search("shop server box", "", 8, None, 0.0).unwrap()[0].note;
        assert_eq!((nested.kind.as_str(), nested.title.as_str()), ("project", "Shop server"));
        assert_eq!(s.unembedded(10).unwrap().len(), 5);
        fs::remove_file(vault.join("Projects/Shop/plan.md")).unwrap();
        assert_eq!(s.index_files(&vault, "Inbox", std::slice::from_ref(&claude)).unwrap(), 1);
        assert!(s.search("plan", "", 8, None, 0.0).unwrap().is_empty());
        drop(s);
        let _ = fs::remove_dir_all(&base);
    }
}
