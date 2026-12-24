//! Diagnostics: `file:line:col: error: text | hint: fix` and `file:line: warn text`.

use std::fmt;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Level {
    Error,
    Warn,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub level: Level,
    pub file: Arc<str>,
    pub line: u32,
    pub col: u32,
    pub msg: String,
    pub hint: String,
}

impl Diag {
    pub fn error(file: &Arc<str>, line: u32, col: u32, msg: impl Into<String>, hint: impl Into<String>) -> Diag {
        Diag { level: Level::Error, file: file.clone(), line, col, msg: msg.into(), hint: hint.into() }
    }
    pub fn warn(file: &Arc<str>, line: u32, msg: impl Into<String>) -> Diag {
        Diag { level: Level::Warn, file: file.clone(), line, col: 0, msg: msg.into(), hint: String::new() }
    }
    pub fn is_error(&self) -> bool {
        self.level == Level::Error
    }
}

impl fmt::Display for Diag {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.level {
            Level::Error => {
                write!(f, "{}:{}:{}: error: {}", self.file, self.line, self.col.max(1), self.msg)?;
                if !self.hint.is_empty() {
                    write!(f, " | hint: {}", self.hint)?;
                }
                Ok(())
            }
            Level::Warn => {
                write!(f, "{}:{}: warn {}", self.file, self.line, self.msg)?;
                if !self.hint.is_empty() {
                    write!(f, " | hint: {}", self.hint)?;
                }
                Ok(())
            }
        }
    }
}

/// Levenshtein distance (small strings).
pub fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        for j in 1..=b.len() {
            let c = if a[i - 1] == b[j - 1] { 0 } else { 1 };
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + c);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// Nearest candidate by edit distance (prefix/substring matches win), if reasonably close.
pub fn nearest<'a>(word: &str, cands: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let w = word.to_ascii_lowercase();
    let mut best: Option<(usize, &str)> = None;
    for c in cands {
        let mut d = edit_distance(&w, c);
        if c.starts_with(&w) || (w.len() >= 3 && c.contains(&w)) {
            d = d.min(1);
        }
        if best.is_none_or(|(bd, _)| d < bd) {
            best = Some((d, c));
        }
    }
    let (d, c) = best?;
    let limit = (w.len().max(3) / 2).max(2);
    (d <= limit).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn suggest() {
        assert_eq!(nearest("bxo", ["box", "sphere", "cyl"]), Some("box"));
        assert_eq!(nearest("oak_odl", ["oak_old", "oak", "steel"]), Some("oak_old"));
        assert_eq!(nearest("zzzzzz", ["box"]), None);
        let f: Arc<str> = "a.forge".into();
        let d = Diag::error(&f, 3, 5, "bad", "fix it");
        assert_eq!(d.to_string(), "a.forge:3:5: error: bad | hint: fix it");
    }
}
