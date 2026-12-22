//! How the rows of a report look: one line each when piped, wrapped under their column in a terminal.

use std::env;
use std::io::{self, IsTerminal};

use super::{Level, Row};

const TEXT_AT: usize = 13;
const WIDTH: usize = 110;
const NARROW: usize = 40;
const COLOR_HINTS: [&str; 3] = ["WT_SESSION", "TERM", "TERM_PROGRAM"];

pub struct Look {
    width: Option<usize>,
    color: bool,
}

impl Look {
    pub fn now() -> Look {
        if !io::stdout().is_terminal() {
            return Look { width: None, color: false };
        }
        let width = env::var("COLUMNS").ok().and_then(|c| c.parse().ok()).unwrap_or(WIDTH);
        let known = cfg!(not(windows)) || COLOR_HINTS.iter().any(|k| env::var_os(k).is_some());
        Look { width: Some(width.max(TEXT_AT + NARROW)), color: known && env::var_os("NO_COLOR").is_none() }
    }

    fn tag(&self, level: &Level) -> String {
        let (word, color) = match level {
            Level::Ok => ("ok  ", 32),
            Level::Warn => ("warn", 33),
            Level::Fail => ("FAIL", 31),
        };
        if self.color { format!("\u{1b}[{color}m{word}\u{1b}[0m") } else { word.to_string() }
    }

    pub fn row(&self, r: &Row) -> String {
        let (tag, fix) = (self.tag(&r.level), Some(&r.fix).filter(|f| !f.is_empty() && r.level != Level::Ok));
        let Some(width) = self.width else {
            let fix = fix.map(|f| format!(" -> fix: {f}")).unwrap_or_default();
            return format!("{tag} {:<7} {}{fix}", r.name, r.text);
        };
        let mut lines = wrap(&r.text, width - TEXT_AT);
        lines.extend(fix.iter().flat_map(|f| wrap(&format!("fix: {f}"), width - TEXT_AT)));
        format!("{tag} {:<7} {}", r.name, lines.join(&format!("\n{}", " ".repeat(TEXT_AT))))
    }
}

/// Breaks a text between words; a word longer than a line keeps a line of its own.
fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match out.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                line.push(' ');
                line.push_str(word);
            }
            _ => out.push(word.to_string()),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::row;
    use super::*;

    #[test]
    fn a_piped_row_is_one_line_and_a_terminal_row_wraps_under_its_column() {
        let long = row(Level::Warn, "skills", format!("{}end", "word ".repeat(12)), "wisply lean apply skills");
        let piped = Look { width: None, color: false }.row(&long);
        assert_eq!(piped, format!("warn skills  {}end -> fix: wisply lean apply skills", "word ".repeat(12)));
        let shown = Look { width: Some(53), color: false }.row(&long);
        let lines: Vec<&str> = shown.lines().collect();
        assert_eq!(lines[0], format!("warn skills  {}", "word ".repeat(8).trim_end()));
        assert_eq!(lines[1], format!("{}{}end", " ".repeat(TEXT_AT), "word ".repeat(4)));
        assert_eq!(lines[2], format!("{}fix: wisply lean apply skills", " ".repeat(TEXT_AT)));
        assert!(lines.iter().all(|l| l.chars().count() <= 53));
    }

    #[test]
    fn colour_marks_only_the_level_and_a_good_row_names_no_fix() {
        let fine = Look { width: Some(80), color: true }.row(&row(Level::Ok, "disk", "out 44 MB", "never shown"));
        assert_eq!(fine, "\u{1b}[32mok  \u{1b}[0m disk    out 44 MB");
    }
}
