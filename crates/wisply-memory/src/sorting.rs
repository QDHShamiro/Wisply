//! Sorts the drafts the learner wrote: one that names real things goes into the knowledge, one that repeats a page
//! or another draft is joined with it, and only the rest waits for the user. A rule somebody's AI wrote is filed as
//! knowledge: only the user makes rules, and those are read at every start.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use super::expand::stem_word;
use super::text::{similar, title_words};
use super::vault::{Found, HEAD, front, walk};
use super::wiki::{accept, drafts, drop_draft, rel_path};

const NAMED_MIN: usize = 2;
const SAME_TEXT: f64 = 0.3;
const SAME_TITLE: f64 = 0.5;
const NEAR_TEXT: f64 = 0.18;
const LINE_KNOWN: f64 = 0.6;
const RULE_HOME: &str = "Knowledge/Patterns";
const RULES: &str = "Rules";
const HOMES: [&str; 2] = ["Knowledge", RULES];

/// Something of this computer or project a reader can look up: a command, a file, a name from code, a measure.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"`[^`\n]{2,}`",
        r"|\b[\w-]+\.(?:rs|py|java|kt|js|jsx|ts|tsx|json|toml|ya?ml|md|kts|gradle|exe|sh|ps1|html|css|sql|db|txt|jar|log)\b",
        r"|\b\w+_\w+\b|\b[a-z]+[A-Z]\w+\b|\b[A-Z][a-z]+[A-Z]\w+\b",
        r"|\b\d+(?:[.,]\d+)?\s?(?:%|ms|s|MB|GB|KB|px|ticks?|lines|Zeilen|Uhr|min)(?:\b|$)",
        r"|(?:^|\s)--[a-z][\w-]+"
    ))
    .expect("named pattern")
});
static LINK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[\[[^\]]*\]\]").expect("link pattern"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Doubt {
    Vague,
    NoProject,
    Unfinished,
}

impl Doubt {
    pub fn why(self) -> &'static str {
        match self {
            Doubt::Vague => "names no file, command or number",
            Doubt::NoProject => "no project",
            Doubt::Unfinished => "a part is empty",
        }
    }
}

#[derive(Debug, Default)]
pub struct Sorted {
    pub filed: Vec<String>,
    pub joined: Vec<(String, String)>,
    pub waiting: usize,
}

struct Sheet {
    path: PathBuf,
    title: String,
    words: HashSet<String>,
    named: usize,
}

fn read(path: &Path) -> String {
    fs::read(path).map(|raw| String::from_utf8_lossy(&raw).replace("\r\n", "\n")).unwrap_or_default()
}

/// The things a page names, without its front matter, title and links.
fn named(text: &str) -> usize {
    let body = HEAD.replace(front(text).1, "").into_owned();
    let body = LINK.replace_all(&body, "").into_owned();
    NAMED.find_iter(&body).map(|m| m.as_str().trim().trim_matches('`').to_lowercase()).collect::<HashSet<_>>().len()
}

fn words(text: &str) -> HashSet<String> {
    title_words(&LINK.replace_all(front(text).1, "")).iter().map(|w| stem_word(w)).collect()
}

fn alike(a: &HashSet<String>, b: &HashSet<String>) -> f64 {
    a.intersection(b).count() as f64 / a.union(b).count().max(1) as f64
}

fn sheet(path: &Path) -> Sheet {
    let text = read(path);
    let title = HEAD.captures(&text).map_or(String::new(), |h| h[1].trim().to_string());
    Sheet { path: path.to_path_buf(), title, words: words(&text), named: named(&text) }
}

fn same(a: &Sheet, b: &Sheet) -> bool {
    let text = alike(&a.words, &b.words);
    text >= SAME_TEXT || (text >= NEAR_TEXT && similar(&a.title, &b.title) >= SAME_TITLE)
}

fn parts(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in front(text).1.lines() {
        if let Some(head) = line.strip_prefix("## ") {
            out.push((head.trim().to_string(), Vec::new()));
        } else if let Some((_, lines)) = out.last_mut()
            && !line.trim().is_empty()
            && !LINK.is_match(line)
        {
            lines.push(line.trim_end().to_string());
        }
    }
    out
}

