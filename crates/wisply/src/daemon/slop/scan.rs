use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};

use super::files::{self, Ignore, Kind};
use super::report::{Hit, Meta, Report, Sev};
use super::rules::{Min, Rule, TABLE, TEXTS, Unit};
use super::{deps, docs, facts, text, visual};

const MAX_FILES: usize = 20_000;
const MAX_TEXT: u64 = 1_000_000;
const PER_FILE: usize = 5;
const TEST_NOISE: &[&str] = &[
    "sec.hardcoded-password",
    "sec.weak-random-token",
    "sec.jwt-decode",
    "sec.db-url-in-code",
    "sec.fallback-secret",
    "sec.log-secrets",
    "sec.debug-routes",
    "sec.long-jwt-expiry",
];

pub const CHECKS: &[Meta] = &[
    Meta {
        id: "sec.secret",
        sev: Sev::High,
        why: "a key, token or password is written in the code",
        fix: "move it to an environment variable or secret store and make a new key, the old one is burned",
    },
    Meta {
        id: "sec.unsafe-code",
        sev: Sev::Medium,
        why: "this code pattern is a known way in for attackers",
        fix: "follow the fix in the line; wisply secure fix can write a FIX.md for it",
    },
];

pub struct Opts {
    pub skip: Vec<String>,
    pub deps: bool,
}

pub struct Source<'a> {
    pub name: &'a str,
    pub text: &'a str,
    pub mask: u32,
    pub hash: bool,
    pub tags: u32,
    pub lang: Option<&'static str>,
    pub unit: &'static str,
    pub map: Option<&'a [usize]>,
    pub test: bool,
}

impl<'a> Source<'a> {
    pub fn new(name: &'a str, text: &'a str, mask: u32) -> Source<'a> {
        Source { name, text, mask, hash: false, tags: 0, lang: None, unit: "", map: None, test: false }
    }

    pub fn at(&self, line: usize) -> usize {
        self.map.and_then(|m| m.get(line.saturating_sub(1)).copied()).unwrap_or(line)
    }
}

fn test_ok(id: &str, test: bool, package: bool) -> bool {
    let test_rule = id.starts_with("code.test-");
    if test {
        test_rule || (id.starts_with("sec.") && !TEST_NOISE.contains(&id))
    } else {
        !test_rule || (package && id == "code.test-skip")
    }
}

pub fn rule_hits(src: &Source, ignore: &Ignore) -> Vec<Hit> {
    let package = src.name.ends_with("package.json");
    let unit = Unit { text: src.text, mask: src.mask, tags: src.tags, lang: src.lang, hash_comments: src.hash };
    let skip = |r: &Rule| ignore.rule(r.id) || !test_ok(r.id, src.test, package);
    let mut out = Vec::new();
    for found in TABLE.scan(&unit, &skip) {
        let rule = &TABLE.rules[found.rule];
        let hit = |line: usize| Hit::new(rule.sev, rule.id, src.name, src.at(line), rule.why, rule.fix).unit(src.unit);
        let first = found.lines.first().copied().unwrap_or(0);
        match (rule.min, found.density) {
            (_, Some(per)) => out.push(hit(first).more(format!("{per} per 1000 words"))),
            (Min::Lines(n), _) if n > 1 => out.push(hit(first).more(format!("{} lines", found.lines.len()))),
            _ => {
                let mut at: Vec<usize> = found.lines.iter().map(|l| src.at(*l)).collect();
                at.dedup();
                let extra = at.len().saturating_sub(PER_FILE);
                for (i, line) in at.iter().take(PER_FILE).enumerate() {
                    let h = hit(*line);
                    out.push(if extra > 0 && i + 1 == PER_FILE { h.more(format!("+{extra} more")) } else { h });
                }
            }
        }
    }
    out
}

fn git_files(root: &Path) -> Option<Vec<String>> {
    let mut cmd = Command::new("git");
    cmd.args(["-c", "core.quotePath=false", "-C"])
        .arg(root)
        .args(["ls-files", "-z", "-co", "--exclude-standard"])
        .stdin(Stdio::null())
        .stderr(Stdio::null());
    crate::v2::hide(&mut cmd);
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    let names: Vec<String> =
        String::from_utf8_lossy(&out.stdout).split('\0').filter(|n| !n.is_empty()).map(String::from).collect();
    (!names.is_empty()).then_some(names)
}

fn walk(root: &Path, dir: &Path, found: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        if found.len() >= MAX_FILES * 2 {
            return;
        }
        let path = entry.path();
        let Ok(rel) = path.strip_prefix(root) else { continue };
        let rel = rel.to_string_lossy().replace('\\', "/");
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if entry.file_type().is_ok_and(|t| t.is_dir()) {
            let dot = name.starts_with('.') && !matches!(name.as_str(), ".github" | ".gitlab");
            if !dot && !files::skipped(&format!("{rel}/x")) {
                walk(root, &path, found);
            }
        } else {
            found.push(rel);
        }
    }
}

