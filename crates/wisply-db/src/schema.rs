//! The tables of a database, the same for every kind.

use std::time::{Duration, Instant};

use crate::address::Kind;
use crate::{Db, No};

/// Small tables are counted exactly up to here; a bigger one keeps the server's own estimate.
const COUNTED: u64 = 100_000;
/// With an estimate above this a table is not counted.
const ESTIMATE_OK: u64 = 50_000;
const COUNT_AT_ONCE: usize = 25;
const COUNT_TIME: Duration = Duration::from_secs(4);
const COLUMNS_MAX: usize = 20_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Size {
    Exact(u64),
    About(u64),
    Over(u64),
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: String,
    pub key: bool,
    pub must: bool,
    pub default: Option<String>,
    /// The column of another table it points to.
    pub to: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    /// Empty for the usual schema of its kind.
    pub schema: String,
    pub name: String,
    pub view: bool,
    pub size: Size,
    pub columns: Vec<Column>,
}

impl Table {
    pub fn label(&self) -> String {
        if self.schema.is_empty() { self.name.clone() } else { format!("{}.{}", self.schema, self.name) }
    }

    /// The name as it has to stand in a question.
    pub fn quoted(&self, db: &Db) -> String {
        let one = |n: &str| match db.kind() {
            Some(Kind::Mysql) => format!("`{}`", n.replace('`', "``")),
            _ => format!("\"{}\"", n.replace('"', "\"\"")),
        };
        if self.schema.is_empty() { one(&self.name) } else { format!("{}.{}", one(&self.schema), one(&self.name)) }
    }
}

pub fn text(db: &Db, value: &str) -> String {
    let value = if db.kind() == Some(Kind::Mysql) { value.replace('\\', "\\\\") } else { value.into() };
    format!("'{}'", value.replace('\'', "''"))
}

// Every query gives: schema, table, view, rows, column, type, must, default, key, points to.
const POSTGRES: &str = r"select case n.nspname when 'public' then '' else n.nspname end, c.relname,
 (c.relkind in ('v', 'm'))::int, case when c.reltuples < 0 then null else c.reltuples::bigint end,
 a.attname, format_type(a.atttypid, a.atttypmod), a.attnotnull::int, pg_get_expr(d.adbin, d.adrelid),
 exists(select 1 from pg_constraint k where k.conrelid = c.oid and k.contype = 'p' and a.attnum = any(k.conkey))::int,
 (select f.relname || '.' || o.attname from pg_constraint k join pg_class f on f.oid = k.confrelid
  join pg_attribute o on o.attrelid = k.confrelid and o.attnum = k.confkey[array_position(k.conkey, a.attnum)]
  where k.conrelid = c.oid and k.contype = 'f' and a.attnum = any(k.conkey) limit 1)
 from pg_class c join pg_namespace n on n.oid = c.relnamespace join pg_attribute a on a.attrelid = c.oid
 left join pg_attrdef d on d.adrelid = c.oid and d.adnum = a.attnum
 where c.relkind in ('r', 'p', 'v', 'm', 'f') and not c.relispartition and a.attnum > 0 and not a.attisdropped
 and n.nspname <> 'information_schema' and n.nspname !~ '^pg_'
 order by n.nspname <> 'public', n.nspname, c.relname, a.attnum";
const MYSQL: &str = "select '', c.table_name, t.table_type like '%VIEW%', t.table_rows, c.column_name, c.column_type,
 c.is_nullable = 'NO', c.column_default, c.column_key = 'PRI',
 concat(k.referenced_table_name, '.', k.referenced_column_name)
 from information_schema.columns c
 join information_schema.tables t on t.table_schema = c.table_schema and t.table_name = c.table_name
 left join information_schema.key_column_usage k on k.table_schema = database() and k.table_name = c.table_name
 and k.column_name = c.column_name and k.referenced_table_name is not null
 where c.table_schema = database() order by c.table_name, c.ordinal_position";
const SQLITE_TABLES: &str = r"select name, type = 'view' from pragma_table_list where schema = 'main' and type <> 'shadow'
 and name not like 'sqlite\_%' escape '\' order by name";

fn sqlite(name: &str, view: &str) -> String {
    format!(
        r#"select '', {name}, {view}, null, x.name, x.type, x."notnull", x.dflt_value, x.pk > 0,
 (select f."table" || coalesce('.' || f."to", '') from pragma_foreign_key_list({name}) f where f."from" = x.name limit 1)
 from pragma_table_xinfo({name}) x where x.hidden <> 1 order by x.cid"#
    )
}

/// Shorter names for the long types of the standard.
fn short(kind: &str) -> String {
    let low = kind.to_lowercase();
    [
        ("character varying", "varchar"),
        ("timestamp without time zone", "timestamp"),
        ("timestamp with time zone", "timestamptz"),
        ("time without time zone", "time"),
        ("double precision", "double"),
        ("integer", "int"),
    ]
    .iter()
    .fold(low, |t, (long, short)| t.replace(long, short))
}

type Row = Vec<Option<String>>;

/// The tables out of one row per column.
fn build(rows: Vec<Row>) -> Vec<Table> {
    let mut out: Vec<Table> = Vec::new();
    for mut row in rows {
        row.resize(10, None);
        let mut cell = |i: usize| row[i].take();
        let (schema, name) = (cell(0).unwrap_or_default(), cell(1).unwrap_or_default());
        let yes = |v: Option<String>| v.is_some_and(|v| v == "1");
        let view = yes(cell(2));
        let size = cell(3).and_then(|n| n.parse().ok()).map_or(Size::Unknown, Size::About);
        let column = Column {
            name: cell(4).unwrap_or_default(),
            kind: short(&cell(5).unwrap_or_default()),
            must: yes(cell(6)),
            default: cell(7),
            key: yes(cell(8)),
            to: cell(9),
        };
        match out.last_mut().filter(|t| t.schema == schema && t.name == name) {
            // A column that points to two tables comes twice.
            Some(t) if t.columns.last().is_some_and(|c| c.name == column.name) => {}
            Some(t) => t.columns.push(column),
            None => out.push(Table { schema, name, view, size, columns: vec![column] }),
        }
    }
    out
}

