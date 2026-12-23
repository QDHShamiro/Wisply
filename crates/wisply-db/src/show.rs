//! Answers in as few words as they need.

use crate::Rows;
use crate::address::Target;
use crate::find::{Source, words};
use crate::schema::{Column, Size, Table};

const CELL: usize = 200;
const ONE_CELL: usize = 4000;
/// Above this the overview leaves out the types, then the columns.
const OVERVIEW: usize = 7000;
pub const HIDDEN: &str = "***";
const SECRETS: &[&str] = &[
    "password",
    "passwd",
    "passwort",
    "pass",
    "pwd",
    "secret",
    "token",
    "salt",
    "credential",
    "credentials",
    "otp",
    "totp",
    "apikey",
    "privatekey",
    "cvv",
    "iban",
];
const SECRET_PAIRS: &[[&str; 2]] = &[["api", "key"], ["private", "key"], ["secret", "key"], ["recovery", "code"]];

fn size_of(bytes: u64) -> String {
    match bytes {
        0..=1023 => format!("{bytes} B"),
        1024..=1_048_575 => format!("{} KB", bytes / 1024),
        _ => format!("{:.1} MB", bytes as f64 / 1_048_576.0),
    }
}

fn place(target: &Target) -> String {
    match target {
        Target::File(path) => {
            let size = path.metadata().map_or(String::new(), |m| format!(" {}", size_of(m.len())));
            format!("SQLite{size}")
        }
        Target::Server(s) => {
            let far = if s.here() { "" } else { " (another computer)" };
            format!("{} {}{far}", s.kind.word(), s.label())
        }
    }
}

pub fn list(all: &[Source]) -> String {
    if all.is_empty() {
        return "no database in this project's files and settings\n-> wisply db <file.db | postgres://user:password@host/name | mysql://... | redis://...>".into();
    }
    let mut out: Vec<String> = all
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let from = if s.place.is_empty() { String::new() } else { format!("  {}", s.place) };
            format!("{} {}  {}{from}", i + 1, s.name, place(&s.target))
        })
        .collect();
    out.push("-> wisply db 1 (tables)   wisply db 1 <table>   wisply db 1 \"select ...\"".into());
    out.join("\n")
}

fn round(n: u64) -> String {
    match n {
        0..=9_999 => n.to_string(),
        10_000..=999_999 => format!("{}k", n / 1000),
        _ => format!("{:.1}M", n as f64 / 1e6),
    }
}

fn size(t: &Table) -> String {
    match t.size {
        _ if t.view => "view".into(),
        Size::Exact(n) => n.to_string(),
        Size::About(n) => format!("~{}", round(n)),
        Size::Over(n) => format!(">{}", round(n)),
        Size::Unknown => "?".into(),
    }
}

fn column(c: &Column, whole: bool) -> String {
    let mut out = c.name.clone();
    if !c.kind.is_empty() {
        out += &format!(" {}", c.kind);
    }
    if c.key {
        out += " key";
    }
    if whole && c.must && !c.key {
        out += " not null";
    }
    if let Some(d) = c.default.as_deref().filter(|d| whole && !d.eq_ignore_ascii_case("null")) {
        out += &format!(" default {}", cut(d, CELL));
    }
    if let Some(to) = &c.to {
        out += &format!(" -> {to}");
    }
    out
}

/// One line per table with its columns and types.
pub fn lines(tables: &[&Table]) -> String {
    let one = |t: &&Table| {
        let columns: Vec<String> = t.columns.iter().map(|c| column(c, false)).collect();
        let size = if t.size == Size::Unknown && !t.view { String::new() } else { format!(" ({})", size(t)) };
        format!("{}{size}: {}", t.label(), columns.join(", "))
    };
    tables.iter().map(one).collect::<Vec<_>>().join("\n")
}

pub fn overview(title: &str, target: &Target, tables: &[Table]) -> String {
    let at = match target {
        Target::File(path) => path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
        Target::Server(s) => s.label(),
    };
    let views = tables.iter().filter(|t| t.view).count();
    let views = if views > 0 { format!(", {views} views") } else { String::new() };
    let head =
        format!("{title} {at}, {} tables{views} (rows)", tables.len() - tables.iter().filter(|t| t.view).count());
    let all: Vec<&Table> = tables.iter().collect();
    let whole = lines(&all);
    if whole.len() <= OVERVIEW {
        return format!("{head}\n{whole}");
    }
    let names = |t: &&Table| {
        let columns: Vec<&str> = t.columns.iter().map(|c| c.name.as_str()).collect();
        format!("{} ({}): {}", t.label(), size(t), columns.join(", "))
    };
    let short = all.iter().map(names).collect::<Vec<_>>().join("\n");
    if short.len() <= OVERVIEW {
        return format!("{head}\n{short}\n-> wisply db <which> <table> has the types");
    }
    let only: Vec<String> = all.iter().map(|t| format!("{} ({})", t.label(), size(t))).collect();
    format!("{head}\n{}\n-> wisply db <which> <table> has the columns", only.join(", "))
}

pub fn table(t: &Table, indexes: &[String], rows: &str) -> String {
    let mut out = vec![format!("{} ({})", t.label(), size(t))];
    out.extend(t.columns.iter().map(|c| format!("  {}", column(c, true))));
    if !indexes.is_empty() {
        out.push(format!("indexes: {}", indexes.join("; ")));
    }
    out.push(String::new());
    out.push(rows.to_string());
    out.join("\n")
}

