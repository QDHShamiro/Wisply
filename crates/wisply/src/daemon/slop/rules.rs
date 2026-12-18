use std::collections::HashMap;
use std::sync::LazyLock;

use regex::{Regex, RegexSet, RegexSetBuilder};

use super::report::Sev;

pub const MARKUP: u32 = 1;
pub const CSS: u32 = 1 << 1;
pub const CODE: u32 = 1 << 2;
pub const CLIENT: u32 = 1 << 3;
pub const SERVER: u32 = 1 << 4;
pub const SQL: u32 = 1 << 5;
pub const RULES: u32 = 1 << 6;
pub const CONFIG: u32 = 1 << 7;
pub const PROSE: u32 = 1 << 8;
pub const README: u32 = 1 << 9;
pub const DOC: u32 = 1 << 10;
pub const SLIDE: u32 = 1 << 11;
pub const SHEET: u32 = 1 << 12;
pub const MAIL: u32 = 1 << 13;
pub const HTML: u32 = 1 << 14;
pub const SOCIAL: u32 = 1 << 15;
pub const CI: u32 = 1 << 16;
pub const COMMENT: u32 = 1 << 30;
pub const TEXTS: u32 = PROSE | README | DOC | SLIDE | MAIL | SOCIAL;
/// An HTML page: markup plus the CSS of its `<style>` blocks and `style=` attributes.
pub const PAGE: u32 = MARKUP | CSS | HTML;

const SCOPES: &[(&str, u32)] = &[
    ("markup", MARKUP),
    ("css", CSS),
    ("code", CODE),
    ("client", CLIENT),
    ("server", SERVER),
    ("sql", SQL),
    ("rules", RULES),
    ("config", CONFIG),
    ("prose", PROSE),
    ("readme", README),
    ("doc", DOC),
    ("slide", SLIDE),
    ("sheet", SHEET),
    ("mail", MAIL),
    ("html", HTML),
    ("social", SOCIAL),
    ("ci", CI),
    ("comment", COMMENT),
    ("ui", MARKUP | CSS),
    ("text", TEXTS),
    ("copy", MARKUP | TEXTS),
    ("any", !COMMENT),
];

pub const TAGS: &[&str] = &[
    "next", "vite", "react", "vue", "svelte", "astro", "supabase", "firebase", "prisma", "tailwind", "stripe",
    "express",
];

const EMOJI: &str = r"[\x{1F300}-\x{1FAFF}\x{2600}-\x{27BF}\x{1F000}-\x{1F2FF}\x{2B50}\x{2B55}\x{2705}\x{274C}]";

pub fn tag(name: &str) -> u32 {
    TAGS.iter().position(|t| *t == name).map_or(0, |i| 1 << i)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Min {
    Lines(usize),
    PerK(usize),
}

pub enum Unless {
    No,
    Skip(Regex),
    Need(Regex),
    Line(Regex),
}

pub struct Rule {
    pub id: &'static str,
    pub sev: Sev,
    pub scope: u32,
    pub tags: u32,
    pub min: Min,
    pub unless: Unless,
    pub pattern: String,
    pub single: Option<Regex>,
    pub why: &'static str,
    pub fix: &'static str,
    pub example: &'static str,
}

impl Rule {
    pub fn area(&self) -> &'static str {
        self.id.split('.').next().unwrap_or("")
    }

    pub fn lang(&self) -> Option<&'static str> {
        self.id.split('.').find(|p| *p == "en" || *p == "de")
    }

    fn line_skip(&self, line: &str) -> bool {
        matches!(&self.unless, Unless::Line(re) if re.is_match(line))
    }

    fn fits(&self, unit: &Unit) -> bool {
        self.scope & unit.mask & !COMMENT != 0
            && (self.tags == 0 || self.tags & unit.tags != 0)
            && self.lang().is_none_or(|l| unit.lang.is_none_or(|u| u == l))
    }
}

struct Group {
    set: RegexSet,
    ids: Vec<usize>,
    scope: u32,
}

pub struct Table {
    pub rules: Vec<Rule>,
    groups: Vec<Group>,
}

