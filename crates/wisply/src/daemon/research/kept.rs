use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use wisply_core::{local_now, out_file, save};

use super::super::memory::index::vault;
use super::engines::host_of;
use super::pages::Page;
use super::question::{Question, day, epoch};

const VAULT_DIR: &str = "Research";
const REPORT_MARK: &str = "<!-- report -->";
const DAYS: i64 = 7;
const SAME: f64 = 0.8;
const SLUG_MAX: usize = 60;
const PLACE: &str = "place: ";
const WORDS: &str = "words: ";
const LEVEL: &str = "level: ";

fn place(q: &Question) -> String {
    let or = |v: &Option<String>| v.clone().unwrap_or_else(|| "any".into());
    format!("{} since {} {}", or(&q.site), or(&q.since), q.mood).trim_end().to_string()
}

fn words(q: &Question) -> String {
    q.keys().iter().map(|k| k.iter().cloned().collect::<Vec<_>>().join(" ")).collect::<Vec<_>>().join(" / ")
}

fn alike(a: &BTreeSet<String>, b: &BTreeSet<String>) -> bool {
    let numbers = |s: &BTreeSet<String>| {
        s.iter().filter(|w| w.chars().any(|c| c.is_ascii_digit())).cloned().collect::<BTreeSet<_>>()
    };
    let all = a.union(b).count();
    all > 0 && numbers(a) == numbers(b) && a.intersection(b).count() as f64 / all as f64 >= SAME
}

fn field<'a>(head: &'a str, name: &str) -> Option<&'a str> {
    head.lines().find_map(|l| l.strip_prefix(name)).map(str::trim)
}

pub fn find(home: &Path, q: &Question, level: usize) -> Option<String> {
    let today = local_now()[..10].to_string();
    let oldest = if q.fresh { today.clone() } else { day(epoch(&today)? - DAYS * 86_400) };
    let (asked, here) = (q.keys(), place(q));
    let mut files: Vec<(String, PathBuf)> = fs::read_dir(vault(home).join(VAULT_DIR))
        .ok()?
        .flatten()
        .filter_map(|f| f.file_name().into_string().ok().map(|n| (n, f.path())))
        .filter(|(n, _)| n.get(..10).is_some_and(|d| d >= oldest.as_str() && d <= today.as_str()))
        .collect();
    files.sort_by(|a, b| b.0.cmp(&a.0));
    files.into_iter().find_map(|(name, path)| {
        let text = fs::read_to_string(path).ok()?;
        let (head, report) = text.split_once(REPORT_MARK)?;
        let same = field(head, WORDS)?
            .split(" / ")
            .map(|w| w.split_whitespace().map(str::to_string).collect::<BTreeSet<_>>())
            .any(|k| asked.iter().any(|a| alike(a, &k)));
        let deep = field(head, LEVEL)?.parse::<usize>().ok()? >= level;
        (same && deep && field(head, PLACE) == Some(here.as_str())).then(|| {
            let when = if name.starts_with(&today) { "today".to_string() } else { format!("on {}", &name[..10]) };
            format!("{}\n(saved {when}; --fresh searches again)", report.trim())
        })
    })
}

pub fn file(home: &Path, q: &Question, level: usize) -> PathBuf {
    let words = q.wordings.iter().flat_map(|w| w.words.iter().chain(&w.years)).map(|w| w.text.clone());
    let mut all: Vec<String> = words.collect::<BTreeSet<_>>().into_iter().collect();
    all.extend(q.site.as_deref().map(|s| format!("site-{}", host_of(s))));
    all.extend(q.since.as_deref().map(|s| format!("since-{s}")));
    let raw: String = all.join("-").chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let cut: String = raw.chars().take(SLUG_MAX).collect();
    let cut = cut.trim_matches('-');
    let slug = if cut.is_empty() { "research" } else { cut };
    let tag = [" quick", "", " deep"].get(level).copied().unwrap_or("");
    vault(home).join(VAULT_DIR).join(format!("{} {slug}{tag}.md", &local_now()[..10]))
}

pub fn keep(home: &Path, q: &Question, level: usize, report: &str) {
    let path = file(home, q, level);
    let Some(dir) = path.parent() else { return };
    let asked: Vec<String> = q.wordings.iter().map(|w| w.text.replace('"', "'")).collect();
    let text = format!(
        "---\ntype: research\ndate: {}\nqueries:\n{}\n{WORDS}{}\n{LEVEL}{level}\n{PLACE}{}\n---\n\n# Research: {}\n\n{REPORT_MARK}\n{report}\n",
        local_now(),
        asked.iter().map(|q| format!("  - \"{q}\"")).collect::<Vec<_>>().join("\n"),
        words(q),
        place(q),
        asked.first().map_or("", String::as_str)
    );
    if fs::create_dir_all(dir).is_ok() {
        let _ = save(path, text);
    }
}

pub fn texts(home: &Path, pages: &[Page]) -> PathBuf {
    let path = out_file(&home.join("out"), "research", "md");
    let text: Vec<String> = pages.iter().map(|p| format!("# {}\n{}\n\n{}\n", p.title, p.url, p.text)).collect();
    if let Some(dir) = path.parent() {
        let _ = fs::create_dir_all(dir);
    }
    let _ = fs::write(&path, text.join("\n\n"));
    path
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(text: &str) -> Question {
        Question::new(&[text.to_string()], None, None, None)
    }

    #[test]
    fn almost_the_same_question_is_answered_from_the_vault() {
        let home = std::env::temp_dir().join(format!("wisply-kept-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        keep(&home, &ask("how to use the folia region scheduler"), 1, "[1] Folia · https://a.com\n  Use it.");
        let found = |text: &str, level: usize| find(&home, &ask(text), level).is_some();
        assert!(found("folia region scheduler", 1) && found("region scheduler in folia", 0));
        assert!(!found("folia region scheduler", 2), "a normal report is no deep one");
        assert!(!found("folia global scheduler", 1), "another thing");
        assert!(!found("folia region scheduler 1.21", 1), "another version");
        assert!(!found("folia region scheduler not working", 1), "another matter");
        let site = Question::new(&["folia region scheduler".into()], Some("papermc.io"), None, None);
        assert!(find(&home, &site, 1).is_none());
        assert!(
            find(&home, &ask("folia region scheduler"), 1).unwrap().ends_with("(saved today; --fresh searches again)")
        );
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn files_are_named_after_the_words() {
        let home = Path::new("h");
        let name = |q: &Question, level| file(home, q, level).file_name().unwrap().to_string_lossy()[11..].to_string();
        assert_eq!(name(&ask("ureq timeout"), 1), "timeout-ureq.md");
        let q = Question::new(&["wal".into()], Some("https://sqlite.org"), Some("2026-01-01".into()), None);
        assert_eq!(name(&q, 0), "wal-site-sqlite-org-since-2026-01-01 quick.md");
    }
}
