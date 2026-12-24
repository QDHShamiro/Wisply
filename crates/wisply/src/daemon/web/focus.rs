//! `read <url> -q "question"`: keeps the top of a long page and the parts that answer the question, and leaves the
//! whole page in a file. The parts are picked by words (BM25), with no model, so it takes milliseconds and works
//! offline and during a game. Three things let it find answers worded unlike the question: words count by their
//! first six letters ("connected" finds "connection"), a question word not on the page matches near spellings
//! ("Maskottchen" finds "mascot"), and the best part lends its rare words to a second round ("file extension" leads to
//! "suffix" and on to `with_suffix`). Measured on 42 questions over 14 pages: no fact lost, about 11 % of the text kept.

use std::collections::HashMap;
use std::sync::LazyLock;
use std::time::Instant;

use regex::Regex;
use wisply_core::out_file;

use super::super::Daemon;
use super::re;

/// A page this short comes whole: there is little to save.
const SHORT: usize = 12_000;
/// When the kept parts would be this share of the page or more, the page comes whole.
const MOSTLY: f64 = 0.6;
/// Paragraphs are joined into parts of about this many characters; a longer paragraph is cut at PART_MAX.
const PART: usize = 700;
const PART_MAX: usize = 1200;
/// A heading starts a new part once the current one has this much text.
const HEAD_MIN: usize = 200;
/// The top of the page always stays: the lead and the fact box name the main facts.
const LEAD: usize = 2500;
/// The best parts are kept until this many characters, beyond the top.
const BUDGET: usize = 6000;
/// Words count by their first letters, so the forms of a word match across languages without a word list.
const STEM: usize = 6;
/// A question word not on the page matches words one letter apart, at this weight.
const NEAR: f64 = 0.5;
const NEAR_MIN: usize = 5;
/// The rarest words of the best part join the question at this weight for a second round.
const LEND: usize = 3;
const LEND_WEIGHT: f64 = 0.3;
/// A word on more than this share of the parts is too common to lend.
const LEND_RARE: f64 = 0.1;
/// BM25.
const K1: f64 = 1.2;
const B: f64 = 0.75;

static PARA: LazyLock<Regex> = LazyLock::new(|| re(r"\n\s*\n"));
static SENTENCE: LazyLock<Regex> = LazyLock::new(|| re(r"[.!?]\s+"));
static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"\w+"));
const STOP: &[&str] = &[
    "a", "an", "the", "is", "are", "was", "were", "be", "been", "do", "does", "did", "i", "you", "we", "it", "its",
    "of", "in", "on", "at", "to", "for", "from", "by", "with", "and", "or", "not", "how", "what", "who", "whom",
    "which", "when", "where", "why", "can", "could", "should", "would", "will", "my", "your", "this", "that", "these",
    "those", "there", "here", "get", "make", "use", "using", "about", "into", "as", "than", "then", "so", "if", "any",
    "all", "some", "much", "many", "more", "most", "der", "die", "das", "den", "dem", "des", "ein", "eine", "einer",
    "eines", "einem", "einen", "ist", "sind", "war", "waren", "wird", "werden", "hat", "haben", "gibt", "es", "wie",
    "wer", "wen", "wem", "wann", "wo", "warum", "welche", "welcher", "welches", "welchen", "kann", "können", "soll",
    "sollte", "ich", "du", "wir", "man", "und", "oder", "nicht", "im", "am", "auf", "aus", "bei", "mit", "nach", "von",
    "vor", "zu", "zum", "zur", "für", "über", "um", "viel", "viele", "mehr",
];

#[derive(Debug, PartialEq)]
struct Part {
    text: String,
    head: String,
}

pub fn focus(d: &Daemon, title: &str, text: &str, question: &str) -> String {
    if text.chars().count() <= SHORT {
        return text.to_string();
    }
    let dir = d.home.join("out");
    let full = out_file(&dir, "read", "txt");
    let saved = std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&full, text)).is_ok();
    let whole = if saved { full.to_string_lossy().replace('\\', "/") } else { String::new() };
    cut(title, text, question, &whole)
}

