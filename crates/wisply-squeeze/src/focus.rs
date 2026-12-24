//! Caps a squeezed output that is still big: the head, every error line, the end and the
//! blocks that best fit what the agent wanted (BM25 over the words of its intent) stay,
//! the rest becomes one "... N lines" mark. The full text stays on disk, so nothing is lost.

use crate::{pat, text};
use std::collections::{HashMap, HashSet};

/// Output size after the squeeze from which `focus` starts, as a multiple of the cap.
pub const FOCUS_FROM: usize = 2;
/// Characters a focused output aims for at brake level 0.
pub const FOCUS_CAP: usize = 4000;

const HEAD_LINES: usize = 6;
const HEAD_CHARS: usize = 700;
const TAIL_LINES: usize = 10;
const TAIL_CHARS: usize = 1200;
const LINE_CHARS: usize = 300;
const BLOCK_LINES: usize = 12;
const MIN_GAIN: usize = 30;
const GAP_MIN: usize = 2;
const K1: f64 = 1.2;
const B: f64 = 0.75;
const STOP: [&str; 40] = [
    "the", "and", "for", "with", "that", "this", "from", "into", "what", "which", "show", "list", "find", "get", "run",
    "check", "read", "see", "all", "any", "are", "was", "has", "have", "not", "but", "its", "out", "use", "via", "how",
    "why", "who", "der", "die", "das", "und", "mit", "von", "für",
];

pub struct Focused {
    pub body: String,
    pub lines_out: usize,
    pub chars_out: usize,
    /// Blocks picked because they fit the intent.
    pub hits: usize,
}

/// The words of an intent worth searching for: lower case, 3+ characters, no stop words.
pub fn terms(intent: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    intent
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .map(str::to_lowercase)
        .filter(|w| w.chars().count() >= 3 && !w.chars().all(|c| c.is_ascii_digit()) && !STOP.contains(&w.as_str()))
        .filter(|w| seen.insert(w.clone()))
        .collect()
}

/// `None` when `body` is small enough already or focusing would not save at least 30 %.
pub fn focus(body: &str, intent: &str, cap: usize) -> Option<Focused> {
    let total = text::len(body);
    if cap == 0 || total <= cap * FOCUS_FROM {
        return None;
    }
    let lines: Vec<&str> = body.split('\n').collect();
    let mut pick = Pick { keep: vec![false; lines.len()], used: 0, lines: &lines };
    pick.ends();
    pick.errors();
    let words = terms(intent);
    let hits = if words.is_empty() { 0 } else { pick.intent(&words, cap) };
    pick.fill(cap);
    let (body, lines_out) = pick.render();
    let chars_out = text::len(&body);
    (chars_out * 100 <= total * (100 - MIN_GAIN)).then_some(Focused { body, lines_out, chars_out, hits })
}

/// The parts of a file that fit what the agent is after: line ranges `[from, to)` in order, its top and its end
/// always among them. `None` when the file is hardly longer than the cap or none of the words is in it.
pub fn fitting(lines: &[&str], words: &[String], cap: usize) -> Option<Vec<(usize, usize)>> {
    let total: usize = lines.iter().map(|l| text::len(l) + 1).sum();
    if cap == 0 || total * 2 <= cap * 3 {
        return None;
    }
    let mut pick = Pick { keep: vec![false; lines.len()], used: 0, lines };
    pick.ends();
    pick.whole_blocks(words, cap).then(|| pick.ranges())
}

struct Pick<'a> {
    keep: Vec<bool>,
    used: usize,
    lines: &'a [&'a str],
}

