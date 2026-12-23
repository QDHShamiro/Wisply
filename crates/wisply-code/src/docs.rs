//! Markdown and SQL have no parser in the pack wisply loads, so a few patterns find their parts:
//! headings become sections, `create table/view/index/...` become symbols, and the tables a
//! statement reads or points to become its uses. Settings, scripts, styles and pages are cut where a person would
//! look: at the steps and keys of YAML, the tables of TOML and the functions of a script.

use std::sync::LazyLock;

use regex::Regex;

use super::extract::{Def, Ref};

pub const TEXT_LANGS: &[&str] = &["markdown", "sql", "yaml", "toml", "shell", "powershell", "css", "html"];
/// The kind of a piece of a file that is no code of its own, like a step of a workflow.
pub const PART: &str = "part";
const NAME_CHARS: usize = 80;
/// Bigger settings and pages are made by a program.
const MOST_BYTES: usize = 200_000;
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

static YAML: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*-\s+name:\s*(?P<a>.+?)\s*$|^(?:  )?(?P<b>[\w-]+):\s*$").expect("yaml"));
static TOML: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[+(?P<a>[^\]]+)\]+").expect("toml"));
static SHELL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:function\s+)?(?P<a>[\w-]+)\s*\(\)\s*\{|^(?i:function)\s+(?P<b>[\w-]+)").expect("shell")
});

pub fn is_text(lang: &str) -> bool {
    TEXT_LANGS.contains(&lang)
}

/// `name` is the one of the file, without its folder and ending.
pub fn extract_text(lang: &str, name: &str, data: &[u8]) -> (Vec<Def>, Vec<Ref>) {
    let text = String::from_utf8_lossy(data);
    let lines: Vec<&str> = text.lines().collect();
    match lang {
        "markdown" => (sections(&lines), Vec::new()),
        "sql" => statements(&lines),
        _ if data.len() > MOST_BYTES => (Vec::new(), Vec::new()),
        "yaml" => (parts(&lines, name, Some(&YAML)), Vec::new()),
        "toml" => (parts(&lines, name, Some(&TOML)), Vec::new()),
        "shell" | "powershell" => (parts(&lines, name, Some(&SHELL)), Vec::new()),
        _ => (parts(&lines, name, None), Vec::new()),
    }
}

/// The parts of a file, each from its mark to the next one. What stands before the first has the name of the file.
fn parts(lines: &[&str], file: &str, mark: Option<&Regex>) -> Vec<Def> {
    let named = |line: &str| {
        let found = mark?.captures(line)?;
        let name = found.name("a").or_else(|| found.name("b"))?;
        Some(clip(name.as_str().trim_matches(['\'', '"']), NAME_CHARS))
    };
    let mut marks: Vec<(usize, String)> =
        lines.iter().enumerate().filter_map(|(i, l)| Some((i, named(l)?))).filter(|(_, n)| !n.is_empty()).collect();
    if marks.first().is_none_or(|(at, _)| *at > 0) && !lines.is_empty() {
        marks.insert(0, (0, clip(file, NAME_CHARS)));
    }
    let ends: Vec<usize> = marks.iter().skip(1).map(|(at, _)| *at).chain([lines.len()]).collect();
    let part = |((at, name), end): ((usize, String), usize)| Def {
        name,
        kind: PART.into(),
        line: at as i64 + 1,
        end: end as i64,
        parent: String::new(),
        sig: String::new(),
    };
    marks.into_iter().zip(ends).map(part).collect()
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
        let (defs, refs) = extract_text("markdown", "a", md.as_bytes());
        let names: Vec<&str> = defs.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["Wisply", "Code map", "wisply code path", "Honest numbers"]);
        assert!(refs.is_empty());
        let code = &defs[1];
        assert_eq!((code.line, code.end, code.parent.as_str(), code.kind.as_str()), (3, 9, "Wisply", "section"));
        assert_eq!((defs[2].parent.as_str(), defs[0].end), ("Code map", 11));
    }

    #[test]
    fn settings_and_scripts_are_cut_where_a_person_would_look() {
        let got = |lang: &str, text: &str| -> Vec<(String, i64, i64)> {
            let (defs, refs) = extract_text(lang, "file", text.as_bytes());
            assert!(refs.is_empty() && defs.iter().all(|d| d.kind == PART));
            defs.into_iter().map(|d| (d.name, d.line, d.end)).collect()
        };
        let all = |list: &[(&str, i64, i64)]| list.iter().map(|(n, a, b)| (n.to_string(), *a, *b)).collect::<Vec<_>>();
        let flow = "on: push\njobs:\n  test:\n    steps:\n      - name: \"Run it\"\n        run: cargo test\n";
        assert_eq!(got("yaml", flow), all(&[("file", 1, 1), ("jobs", 2, 2), ("test", 3, 4), ("Run it", 5, 6)]));
        let toml = "[package]\nname = \"a\"\n[[bin]]\nname = \"b\"\n";
        assert_eq!(got("toml", toml), all(&[("package", 1, 2), ("bin", 3, 4)]));
        let shell = "set -e\nbuild() {\n  make\n}\nfunction clean {\n  rm x\n}\n";
        assert_eq!(got("shell", shell), all(&[("file", 1, 1), ("build", 2, 4), ("clean", 5, 7)]));
        assert_eq!(got("powershell", "Function Get-It {\n}\n"), all(&[("Get-It", 1, 2)]));
        assert_eq!(got("css", ".a { color: red }\n.b {}\n"), all(&[("file", 1, 2)]));
        assert!(got("html", "").is_empty() && got("css", &"a".repeat(MOST_BYTES + 1)).is_empty());
    }

    #[test]
    fn sql_creates_become_symbols_and_their_tables_become_uses() {
        let sql = "-- schema\ncreate table if not exists users(id integer primary key, name text);\nCREATE TABLE \"main\".orders(\n  id integer,\n  user_id integer references users(id) on delete cascade\n);\ncreate index orders_user on orders(user_id);\ncreate view big_orders as\n  select * from orders o join users u on u.id = o.user_id; -- from nowhere\ninsert into users values (1, 'a');\n";
        let (defs, refs) = extract_text("sql", "a", sql.as_bytes());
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
        let (defs, refs) = extract_text("sql", "a", sql.as_bytes());
        assert_eq!((defs[0].name.as_str(), defs[0].line, defs[0].end), ("bump", 1, 6));
        assert_eq!((defs[1].name.as_str(), defs[1].kind.as_str()), ("t", "trigger"));
        assert!(refs.iter().any(|r| r.name == "stats" && r.caller == "bump"), "{refs:?}");
        assert!(refs.iter().any(|r| r.name == "users" && r.caller == "t"), "{refs:?}");
    }
}
