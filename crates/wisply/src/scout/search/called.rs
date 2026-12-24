//! The short functions a shown one calls. The place that answers a question is often one step below the one the words
//! of the question lead to, so it is shown with it and the helper does not have to ask.

use std::sync::LazyLock;

use regex::Regex;

use super::{Search, Shown, block, numbered};

/// Room for them in one message, in characters.
pub const ROOM: usize = 3_200;
/// A function with fewer lines is shown, a longer one only named.
const SHORT: usize = 18;
const PER_PLACE: usize = 4;
/// Names that stand in every file and say nothing.
pub const PLAIN: [&str; 4] = ["new", "default", "fmt", "main"];

static CALL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\b([A-Za-z_]\w*)\s*\(").expect("call pattern"));

/// The names a text calls, each once.
fn calls(text: &str) -> Vec<&str> {
    let mut out: Vec<&str> = Vec::new();
    for caps in CALL.captures_iter(text) {
        let name = caps.get(1).map_or("", |m| m.as_str());
        if !PLAIN.contains(&name) && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// Where a file defines the function `name`.
fn defined(lines: &[String], name: &str) -> Option<usize> {
    lines.iter().position(|l| l.contains(name) && block::is_function(l) && block::name(l) == Some(name))
}

impl Search {
    /// The next message to the helper has its room for called functions again.
    pub fn turn(&mut self) {
        self.room = ROOM;
    }

    /// The pieces of code as one text, below each the functions of its file it calls that were not shown yet.
    pub(super) fn with_called(&mut self, shown: &[Shown]) -> String {
        let (mut out, mut named) = (Vec::new(), Vec::new());
        for place in shown {
            out.push(place.text.clone());
            let file = place.file;
            let mut found = 0;
            for name in calls(&place.text) {
                if found == PER_PLACE {
                    break;
                }
                let Some(at) = defined(self.lines(file), name) else { continue };
                let span = block::around(self.lines(file), at);
                let here = shown.iter().any(|s| s.file == file && (s.span.start..=s.span.end).contains(&at));
                if here || self.seen.contains(&(file, span)) || named.contains(&(file, at)) {
                    continue;
                }
                found += 1;
                let head = format!("== {}:{}-{}", self.files[file], at + 1, span.end + 1);
                let text = numbered(self.lines(file), &(at..=span.end).collect::<Vec<_>>());
                let chars = text.chars().count();
                if span.end - at < SHORT && chars <= self.room {
                    self.room -= chars;
                    self.seen.insert((file, span));
                    out.push(format!("{head}  (called there)\n{text}"));
                } else {
                    named.push((file, at));
                    out.push(format!("{head}  {name}, called there, not shown"));
                }
            }
        }
        out.join("\n\n")
    }
}