pub struct Unit<'a> {
    pub text: &'a str,
    pub mask: u32,
    pub tags: u32,
    pub lang: Option<&'static str>,
    pub hash_comments: bool,
}

pub struct Found {
    pub rule: usize,
    pub lines: Vec<usize>,
    pub density: Option<usize>,
}

const SOURCES: &[(&str, &str)] = &[
    ("design", include_str!("rules/design.tsv")),
    ("copy", include_str!("rules/copy.tsv")),
    ("text", include_str!("rules/text.tsv")),
    ("formats", include_str!("rules/formats.tsv")),
    ("launch", include_str!("rules/launch.tsv")),
    ("code", include_str!("rules/code.tsv")),
    ("sec", include_str!("rules/sec.tsv")),
    ("perf", include_str!("rules/perf.tsv")),
];

pub static TABLE: LazyLock<Table> = LazyLock::new(|| load(SOURCES).unwrap_or_else(|e| panic!("slop rules: {e}")));

fn ascii_bounds(pattern: &str) -> String {
    let mut out = String::with_capacity(pattern.len() + 16);
    let mut chars = pattern.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('b') => out.push_str("(?-u:\\b)"),
            Some(n) => {
                out.push('\\');
                out.push(n);
            }
            None => out.push('\\'),
        }
    }
    out.replace("%EMOJI%", EMOJI)
}

fn scope_of(text: &str) -> Result<(u32, u32), String> {
    let (scopes, tags) = text.split_once('@').unwrap_or((text, ""));
    let mut mask = 0;
    for part in scopes.split(',') {
        mask |= SCOPES.iter().find(|(n, _)| *n == part).map(|(_, m)| *m).ok_or(format!("unknown scope '{part}'"))?;
    }
    let mut bits = 0;
    for part in tags.split(',').filter(|p| !p.is_empty()) {
        match tag(part) {
            0 => return Err(format!("unknown tag '{part}'")),
            b => bits |= b,
        }
    }
    Ok((mask, bits))
}

fn min_of(text: &str) -> Result<Min, String> {
    let bad = || format!("bad min '{text}'");
    match text.strip_suffix('k') {
        Some(n) => n.parse().map(Min::PerK).map_err(|_| bad()),
        None => text.parse().map(Min::Lines).map_err(|_| bad()),
    }
}

fn unless_of(text: &str) -> Result<Unless, String> {
    let compile = |p: &str| Regex::new(&ascii_bounds(p)).map_err(|e| format!("unless: {e}"));
    if text == "-" || text.is_empty() {
        return Ok(Unless::No);
    }
    if let Some(p) = text.strip_prefix('+') {
        return Ok(Unless::Need(compile(p)?));
    }
    if let Some(p) = text.strip_prefix("L:") {
        return Ok(Unless::Line(compile(p)?));
    }
    Ok(Unless::Skip(compile(text)?))
}