impl Pick<'_> {
    fn cost(&self, i: usize) -> usize {
        text::len(self.lines[i]).min(LINE_CHARS) + 1
    }

    fn take(&mut self, i: usize) {
        if !self.keep[i] {
            self.keep[i] = true;
            self.used += self.cost(i);
        }
    }

    fn ends(&mut self) {
        let n = self.lines.len();
        let mut head = 0;
        for i in 0..n.min(HEAD_LINES) {
            head += self.cost(i);
            if i > 0 && head > HEAD_CHARS {
                break;
            }
            self.take(i);
        }
        let mut tail = 0;
        for i in (n.saturating_sub(TAIL_LINES)..n).rev() {
            tail += self.cost(i);
            if i + 1 < n && tail > TAIL_CHARS {
                break;
            }
            self.take(i);
        }
    }

    /// Every error line stays, with the indented line under it (a file:line pointer).
    fn errors(&mut self) {
        let lines = self.lines;
        for (i, line) in lines.iter().enumerate() {
            if pat::important(line) {
                self.take(i);
                if lines.get(i + 1).is_some_and(|next| next.starts_with([' ', '\t'])) {
                    self.take(i + 1);
                }
            }
        }
    }

    /// Adds the blocks that fit the intent best while they fit under the cap; a block too big
    /// gives only its lines with an intent word. Returns how many blocks gave something.
    fn intent(&mut self, words: &[String], cap: usize) -> usize {
        let mut hits = 0;
        for (score, (from, to)) in ranked(self.lines, &blocks(self.lines), words) {
            if score <= 0.0 || self.used >= cap {
                break;
            }
            let size: usize = (from..to).filter(|i| !self.keep[*i]).map(|i| self.cost(i)).sum();
            if self.used + size <= cap {
                (from..to).for_each(|i| self.take(i));
                hits += 1;
                continue;
            }
            let before = self.used;
            for i in from..to {
                let line = self.lines[i].to_lowercase();
                if !self.keep[i] && self.used + self.cost(i) <= cap && words.iter().any(|w| line.contains(w.as_str())) {
                    self.take(i);
                }
            }
            hits += usize::from(self.used > before);
        }
        hits
    }

    /// Adds the blocks that fit best, each one whole, as code is of no use in single lines.
    fn whole_blocks(&mut self, words: &[String], cap: usize) -> bool {
        let mut any = false;
        for (score, (from, to)) in ranked(self.lines, &blocks(self.lines), words) {
            if score <= 0.0 || self.used >= cap {
                break;
            }
            let size: usize = (from..to).filter(|i| !self.keep[*i]).map(|i| self.cost(i)).sum();
            if self.used + size <= cap {
                (from..to).for_each(|i| self.take(i));
                any = true;
            }
        }
        any
    }

    /// The kept lines as ranges. A gap of a line or two is closed: naming it would cost as much.
    fn ranges(&self) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        for (i, _) in self.keep.iter().enumerate().filter(|(_, keep)| **keep) {
            match out.last_mut() {
                Some(last) if i - last.1 <= GAP_MIN => last.1 = i + 1,
                _ => out.push((i, i + 1)),
            }
        }
        out
    }

    /// Room left under the cap goes to the lines right after the head.
    fn fill(&mut self, cap: usize) {
        let mut i = HEAD_LINES.min(self.lines.len());
        while i < self.lines.len() && (self.keep[i] || self.used + self.cost(i) <= cap) {
            self.take(i);
            i += 1;
        }
    }

    fn render(&self) -> (String, usize) {
        let mut out: Vec<String> = Vec::new();
        let mut gap = 0usize;
        for (line, keep) in self.lines.iter().zip(&self.keep) {
            if !keep {
                gap += 1;
                continue;
            }
            if gap > 0 {
                out.push(format!("... {gap} lines"));
                gap = 0;
            }
            out.push(text::clip(line, LINE_CHARS));
        }
        if gap > 0 {
            out.push(format!("... {gap} lines"));
        }
        (out.join("\n"), out.len())
    }
}

/// Line ranges `[from, to)`: a new block starts after a blank line, at a heading or after 12 lines.
fn blocks(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    for (i, line) in lines.iter().enumerate() {
        let trimmed = text::strip(line);
        let heading = i > from
            && (trimmed.starts_with('#')
                || trimmed.starts_with("diff --git")
                || trimmed.starts_with("@@")
                || trimmed.starts_with("==>")
                || trimmed.starts_with("---- ")
                || trimmed.starts_with("test "));
        if heading || i - from >= BLOCK_LINES {
            out.push((from, i));
            from = i;
        }
        if trimmed.is_empty() {
            if i + 1 > from {
                out.push((from, i + 1));
            }
            from = i + 1;
        }
    }
    if from < lines.len() {
        out.push((from, lines.len()));
    }
    out
}

