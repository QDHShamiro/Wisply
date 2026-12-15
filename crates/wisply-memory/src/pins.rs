use rusqlite::params;

use super::store::{Note, Store, note_of};

pub const PIN_MAX: usize = 10;
const PIN_KINDS: &[&str] = &["rule", "decision", "fact", "preference", "feedback", "reference", "pattern", "mistake"];

impl Store {
    /// Pins or unpins a note: at most `PIN_MAX` rules and facts per project, shown at every start.
    pub fn pin(&mut self, id: i64, on: bool) -> rusqlite::Result<Result<Note, String>> {
        let Some(n) = self.note(id)? else { return Ok(Err(format!("no note #{id}"))) };
        if on && n.pinned {
            return Ok(Ok(n));
        }
        if on {
            if !PIN_KINDS.contains(&n.kind.as_str()) {
                return Ok(Err(format!("#{id} is a {}: only rules, decisions and facts can be pinned", n.kind)));
            }
            if n.superseded_by != 0 {
                return Ok(Err(format!("#{id} was replaced by #{}", n.superseded_by)));
            }
            let held: i64 = self.db.query_row(
                "select count(*) from notes where pinned = 1 and project = ?1 and superseded_by = 0",
                [&n.project],
                |r| r.get(0),
            )?;
            if held as usize >= PIN_MAX {
                let place = if n.project.is_empty() { "global" } else { &n.project };
                return Ok(Err(format!("{PIN_MAX} pins already in {place}: wisply pins drop <id> first")));
            }
        }
        self.db.execute("update notes set pinned = ?2 where id = ?1", params![id, i64::from(on)])?;
        Ok(Ok(Note { pinned: on, ..n }))
    }

    /// The pinned notes of a project, then the global ones.
    pub fn pinned(&self, project: &str, limit: usize) -> rusqlite::Result<Vec<Note>> {
        let mut stmt = self.db.prepare(
            "select * from notes where pinned = 1 and superseded_by = 0 and project in (?1, '') \
             order by project = ?1 desc, updated desc limit ?2",
        )?;
        stmt.query_map(params![project, limit as i64], note_of)?.collect()
    }

    /// Rules and facts that were found and opened most, not pinned yet.
    pub fn pin_suggestions(&self, project: &str, limit: usize) -> rusqlite::Result<Vec<Note>> {
        let kinds = PIN_KINDS.iter().map(|k| format!("'{k}'")).collect::<Vec<_>>().join(",");
        let mut stmt = self.db.prepare(&format!(
            "select * from notes where pinned = 0 and superseded_by = 0 and hits + used > 0 and kind in ({kinds}) \
             and project in (?1, '') order by used * 3 + hits desc, updated desc limit ?2"
        ))?;
        stmt.query_map(params![project, limit as i64], note_of)?.collect()
    }
}