/// A long text in parts, each with the heading it stands under.
pub fn chapters(text: &str) -> Vec<(String, String)> {
    parts(text).into_iter().map(|p| (p.head, p.text)).collect()
}

/// How well each `(heading, text)` answers the question, and which share of the question the best three hold:
/// a rare word counts more than a common one.
pub fn rank_parts(list: Vec<(String, String)>, question: &str) -> (Vec<f64>, f64) {
    let list: Vec<Part> = list.into_iter().map(|(head, text)| Part { text, head }).collect();
    let page = Page::new("", &list);
    let scores = page.query(question);
    let mut order: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] > 0.0).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    order.truncate(3);
    let (mut all, mut held) = (0.0, 0.0);
    let mut asked = terms(question);
    asked.sort();
    asked.dedup();
    for t in asked {
        let weight = page.idf(&t);
        all += weight;
        let there = |u: &String| *u == t || (t.chars().count() >= NEAR_MIN && one_apart(&t, u));
        if order.iter().any(|&i| page.docs[i].contains_key(&t) || page.docs[i].keys().any(there)) {
            held += weight;
        }
    }
    (scores, if all > 0.0 { held / all } else { 0.0 })
}

/// The kept parts in page order, `[...]` where something was left out, under a line that says what was kept and
/// where the whole page is.
fn cut(title: &str, text: &str, question: &str, whole: &str) -> String {
    let t0 = Instant::now();
    let total = text.chars().count();
    let list = parts(text);
    let page = Page::new(title, &list);
    let scores = page.query(question);
    let keep = pick(&list, &scores, LEAD, BUDGET);
    let shown = keep.iter().map(|&i| list[i].text.chars().count()).sum::<usize>();
    if shown as f64 >= total as f64 * MOSTLY {
        return text.to_string();
    }
    let mut out = String::new();
    let mut last = None;
    for &i in &keep {
        if last.is_none_or(|l: usize| l + 1 != i) && (i > 0 || last.is_some()) {
            out.push_str("[...]\n\n");
        }
        out.push_str(&list[i].text);
        out.push_str("\n\n");
        last = Some(i);
    }
    if last.is_some_and(|l| l + 1 < list.len()) {
        out.push_str("[...]");
    }
    let whole = if whole.is_empty() { String::new() } else { format!("; the whole page: {whole}") };
    let found = keep.iter().filter(|&&i| scores[i] > 0.0).count();
    let what = if found == 0 {
        "only the top of the page, no part has the question's words".to_string()
    } else {
        format!("the top of the page and {found} of {} parts with the question's words", list.len())
    };
    let (shown, total, ms) = (kilo(shown), kilo(total), t0.elapsed().as_millis());
    format!("focus: {what} ({shown} of {total} chars, {ms} ms){whole}\n{}", out.trim_end())
}

fn kilo(n: usize) -> String {
    if n < 1000 { n.to_string() } else { format!("{:.1}k", n as f64 / 1000.0) }
}

/// The words of a text, lower case, without the most common ones, cut to STEM letters.
fn terms(text: &str) -> Vec<String> {
    let lower = text.to_lowercase();
    WORD.find_iter(&lower)
        .map(|m| m.as_str())
        .filter(|w| !STOP.contains(w) && (w.chars().count() > 1 || w.chars().all(|c| c.is_ascii_digit())))
        .map(|w| w.chars().take(STEM).collect())
        .collect()
}

/// The parts of a page as word counts, for BM25.
struct Page {
    docs: Vec<HashMap<String, u32>>,
    lens: Vec<f64>,
    avg: f64,
    df: HashMap<String, u32>,
}