/// Blocks by BM25 score for the intent words, best first; ties keep the earlier block.
fn ranked(lines: &[&str], blocks: &[(usize, usize)], words: &[String]) -> Vec<(f64, (usize, usize))> {
    let lower: Vec<String> = lines.iter().map(|l| l.to_lowercase()).collect();
    let counts: Vec<(usize, HashMap<&str, usize>)> = blocks
        .iter()
        .map(|&(from, to)| {
            let mut tf = HashMap::new();
            let mut len = 0;
            for line in &lower[from..to] {
                len += line.split_whitespace().count();
                for w in words {
                    let c = line.matches(w.as_str()).count();
                    if c > 0 {
                        *tf.entry(w.as_str()).or_insert(0) += c;
                    }
                }
            }
            (len.max(1), tf)
        })
        .collect();
    let docs = blocks.len().max(1) as f64;
    let avg = counts.iter().map(|(len, _)| *len as f64).sum::<f64>() / docs;
    let idf: HashMap<&str, f64> = words
        .iter()
        .map(|w| {
            let df = counts.iter().filter(|(_, tf)| tf.contains_key(w.as_str())).count() as f64;
            (w.as_str(), ((docs - df + 0.5) / (df + 0.5) + 1.0).ln())
        })
        .collect();
    let mut scored: Vec<(f64, (usize, usize))> = counts
        .iter()
        .zip(blocks)
        .map(|((len, tf), &range)| {
            let score: f64 = tf
                .iter()
                .map(|(w, &f)| {
                    let f = f as f64;
                    idf[w] * f * (K1 + 1.0) / (f + K1 * (1.0 - B + B * *len as f64 / avg.max(1.0)))
                })
                .sum();
            (score, range)
        })
        .collect();
    scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.0.cmp(&b.1.0)));
    scored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn log(n: usize) -> Vec<String> {
        (0..n).map(|i| format!("[12:00:{:02} INFO]: worker {i} finished batch {}", i % 60, i * 7)).collect()
    }

    #[test]
    fn small_bodies_stay() {
        assert!(focus("a\nb\nc", "x", FOCUS_CAP).is_none());
        assert!(focus(&"x".repeat(FOCUS_CAP * FOCUS_FROM), "x", FOCUS_CAP).is_none());
        assert!(focus(&log(400).join("\n"), "x", 0).is_none());
    }

    #[test]
    fn keeps_head_tail_errors_and_the_intent() {
        let mut rows = log(600);
        rows[250] = "error[E0425]: cannot find value `shop` in this scope".into();
        rows[251] = "   --> src/shop.rs:12:5".into();
        rows[400] = "payment gateway answered 502 for order 77".into();
        let body = rows.join("\n");
        let got = focus(&body, "why does the payment gateway fail", FOCUS_CAP).unwrap();
        assert!(got.body.starts_with(&rows[0]));
        assert!(got.body.ends_with(&rows[599]));
        assert!(got.body.contains(&rows[250]) && got.body.contains(&rows[251]));
        assert!(got.body.contains(&rows[400]));
        assert!(got.hits >= 1);
        assert!(got.chars_out <= FOCUS_CAP + 200, "{}", got.chars_out);
        assert!(got.body.contains("... "));
    }

    #[test]
    fn every_error_line_stays_even_over_the_cap() {
        let mut rows = log(2000);
        for i in (0..2000).step_by(20) {
            rows[i] = format!("FAILED tests::case_{i} panicked at src/lib.rs:{i}");
        }
        let got = focus(&rows.join("\n"), "", FOCUS_CAP).unwrap();
        for i in (0..2000).step_by(20) {
            assert!(got.body.contains(&format!("FAILED tests::case_{i} ")), "lost error {i}");
        }
    }

    #[test]
    fn no_intent_fills_from_the_top() {
        let rows = log(800);
        let got = focus(&rows.join("\n"), "", FOCUS_CAP).unwrap();
        assert!(got.body.contains(&rows[20]));
        assert_eq!(got.hits, 0);
    }

    #[test]
    fn a_file_gives_its_top_its_end_and_the_whole_blocks_that_fit() {
        let mut rows: Vec<String> = Vec::new();
        for i in 0..200 {
            rows.extend([format!("fn worker_{i}() {{"), format!("    let batch = {i};"), "}".into(), String::new()]);
        }
        rows[401] = "    let shop = open_shop(price);".into();
        let lines: Vec<&str> = rows.iter().map(String::as_str).collect();
        let parts = fitting(&lines, &["shop".into(), "price".into()], 2000).unwrap();
        assert_eq!(parts[0].0, 0);
        assert_eq!(parts.last().unwrap().1, lines.len());
        assert!(parts.iter().any(|p| p.0 <= 400 && p.1 >= 403), "the whole function stays: {parts:?}");
        assert!(parts.windows(2).all(|w| w[1].0 - w[0].1 > GAP_MIN), "{parts:?}");
        assert!(fitting(&lines, &["nowhere".into()], 2000).is_none(), "nothing fits, so nothing is cut");
        assert!(fitting(&lines[..40], &["worker".into()], 2000).is_none(), "small enough already");
    }

    #[test]
    fn terms_drop_noise() {
        assert_eq!(terms("Show the failing Tests in shop_core, 2026 run"), ["failing", "tests", "shop_core"]);
        assert!(terms("a an to of 12345").is_empty());
    }

    #[test]
    fn blocks_split_on_blank_lines_and_headings() {
        let lines = ["a", "b", "", "# h", "c", "d"];
        assert_eq!(blocks(&lines), [(0, 3), (3, 6)]);
        let many: Vec<&str> = vec!["x"; 30];
        assert_eq!(blocks(&many).len(), 3);
    }
}