pub fn list(root: &Path) -> Vec<String> {
    let names = git_files(root).unwrap_or_else(|| {
        let mut found = Vec::new();
        walk(root, root, &mut found);
        found
    });
    let mut names: Vec<String> = names.into_iter().filter(|n| !files::skipped(n)).collect();
    names.sort();
    names.truncate(MAX_FILES);
    names
}

pub fn read_text(path: &Path) -> Option<String> {
    let file = fs::File::open(path).ok()?;
    if file.metadata().ok()?.len() > MAX_TEXT {
        return None;
    }
    let mut raw = Vec::new();
    file.take(MAX_TEXT).read_to_end(&mut raw).ok()?;
    if raw.iter().take(8000).any(|b| *b == 0) {
        return None;
    }
    let text = String::from_utf8_lossy(&raw).into_owned();
    Some(text.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(text))
}

pub struct Scan<'a> {
    pub root: &'a Path,
    pub tags: u32,
    pub ignore: &'a Ignore,
    pub report: Report,
    pub facts: facts::Facts,
    pub files: usize,
    pub docs: usize,
    pub media: usize,
}

impl Scan<'_> {
    fn add(&mut self, hits: Vec<Hit>) {
        self.report.hits.extend(hits.into_iter().filter(|h| !self.ignore.rule(&h.rule)));
    }

    pub fn file(&mut self, name: &str, test: bool) {
        let path = self.root.join(name);
        self.facts.name(name, test);
        let Some(class) = files::classify(name, "", self.tags) else {
            return;
        };
        match class.kind {
            Kind::Text => {
                let Some(body) = read_text(&path) else { return };
                let Some(class) = files::classify(name, &body, self.tags) else { return };
                self.files += 1;
                let mut src = Source::new(name, &body, class.mask);
                src.hash = class.hash;
                src.tags = self.tags;
                src.lang = files::language(&body, class.mask);
                src.test = test;
                let mut hits = rule_hits(&src, self.ignore);
                if class.mask & TEXTS != 0 && !test {
                    hits.extend(text::check(&src, &text::headings_md(&body)));
                }
                if !test {
                    hits.extend(facts::per_file(name, &body, class.mask, self.tags));
                }
                self.facts.see(name, &body, class.mask, src.lang, test);
                self.add(hits);
            }
            Kind::Image | Kind::Video => {
                self.media += 1;
                let hits = visual::check(&path, name, class.kind, facts::served(name));
                self.add(hits);
            }
            kind => {
                self.docs += 1;
                match docs::check(&path, name, kind, self.ignore) {
                    Ok(hits) => self.add(hits),
                    Err(why) => self.report.notes.push(format!("{name}: {why}")),
                }
            }
        }
        if !test {
            self.add(facts::by_name(name));
        }
    }
}

pub fn folder(root: &Path, opts: &Opts) -> Report {
    let names = list(root);
    let ignore = Ignore::load(root, &opts.skip);
    let tags = files::tags_of(root, &names);
    let mut scan = Scan {
        root,
        tags,
        ignore: &ignore,
        report: Report::new(root.to_string_lossy().replace('\\', "/")),
        facts: facts::Facts::default(),
        files: 0,
        docs: 0,
        media: 0,
    };
    for name in names.iter().filter(|n| !ignore.path(n)) {
        scan.file(name, files::is_test(name));
    }
    let combos = facts::combos(&scan.report.hits);
    scan.add(combos);
    let project = scan.facts.finish(tags);
    scan.add(project);
    let (files, docs, media) = (scan.files, scan.docs, scan.media);
    let mut report = scan.report;
    report.checked.push(format!("{files} code and text files"));
    if docs > 0 {
        report.checked.push(format!("{docs} documents"));
    }
    if media > 0 {
        report.checked.push(format!("{media} images and videos"));
    }
    add_secure(root, &names, opts, &ignore, &mut report);
    report.sorted();
    report
}

fn add_secure(root: &Path, names: &[String], opts: &Opts, ignore: &Ignore, report: &mut Report) {
    let base = super::super::secure::scan_code(root, false, opts.deps);
    for f in base.found {
        let id = format!("sec.{}", if f.kind == "secret" { "secret" } else { "unsafe-code" });
        if ignore.rule(&id) || ignore.path(&f.file) {
            continue;
        }
        let sev = Sev::parse(f.sev.word()).unwrap_or(Sev::Medium);
        report.hits.push(Hit::new(sev, id, f.file, f.line, f.why, f.fix));
    }
    report.checked.extend(base.checked.into_iter().filter(|c| c.contains("osv")));
    report.notes.extend(base.notes);
    if opts.deps && !ignore.rule("sec.unknown-package") {
        match deps::check(root, names, ignore) {
            Ok((hits, checked)) => {
                report.hits.extend(hits);
                if checked > 0 {
                    report.checked.push(format!("{checked} package names on npm/PyPI"));
                }
            }
            Err(why) => report.notes.push(format!("package names not checked: {why}")),
        }
    }
}

