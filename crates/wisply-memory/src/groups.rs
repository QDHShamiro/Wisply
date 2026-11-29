//! Named groups of notes. `recall group:unstable "words"` searches only inside one group, so the
//! answer is shorter and has no hits from other topics. A note can sit in several groups, and a
//! project folder counts as a group of its own name (notes kept in `E:\Unstable` are in `unstable`).

use std::collections::{HashMap, HashSet};

use rusqlite::{Transaction, params, params_from_iter};

use super::expand::near;
use super::store::{Note, Store, note_of};
use super::text::fts_query;

const NAME_CHARS: usize = 40;
const PREFIX_MIN: usize = 3;
pub const BY_USER: &str = "user";
pub const BY_VAULT: &str = "vault";

/// One group and how many notes it holds; `folder` when it only exists as a project folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupCount {
    pub name: String,
    pub notes: usize,
    pub folder: bool,
}

/// Lower case, spaces become '-', only letters, digits, '-' and '_' stay. Empty when nothing is
/// left or only digits are (those are note numbers).
pub fn group_name(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.trim().trim_start_matches('#').chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch);
        } else if matches!(ch, ' ' | '\t' | '.' | '/' | '\\') && !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(NAME_CHARS).collect();
    if out.chars().all(|c| c.is_ascii_digit() || c == '-') { String::new() } else { out }
}