pub fn tables(db: &mut Db) -> Result<Vec<Table>, No> {
    let rows = match db.kind() {
        Some(Kind::Postgres) => db.run(POSTGRES, COLUMNS_MAX)?.rows,
        Some(Kind::Mysql) => db.run(MYSQL, COLUMNS_MAX)?.rows,
        None => {
            let mut all = Vec::new();
            for row in db.run(SQLITE_TABLES, COLUMNS_MAX)?.rows {
                let [Some(name), Some(view)] = row.as_slice() else { continue };
                let name = text(db, name);
                // A view on a table that is gone, or a table of a module this SQLite does not have.
                all.extend(db.run(&sqlite(&name, view), COLUMNS_MAX).map(|r| r.rows).unwrap_or_default());
            }
            all
        }
    };
    Ok(build(rows))
}

/// Counts the tables that are small or unknown; a refused count leaves what was there.
pub fn count(db: &mut Db, tables: &mut [Table]) {
    let wanted = |t: &Table| !t.view && !matches!(t.size, Size::About(n) if n > ESTIMATE_OK);
    let which: Vec<usize> = (0..tables.len()).filter(|i| wanted(&tables[*i])).collect();
    let t0 = Instant::now();
    let mut parts: Vec<&[usize]> = which.chunks(COUNT_AT_ONCE).rev().collect();
    while let Some(part) = parts.pop() {
        if t0.elapsed() > COUNT_TIME {
            return;
        }
        let one = |i: &usize| {
            let from = tables[*i].quoted(db);
            format!("(select count(*) from (select 1 from {from} limit {}) x{i})", COUNTED + 1)
        };
        let sql = format!("select {}", part.iter().map(one).collect::<Vec<_>>().join(", "));
        let Ok(rows) = db.run(&sql, 1) else {
            // One table nobody may read must not cost the others their number.
            if part.len() > 1 {
                let (a, b) = part.split_at(part.len() / 2);
                parts.extend([b, a]);
            }
            continue;
        };
        for (i, n) in part.iter().zip(rows.rows.into_iter().flatten()) {
            if let Some(n) = n.and_then(|n| n.parse::<u64>().ok()) {
                tables[*i].size = match tables[*i].size {
                    _ if n <= COUNTED => Size::Exact(n),
                    Size::About(old) if old > COUNTED => Size::About(old),
                    _ => Size::Over(COUNTED),
                };
            }
        }
    }
}

/// The indexes of a table: name, unique, columns.
pub fn indexes(db: &mut Db, t: &Table) -> Vec<String> {
    let name = text(db, &t.name);
    let sql = match db.kind() {
        Some(Kind::Postgres) => format!(
            "select i.relname, x.indisunique::int, (select string_agg(pg_get_indexdef(x.indexrelid, n, true), ', ' order by n)
 from generate_series(1, x.indnatts) n) from pg_index x join pg_class i on i.oid = x.indexrelid
 where x.indrelid = {}::regclass order by i.relname",
            text(db, &t.quoted(db))
        ),
        Some(Kind::Mysql) => format!(
            "select index_name, non_unique = 0, group_concat(column_name order by seq_in_index separator ', ')
 from information_schema.statistics where table_schema = database() and table_name = {name}
 group by index_name, non_unique order by index_name"
        ),
        None => format!(
            r#"select l.name, l."unique", (select group_concat(coalesce(name, 'expression'), ', ') from pragma_index_info(l.name))
 from pragma_index_list({name}) l"#
        ),
    };
    let rows = db.run(&sql, 200).map(|r| r.rows).unwrap_or_default();
    rows.into_iter()
        .filter_map(|mut r| {
            let (columns, unique, name) = (r.pop()??, r.pop()??, r.pop()??);
            let own = name.starts_with("sqlite_autoindex");
            let name = if own { String::new() } else { format!("{name} ") };
            Some(format!("{name}({columns}){}", if unique == "1" { " unique" } else { "" }))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: [&str; 10]) -> Row {
        cells.iter().map(|c| (*c != "-").then(|| (*c).to_string())).collect()
    }

    #[test]
    fn one_row_per_column_becomes_tables() {
        let t = build(vec![
            row(["", "players", "0", "12", "id", "BIGINT", "1", "-", "1", "-"]),
            row(["", "players", "0", "12", "clan", "character varying(40)", "0", "'x'", "0", "clans.id"]),
            row(["", "players", "0", "12", "clan", "character varying(40)", "0", "'x'", "0", "other.id"]),
            row(["auth", "players", "1", "-", "id", "timestamp with time zone", "0", "-", "0", "-"]),
        ]);
        assert_eq!(t.len(), 2);
        assert_eq!((t[0].size, t[0].columns.len(), t[0].columns[1].kind.as_str()), (Size::About(12), 2, "varchar(40)"));
        assert_eq!(t[0].columns[1].to.as_deref(), Some("clans.id"));
        assert_eq!((t[1].label().as_str(), t[1].view, t[1].size), ("auth.players", true, Size::Unknown));
        assert_eq!(t[1].columns[0].kind, "timestamptz");
    }
}
