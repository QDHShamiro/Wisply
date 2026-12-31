//! The places in a project a request is about, so that an AI gets them with the request and need not search for them.

use std::collections::{HashMap, HashSet};
use std::fs;

use super::ask::{SECTION, Sym};
use super::comments;
use super::find::{Lex, SAID};
use super::index::{Index, Times, lang_of};
use super::words::{query_terms, synonyms};

const FILES: usize = 8;
const OF_ONE_FILE: usize = 4;
/// A request is about this project when one of so many first names fits it.
const FIRST: usize = 8;
/// A word says something as long as no more than this part of the names is told by it.
const RARE: f32 = 0.05;
const RARE_LEAST: usize = 3;
/// A name that fits holds so many words of the request, and this part of those the project knows at all.
const WORDS: usize = 2;
const PART: f32 = 0.3;
/// Annotations can stand between the first line of a name and the name itself.
const HEAD: usize = 4;
const USES: i64 = 60;
/// A request asks where something is done, and texts, pages and settings do nothing.
const NO_CODE: &[&str] = &["markdown", "toml", "yaml", "css", "html"];

#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub path: String,
    pub line: i64,
    pub name: String,
    /// The line of the name as it stands in the file now, and the comment next to it.
    pub code: String,
    pub said: String,
}

/// The name of the function each use of a name stands in, by file and line.
pub type Uses = HashMap<(String, i64), String>;

/// Whether a file does something, other than a text, a page or settings.
pub fn is_code(path: &str) -> bool {
    lang_of(path).is_some_and(|lang| !NO_CODE.contains(&lang))
}

/// Whether one of these names surely belongs to a request. The search finds something for every text, also for a mail
/// or a thank you, so a name counts only when its own words, its comment or its path hold several of the rarer ones.
fn about(lex: &Lex, text: &str, found: &[&Sym]) -> bool {
    let at: Vec<u32> = found
        .iter()
        .filter_map(|s| lex.docs.binary_search_by_key(&s.id, |d| d.sym.id).ok())
        .map(|i| i as u32)
        .collect();
    let most = RARE_LEAST.max((lex.docs.len() as f32 * RARE) as usize);
    let mut met: Vec<(HashSet<&str>, bool)> = vec![Default::default(); at.len()];
    let terms = query_terms(text);
    let mut known = 0;
    for term in &terms {
        let own = std::iter::once(&term.word).chain(&term.english).map(|w| (w.as_str(), true));
        let alike = if term.english.is_empty() { synonyms(&term.word) } else { Vec::new() };
        let ways: Vec<_> = own
            .chain(alike.into_iter().map(|w| (w, false)))
            .filter_map(|(word, own)| Some((word, own, lex.names.get(word)?)))
            .collect();
        known += usize::from(!ways.is_empty());
        let mut left: HashSet<usize> = (0..at.len()).collect();
        for (word, own, list) in ways {
            if list.iter().filter(|(_, much)| *much >= SAID).count() > most {
                continue;
            }
            left.retain(|n| {
                let says = list.binary_search_by_key(&at[*n], |(doc, _)| *doc).is_ok_and(|i| list[i].1 >= SAID);
                if says {
                    met[*n].0.insert(word);
                    met[*n].1 |= own;
                }
                !says
            });
        }
    }
    met.iter().any(|(words, own)| *own && words.len() >= WORDS && words.len() as f32 >= PART * known as f32)
}

impl Index {
    /// Where a name is used and in which function, only for files that are still as the map read them.
    pub fn uses(&self, name: &str) -> rusqlite::Result<Uses> {
        let mut q = self.db.prepare_cached(
            "select r.path, r.line, r.caller, f.mtime from refs r join files f on f.path = r.path
             where r.low = ?1 and r.name = ?2 and r.caller <> '' limit ?3",
        )?;
        let mut times = Times::new(&self.root);
        let mut out = Uses::new();
        let mut rows = q.query(rusqlite::params![name.to_lowercase(), name, USES])?;
        while let Some(row) = rows.next()? {
            let (path, read): (String, f64) = (row.get(0)?, row.get(3)?);
            if times.of(&path).is_some_and(|(now, _)| now == read) {
                out.insert((path, row.get(1)?), row.get(2)?);
            }
        }
        Ok(out)
    }

