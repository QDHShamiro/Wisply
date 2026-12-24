//! What the code map finds for a question that is said in several ways, put into one list. A place that stands high in
//! more than one answer comes first, and each file and name says what its comment says, so the helper can tell which
//! of them fits without reading them all.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::sync::LazyLock;

use regex::Regex;

use super::called::PLAIN;
use super::{Search, Shown, block, cut, header};

/// Files taken from one answer of the map, files in the list, and names of one file.
const TAKEN: usize = 16;
const FILES: usize = 48;
const NAMES: usize = 4;
/// So many of the first files say what else they define, in so many characters each: the map often finds the right
/// file and the wrong function of it.
const MORE_FILES: usize = 10;
const MORE_CHARS: usize = 400;
/// How much the first places of an answer count above the next ones; a small number counts them much more.
const EVEN: usize = 3;
/// Room for the code of the closest places and for the list, in characters.
const CODE_ROOM: usize = 9_000;
const LIST_ROOM: usize = 10_500;
/// Lines shown of one place.
const LINES: usize = 40;
const FILE_CHARS: usize = 140;
const NAME_CHARS: usize = 110;
/// Lines of a comment that are read for its first sentence.
const COMMENT: usize = 14;

/// One name of a file: `5 retry`, `9 Seen.read`.
static NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(\d+) (.+)$").expect("name pattern"));
static FILE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?):(\d+ .+)$").expect("map line pattern"));
/// The end of a sentence, not the dot of `1. x` or `e.g. x`.
static SENTENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[\w)`\x22'][\w)`\x22']\.\s").expect("sentence pattern"));

/// A place the map names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Near {
    pub path: String,
    pub line: usize,
    pub name: String,
}

/// The places of several answers of the map, best first.
pub fn merged(answers: &[Vec<String>]) -> Vec<Near> {
    let mut all: Vec<(f64, Near)> = Vec::new();
    let mut known: HashMap<(String, usize), usize> = HashMap::new();
    for answer in answers {
        for (i, row) in answer.iter().take(TAKEN).enumerate() {
            let Some(caps) = FILE.captures(row) else { continue };
            for (k, caps_of) in caps[2].split(", ").filter_map(|name| NAME.captures(name)).enumerate() {
                let Ok(line) = caps_of[1].parse::<usize>() else { continue };
                let at = *known.entry((caps[1].to_string(), line)).or_insert_with(|| {
                    all.push((0.0, Near { path: caps[1].to_string(), line, name: caps_of[2].to_string() }));
                    all.len() - 1
                });
                all[at].0 += 1.0 / (EVEN + i + k) as f64;
            }
        }
    }
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, near)| near).collect()
}

/// The first sentence of a comment without its marks.
fn sentence(lines: &[&str], most: usize) -> String {
    let bare = lines.iter().map(|l| l.trim().trim_matches(|c: char| " /*#!\"'-=".contains(c)));
    let text = bare.filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ");
    let end = SENTENCE.find(&text).map_or(text.len(), |m| m.end());
    cut(text[..end].trim().trim_end_matches('.'), most).to_string()
}

/// What the comment at the top of a file says it is for; a licence says nothing.
fn about(lines: &[String]) -> String {
    let skipped = |l: &&str| l.is_empty() || l.starts_with("#!") || l.starts_with("#[") || l.starts_with("#include");
    let top = lines.iter().take(COMMENT).map(|l| l.trim()).skip_while(skipped);
    let top: Vec<&str> = top.take_while(|l| !l.is_empty() && !l.starts_with("///")).collect();
    let said = sentence(&header(&top.join("\n")).lines().collect::<Vec<_>>(), FILE_CHARS);
    let low = said.to_lowercase();
    if ["copyright", "license", "spdx"].iter().any(|word| low.contains(word)) { String::new() } else { said }
}

/// What the comment above line `at` says, or the text a Python function starts with.
fn doc(lines: &[String], at: usize) -> String {
    let comment = |l: &&String| block::is_comment(l) && !l.trim_start().starts_with("#include");
    let mut above: Vec<&str> = lines[..at].iter().rev().take(COMMENT).take_while(comment).map(String::as_str).collect();
    above.reverse();
    above.retain(|l| !l.trim_start().starts_with("#[") && !l.trim_start().starts_with('@'));
    let said = sentence(&above, NAME_CHARS);
    if !said.is_empty() {
        return said;
    }
    let below = lines[at + 1..].iter().take(1).filter(|l| l.trim_start().starts_with("\"\"\""));
    sentence(&below.map(String::as_str).collect::<Vec<_>>(), NAME_CHARS)
}

/// The functions of a file that are not `told` yet, by name, without its tests.
fn others(lines: &[String], told: &[&str]) -> String {
    let code = lines.iter().take_while(|l| !l.starts_with("mod tests {") && !l.starts_with("mod test {"));
    let mut names: Vec<&str> = Vec::new();
    let mut chars = 0;
    for name in code.filter(|l| block::is_function(l)).filter_map(|l| block::name(l)) {
        if told.contains(&name) || names.contains(&name) || PLAIN.contains(&name) {
            continue;
        }
        chars += name.chars().count() + 1;
        if chars > MORE_CHARS {
            break;
        }
        names.push(name);
    }
    names.join(" ")
}