pub fn single(path: &Path, opts: &Opts) -> Report {
    let root = path.parent().unwrap_or(Path::new("."));
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ignore = Ignore::load(root, &opts.skip);
    let project = wisply_memory::root_of(root).unwrap_or_else(|| root.to_path_buf());
    let tags = files::tags_of(&project, &list_top(&project));
    let mut scan = Scan {
        root,
        tags,
        ignore: &ignore,
        report: Report::new(path.to_string_lossy().replace('\\', "/")),
        facts: facts::Facts::default(),
        files: 0,
        docs: 0,
        media: 0,
    };
    scan.file(&name, files::is_test(&name));
    let combos = facts::combos(&scan.report.hits);
    scan.add(combos);
    let mut report = scan.report;
    if report.hits.is_empty() && files::classify(&name, "", tags).is_none() {
        report.notes.push("this file type is not checked (try a folder, a document, an image or --text)".into());
    }
    report.sorted();
    report
}

fn list_top(root: &Path) -> Vec<String> {
    let mut names: Vec<String> = ["package.json", "firebase.json", "requirements.txt", "pyproject.toml"]
        .iter()
        .filter(|n| root.join(n).is_file())
        .map(|n| n.to_string())
        .collect();
    if root.join("supabase").is_dir() {
        names.push("supabase/config.toml".into());
    }
    if root.join("prisma/schema.prisma").is_file() {
        names.push("prisma/schema.prisma".into());
    }
    names
}

pub fn draft(body: &str, mask: u32, skip: &[String]) -> Report {
    let ignore = Ignore::load(Path::new("\u{0}none"), skip);
    let mut src = Source::new("text", body, mask);
    src.lang = files::language(body, mask);
    let mut report = Report::new(format!("text ({} words)", super::rules::words(body)));
    report.hits.extend(rule_hits(&src, &ignore));
    report.hits.extend(text::check(&src, &text::headings_md(body)).into_iter().filter(|h| !ignore.rule(&h.rule)));
    let combos = facts::combos(&report.hits);
    report.hits.extend(combos);
    report.sorted();
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::slop::rules::{CLIENT, CODE, MARKUP, SOCIAL};

    #[test]
    fn hits_cap_per_file_and_tests_keep_only_test_and_security_rules() {
        let ignore = Ignore::load(Path::new("\u{0}none"), &[]);
        let text = "console.log(1)\n".repeat(9) + "var a = 1\n";
        let mut src = Source::new("src/a.js", &text, CODE | CLIENT);
        let hits = rule_hits(&src, &ignore);
        let logs: Vec<&Hit> = hits.iter().filter(|h| h.rule == "code.console-log").collect();
        assert_eq!(logs.len(), 1, "a 6-line rule is one hit");
        assert!(logs[0].why.contains("9 lines"));
        src.test = true;
        assert!(rule_hits(&src, &ignore).is_empty());
        let skip = "it.skip(\"x\", () => {})\n";
        let src = Source { test: true, ..Source::new("a.test.js", skip, CODE | CLIENT) };
        assert_eq!(rule_hits(&src, &ignore)[0].rule, "code.test-skip");
        let lorem = "<p>Lorem ipsum dolor sit amet</p>\n".repeat(8);
        let hits = rule_hits(&Source::new("a.html", &lorem, MARKUP), &ignore);
        let l: Vec<&Hit> = hits.iter().filter(|h| h.rule == "launch.lorem").collect();
        assert_eq!(l.len(), PER_FILE);
        assert!(l[PER_FILE - 1].why.ends_with("(+3 more)"));
        let mapped = [4usize, 4, 9];
        let three = "Lorem ipsum\nLorem ipsum\nLorem ipsum\n";
        let src = Source { unit: "slide", map: Some(&mapped), ..Source::new("d.pptx", three, MARKUP) };
        let at: Vec<String> = rule_hits(&src, &ignore).iter().map(Hit::at).collect();
        assert_eq!(at, ["d.pptx:slide4", "d.pptx:slide9"]);
        let inline = "<body style=\"background:linear-gradient(135deg,#667eea,#764ba2)\">\n";
        let page = files::classify("index.html", inline, 0).unwrap().mask;
        let hits = rule_hits(&Source::new("index.html", inline, page), &ignore);
        assert!(hits.iter().any(|h| h.rule == "look.purple-gradient-css"), "{hits:?}");
        let report =
            draft("🚀 Exciting news! We're thrilled to announce our game-changing app! #ai #tech", SOCIAL, &[]);
        assert!(report.score() < 100, "{}", report.text());
    }
}