    /// At most `most` places that fit a request, the best file first; none when the request is hardly about this code.
    /// A name that no longer stands where the map has it is left out.
    pub fn places(&mut self, text: &str, most: usize) -> rusqlite::Result<Vec<Place>> {
        let lex = self.lex()?;
        let files = lex.search(text, FILES);
        let code = files
            .iter()
            .flat_map(|names| names.iter().filter(|s| s.kind != SECTION && is_code(&s.path)).take(OF_ONE_FILE));
        let found: Vec<&Sym> = code.copied().collect();
        if !about(lex, text, &found[..found.len().min(FIRST)]) {
            return Ok(Vec::new());
        }
        let found: Vec<Sym> = found.into_iter().cloned().collect();
        let mut texts: HashMap<String, String> = HashMap::new();
        let mut out = Vec::new();
        for sym in found {
            let read = || fs::read_to_string(self.root.join(&sym.path)).unwrap_or_default();
            let rows: Vec<&str> = texts.entry(sym.path.clone()).or_insert_with(read).lines().collect();
            let first = usize::try_from(sym.line - 1).unwrap_or(0).min(rows.len());
            let Some(row) = rows[first..].iter().take(HEAD).find(|row| row.contains(&sym.name)) else { continue };
            let (code, said) = (row.trim().to_string(), comments::beside(&rows, sym.line));
            out.push(Place { path: sym.path, line: sym.line, name: sym.name, code, said });
            if out.len() == most {
                break;
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::params;

    /// A project of one file, with its names read into the map by hand.
    fn project(tag: &str, source: &str, names: &[(&str, i64)]) -> Index {
        let dir = std::env::temp_dir().join(format!("code-places-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let root = dir.join("proj");
        fs::create_dir_all(root.join("src")).unwrap();
        fs::write(root.join("src/text.rs"), source).unwrap();
        let index = Index::open(&dir, &root).unwrap();
        let rows: Vec<&str> = source.lines().collect();
        for (name, line) in names {
            index
                .db
                .execute(
                    "insert into symbols(path, name, low, kind, line, end_line, parent, sig, doc)
                     values ('src/text.rs', ?1, ?2, 'function', ?3, ?3, '', '', ?4)",
                    params![name, name.to_lowercase(), line, comments::above(&rows, *line)],
                )
                .unwrap();
        }
        index
    }

    const SOURCE: &str =
        "/// Removes colour codes from the output\n/// of a terminal.\nfn strip_ansi() {}\n\nfn open() {}\n";

    #[test]
    fn a_request_about_the_code_gets_the_line_and_the_comment_of_a_name() {
        let mut index = project("fits", SOURCE, &[("strip_ansi", 3), ("open", 5)]);
        let found = index.places("Which function removes the colour codes from terminal output?", 9).unwrap();
        let first = Place {
            path: "src/text.rs".into(),
            line: 3,
            name: "strip_ansi".into(),
            code: "fn strip_ansi() {}".into(),
            said: "Removes colour codes from the output of a terminal.".into(),
        };
        assert_eq!(found.first(), Some(&first));
        assert!(index.places("Which function removes the colour codes from terminal output?", 1).unwrap().len() == 1);
    }

    #[test]
    fn a_text_that_is_not_about_the_code_gets_nothing() {
        let mut index = project("other", SOURCE, &[("strip_ansi", 3), ("open", 5)]);
        for text in ["thanks, go on", "Write a mail to my teacher that I am ill", "open the door", ""] {
            assert_eq!(index.places(text, 9).unwrap(), [], "{text}");
        }
    }

    #[test]
    fn a_name_that_moved_away_is_left_out() {
        let mut index = project("moved", SOURCE, &[("strip_ansi", 3)]);
        fs::write(index.root.join("src/text.rs"), "fn other() {}\n").unwrap();
        assert_eq!(index.places("Which function removes the colour codes from terminal output?", 9).unwrap(), []);
    }

    #[test]
    fn a_use_is_told_with_its_function_until_the_file_changes() {
        let index = project("uses", SOURCE, &[]);
        let (now, _) = Times::new(&index.root).of("src/text.rs").unwrap();
        let read = |at: f64| {
            let file = "insert or replace into files(path, mtime, lang, lines) values ('src/text.rs', ?1, 'rust', 5)";
            index.db.execute(file, [at]).unwrap();
        };
        for (name, line, caller) in [("strip_ansi", 5, "open"), ("Strip_Ansi", 4, "other"), ("strip_ansi", 1, "")] {
            index
                .db
                .execute(
                    "insert into refs(path, name, low, line, caller) values ('src/text.rs', ?1, ?2, ?3, ?4)",
                    params![name, name.to_lowercase(), line, caller],
                )
                .unwrap();
        }
        read(now);
        assert_eq!(index.uses("strip_ansi").unwrap(), Uses::from([(("src/text.rs".into(), 5), "open".into())]));
        read(now - 1.0);
        assert_eq!(index.uses("strip_ansi").unwrap(), Uses::new(), "the lines may have moved");
    }
}