/// `unstable, Edits` → `["unstable", "edits"]`, each name once. Brackets of a list are dropped.
pub fn group_names(raw: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for name in raw.trim().trim_start_matches('[').trim_end_matches(']').split(',').map(group_name) {
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// The group a typed name means: the exact one, else one it is the start of (`unst` →
/// `unstable`), else one typo away (`unstabel` → `unstable`). On a tie the bigger group wins.
pub fn closest(want: &str, all: &[GroupCount]) -> Option<String> {
    if want.is_empty() {
        return None;
    }
    if all.iter().any(|g| g.name == want) {
        return Some(want.to_string());
    }
    let bigger = |a: &&GroupCount, b: &&GroupCount| a.notes.cmp(&b.notes).then_with(|| b.name.cmp(&a.name));
    let starts = |g: &&GroupCount| want.chars().count() >= PREFIX_MIN && g.name.starts_with(want);
    let typo = |g: &&GroupCount| near(want, &g.name);
    all.iter().filter(starts).max_by(bigger).or_else(|| all.iter().filter(typo).max_by(bigger)).map(|g| g.name.clone())
}

/// Puts the vault groups of one file note in place (`group:` / `groups:` at the top of the file);
/// groups set by hand stay.
pub(crate) fn set_vault_groups(tx: &Transaction, id: i64, groups: &[String]) -> rusqlite::Result<()> {
    tx.execute("delete from note_groups where note = ?1 and by = ?2", params![id, BY_VAULT])?;
    for g in groups {
        tx.execute("insert or ignore into note_groups(note, grp, by) values (?1, ?2, ?3)", params![id, g, BY_VAULT])?;
    }
    Ok(())
}

impl Store {
    /// Adds every note in `ids` to every group in `groups`; returns how many links are new.
    pub fn group_add(&mut self, ids: &[i64], groups: &[String], by: &str) -> rusqlite::Result<usize> {
        let tx = self.db.transaction()?;
        let mut added = 0;
        {
            let mut stmt = tx.prepare_cached(
                "insert or ignore into note_groups(note, grp, by) select id, ?2, ?3 from notes where id = ?1",
            )?;
            for id in ids {
                for g in groups {
                    added += stmt.execute(params![id, g, by])?;
                }
            }
        }
        tx.commit()?;
        Ok(added)
    }

    /// Takes the notes out of the group (only links set by hand or by a vault file, a project
    /// folder stays its own group).
    pub fn group_drop(&mut self, ids: &[i64], group: &str) -> rusqlite::Result<usize> {
        let mut stmt = self.db.prepare_cached("delete from note_groups where note = ?1 and grp = ?2")?;
        let mut gone = 0;
        for id in ids {
            gone += stmt.execute(params![id, group])?;
        }
        Ok(gone)
    }

    /// The groups each note was put in (not its project folder, that one shows as the project).
    pub fn groups_of(&self, ids: &[i64]) -> rusqlite::Result<HashMap<i64, Vec<String>>> {
        let mut out: HashMap<i64, Vec<String>> = HashMap::new();
        if ids.is_empty() {
            return Ok(out);
        }
        let marks = vec!["?"; ids.len()].join(",");
        let mut stmt =
            self.db.prepare(&format!("select note, grp from note_groups where note in ({marks}) order by grp"))?;
        let rows =
            stmt.query_map(params_from_iter(ids.iter()), |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
        for row in rows {
            let (id, g) = row?;
            out.entry(id).or_default().push(g);
        }
        Ok(out)
    }

    /// Every group with its size: the groups notes were sorted into first (a store has hundreds of
    /// project folders, which would hide them), then the folders, each biggest first.
    pub fn groups(&self) -> rusqlite::Result<Vec<GroupCount>> {
        let mut stmt = self.db.prepare_cached(
            "select g, count(distinct id), min(f) from (select grp g, note id, 0 f from note_groups \
             union all select lower(project), id, 1 from notes where project != '') group by g",
        )?;
        let rows = stmt.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?, r.get::<_, i64>(2)?)))?;
        let mut merged: HashMap<String, GroupCount> = HashMap::new();
        for row in rows {
            let (raw, n, f) = row?;
            let name = group_name(&raw);
            if name.is_empty() {
                continue;
            }
            let g = merged.entry(name.clone()).or_insert(GroupCount { name, notes: 0, folder: true });
            g.notes += usize::try_from(n).unwrap_or(0);
            g.folder &= f == 1;
        }
        let mut all: Vec<GroupCount> = merged.into_values().collect();
        all.sort_by(|a, b| a.folder.cmp(&b.folder).then(b.notes.cmp(&a.notes)).then_with(|| a.name.cmp(&b.name)));
        Ok(all)
    }

    /// The group a typed name means (see `closest`). The exact name is checked without counting
    /// every group first.
    pub fn group_resolve(&self, raw: &str) -> rusqlite::Result<Option<String>> {
        let want = group_name(raw);
        if want.is_empty() {
            return Ok(None);
        }
        let exact: bool =
            self.db.query_row("select exists(select 1 from note_groups where grp = ?1)", [&want], |r| r.get(0))?;
        if exact || !self.folders_named(&want)?.is_empty() {
            return Ok(Some(want));
        }
        Ok(closest(&want, &self.groups()?))
    }

    /// The raw project names that count as this group (`Unstable` for `unstable`).
    fn folders_named(&self, group: &str) -> rusqlite::Result<Vec<String>> {
        let mut stmt = self.db.prepare_cached("select distinct project from notes where project != ''")?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0))?;
        let mut out = Vec::new();
        for p in rows {
            let p = p?;
            if group_name(&p) == group {
                out.push(p);
            }
        }
        Ok(out)
    }

    fn group_where(&self, group: &str) -> rusqlite::Result<(String, Vec<String>)> {
        let folders = self.folders_named(group)?;
        let mut sql = "id in (select note from note_groups where grp = ?1)".to_string();
        if !folders.is_empty() {
            let marks: Vec<String> = (0..folders.len()).map(|i| format!("?{}", i + 2)).collect();
            sql.push_str(&format!(" or project in ({})", marks.join(",")));
        }
        let mut args = vec![group.to_string()];
        args.extend(folders);
        Ok((sql, args))
    }

    /// The ids of every note in the group, the folder of the same name included.
    pub fn group_members(&self, group: &str) -> rusqlite::Result<HashSet<i64>> {
        let (cond, args) = self.group_where(group)?;
        let mut stmt = self.db.prepare(&format!("select id from notes where {cond}"))?;
        let ids = stmt.query_map(params_from_iter(args.iter()), |r| r.get::<_, i64>(0))?;
        ids.collect()
    }

    /// The newest notes of the group and how many it holds in all.
    pub fn group_notes(&self, group: &str, limit: usize) -> rusqlite::Result<(usize, Vec<Note>)> {
        let (cond, args) = self.group_where(group)?;
        let total: i64 = self.db.query_row(
            &format!("select count(*) from notes where {cond}"),
            params_from_iter(args.iter()),
            |r| r.get(0),
        )?;
        let mut stmt =
            self.db.prepare(&format!("select * from notes where {cond} order by updated desc limit {limit}"))?;
        let notes = stmt.query_map(params_from_iter(args.iter()), note_of)?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok((usize::try_from(total).unwrap_or(0), notes))
    }

    /// The ids of every note that has all these words (for sorting old notes into a group).
    pub fn notes_with(&self, words: &str) -> rusqlite::Result<Vec<i64>> {
        let fq = fts_query(words).replace(" OR ", " AND ");
        if fq.is_empty() {
            return Ok(Vec::new());
        }
        let mut stmt = self.db.prepare_cached("select rowid from notes_fts where notes_fts match ?1 order by rowid")?;
        let ids = stmt.query_map([&fq], |r| r.get::<_, i64>(0))?;
        ids.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(name: &str, notes: usize) -> GroupCount {
        GroupCount { name: name.into(), notes, folder: false }
    }

    #[test]
    fn names_are_folded_and_numbers_are_not_names() {
        assert_eq!(group_name("  Unstable SMP "), "unstable-smp");
        assert_eq!(group_name("#Edits"), "edits");
        assert_eq!(group_name("E:/Unstable"), "e-unstable");
        assert_eq!(group_name("Müll_2"), "müll_2");
        assert_eq!(group_name("21427"), "");
        assert_eq!(group_name("!!"), "");
        assert_eq!(group_names("[unstable, Edits,unstable, ]"), ["unstable", "edits"]);
    }

    fn store(tag: &str) -> Store {
        let dir = std::env::temp_dir().join(format!("ltm-groups-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        Store::open(&dir).unwrap()
    }

    fn add(s: &mut Store, title: &str, project: &str) -> i64 {
        let n = super::super::NewNote { project, kind: "fact", title, body: "", source: "user", session: "s" };
        s.add_note(&n).unwrap().unwrap()
    }

    #[test]
    fn a_group_search_only_scores_its_own_notes() {
        let mut s = store("search");
        let strong = add(&mut s, "Wemmbu is the strongest fighter on Unstable", "");
        let death = add(&mut s, "Leo died, Spoke killed him", "");
        let other = add(&mut s, "The strongest coffee is espresso", "");
        let folder = add(&mut s, "Strongest timeline per video", "Unstable");
        assert_eq!(s.group_add(&[strong, death, 999], &["unstable".into(), "smp".into()], BY_USER).unwrap(), 4);
        assert_eq!(s.group_add(&[strong], &["unstable".into()], BY_USER).unwrap(), 0, "already in it");
        let everywhere = s.search("strongest", "", 8, None, 0.0).unwrap();
        assert!(everywhere.iter().any(|h| h.note.id == other));
        let members = s.group_members("unstable").unwrap();
        assert_eq!(members, HashSet::from([strong, death, folder]), "the folder Unstable counts as the group");
        let ids: HashSet<i64> = s
            .search_in("strongest", "", 8, None, 0.0, Some(&members))
            .unwrap()
            .into_iter()
            .map(|h| h.note.id)
            .collect();
        assert_eq!(ids, HashSet::from([strong, folder]));
        assert!(s.search_in("strongest", "", 8, None, 0.0, Some(&HashSet::new())).unwrap().is_empty());
        let (total, newest) = s.group_notes("unstable", 2).unwrap();
        assert_eq!((total, newest.len(), newest[0].id), (3, 2, folder));
        assert_eq!(s.groups_of(&[strong, other]).unwrap().get(&strong).unwrap(), &["smp", "unstable"]);
        for title in ["Build one", "Build two", "Build three"] {
            add(&mut s, title, "Big");
        }
        let all = s.groups().unwrap();
        assert_eq!(all[0], GroupCount { name: "unstable".into(), notes: 3, folder: false });
        let order: Vec<&str> = all.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(order, ["unstable", "smp", "big"], "sorted-in groups before a bigger folder");
        assert_eq!(s.group_resolve("Unstabel").unwrap().as_deref(), Some("unstable"));
        assert_eq!(s.group_resolve("garden").unwrap(), None);
        assert_eq!(s.group_drop(&[death], "unstable").unwrap(), 1);
        s.forget(strong).unwrap().unwrap();
        assert_eq!(s.group_members("unstable").unwrap(), HashSet::from([folder]), "links go with the note");
        assert_eq!(s.groups_of(&[death]).unwrap().get(&death).unwrap(), &["smp"]);
        assert_eq!(s.notes_with("strongest coffee").unwrap(), [other]);
    }

    #[test]
    fn vault_files_name_their_groups_at_the_top() {
        let dir = std::env::temp_dir().join(format!("ltm-groups-vault-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let vault = dir.join("vault");
        std::fs::create_dir_all(vault.join("notes")).unwrap();
        let file = vault.join("notes/redunes.md");
        std::fs::write(&file, "---\ngroups:\n  - Unstable\n  - lore\n---\n# Redunes\nMayor of Capital City.\n")
            .unwrap();
        std::fs::write(vault.join("notes/one.md"), "---\ngroup: [edits, unstable]\n---\n# Cut list\n").unwrap();
        let mut s = Store::open(&dir).unwrap();
        s.index_vault(&vault, "inbox").unwrap();
        let members = s.group_members("unstable").unwrap();
        assert_eq!(members.len(), 2);
        let lore = s.group_members("lore").unwrap();
        assert_eq!(lore.len(), 1);
        let id = *lore.iter().next().unwrap();
        s.group_add(&[id], &["mine".into()], BY_USER).unwrap();
        std::fs::write(&file, "---\ngroup: lore\n---\n# Redunes\nRichest player.\n").unwrap();
        let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options().write(true).open(&file).unwrap().set_modified(later).unwrap();
        s.index_vault(&vault, "inbox").unwrap();
        assert_eq!(s.groups_of(&[id]).unwrap().get(&id).unwrap(), &["lore", "mine"], "the hand-set group stays");
        assert_eq!(s.group_members("edits").unwrap().len(), 1);
    }

    #[test]
    fn the_closest_group_is_exact_then_prefix_then_one_typo() {
        let all = [g("unstable", 9), g("unsure", 2), g("wisply", 400)];
        assert_eq!(closest("unstable", &all).as_deref(), Some("unstable"));
        assert_eq!(closest("unst", &all).as_deref(), Some("unstable"));
        assert_eq!(closest("uns", &all).as_deref(), Some("unstable"), "bigger group wins a tie");
        assert_eq!(closest("unstabel", &all).as_deref(), Some("unstable"));
        assert_eq!(closest("wisplx", &all).as_deref(), Some("wisply"));
        assert_eq!(closest("un", &all), None, "too short for a prefix");
        assert_eq!(closest("garden", &all), None);
    }
}
