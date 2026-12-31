//! The comments that say in plain words what code does: right above a name, in Python also below it, and at the top of
//! its file.

use super::words::words_of;

const ABOVE: usize = 12;
const TOP: usize = 15;
const WORDS: usize = 48;
const QUOTES: &str = "\"\"\"";
/// So many lines of a Python definition may stand before what it says about itself, and so many of that are read.
const BEFORE: usize = 40;
const BELOW: usize = 12;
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
    words(&right_above(rows, line))
}

/// The comment right above a line as it was written, or the first line of the text in quotes below it.
pub fn beside(rows: &[&str], line: i64) -> String {
    let said = right_above(rows, line).join(" ");
    let below = || usize::try_from(line).ok().and_then(|next| rows.get(next)?.trim().strip_prefix(QUOTES));
    let said = if said.trim().is_empty() { below().unwrap_or_default().replace(QUOTES, "") } else { said };
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn right_above<'a>(rows: &[&'a str], line: i64) -> Vec<&'a str> {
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
    said
}

/// The words of the comment above a Python name and of the text in quotes its body begins with.
pub fn python(rows: &[&str], line: i64, end: i64) -> String {
    let first = usize::try_from(line - 1).unwrap_or(0).min(rows.len());
    let body = &rows[first..usize::try_from(end).unwrap_or(0).clamp(first, rows.len())];
    // The head of a definition goes on until a line ends with a colon outside of its brackets.
    let mut open = 0i64;
    let head = body.iter().take(BEFORE).position(|row| {
        open += row.chars().map(|c| i64::from("([{".contains(c)) - i64::from(")]}".contains(c))).sum::<i64>();
        open <= 0 && row.split(" #").next().is_some_and(|code| code.trim_end().ends_with(':'))
    });
    let said = head.map_or(&[][..], |at| &body[at + 1..]);
    let text = said.first().and_then(|row| row.trim().trim_start_matches(['r', 'R', 'u', 'U']).strip_prefix(QUOTES));
    let mut all = above(rows, line);
    if let Some(text) = text {
        let mut quoted = vec![text];
        if !text.contains(QUOTES) {
            quoted.extend(said[1..].iter().take(BELOW).take_while(|row| !row.trim_start().starts_with(QUOTES)));
        }
        all = words(&[&all, &quoted.join("\n")]);
    }
    all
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
        let rust = ["let a = 1;", "/// Joins replies.", "/// Later wins.", "#[must_use]", "fn joined() {}"];
        assert_eq!(above(&rust, 5), "joins replies later wins");
        assert_eq!(above(&rust, 2), "", "code above is no comment");
        assert_eq!(above(&["/**", " * Pays the player.", " */", "@Override", "void pay() {}"], 5), "pays player");
        assert_eq!(above(&["# Loads the kingdom", "def load():"], 2), "loads kingdom");
        assert_eq!(above(&["#include <a.h>", "int main() {"], 2), "");
        assert_eq!((above(&[], 1), above(&["fn a() {}"], 1), above(&["fn a() {}"], 9)), Default::default());
    }

    #[test]
    fn what_stands_beside_a_name_is_kept_as_it_was_written() {
        assert_eq!(
            beside(&["/// Joins  the replies.", "/// Later wins.", "fn joined() {}"], 3),
            "Joins the replies. Later wins."
        );
        assert_eq!(beside(&["def go():", "    \"\"\"Starts the server.\"\"\""], 1), "Starts the server.");
        assert_eq!((beside(&["fn a() {}"], 1), beside(&[], 7)), Default::default());
    }

    #[test]
    fn a_python_name_says_below_what_it_does() {
        let one = [
            "def run(",
            "    host: str = \"a:\",",
            ") -> None:  # later",
            "    \"\"\"Starts the server.\"\"\"",
            "    go()",
        ];
        assert_eq!(python(&one, 1, 5), "starts server");
        let more =
            ["# Loads the kingdom", "def load():", "    r\"\"\"Reads it.", "    Slowly.", "    \"\"\"", "    hidden()"];
        assert_eq!(python(&more, 2, 6), "loads kingdom reads slowly");
        let none = ["def a():", "    x = 1", "    \"\"\"no comment\"\"\""];
        assert_eq!((python(&none, 1, 3), python(&[], 1, 9), python(&["x: int"], 1, 1)), Default::default());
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