impl Search {
    /// What the map found, asked in several ways: the code of the best `most` places that was not shown yet, then all
    /// names by file.
    pub fn mapped(&mut self, answers: &[Vec<String>], most: usize) -> String {
        let near = merged(answers);
        if near.is_empty() {
            return String::new();
        }
        let (mut shown, mut used) = (Vec::new(), 0);
        for place in &near {
            if shown.len() >= most {
                break;
            }
            let Some(file) = self.files.iter().position(|f| *f == place.path) else { continue };
            let at = place.line.wrapping_sub(1);
            if at >= self.lines(file).len() {
                continue;
            }
            let span = block::around(self.lines(file), at);
            if self.seen.contains(&(file, span)) {
                continue;
            }
            let keep: Vec<usize> = (span.start..=span.end).take(LINES).collect();
            let mut text = self.text(file, span, &keep);
            if span.end - span.start >= LINES {
                text.push_str("\n  …");
            }
            let chars = text.chars().count();
            if used + chars <= CODE_ROOM {
                used += chars;
                self.seen.insert((file, span));
                shown.push(Shown { file, span, text });
            }
        }
        let names = format!("== closest names per file\n{}", self.named(&near));
        if shown.is_empty() { names } else { format!("{}\n\n{names}", self.with_called(&shown)) }
    }

    /// `path  (what the file is for)` and below it `line name — what it does`, the file of the best place first. The
    /// first files name their other functions too.
    fn named(&mut self, near: &[Near]) -> String {
        let mut files: Vec<(&str, Vec<&Near>)> = Vec::new();
        for place in near {
            match files.iter_mut().find(|(path, _)| *path == place.path) {
                Some((_, places)) => places.push(place),
                None => files.push((&place.path, vec![place])),
            }
        }
        let mut out = String::new();
        for (i, (path, places)) in files.into_iter().take(FILES).enumerate() {
            let lines = match self.files.iter().position(|f| f == path) {
                Some(file) => self.lines(file),
                None => &[],
            };
            let mut part = path.to_string();
            let says = about(lines);
            if !says.is_empty() {
                let _ = write!(part, "  ({says})");
            }
            for place in places.iter().take(NAMES) {
                let at = place.line.wrapping_sub(1);
                let says = if at < lines.len() { doc(lines, at) } else { String::new() };
                let says = if says.is_empty() { says } else { format!(" — {says}") };
                let _ = write!(part, "\n  {} {}{says}", place.line, place.name);
            }
            if i < MORE_FILES {
                let last = |place: &&Near| place.name.rsplit(['.', ':']).next().unwrap_or_default().to_string();
                let told: Vec<String> = places.iter().take(NAMES).map(last).collect();
                let more = others(lines, &told.iter().map(String::as_str).collect::<Vec<_>>());
                if !more.is_empty() {
                    let _ = write!(part, "\n  also: {more}");
                }
            }
            if out.chars().count() + part.chars().count() > LIST_ROOM {
                break;
            }
            let _ = writeln!(out, "{part}");
        }
        out.trim_end().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(rows: &[&str]) -> Vec<String> {
        rows.iter().map(ToString::to_string).collect()
    }

    #[test]
    fn a_place_in_several_answers_comes_first() {
        let question = rows(&["src/a.rs:5 retry, 9 Seen.read", "src/b.rs:2 cut"]);
        let comment = rows(&["src/b.rs:2 cut", "src/c.rs:1 keep"]);
        let places: Vec<String> = merged(&[question, comment, rows(&["src/b.rs:7 fn cut in View", "no place"])])
            .into_iter()
            .map(|n| format!("{}:{} {}", n.path, n.line, n.name))
            .collect();
        let told = [
            "src/b.rs:2 cut",
            "src/a.rs:5 retry",
            "src/b.rs:7 fn cut in View",
            "src/a.rs:9 Seen.read",
            "src/c.rs:1 keep",
        ];
        assert_eq!(places, told);
        assert!(merged(&[Vec::new()]).is_empty());
    }

    #[test]
    fn a_file_and_a_name_say_what_their_comment_says() {
        let lines = |text: &str| text.lines().map(str::to_string).collect::<Vec<_>>();
        let rust = lines(
            "//! Keeps answers,\n//! e.g. for a day. More.\n\n/// Drops old ones. Not all.\n#[inline]\nfn a() {}\n",
        );
        assert_eq!(about(&rust), "Keeps answers, e.g. for a day");
        assert_eq!(doc(&rust, 5), "Drops old ones");
        assert_eq!(about(&lines("// Copyright 2014 A. Person\n\npackage a\n")), "");
        let python =
            lines("#!/usr/bin/env python\n\"\"\"Sends mail.\"\"\"\n\ndef a():\n    \"\"\"Writes one.\"\"\"\n    b()\n");
        assert_eq!((about(&python).as_str(), doc(&python, 3).as_str()), ("Sends mail", "Writes one"));
        let script = lines("/**\n * Reads it.\n */\nfunction a() {\n}\n");
        assert_eq!((doc(&script, 3).as_str(), doc(&script, 4).as_str()), ("Reads it", ""));
    }
}