impl Page {
    fn new(title: &str, list: &[Part]) -> Self {
        let title: String = title.chars().take(90).collect();
        let docs: Vec<HashMap<String, u32>> = list
            .iter()
            .map(|p| {
                let mut counts = HashMap::new();
                for t in terms(&format!("{title}\n{}\n{}", p.head, p.text)) {
                    *counts.entry(t).or_insert(0) += 1;
                }
                counts
            })
            .collect();
        let lens: Vec<f64> = docs.iter().map(|d| f64::from(d.values().sum::<u32>())).collect();
        let avg = (lens.iter().sum::<f64>() / lens.len().max(1) as f64).max(1.0);
        let mut df = HashMap::new();
        for d in &docs {
            for t in d.keys() {
                *df.entry(t.clone()).or_insert(0) += 1;
            }
        }
        Self { docs, lens, avg, df }
    }

    fn idf(&self, t: &str) -> f64 {
        let n = self.docs.len() as f64;
        let df = f64::from(self.df.get(t).copied().unwrap_or(0));
        ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
    }

    fn scores(&self, weights: &HashMap<String, f64>) -> Vec<f64> {
        let idf: Vec<(&String, f64)> = weights.iter().map(|(t, w)| (t, w * self.idf(t))).collect();
        self.docs
            .iter()
            .zip(&self.lens)
            .map(|(d, len)| {
                idf.iter()
                    .filter_map(|(t, wi)| d.get(*t).map(|&f| (wi, f64::from(f))))
                    .map(|(wi, f)| wi * f * (K1 + 1.0) / (f + K1 * (1.0 - B + B * len / self.avg)))
                    .sum()
            })
            .collect()
    }

    /// Each part's score for the question: its words, near spellings of words the page lacks, then a second round
    /// with the rarest words of the best part.
    fn query(&self, question: &str) -> Vec<f64> {
        let mut weights: HashMap<String, f64> = HashMap::new();
        for t in terms(question) {
            if self.df.contains_key(&t) {
                weights.insert(t, 1.0);
            } else if t.chars().count() >= NEAR_MIN {
                for u in self.df.keys().filter(|u| u.chars().count() >= NEAR_MIN && one_apart(&t, u)) {
                    let w = weights.entry(u.clone()).or_insert(0.0);
                    *w = w.max(NEAR);
                }
            }
        }
        let scores = self.scores(&weights);
        let Some(best) = first_max(&scores) else { return scores };
        let rare = self.docs.len() as f64 * LEND_RARE;
        let mut lend: Vec<(f64, &String)> = self.docs[best]
            .iter()
            .filter(|(t, _)| !weights.contains_key(*t) && f64::from(self.df[*t]) < rare)
            .map(|(t, &f)| (self.idf(t) * f64::from(f.min(3)), t))
            .collect();
        lend.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| b.1.cmp(a.1)));
        let lend: Vec<String> = lend.into_iter().take(LEND).map(|(_, t)| t.clone()).collect();
        for t in lend {
            weights.insert(t, LEND_WEIGHT);
        }
        self.scores(&weights)
    }
}

/// The first part with the highest score, if any part scores.
fn first_max(scores: &[f64]) -> Option<usize> {
    let mut best: Option<usize> = None;
    for (i, &s) in scores.iter().enumerate() {
        if s > 0.0 && best.is_none_or(|b| s > scores[b]) {
            best = Some(i);
        }
    }
    best
}

/// Same first letter and at most one letter added, dropped or changed.
fn one_apart(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    if a.first() != b.first() || a.len().abs_diff(b.len()) > 1 || a == b {
        return false;
    }
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    let Some(i) = short.iter().zip(long.iter()).position(|(x, y)| x != y) else { return true };
    if short.len() == long.len() { short[i + 1..] == long[i + 1..] } else { short[i..] == long[i + 1..] }
}

