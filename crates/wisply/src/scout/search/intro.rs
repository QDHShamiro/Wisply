//! What a project says about itself, in a few sentences. The helper guesses names and words of code it has not seen yet,
//! and "an app stays open" means something else in a program that drives apps than in a web server.

use std::fs;
use std::sync::LazyLock;

use regex::Regex;

use super::{Search, cut};

const READMES: [&str; 5] = ["README.md", "readme.md", "README.rst", "README.txt", "README"];
/// The start of the file that is read, the shortest text that counts as a sentence, and how much of all is told.
const BYTES: usize = 24_000;
const SHORT: usize = 40;
const CHARS: usize = 350;

static NOT_TEXT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)```.*?```|<!--.*?-->|<[^>]*>|!\[[^\]]*\]\([^)]*\)").expect("markup pattern"));
static LINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\[([^\]]*)\](?:\([^)]*\)|\[[^\]]*\])").expect("link pattern"));

/// The first sentences of a README: no headings, badges, lists, tables or code.
fn sentences(readme: &str) -> String {
    let text = NOT_TEXT.replace_all(cut(readme, BYTES), "");
    let text = LINK.replace_all(&text, "$1").replace('\r', "");
    let parts = text.split("\n\n").map(|part| part.split_whitespace().collect::<Vec<_>>().join(" "));
    let told =
        parts.filter(|part| part.chars().count() >= SHORT && !part.starts_with(['#', '|', '-', '*', '=', '[', '.']));
    cut(&told.take(3).collect::<Vec<_>>().join(" "), CHARS).to_string()
}

impl Search {
    /// What the README of the project says it is; empty without one.
    pub fn intro(&self) -> String {
        let read = |name: &&str| fs::read(self.root.join(name)).ok();
        let Some(readme) = READMES.iter().find_map(|name| read(&name)) else { return String::new() };
        sentences(&String::from_utf8_lossy(&readme))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_readme_tells_what_the_project_is() {
        let readme = "# Title\r\n\r\n<p align=\"center\"><img src=\"a.png\"></p>\r\n\r\n[![CI](a.svg)](b)\r\n\r\n```\r\n\
                      a line of code that is longer than forty characters\r\n```\r\n\r\nThis [little tool](https://x.y) \
                      keeps\r\nthe windows of an app open.\r\n\r\nShort.\r\n\r\n- one point of a list that is longer than \
                      forty characters\r\n";
        assert_eq!(sentences(readme), "This little tool keeps the windows of an app open.");
        assert_eq!(sentences(&"word ".repeat(400)).chars().count(), CHARS);
        assert_eq!(sentences("# Only a title\n"), "");
    }
}