pub fn load(sources: &[(&str, &'static str)]) -> Result<Table, String> {
    let mut rules = Vec::new();
    let mut seen = HashMap::new();
    for (file, n, line) in sources.iter().flat_map(|(f, s)| s.lines().enumerate().map(move |(n, l)| (*f, n, l))) {
        if line.trim().is_empty() || line.starts_with('#') {
            continue;
        }
        let cols: Vec<&'static str> = line.split('\t').collect();
        let [id, sev, scope, min, pattern, unless, why, fix, example] = cols[..] else {
            return Err(format!("{file}.tsv line {}: {} columns, want 9", n + 1, cols.len()));
        };
        let at = |e: String| format!("{file}.tsv line {} ({id}): {e}", n + 1);
        if seen.insert(id, n).is_some() {
            return Err(at("duplicate id".into()));
        }
        let (scope, tags) = scope_of(scope).map_err(at)?;
        let min = min_of(min).map_err(at)?;
        let pattern = ascii_bounds(pattern);
        let single = match min {
            Min::PerK(_) => Some(Regex::new(&pattern).map_err(|e| at(e.to_string()))?),
            Min::Lines(_) => None,
        };
        rules.push(Rule {
            id,
            sev: Sev::parse(sev).ok_or_else(|| at(format!("bad severity '{sev}'")))?,
            scope,
            tags,
            min,
            unless: unless_of(unless).map_err(at)?,
            pattern,
            single,
            why,
            fix,
            example,
        });
    }
    let mut areas: Vec<&str> = rules.iter().map(Rule::area).collect();
    areas.sort_unstable();
    areas.dedup();
    let mut groups = Vec::new();
    for area in areas {
        let ids: Vec<usize> = (0..rules.len()).filter(|i| rules[*i].area() == area).collect();
        let set = RegexSetBuilder::new(ids.iter().map(|i| rules[*i].pattern.as_str()))
            .size_limit(64 << 20)
            .dfa_size_limit(32 << 20)
            .build()
            .map_err(|e| format!("area {area}: {e}"))?;
        let scope = ids.iter().fold(0, |m, i| m | rules[*i].scope);
        groups.push(Group { set, ids, scope });
    }
    Ok(Table { rules, groups })
}

pub fn comment_line(line: &str, hash: bool) -> bool {
    let t = line.trim_start();
    t.starts_with("//")
        || t.starts_with("/*")
        || t.starts_with("{/*")
        || t.starts_with("* ")
        || t == "*"
        || t.starts_with("*/")
        || t.starts_with("<!--")
        || t.starts_with("-- ")
        || (hash && t.starts_with('#'))
}

pub fn words(text: &str) -> usize {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).count()
}

impl Table {
    fn lines(&self, unit: &Unit, groups: &[&Group]) -> HashMap<usize, (Vec<usize>, usize)> {
        let code = unit.mask & (CODE | CSS | SQL | CONFIG | RULES | CI) != 0 && unit.mask & TEXTS == 0;
        let mut hits: HashMap<usize, (Vec<usize>, usize)> = HashMap::new();
        for (n, line) in unit.text.lines().enumerate() {
            if line.len() > 4000 || line.contains("slop-ignore") {
                continue;
            }
            let comment = code && comment_line(line, unit.hash_comments);
            for g in groups {
                for m in g.set.matches(line).iter() {
                    let i = g.ids[m];
                    let rule = &self.rules[i];
                    if (rule.scope & COMMENT != 0) != comment || rule.line_skip(line) {
                        continue;
                    }
                    let entry = hits.entry(i).or_default();
                    entry.0.push(n + 1);
                    entry.1 += rule.single.as_ref().map_or(1, |re| re.find_iter(line).count().max(1));
                }
            }
        }
        hits
    }

    fn keep(&self, unit: &Unit, i: usize, (lines, count): (Vec<usize>, usize), total: usize) -> Option<Found> {
        let rule = &self.rules[i];
        match &rule.unless {
            Unless::Skip(re) if re.is_match(unit.text) => return None,
            Unless::Need(re) if !re.is_match(unit.text) => return None,
            _ => {}
        }
        let density = match rule.min {
            Min::Lines(n) => (lines.len() >= n).then_some(None)?,
            Min::PerK(n) => {
                let per = count * 1000 / total;
                (count >= 2 && per >= n).then_some(Some(per))?
            }
        };
        Some(Found { rule: i, lines, density })
    }

    pub fn scan(&self, unit: &Unit, skip: &dyn Fn(&Rule) -> bool) -> Vec<Found> {
        let groups: Vec<&Group> = self.groups.iter().filter(|g| g.scope & unit.mask & !COMMENT != 0).collect();
        if groups.is_empty() {
            return Vec::new();
        }
        let total = words(unit.text).max(1);
        let mut found: Vec<Found> = self
            .lines(unit, &groups)
            .into_iter()
            .filter(|(i, _)| self.rules[*i].fits(unit) && !skip(&self.rules[*i]))
            .filter_map(|(i, hit)| self.keep(unit, i, hit, total))
            .collect();
        found.sort_by_key(|f| f.rule);
        found
    }

    pub fn find(&self, word: &str) -> Vec<&Rule> {
        let word = word.to_lowercase();
        self.rules
            .iter()
            .filter(|r| {
                word.is_empty()
                    || r.id.contains(&word)
                    || r.why.to_lowercase().contains(&word)
                    || r.fix.to_lowercase().contains(&word)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(text: &str, mask: u32) -> Unit<'_> {
        Unit { text, mask, tags: u32::MAX, lang: None, hash_comments: false }
    }

    #[test]
    fn every_rule_matches_its_own_example_and_the_table_is_big() {
        let table = &*TABLE;
        assert!(table.rules.len() >= 300, "only {} rules", table.rules.len());
        for rule in &table.rules {
            let re = Regex::new(&rule.pattern).unwrap();
            assert!(re.is_match(rule.example), "{} does not match its example: {}", rule.id, rule.example);
            assert!(!rule.why.is_empty() && !rule.fix.is_empty(), "{} needs why and fix", rule.id);
            assert!(rule.why.len() <= 120 && rule.fix.len() <= 160, "{} text too long", rule.id);
            assert!(rule.id.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-'));
        }
    }

    #[test]
    fn scopes_comments_minimums_and_unless_are_respected() {
        let table = load(&[(
            "t",
            concat!(
                "a.one\tmedium\tcode\t1\tdanger\\(\t-\tdanger\tdrop it\tdanger(1)\n",
                "a.two\tlow\tcode,comment\t1\tTODO\t-\ttodo\tfinish\t// TODO\n",
                "a.three\tlow\tprose\t2\tdelve\t-\tdelve\tsay it plain\tdelve\n",
                "a.four\thigh\tcode\t1\tcreate table\tenable row level security\trls\tenable it\tcreate table x\n",
                "b.five\tlow\ttext\t3k\tseamless\t-\tvague\tbe concrete\tseamless\n",
                "b.six\tlow\tmarkup\t1\t<img\\b\tL:alt=\tno alt\tadd alt\t<img src=x>\n",
            ),
        )])
        .unwrap();
        let ids = |u: &Unit| table.scan(u, &|_| false).iter().map(|f| table.rules[f.rule].id).collect::<Vec<_>>();
        assert_eq!(ids(&unit("x = danger(1)\n// danger( in a comment\n// TODO later", CODE)), ["a.one", "a.two"]);
        assert_eq!(ids(&unit("we delve here", PROSE)), Vec::<&str>::new());
        assert_eq!(ids(&unit("we delve\nand delve", PROSE)), ["a.three"]);
        assert_eq!(ids(&unit("create table x;\nalter table x enable row level security;", CODE)), Vec::<&str>::new());
        assert_eq!(ids(&unit("create table x;", CODE)), ["a.four"]);
        let long = format!("seamless and seamless {}", "word ".repeat(600));
        assert_eq!(ids(&unit(&long, PROSE)), ["b.five"]);
        assert_eq!(ids(&unit(&format!("seamless seamless {}", "word ".repeat(2000)), PROSE)), Vec::<&str>::new());
        assert_eq!(ids(&unit("<img src=a alt=\"\">\n<img src=b>", MARKUP)), ["b.six"]);
        assert_eq!(table.scan(&unit("<img src=b> slop-ignore", MARKUP), &|_| false).len(), 0);
        assert_eq!(table.scan(&unit("<img src=b>", MARKUP), &|r| r.id.starts_with("b.")).len(), 0);
    }

    #[test]
    fn bounds_become_ascii_and_emoji_expands() {
        assert_eq!(ascii_bounds(r"\bdelve\b"), r"(?-u:\b)delve(?-u:\b)");
        assert_eq!(ascii_bounds(r"a\\b"), r"a\\b");
        assert!(Regex::new(&ascii_bounds("^#+ %EMOJI%")).unwrap().is_match("## 🚀 Features"));
        assert_eq!(scope_of("markup,css@next").unwrap(), (MARKUP | CSS, tag("next")));
        assert!(scope_of("nope").is_err());
        assert_eq!(min_of("3k").unwrap(), Min::PerK(3));
    }
}