/// The parts to keep, in page order: the top of the page up to `lead` characters, then the best scoring parts
/// until `budget` more characters.
fn pick(list: &[Part], scores: &[f64], lead: usize, budget: usize) -> Vec<usize> {
    let mut keep = vec![false; list.len()];
    let mut size = 0;
    for (i, p) in list.iter().enumerate() {
        if size >= lead {
            break;
        }
        keep[i] = true;
        size += p.text.chars().count();
    }
    let mut order: Vec<usize> = (0..scores.len()).filter(|&i| scores[i] > 0.0).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    let mut size = 0;
    for i in order {
        if !keep[i] {
            keep[i] = true;
            size += list[i].text.chars().count();
        }
        if size >= budget {
            break;
        }
    }
    keep.iter().enumerate().filter(|(_, k)| **k).map(|(i, _)| i).collect()
}

/// The page in parts of about PART characters, each with the heading it stands under.
fn parts(text: &str) -> Vec<Part> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut len = 0;
    let (mut head, mut cur_head) = (String::new(), String::new());
    for para in PARA.split(text).map(str::trim).filter(|p| !p.is_empty()) {
        if para.starts_with('#') {
            if len >= HEAD_MIN {
                out.push(Part { text: std::mem::take(&mut cur), head: cur_head.clone() });
                len = 0;
            }
            head = para.trim_start_matches('#').trim().chars().take(120).collect();
        }
        for piece in pieces(para) {
            let n = piece.chars().count();
            if !cur.is_empty() && len + 2 + n > PART {
                out.push(Part { text: std::mem::take(&mut cur), head: cur_head.clone() });
                len = 0;
            }
            if cur.is_empty() {
                cur_head.clone_from(&head);
            } else {
                cur.push_str("\n\n");
                len += 2;
            }
            cur.push_str(&piece);
            len += n;
        }
    }
    if !cur.is_empty() {
        out.push(Part { text: cur, head: cur_head });
    }
    out
}

