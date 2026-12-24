//! What a step of a web test has to show, and how a later run is held against it.

use std::collections::HashSet;
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Lines a step has to show. The first step opens the page, so it may name a few more.
const WANTS: usize = 8;
const WANTS_FIRST: usize = 12;
const NOW_SHOWN: usize = 3;

static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new("[0-9]+").expect("digits"));
/// Clocks, dates and "5 minutes ago": they differ on every day without anything being wrong.
static MOVING: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b\d{1,2}:\d{2}\b|\b\d{1,4}[-./]\d{1,2}[-./]\d{1,4}\b|\bago\b|\bjust now\b|\bgerade eben\b",
        r"|\b(?:today|yesterday|tomorrow|heute|gestern|morgen)\b|\bvor (?:\d+|einer|einem|wenigen) ",
        r"|\b\d{1,2}\.? (?:jan|feb|mar|mär|apr|may|mai|jun|jul|aug|sep|oct|okt|nov|dec|dez)[a-zä]*\b",
        r"|\b(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]* \d{1,2}\b"
    ))
    .expect("moving")
});
/// A page that is still loading is no result.
static WAITS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:loading|lädt|lade\b|wird geladen|please wait|bitte warten|einen moment|one moment)")
        .expect("waits")
});
static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\b[0-9a-f]{8}-[0-9a-f-]{27}\b|\b[0-9a-f]{16,}\b|[0-9]+").expect("id"));

/// One look at the page, as `snap.js` prints it.
#[derive(Deserialize, Clone, Debug, Default)]
#[serde(default)]
pub struct Snap {
    pub path: String,
    pub host: String,
    pub busy: bool,
    pub lines: Vec<String>,
    pub failed: Vec<String>,
    pub missing: Vec<usize>,
    pub changed: Vec<(usize, String)>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct Want {
    pub text: String,
    /// The numbers in it differed between the two first runs, so they say nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub any: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Expect {
    pub want: Vec<Want>,
    /// The address after the step, without numbers and ids. None when it differed between the two first runs.
    pub path: Option<String>,
}

/// The answer of `js` can carry a note of Wisply before or after the JSON.
pub fn read(out: &str) -> Option<Snap> {
    let from = out.find("{\"wt\":1")?;
    let value = serde_json::Deserializer::from_str(&out[from..]).into_iter::<Value>().next()?.ok()?;
    serde_json::from_value(value).ok()
}

pub fn loose(line: &str) -> String {
    DIGITS.replace_all(line, "#").into_owned()
}

pub fn plain_path(path: &str) -> String {
    ID.replace_all(path, "*").into_owned()
}

impl Snap {
    /// Still loading, so not worth keeping yet.
    pub fn waits(&self) -> bool {
        self.busy || self.lines.iter().any(|l| WAITS.is_match(l))
    }

    /// The same page as a moment ago, apart from running numbers.
    pub fn same(&self, other: &Snap) -> bool {
        self.path == other.path
            && self.lines.len() == other.lines.len()
            && self.lines.iter().zip(&other.lines).all(|(a, b)| loose(a) == loose(b))
    }
}

fn worth(line: &str) -> bool {
    line.chars().filter(|c| c.is_alphabetic()).count() >= 2 && !MOVING.is_match(line) && !WAITS.is_match(line)
}

/// What each step has to show from now on: the lines it brought in both runs.
pub fn expect(first: &[Snap], second: &[Snap]) -> Vec<Expect> {
    let mut before: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for (i, (a, b)) in first.iter().zip(second).enumerate() {
        let exact: HashSet<&str> = b.lines.iter().map(String::as_str).collect();
        let about: HashSet<String> = b.lines.iter().map(|l| loose(l)).collect();
        let mut used = HashSet::new();
        let want = a
            .lines
            .iter()
            .filter(|l| worth(l) && !before.contains(&loose(l)))
            .filter_map(|l| {
                let text = loose(l);
                if !used.insert(text.clone()) {
                    return None;
                }
                if exact.contains(l.as_str()) {
                    return Some(Want { text: l.clone(), any: false });
                }
                about.contains(&text).then_some(Want { text, any: true })
            })
            .take(if i == 0 { WANTS_FIRST } else { WANTS })
            .collect();
        let path = Some(plain_path(&a.path)).filter(|p| *p == plain_path(&b.path));
        before = a.lines.iter().map(|l| loose(l)).collect();
        out.push(Expect { want, path });
    }
    out
}

/// What went wrong at a step, for the message.
#[derive(Default, Debug, PartialEq)]
pub struct Miss {
    pub missing: Vec<String>,
    pub path: Option<(String, String)>,
    pub failed: Vec<String>,
    pub now: Vec<String>,
}

impl Miss {
    pub fn none(&self) -> bool {
        self.missing.is_empty() && self.path.is_none() && self.failed.is_empty()
    }

