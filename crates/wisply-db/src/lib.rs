//! Reads the databases of a project: which ones there are, their tables, and the answer to one question. Nothing here
//! can write, and no password is ever part of an answer.

mod address;
mod find;
mod lite;
mod my;
mod pg;
mod redis;
mod schema;
mod show;
mod sql;
mod wire;

use std::path::Path;

pub use find::root_of;

use address::{Kind, Target};
use find::Source;
use schema::Table;

/// How long one question may take.
const WAIT_MS: u64 = 15_000;
const ROWS: usize = 30;
const ROWS_MAX: usize = 1000;
const EXAMPLE_ROWS: usize = 3;
const NAMED: usize = 20;

/// Why it did not work, and what to do next.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct No {
    pub what: String,
    pub next: String,
    /// The encrypted line did not come up; a plain one may.
    tls: bool,
}

impl No {
    fn new(what: impl Into<String>, next: impl Into<String>) -> No {
        No { what: what.into(), next: next.into(), tls: false }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Rows {
    heads: Vec<String>,
    /// `None` is NULL.
    rows: Vec<Vec<Option<String>>>,
    /// There were more rows than asked for.
    more: bool,
}

pub(crate) enum Db {
    Lite(lite::Lite),
    Pg(pg::Pg),
    My(my::My),
}

impl Db {
    fn open(target: &Target) -> Result<Db, No> {
        Ok(match target {
            Target::File(path) => Db::Lite(lite::Lite::open(path)?),
            Target::Server(s) if s.kind == Kind::Postgres => Db::Pg(pg::Pg::open(s)?),
            Target::Server(s) => Db::My(my::My::open(s)?),
        })
    }

    fn kind(&self) -> Option<Kind> {
        match self {
            Db::Lite(_) => None,
            Db::Pg(_) => Some(Kind::Postgres),
            Db::My(_) => Some(Kind::Mysql),
        }
    }

    fn run(&mut self, sql: &str, limit: usize) -> Result<Rows, No> {
        match self {
            Db::Lite(d) => d.run(sql, limit),
            Db::Pg(d) => d.run(sql, limit),
            Db::My(d) => d.run(sql, limit),
        }
    }

    fn title(&self) -> String {
        match self {
            Db::Lite(_) => "SQLite".into(),
            Db::Pg(d) => format!("Postgres {}", d.version),
            Db::My(d) => format!("{} {}", if d.maria { "MariaDB" } else { "MySQL" }, d.version),
        }
    }
}

/// Bytes as somebody can read them: text when they are text, an id for 16 of them, else hex.
pub(crate) fn bytes(raw: &[u8]) -> String {
    let text = std::str::from_utf8(raw).ok().filter(|t| !t.chars().any(|c| c.is_control() && !c.is_whitespace()));
    if let Some(text) = text {
        return text.to_string();
    }
    let hex = |part: &[u8]| part.iter().map(|b| format!("{b:02x}")).collect::<String>();
    if raw.len() == 16 {
        let parts = [&raw[..4], &raw[4..6], &raw[6..8], &raw[8..10], &raw[10..]];
        return parts.map(hex).join("-");
    }
    let rest = if raw.len() > 24 { format!("... ({} bytes)", raw.len()) } else { String::new() };
    format!("0x{}{rest}", hex(&raw[..raw.len().min(24)]))
}

pub struct Ask<'a> {
    /// Where relative files start.
    pub cwd: &'a Path,
    pub root: &'a Path,
    pub words: &'a [String],
    pub max: Option<usize>,
    /// Shows the columns with passwords and keys too.
    pub show: bool,
    /// Shows long values whole.
    pub full: bool,
}

/// What an address or a file means.
fn direct(ask: &Ask<'_>, word: &str) -> Option<Target> {
    let file = || [ask.cwd, ask.root].iter().map(|d| d.join(word)).find(|p| p.is_file()).map(Target::File);
    address::parse(word, ask.cwd).or_else(file)
}

/// What a number or a name of the list means; `None` when the word is neither.
fn listed(word: &str, all: &[Source]) -> Result<Option<Target>, No> {
    if let Ok(n) = word.parse::<usize>() {
        let hit = n.checked_sub(1).and_then(|i| all.get(i));
        return hit.map(|s| Some(s.target.clone())).ok_or_else(|| {
            No::new(format!("no database {n}, this project has {}", all.len()), "wisply db lists them")
        });
    }
    let low = word.to_lowercase();
    if let Some(s) = all.iter().find(|s| s.name.to_lowercase() == low) {
        return Ok(Some(s.target.clone()));
    }
    let near: Vec<&Source> = all.iter().filter(|s| s.name.to_lowercase().contains(&low)).collect();
    Ok(if let [one] = near.as_slice() { Some(one.target.clone()) } else { None })
}

/// The only database a `select` can be meant for: a Redis next to it has no tables.
fn tables_of(all: &[Source]) -> Option<Target> {
    let redis = |t: &Target| matches!(t, Target::Server(s) if s.kind == Kind::Redis);
    let with: Vec<&Source> = all.iter().filter(|s| !redis(&s.target)).collect();
    if let [one] = with.as_slice() { Some(one.target.clone()) } else { None }
}

pub fn run(ask: &Ask<'_>) -> Result<String, No> {
    let first = ask.words.first().map(String::as_str).unwrap_or_default();
    let asks = sql::asks(first);
    let place = if asks || first.is_empty() { None } else { direct(ask, first) };
    if let Some(t) = place {
        return on(ask, &t, &ask.words[1..]);
    }
    let all = find::sources(ask.root);
    if first.is_empty() {
        return Ok(show::list(&all));
    }
    let given = if asks { tables_of(&all) } else { listed(first, &all)? };
    let (target, rest) = match (given, all.as_slice()) {
        (Some(t), _) if asks => (t, ask.words),
        (Some(t), _) => (t, &ask.words[1..]),
        // The only database of a project needs no name.
        (None, [one]) => (one.target.clone(), ask.words),
        (None, []) => return Err(No::new(format!("no database here for `{first}`"), "wisply db <file or address>")),
        (None, _) => {
            return Err(No::new(format!("which database? `{first}` names none of them"), show::list(&all)));
        }
    };
    on(ask, &target, rest)
}

fn on(ask: &Ask<'_>, target: &Target, rest: &[String]) -> Result<String, No> {
    if let Target::Server(s) = target
        && s.kind == Kind::Redis
    {
        return redis::on(ask, s, rest);
    }
    match rest {
        [] => overview(target),
        [word] if word.trim().contains(char::is_whitespace) => question(ask, target, word),
        [word] => table(ask, target, word),
        _ => Err(No::new("one table or one question", "wisply db 1 \"select ...\" (the question in quotes)")),
    }
}

fn overview(target: &Target) -> Result<String, No> {
    let mut db = Db::open(target)?;
    let mut tables = schema::tables(&mut db)?;
    schema::count(&mut db, &mut tables);
    Ok(show::overview(&db.title(), target, &tables))
}

fn question(ask: &Ask<'_>, target: &Target, sql: &str) -> Result<String, No> {
    let sql = sql::reads(sql)?;
    let max = ask.max.unwrap_or(ROWS).clamp(1, ROWS_MAX);
    let mut db = Db::open(target)?;
    let rows = db.run(sql, max).map_err(|no| near(&mut db, sql, no))?;
    Ok(show::answer(&rows, ask.show, ask.full))
}

/// A wrong table or column name gets the columns of the tables it was about, so the next try is right.
fn near(db: &mut Db, sql: &str, no: No) -> No {
    let low = sql.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
    let Ok(tables) = schema::tables(db) else { return no };
    let meant: Vec<&Table> = tables.iter().filter(|t| words.contains(&t.name.to_lowercase().as_str())).collect();
    let next = if meant.is_empty() { format!("tables: {}", names(&tables)) } else { show::lines(&meant) };
    if tables.is_empty() { no } else { No { next, ..no } }
}

fn names(tables: &[Table]) -> String {
    let more = if tables.len() > NAMED { format!(" ... ({})", tables.len()) } else { String::new() };
    let names: Vec<String> = tables.iter().take(NAMED).map(Table::label).collect();
    names.join(", ") + &more
}

fn table(ask: &Ask<'_>, target: &Target, word: &str) -> Result<String, No> {
    let mut db = Db::open(target)?;
    let mut tables = schema::tables(&mut db)?;
    let low = word.to_lowercase();
    let is = |t: &Table| t.label().to_lowercase() == low;
    let Some(at) = tables.iter().position(is).or_else(|| tables.iter().position(|t| t.name.to_lowercase() == low))
    else {
        let close: Vec<Table> = tables
            .iter()
            .filter(|t| {
                let name = t.name.to_lowercase();
                name.contains(&low) || low.contains(&name)
            })
            .cloned()
            .collect();
        let known = names(if close.is_empty() { &tables } else { &close });
        return Err(No::new(format!("no table {word}"), if known.is_empty() { "it is empty".into() } else { known }));
    };
    let mut one = vec![tables.swap_remove(at)];
    schema::count(&mut db, &mut one);
    let indexes = schema::indexes(&mut db, &one[0]);
    let max = ask.max.unwrap_or(EXAMPLE_ROWS).clamp(1, ROWS_MAX);
    let sql = format!("select * from {} limit {max}", one[0].quoted(&db));
    let rows = db.run(&sql, max)?;
    Ok(show::table(&one[0], &indexes, &show::answer(&rows, ask.show, ask.full)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_are_shown_as_what_they_are() {
        assert_eq!(bytes(b"plain"), "plain");
        assert_eq!(bytes(&[0xff, 1]), "0xff01");
        let id: Vec<u8> = (0..16).map(|n| n * 16 + 1).collect();
        assert_eq!(bytes(&id), "01112131-4151-6171-8191-a1b1c1d1e1f1");
        assert!(bytes(&[0; 40]).ends_with("... (40 bytes)"));
    }
}