/// Nothing in it can be looked up: such a draft helps nobody later.
pub fn names_nothing(text: &str) -> bool {
    named(text) == 0
}

/// Why a draft is left to the user, or nothing when it can be filed.
pub fn doubt(text: &str) -> Option<Doubt> {
    let found = parts(text);
    let project = front(text).0.get("project").cloned().unwrap_or_default();
    if named(text) == 0 {
        Some(Doubt::Vague)
    } else if project.is_empty() || project == "-" {
        Some(Doubt::NoProject)
    } else if found.len() < 2 || found.iter().any(|(_, lines)| lines.is_empty()) {
        Some(Doubt::Unfinished)
    } else {
        (named(text) < NAMED_MIN).then_some(Doubt::Vague)
    }
}

/// Writes into `kept` each line of `other` it does not say yet, below the same heading.
fn join(kept: &Path, other: &Path) -> Result<(), String> {
    let mut text = read(kept);
    let known = words(&text);
    for (head, lines) in parts(&read(other)) {
        let new: Vec<String> = lines
            .into_iter()
            .filter(|line| {
                let own = words(line);
                (own.intersection(&known).count() as f64) < LINE_KNOWN * own.len() as f64
            })
            .collect();
        if new.is_empty() {
            continue;
        }
        let new = new.join("\n");
        let heading = format!("## {head}\n");
        if let Some(at) = text.find(&heading).map(|i| i + heading.len()) {
            let end = text[at..].find("\n\n").map_or(text.trim_end().len(), |i| at + i);
            text.insert_str(end, &format!("\n{new}"));
        } else {
            let at = LINK.find_iter(&text).last().filter(|m| text[m.end()..].trim().is_empty()).map(|m| m.start());
            let at = at.unwrap_or(text.len());
            text.insert_str(at, &format!("{heading}{new}\n\n"));
        }
    }
    wisply_core::save(kept, text.as_bytes()).map_err(|e| format!("{}: {e}", kept.display()))
}

fn pages(root: &Path) -> Vec<Sheet> {
    let mut found: Vec<Found> = Vec::new();
    for home in HOMES {
        walk(&root.join(home), home, &mut found);
    }
    found.iter().filter(|(p, _, _)| !p.ends_with("INDEX.md")).map(|(p, _, _)| sheet(p)).collect()
}

