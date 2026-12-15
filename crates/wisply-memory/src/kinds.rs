use std::collections::HashSet;

use rusqlite::params;

use super::store::{Note, Store, note_of};

impl Store {
    /// Notes of one kind written by one source, newest first. A project keeps its own notes and the
    /// global ones; an empty project keeps all.
    pub fn of_kind(&self, kind: &str, source: &str, project: &str, limit: usize) -> rusqlite::Result<Vec<Note>> {
        let mut stmt = self.db.prepare(
            "select * from notes where kind = ?1 and source = ?2 and (?3 = '' or project = ?3 or project = '') \
             order by updated desc limit ?4",
        )?;
        stmt.query_map(params![kind, source, project, limit as i64], note_of)?.collect()
    }

    /// The ids of all notes of one kind and source, to search only among them.
    pub fn kind_ids(&self, kind: &str, source: &str) -> rusqlite::Result<HashSet<i64>> {
        let mut stmt = self.db.prepare("select id from notes where kind = ?1 and source = ?2")?;
        stmt.query_map(params![kind, source], |r| r.get(0))?.collect()
    }
}

#[cfg(test)]
mod tests {
    use crate::{NewNote, Store};

    #[test]
    fn notes_of_a_kind_come_newest_first_with_the_global_ones() {
        let home = std::env::temp_dir().join(format!("lt-kinds-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let mut s = Store::open(&home).unwrap();
        let add = |s: &mut Store, project: &str, kind: &str, title: &str, source: &str| {
            s.add_note(&NewNote { project, kind, title, body: "", source, session: "" }).unwrap().unwrap()
        };
        let old = add(&mut s, "Shop", "example", "Landing page with one big photo", "pyramid");
        let global = add(&mut s, "", "example", "Short buttons, no walls of text", "pyramid");
        let other = add(&mut s, "Bot", "example", "Bot replies in one line", "pyramid");
        add(&mut s, "Shop", "example", "Typed by hand", "user");
        add(&mut s, "Shop", "decision", "Payments with Stripe", "pyramid");
        s.db.execute("update notes set updated = updated - 100 where id = ?1", [old]).unwrap();
        let shop: Vec<i64> = s.of_kind("example", "pyramid", "Shop", 10).unwrap().into_iter().map(|n| n.id).collect();
        assert_eq!(shop, [global, old]);
        assert_eq!(s.of_kind("example", "pyramid", "", 10).unwrap().len(), 3);
        assert_eq!(s.of_kind("example", "pyramid", "Shop", 1).unwrap().len(), 1);
        let ids = s.kind_ids("example", "pyramid").unwrap();
        assert!(ids.len() == 3 && ids.contains(&other), "{ids:?}");
        let _ = std::fs::remove_dir_all(&home);
    }
}