    pub fn text(&self) -> String {
        let mut out = Vec::new();
        if !self.missing.is_empty() {
            let list: Vec<String> = self.missing.iter().map(|m| format!("\"{m}\"")).collect();
            out.push(format!("missing: {}", list.join(", ")));
        }
        if let Some((now, want)) = &self.path {
            out.push(format!("page {now} instead of {want}"));
        }
        if !self.failed.is_empty() {
            out.push(format!("failed requests: {}", self.failed.join(", ")));
        }
        if !self.now.is_empty() {
            let list: Vec<String> = self.now.iter().map(|m| format!("\"{m}\"")).collect();
            out.push(format!("new on the page instead: {}", list.join(", ")));
        }
        out.join("\n")
    }
}

/// Holds one look at the page against what the step has to show. `open` are the wanted lines not seen in any look yet,
/// `before` the lines of the step before.
pub fn judge(snap: &Snap, step: &Expect, open: &[usize], before: &[String], known: &[String]) -> Miss {
    let missing: Vec<String> = open.iter().filter_map(|i| step.want.get(*i)).map(|w| w.text.clone()).collect();
    let now_path = plain_path(&snap.path);
    let path = step.path.as_ref().filter(|p| **p != now_path).map(|p| (now_path, p.clone()));
    let failed = snap.failed.iter().filter(|f| f.starts_with('5') && !known.contains(f)).cloned().collect();
    let mut miss = Miss { missing, path, failed, now: Vec::new() };
    if !miss.none() {
        let old: HashSet<String> = before.iter().map(|l| loose(l)).collect();
        let wanted: HashSet<String> = step.want.iter().map(|w| loose(&w.text)).collect();
        let fresh = snap.lines.iter().filter(|l| !old.contains(&loose(l)) && !wanted.contains(&loose(l)));
        miss.now = fresh.take(NOW_SHOWN).cloned().collect();
    }
    miss
}

/// Lines that are there with other numbers: told, but no reason to call a test broken.
pub fn numbers(snap: &Snap, step: &Expect) -> Vec<String> {
    let differs = snap.changed.iter().filter_map(|(i, now)| {
        let want = step.want.get(*i).filter(|w| !w.any)?;
        Some(format!("\"{}\" is now \"{now}\"", want.text))
    });
    differs.collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(path: &str, lines: &[&str]) -> Snap {
        Snap { path: path.into(), lines: lines.iter().map(|l| (*l).to_string()).collect(), ..Snap::default() }
    }

    #[test]
    fn a_step_has_to_show_what_it_brought_in_both_runs() {
        let first = [
            snap("/login", &["Sign in", "Email", "12:41", "Loading..."]),
            snap(
                "/orders/17",
                &["Email", "Welcome back, Ada", "Order 17", "Total: 12.50", "Tip a1", "3 minutes ago", "42"],
            ),
        ];
        let second = [
            snap("/login", &["Sign in", "Email", "12:42"]),
            snap("/orders/18", &["Welcome back, Ada", "Order 18", "Total: 12.50", "Hint", "4 minutes ago", "42"]),
        ];
        let got = expect(&first, &second);
        let texts = |i: usize| got[i].want.iter().map(|w| (w.text.as_str(), w.any)).collect::<Vec<_>>();
        assert_eq!(texts(0), [("Sign in", false), ("Email", false)]);
        assert_eq!(texts(1), [("Welcome back, Ada", false), ("Order #", true), ("Total: 12.50", false)]);
        assert_eq!((got[0].path.as_deref(), got[1].path.as_deref()), (Some("/login"), Some("/orders/*")));
    }

    #[test]
    fn a_miss_names_what_is_gone_and_what_stands_there_now() {
        let step =
            Expect { want: vec![Want { text: "Welcome back, Ada".into(), any: false }], path: Some("/home".into()) };
        let mut now = snap("/login", &["Sign in", "Something went wrong"]);
        now.failed = vec!["500 /api/login".into(), "404 /favicon.ico".into()];
        let miss = judge(&now, &step, &[0], &["Sign in".into()], &[]);
        assert_eq!(
            miss.text(),
            "missing: \"Welcome back, Ada\"\npage /login instead of /home\nfailed requests: 500 /api/login\n\
             new on the page instead: \"Something went wrong\""
        );
        let good = snap("/home", &["Welcome back, Ada"]);
        assert!(judge(&good, &step, &[], &[], &[]).none());
        assert!(judge(&now, &Expect::default(), &[], &[], &["500 /api/login".into()]).none(), "known before");
    }

    #[test]
    fn other_numbers_are_a_note_and_an_id_in_the_address_is_no_difference() {
        let step = Expect {
            want: vec![Want { text: "Total: 12.50".into(), any: false }, Want { text: "Order #".into(), any: true }],
            path: None,
        };
        let mut now = snap("/", &[]);
        now.changed = vec![(0, "Total: 13.50".into()), (1, "Order 99".into())];
        assert_eq!(numbers(&now, &step), ["\"Total: 12.50\" is now \"Total: 13.50\""]);
        assert_eq!(plain_path("/u/550e8400-e29b-41d4-a716-446655440000/p/7"), "/u/*/p/*");
        assert!(snap("/", &["Visit 1"]).same(&snap("/", &["Visit 2"])));
        assert!(snap("/", &["Loading your data"]).waits() && !snap("/", &["Download"]).waits());
    }

    #[test]
    fn the_answer_is_read_past_notes_around_it() {
        let out =
            "note: page changed\n{\"wt\":1,\"path\":\"/a\",\"lines\":[\"x}\"],\"changed\":[[0,\"b\"]]}\nnot a request";
        let got = read(out).unwrap();
        assert_eq!((got.path.as_str(), got.lines.len(), got.changed[0].1.as_str()), ("/a", 1, "b"));
        assert!(read("undefined").is_none());
    }
}