pub fn secret(head: &str) -> bool {
    let w = words(head);
    let joined = w.concat();
    w.iter().any(|w| SECRETS.contains(&w.as_str()))
        || SECRETS.contains(&joined.as_str())
        || w.windows(2).any(|p| SECRET_PAIRS.iter().any(|s| p[0] == s[0] && p[1] == s[1]))
}

fn cut(text: &str, max: usize) -> String {
    let flat = text.replace('\r', "").replace('\n', "\\n");
    match flat.char_indices().nth(max) {
        Some((at, _)) => format!("{}...(+{})", &flat[..at], flat[at..].chars().count()),
        None => flat,
    }
}

pub fn answer(r: &Rows, show: bool, full: bool) -> String {
    if r.heads.is_empty() {
        return "ok, nothing to show".into();
    }
    if r.rows.is_empty() {
        return format!("no rows ({})", r.heads.join(", "));
    }
    let hidden: Vec<bool> = r.heads.iter().map(|h| !show && secret(h)).collect();
    let max = match (full, r.rows.len() * r.heads.len()) {
        (true, _) => usize::MAX,
        (false, 1) => ONE_CELL,
        _ => CELL,
    };
    let cell = |i: usize, v: &Option<String>| match v {
        None => "null".to_string(),
        Some(_) if hidden[i] => HIDDEN.into(),
        Some(v) if v.is_empty() => "\"\"".into(),
        Some(v) => cut(v, max),
    };
    let mut out = Vec::new();
    if let [row] = r.rows.as_slice()
        && r.heads.len() > 1
    {
        out.extend(row.iter().enumerate().map(|(i, v)| format!("{}: {}", r.heads[i], cell(i, v))));
    } else {
        out.push(r.heads.join(" | "));
        for row in &r.rows {
            out.push(row.iter().enumerate().map(|(i, v)| cell(i, v)).collect::<Vec<_>>().join(" | "));
        }
    }
    let mut last = Vec::new();
    if r.more {
        last.push(format!("the first {} rows, --max N for more", r.rows.len()));
    }
    let names: Vec<&str> = r.heads.iter().zip(&hidden).filter(|(_, h)| **h).map(|(n, _)| n.as_str()).collect();
    if !names.is_empty() {
        last.push(format!("{} hidden, --show only when the user asks for it", names.join(", ")));
    }
    if !last.is_empty() {
        out.push(format!("({})", last.join("; ")));
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(heads: &[&str], rows: &[&[&str]]) -> Rows {
        let cell = |v: &&str| (*v != "-").then(|| (*v).to_string());
        Rows {
            heads: heads.iter().map(|h| (*h).to_string()).collect(),
            rows: rows.iter().map(|r| r.iter().map(cell).collect()).collect(),
            more: false,
        }
    }

    #[test]
    fn passwords_and_keys_stay_hidden_until_somebody_asks() {
        for yes in
            ["password", "passwordHash", "user_password", "api_key", "apiKey", "refresh_token", "SALT", "user:1:token"]
        {
            assert!(secret(yes), "{yes}");
        }
        for no in ["id", "passenger", "key", "compass", "hash", "tokens_used", "name", "bypass_until"] {
            assert!(!secret(no), "{no}");
        }
        let r = rows(&["name", "password"], &[&["a", "x1"], &["b", "-"]]);
        let said = answer(&r, false, false);
        assert_eq!(
            said,
            "name | password\na | ***\nb | null\n(password hidden, --show only when the user asks for it)"
        );
        assert!(answer(&r, true, false).ends_with("a | x1\nb | null"));
    }

    #[test]
    fn one_row_stands_upright_and_long_values_are_cut() {
        let long = "x".repeat(300);
        let r = rows(&["id", "text", "none"], &[&["1", &long, ""]]);
        let said = answer(&r, false, false);
        assert!(said.starts_with("id: 1\ntext: xxx") && said.contains("...(+100)\nnone: \"\""), "{said}");
        assert!(answer(&r, false, true).contains(&long));
        assert_eq!(answer(&rows(&["n"], &[&[&long]]), false, false), format!("n\n{long}"));
        assert_eq!(answer(&rows(&["n"], &[]), false, false), "no rows (n)");
    }

    #[test]
    fn a_big_database_loses_types_first_then_columns() {
        let table = |i: usize, n: usize| Table {
            schema: String::new(),
            name: format!("table_{i}"),
            view: false,
            size: Size::About(1_234_567),
            columns: (0..n)
                .map(|c| Column { name: format!("column_{c}"), kind: "varchar(40)".into(), ..Column::default() })
                .collect(),
        };
        let at = Target::File("x/shop.db".into());
        let small = overview("SQLite", &at, &[table(1, 2)]);
        assert_eq!(
            small,
            "SQLite shop.db, 1 tables (rows)\ntable_1 (~1.2M): column_0 varchar(40), column_1 varchar(40)"
        );
        let mid: Vec<Table> = (0..30).map(|i| table(i, 15)).collect();
        let mid = overview("SQLite", &at, &mid);
        assert!(mid.contains("column_14") && !mid.contains("varchar"));
        let big: Vec<Table> = (0..300).map(|i| table(i, 15)).collect();
        let big = overview("SQLite", &at, &big);
        assert!(big.contains("table_299 (~1.2M)") && !big.contains("column_1,"));
    }
}