/// A paragraph longer than PART_MAX in pieces: at its lines, else at sentence ends, else hard.
fn pieces(para: &str) -> Vec<String> {
    if para.chars().count() <= PART_MAX {
        return vec![para.to_string()];
    }
    let units: Vec<&str> = if para.contains('\n') {
        para.split('\n').collect()
    } else {
        let mut v = Vec::new();
        let mut from = 0;
        for m in SENTENCE.find_iter(para) {
            v.push(&para[from..m.end()]);
            from = m.end();
        }
        v.push(&para[from..]);
        v
    };
    let mut out = Vec::new();
    let mut cur = String::new();
    for unit in units {
        let unit = unit.trim_end();
        let mut rest: Vec<char> = unit.chars().collect();
        while rest.len() > PART_MAX {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            out.push(rest.drain(..PART_MAX).collect());
        }
        let unit: String = rest.into_iter().collect();
        if !cur.is_empty() && cur.chars().count() + 1 + unit.chars().count() > PART {
            out.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push('\n');
        }
        cur.push_str(&unit);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const COMMON: &str = "The weather was mild, the market sold bread and the river ran slow past the old mill.";

    fn filler(i: usize) -> String {
        section(&format!("Section {i}"), "")
    }

    /// A section long enough to be a part of its own.
    fn section(head: &str, body: &str) -> String {
        format!("## {head}\n\n{body} {COMMON} {COMMON} {COMMON}")
    }

    #[test]
    fn a_page_is_cut_into_parts_under_their_headings() {
        let text = format!(
            "# Title\n\nintro text\n\n## Install\n\n{}\n\n{}\n\n## Use\n\nshort",
            "a".repeat(400),
            "b ".repeat(800).trim_end()
        );
        let list = parts(&text);
        let heads: Vec<&str> = list.iter().map(|p| p.head.as_str()).collect();
        assert_eq!(heads, ["Title", "Install", "Install", "Use"], "{list:?}");
        assert!(list.iter().all(|p| p.text.chars().count() <= PART_MAX));
        assert!(list[0].text.starts_with("# Title\n\nintro text\n\n## Install\n\naaaa"), "{:?}", list[0]);
        assert_eq!(list[3].text, "## Use\n\nshort");
        let rejoined: usize = list.iter().map(|p| p.text.matches('b').count()).sum();
        assert_eq!(rejoined, 800, "no text is lost when a long paragraph is cut");
    }

    #[test]
    fn long_text_without_breaks_is_cut_at_sentences_then_hard() {
        let long = "Word one is here. ".repeat(100);
        let got = pieces(long.trim());
        assert!(got.len() > 1 && got.iter().all(|p| p.ends_with('.') && p.chars().count() <= PART));
        let solid = "x".repeat(2500);
        assert_eq!(pieces(&solid).iter().map(|p| p.chars().count()).collect::<Vec<_>>(), [1200, 1200, 100]);
        let umlaut = "ä".repeat(1300);
        assert_eq!(pieces(&umlaut).len(), 2);
    }

    #[test]
    fn words_count_by_their_first_letters_without_common_ones() {
        assert_eq!(terms("Who connected the Connection of Python 3?"), ["connec", "connec", "python", "3"]);
        assert!(one_apart("maskot", "mascot") && one_apart("colour", "colur") && one_apart("ab", "abc"));
        assert!(!one_apart("mascot", "mascot") && !one_apart("mascot", "rascot") && !one_apart("mascot", "mas"));
    }

    #[test]
    fn the_answer_is_found_by_near_spelling_and_by_words_the_best_part_lends() {
        let mut page: Vec<String> = (0..30).map(filler).collect();
        page[12] = section("Community", "Users adopted an orange crab, Ferris, as their mascot.");
        page[20] = section("suffix", "The final dot part of a name, commonly called the file extension.");
        page[24] = section("with_suffix", "Return a new path with the suffix changed.");
        let list = parts(&page.join("\n\n"));
        let page = Page::new("Test page", &list);
        let at = |needle: &str| list.iter().position(|p| p.text.contains(needle)).unwrap();
        let best = |q: &str| first_max(&page.query(q)).unwrap();
        assert_eq!(best("wie heißt das Maskottchen"), at("Ferris"));
        assert_eq!(best("the file extension"), at("commonly called"));
        assert!(page.query("the file extension")[at("with_suffix")] > 0.0, "the best part lends `suffix`");
        assert!(page.query("qqqzzz").iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_long_page_keeps_its_top_and_the_answer_in_page_order() {
        let mut page: Vec<String> = (0..400).map(filler).collect();
        page[250] = section("History", "The bridge was opened on 3 May 1911 by the mayor.");
        let text = page.join("\n\n");
        let got = cut("Town", &text, "when was the bridge opened", "C:/out/read-1.txt");
        let head = got.lines().next().unwrap();
        assert!(head.starts_with("focus: the top of the page and 1 of 400 parts"), "{head}");
        assert!(head.ends_with("; the whole page: C:/out/read-1.txt"), "{head}");
        assert!(got.contains("3 May 1911") && got.contains("Section 0") && !got.contains("Section 200\n"), "{got}");
        assert!(got.find("Section 0").unwrap() < got.find("[...]").unwrap());
        assert!(got.find("[...]").unwrap() < got.find("3 May 1911").unwrap());
        assert!(got.chars().count() < text.chars().count() / 3);
        let none = cut("Town", &text, "qqqzzz", "");
        assert!(none.starts_with("focus: only the top") && none.contains("Section 0") && !none.contains("whole page"));
        let short = "## A\n\nsmall page";
        assert_eq!(cut("Town", short, "bridge", ""), short, "a page mostly kept comes whole");
    }

    #[test]
    fn the_top_and_the_best_parts_fit_their_budgets() {
        let list: Vec<Part> = (0..10).map(|i| Part { text: "x".repeat(100 + i), head: String::new() }).collect();
        let scores = [0.0, 0.0, 0.0, 0.1, 0.0, 0.9, 0.0, 0.5, 0.0, 0.3];
        assert_eq!(pick(&list, &scores, 150, 200), [0, 1, 5, 7]);
        assert_eq!(pick(&list, &[0.0; 10], 150, 200), [0, 1]);
        assert!(pick(&[], &[], 150, 200).is_empty());
    }
}