pub fn sort_drafts(root: &Path, inbox: &Path) -> Sorted {
    let mut out = Sorted::default();
    let mut waiting: Vec<(Sheet, String)> = drafts(inbox).into_iter().map(|d| (sheet(&d.path), d.kind)).collect();
    if waiting.is_empty() {
        return out;
    }
    let mut kept = pages(root);
    // The fullest draft of several about the same thing is the one the others are joined with.
    waiting.sort_by_key(|(s, _)| std::cmp::Reverse(s.named));
    let mut left: Vec<Sheet> = Vec::new();
    for (draft, kind) in waiting {
        if let Some(page) = kept.iter_mut().chain(left.iter_mut()).find(|page| same(page, &draft)) {
            // A rule page is the user's own text: what repeats it goes, nothing is written into it.
            let own = page.path.starts_with(root.join(RULES));
            if (own || join(&page.path, &draft.path).is_ok()) && drop_draft(root, &draft.path).is_ok() {
                out.joined.push((draft.title, page.title.clone()));
                *page = sheet(&page.path);
            }
            continue;
        }
        if doubt(&read(&draft.path)).is_some() {
            left.push(draft);
            continue;
        }
        let home = (kind == "rule").then_some(RULE_HOME);
        match accept(root, &draft.path, home) {
            Ok(dest) => {
                out.filed.push(rel_path(root, &dest));
                kept.push(Sheet { path: dest, ..draft });
            }
            Err(_) => left.push(draft),
        }
    }
    out.waiting = left.len();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(kind: &str, project: &str, title: &str, parts: &[(&str, &str)]) -> String {
        let body: String = parts.iter().map(|(head, text)| format!("## {head}\n{text}\n\n")).collect();
        format!("---\ntype: {kind}\nproject: {project}\ndraft: true\n---\n# {title}\n\n{body}[[Projects/{project}]]\n")
    }

    #[test]
    fn a_draft_waits_only_when_it_names_nothing_or_lacks_a_part() {
        let full = [("Regel", "Use `gradlew build` after a change."), ("Warum", "`Blocked.java` breaks otherwise.")];
        assert_eq!(doubt(&page("rule", "Shop", "Build", &full)), None);
        assert_eq!(doubt(&page("rule", "-", "Build", &full)), Some(Doubt::NoProject));
        assert_eq!(doubt(&page("rule", "Shop", "Build", &full[..1])), Some(Doubt::Unfinished));
        let vague = [("Regel", "Always check sources."), ("Warum", "Numbers may be wrong.")];
        assert_eq!(doubt(&page("rule", "Shop", "Sources of config.json", &vague)), Some(Doubt::Vague));
        assert_eq!(doubt(&page("rule", "Shop", "Sources", &[vague[0], full[1]])), Some(Doubt::Vague), "one is too few");
    }

    #[test]
    fn good_drafts_are_filed_and_twins_joined() {
        let root = std::env::temp_dir().join(format!("ltm-sort-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let inbox = root.join("Inbox");
        fs::create_dir_all(&inbox).unwrap();
        fs::create_dir_all(root.join("Knowledge/Mistakes")).unwrap();
        fs::write(root.join("Knowledge/INDEX.md"), "# Index\n").unwrap();
        let put = |name: &str, text: String| fs::write(inbox.join(format!("{name}.md")), text).unwrap();
        put(
            "2026-10-30 rule ProGuard needs jmods",
            page(
                "rule",
                "Shop",
                "Shop: ProGuard needs jmods",
                &[
                    ("Regel", "ProGuard needs a JDK with `jmods`, set `launcherFor` in `build.gradle` to JDK 21."),
                    ("Warum", "Without `jmods` the lookup of `java.lang.Object` fails."),
                ],
            ),
        );
        put(
            "2026-10-30 mistake ProGuard needs jmods folder",
            page(
                "mistake",
                "Shop",
                "Shop: ProGuard needs jmods folder",
                &[
                    ("Fehler", "Without `jmods` the lookup of `java.lang.Object` fails in `build.gradle`."),
                    ("Regel", "The night server keeps only version 25 installed."),
                ],
            ),
        );
        put(
            "2026-10-30 rule Sources",
            page("rule", "Shop", "Sources", &[("Regel", "Always check."), ("Warum", "So.")]),
        );
        let done = sort_drafts(&root, &inbox);
        assert_eq!(done.filed, ["Knowledge/Patterns/ProGuard needs jmods.md"], "a rule of the AI is knowledge");
        assert_eq!((done.joined.len(), done.waiting), (1, 1), "{done:?}");
        let text = fs::read_to_string(root.join(&done.filed[0])).unwrap();
        assert!(text.contains("to JDK 21.\nThe night server keeps only version 25 installed.\n\n## Warum"), "{text}");
        assert!(!text.contains("## Fehler") && text.trim_end().ends_with("[[Projects/Shop]]"), "{text}");
        assert!(root.join(".trash/2026-10-30 mistake ProGuard needs jmods folder.md").exists());
        let rule = "# Payments\nAsk before `pay.sh` sends money from the shop account.\n";
        fs::create_dir_all(root.join("Rules")).unwrap();
        fs::write(root.join("Rules/Payments.md"), rule).unwrap();
        put(
            "2026-10-31 rule Payments",
            page(
                "rule",
                "Shop",
                "Payments",
                &[("Regel", "Ask before `pay.sh` sends money from the shop account now.")],
            ),
        );
        assert_eq!(sort_drafts(&root, &inbox).joined, [("Payments".to_string(), "Payments".to_string())]);
        assert_eq!(fs::read_to_string(root.join("Rules/Payments.md")).unwrap(), rule, "the user's rule stays as it is");
        let again = sort_drafts(&root, &inbox);
        assert_eq!((again.filed.len(), again.joined.len(), again.waiting), (0, 0, 1), "the second time nothing moves");
        let _ = fs::remove_dir_all(&root);
    }
}
