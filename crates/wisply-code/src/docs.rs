//! Markdown and SQL have no parser in the pack wisply loads, so a few patterns find their parts:
//! headings become sections, `create table/view/index/...` become symbols, and the tables a
//! statement reads or points to become its uses.

use std::sync::LazyLock;

use regex::Regex;

use super::extract::{Def, Ref};

pub const TEXT_LANGS: &[&str] = &["markdown", "sql"];
const NAME_CHARS: usize = 80;
const SIG_CHARS: usize = 160;
/// `on <table>` names a table only in `create index` and `create trigger`; in a join it starts a condition.
const ON_TABLE: &[&str] = &["index", "trigger"];
const SQL_WORDS: &[&str] = &[
    "select",
    "delete",
    "update",
    "insert",
    "set",
    "values",
    "where",
    "conflict",
    "cascade",
    "restrict",
    "null",
    "not",
    "exists",
    "lateral",
    "only",
    "each",
    "row",
    "action",
    "default",
    "commit",
    "unnest",
    "generate_series",
];

static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(#{1,6})\s+(.+?)\s*#*\s*$").expect("heading"));
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:```|~~~)").expect("fence"));
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[([^\]]*)\]\([^)]*\)").expect("link"));
static CREATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)^\s*create\s+(?:or\s+replace\s+)?(?:(?:temp|temporary|unique|virtual|materialized)\s+)*(table|view|index|function|procedure|trigger|type|sequence)\s+(?:if\s+not\s+exists\s+)?([\w."`\[\]]+)"#,
    )
    .expect("create")
});
static USES: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)\b(from|join|references|into|update|on)\s+([A-Za-z_"`\[][\w."`\[\]]*)"#).expect("uses")
});
static BEGIN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bbegin\s*$|^\s*begin\b").expect("begin"));
static END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^\s*end\b").expect("end"));

pub fn is_text(lang: &str) -> bool {
    TEXT_LANGS.contains(&lang)
}

pub fn extract_text(lang: &str, data: &[u8]) -> (Vec<Def>, Vec<Ref>) {
    let text = String::from_utf8_lossy(data);
    let lines: Vec<&str> = text.lines().collect();
    match lang {
        "markdown" => (sections(&lines), Vec::new()),
        "sql" => statements(&lines),
        _ => (Vec::new(), Vec::new()),
    }
}

fn clip(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn heading_name(raw: &str) -> String {
    let plain = LINK.replace_all(raw, "$1");
    clip(plain.replace(['`', '*'], "").trim(), NAME_CHARS)
}

fn sections(lines: &[&str]) -> Vec<Def> {
    let mut found: Vec<(usize, Def)> = Vec::new();
    let mut fenced = false;
    for (i, line) in lines.iter().enumerate() {
        if FENCE.is_match(line) {
            fenced = !fenced;
            continue;
        }
        let Some(c) = HEADING.captures(line).filter(|_| !fenced) else { continue };
        let (level, name) = (c[1].len(), heading_name(&c[2]));
        if name.is_empty() {
            continue;
        }
        let parent = found.iter().rev().find(|(l, _)| *l < level).map(|(_, d)| d.name.clone()).unwrap_or_default();
        let line_no = i as i64 + 1;
        for (l, d) in found.iter_mut().rev() {
            if *l >= level && d.end == 0 {
                d.end = line_no - 1;
            }
        }
        let sig = clip(line.trim(), SIG_CHARS);
        found.push((level, Def { name, kind: "section".into(), line: line_no, end: 0, parent, sig }));
    }
    let last = lines.len() as i64;
    found
        .into_iter()
        .map(|(_, mut d)| {
            if d.end == 0 {
                d.end = last;
            }
            d
        })
        .collect()
}

fn sql_name(raw: &str) -> String {
    let bare = raw.trim_matches(['"', '`', '[', ']']);
    let last = bare.rsplit('.').next().unwrap_or(bare);
    last.trim_matches(['"', '`', '[', ']']).to_string()
}

fn code_part(line: &str) -> &str {
    line.split("--").next().unwrap_or(line)
}

/// The line that ends the statement starting at `start`: a `;` outside `$$` bodies and `begin ... end` blocks.
fn statement_end(lines: &[&str], start: usize, next: usize) -> usize {
    let (mut dollars, mut depth) = (0, 0i32);
    for (i, raw) in lines.iter().enumerate().take(next).skip(start) {
        let line = code_part(raw);
        dollars += line.matches("$$").count();
        if BEGIN.is_match(line) {
            depth += 1;
        }
        if END.is_match(line) {
            depth -= 1;
        }
        if dollars % 2 == 0 && depth <= 0 && line.trim_end().ends_with(';') {
            return i;
        }
    }
    next.saturating_sub(1).max(start)
}

fn statements(lines: &[&str]) -> (Vec<Def>, Vec<Ref>) {
    let starts: Vec<(usize, String, String)> = lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| CREATE.captures(code_part(l)).map(|c| (i, c[1].to_lowercase(), sql_name(&c[2]))))
        .filter(|(_, _, name)| !name.is_empty())
        .collect();
    let mut defs = Vec::new();
    let mut spans = Vec::new();
    for (k, (start, kind, name)) in starts.iter().enumerate() {
        let next = starts.get(k + 1).map_or(lines.len(), |s| s.0);
        let end = statement_end(lines, *start, next);
        spans.push((*start, end, name.clone(), kind.clone()));
        let sig = clip(lines[*start].trim(), SIG_CHARS);
        let (line, end) = (*start as i64 + 1, end as i64 + 1);
        defs.push(Def { name: name.clone(), kind: kind.clone(), line, end, parent: String::new(), sig });
    }
    let mut refs = Vec::new();
    for (i, raw) in lines.iter().enumerate() {
        let within = spans.iter().find(|(a, b, _, _)| *a <= i && i <= *b);
        let caller = within.map(|s| s.2.clone()).unwrap_or_default();
        let on_table = within.is_some_and(|s| ON_TABLE.contains(&s.3.as_str()));
        for c in USES.captures_iter(code_part(raw)) {
            let name = sql_name(&c[2]);
            let join_rule = c[1].eq_ignore_ascii_case("on") && !on_table;
            if join_rule || name.is_empty() || name == caller || SQL_WORDS.contains(&name.to_lowercase().as_str()) {
                continue;
            }
            refs.push(Ref { name, line: i as i64 + 1, caller: caller.clone() });
        }
    }
    (defs, refs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_headings_become_sections_and_code_blocks_are_skipped() {
        let md = "# Wisply\nintro\n## Code map\ntext\n```sh\n# not a heading\n```\n### `wisply code path`\nmore\n## [Honest numbers](docs/h.md)\nend\n";
        let (defs, refs) = extract_text("markdown", md.as_bytes());
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Wisply", "Code map", "wisply code path", "Honest numbers"]);
        assert!(refs.is_empty());
        let code = &defs[1];
        assert_eq!((code.line, code.end, code.parent.as_str(), code.kind.as_str()), (3, 9, "Wisply", "section"));
        assert_eq!((defs[2].parent.as_str(), defs[0].end), ("Code map", 11));
    }

    #[test]
    fn sql_creates_become_symbols_and_their_tables_become_uses() {
        let sql = "-- schema\ncreate table if not exists users(id integer primary key, name text);\nCREATE TABLE \"main\".orders(\n  id integer,\n  user_id integer references users(id) on delete cascade\n);\ncreate index orders_user on orders(user_id);\ncreate view big_orders as\n  select * from orders o join users u on u.id = o.user_id; -- from nowhere\ninsert into users values (1, 'a');\n";
        let (defs, refs) = extract_text("sql", sql.as_bytes());
        let got: Vec<(&str, &str, i64, i64)> =
            defs.iter().map(|d| (d.name.as_str(), d.kind.as_str(), d.line, d.end)).collect();
        assert_eq!(
            got,
            [
                ("users", "table", 2, 2),
                ("orders", "table", 3, 6),
                ("orders_user", "index", 7, 7),
                ("big_orders", "view", 8, 9)
            ]
        );
        let uses: Vec<(&str, i64, &str)> = refs.iter().map(|r| (r.name.as_str(), r.line, r.caller.as_str())).collect();
        assert!(uses.contains(&("users", 5, "orders")), "{uses:?}");
        assert!(uses.contains(&("orders", 7, "orders_user")), "{uses:?}");
        assert!(uses.contains(&("orders", 9, "big_orders")) && uses.contains(&("users", 9, "big_orders")), "{uses:?}");
        assert!(uses.contains(&("users", 10, "")), "{uses:?}");
        assert!(!uses.iter().any(|u| ["delete", "cascade", "nowhere", "u", "id"].contains(&u.0)), "{uses:?}");
    }

    #[test]
    fn a_function_body_with_semicolons_stays_one_statement() {
        let sql = "create function bump() returns trigger as $$\nbegin\n  update stats set n = n + 1;\n  return new;\nend;\n$$ language plpgsql;\ncreate trigger t after insert on users for each row execute function bump();\n";
        let (defs, refs) = extract_text("sql", sql.as_bytes());
        assert_eq!((defs[0].name.as_str(), defs[0].line, defs[0].end), ("bump", 1, 6));
        assert_eq!((defs[1].name.as_str(), defs[1].kind.as_str()), ("t", "trigger"));
        assert!(refs.iter().any(|r| r.name == "stats" && r.caller == "bump"), "{refs:?}");
        assert!(refs.iter().any(|r| r.name == "users" && r.caller == "t"), "{refs:?}");
    }
}
