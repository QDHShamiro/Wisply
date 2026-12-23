//! The comments that say in plain words what code does: right above a name and at the top of its file.

use super::words::words_of;

const ABOVE: usize = 12;
const TOP: usize = 15;
const WORDS: usize = 48;
const QUOTES: &str = "\"\"\"";
const MARKS: &[&str] = &["///", "//!", "//", "/**", "/*", "*/", "*", "# ", "-- ", "<!--"];

fn comment(row: &str) -> Option<&str> {
    let row = row.trim();
    if row == "#" { Some("") } else { MARKS.iter().find_map(|m| row.strip_prefix(m)) }
}

/// Attributes and decorators stand between a name and its comment.
fn attribute(row: &str) -> bool {
    let row = row.trim_start();
    row.starts_with("#[") || row.starts_with('@')
}

fn words(said: &[&str]) -> String {
    words_of(&said.join("\n"), WORDS).join(" ")
}

/// The words of the comment right above a line, which counts from 1.
pub fn above(rows: &[&str], line: i64) -> String {
    let end = usize::try_from(line - 1).unwrap_or(0).min(rows.len());
    let mut said: Vec<&str> = Vec::new();
    for row in rows[..end].iter().rev().take(ABOVE) {
        match comment(row) {
            Some(text) => said.push(text),
            None if attribute(row) => {}
            None => break,
        }
    }
    said.reverse();
    words(&said)
}

/// The words of the comment a file begins with.
pub fn top(rows: &[&str]) -> String {
    let mut said: Vec<&str> = Vec::new();
    let mut quoted = false;
    for row in rows.iter().take(TOP).map(|r| r.trim()).filter(|r| !r.is_empty()) {
        let marks = row.matches(QUOTES).count();
        if quoted || (marks > 0 && row.starts_with(QUOTES)) {
            said.push(row);
            quoted ^= marks % 2 == 1;
            if !quoted {
                break;
            }
        } else if let Some(text) = comment(row) {
            said.push(text);
        } else if !row.starts_with("#!") {
            break;
        }
    }
    words(&said)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_comment_above_a_name_is_read_past_its_attributes() {
        let rust = ["let a = 1;", "/// Joins both replies.", "/// One stays.", "#[must_use]", "fn joined() {}"];
        assert_eq!(above(&rust, 5), "joins both replies one stays");
        assert_eq!(above(&rust, 2), "", "code above is no comment");
        assert_eq!(above(&["/**", " * Pays the player.", " */", "@Override", "void pay() {}"], 5), "pays player");
        assert_eq!(above(&["# Loads the kingdom", "def load():"], 2), "loads kingdom");
        assert_eq!(above(&["#include <a.h>", "int main() {"], 2), "");
        assert_eq!((above(&[], 1), above(&["fn a() {}"], 1), above(&["fn a() {}"], 9)), Default::default());
    }

    #[test]
    fn a_file_says_at_its_top_what_it_is_for() {
        assert_eq!(top(&["//! Reads videos.", "", "use std::fs;", "// other"]), "reads videos");
        assert_eq!(
            top(&["#!/usr/bin/env python", "\"\"\"Reads videos.", "Slowly.\"\"\"", "import os"]),
            "reads videos slowly"
        );
        assert_eq!(top(&["\"\"\"Reads videos.\"\"\"", "import os"]), "reads videos");
        assert_eq!(top(&["fn main() {}", "// later"]), "");
    }
}
