use crate::pat;
use crate::text::{clip, len};

pub(crate) const LINE_CHARS: usize = 300;
pub(crate) const WIDE_CHARS: usize = 340;
const GREP_TEXT: usize = 200;
const GREP_PER_FILE: usize = 6;
/// Up to this many matches all stay: a cut match sends the agent back to grep or read again.
const GREP_ALL: usize = 60;
const GREP_MIN_LINES: usize = 6;
const GREP_SHARE: usize = 80;
/// Hits shown per file when a list is too long, tried from the left until it fits.
const FIT_CAPS: [usize; 3] = [60, 20, GREP_PER_FILE];

struct Hit<'a> {
    path: &'a str,
    num: &'a str,
    text: &'a str,
}

fn digits(s: &str) -> usize {
    s.bytes().take_while(u8::is_ascii_digit).count()
}

fn parse(line: &str) -> Option<Hit<'_>> {
    let b = line.as_bytes();
    let from = if b.len() > 2 && b[1] == b':' && matches!(b[2], b'\\' | b'/') { 2 } else { 0 };
    let colon = from + line[from..].find(':')?;
    let path = &line[..colon];
    let file = path.contains(['.', '/', '\\']) && !path.contains(['[', ']']);
    if !file || path.starts_with(char::is_whitespace) || path.starts_with('-') {
        return None;
    }
    let rest = &line[colon + 1..];
    let n = digits(rest);
    if n == 0 || rest.as_bytes().get(n) != Some(&b':') {
        return None;
    }
    let mut end = n;
    let after = &rest[n + 1..];
    let col = digits(after);
    if col > 0 && after.as_bytes().get(col) == Some(&b':') {
        end = n + 1 + col;
    }
    Some(Hit { path, num: &rest[..end], text: &rest[end + 1..] })
}

/// The hits of a search by file, so that each path stands there once.
pub(crate) struct Hits<'a>(Vec<Part<'a>>);

enum Part<'a> {
    File(&'a str, Vec<Hit<'a>>),
    Other(&'a str),
}

impl Part<'_> {
    /// `errors`: hits with an error word come whole, whatever the limits say.
    fn show(&self, cap: usize, width: usize, errors: bool, out: &mut Vec<String>) {
        let free = |h: &Hit| errors && pat::kind(h.text).hot;
        let text = |h: &Hit, free: bool| if free { h.text.to_string() } else { clip(h.text, width) };
        let (path, hits) = match self {
            Part::File(path, hits) => (path, hits),
            Part::Other(line) => {
                out.push((*line).to_string());
                return;
            }
        };
        if let [h] = hits.as_slice() {
            out.push(format!("{path}:{}:{}", h.num, text(h, free(h))));
            return;
        }
        out.push(format!("{path} ({})", hits.len()));
        let (mut shown, mut dropped) = (0, 0);
        for h in hits {
            let free = free(h);
            if !free && shown >= cap {
                dropped += 1;
                continue;
            }
            shown += usize::from(!free);
            out.push(format!("  {}:{}", h.num, text(h, free)));
        }
        if dropped > 0 {
            out.push(format!("  +{dropped} more"));
        }
    }

    fn hits(&self) -> usize {
        if let Part::File(_, hits) = self { hits.len() } else { 0 }
    }
}

impl<'a> Hits<'a> {
    /// None when the lines are not the `path:12:text` of a search.
    pub(crate) fn of<S: AsRef<str>>(lines: &'a [S]) -> Option<Self> {
        let real = lines.iter().filter(|l| !l.as_ref().is_empty()).count();
        if real < GREP_MIN_LINES {
            return None;
        }
        let parsed: Vec<Option<Hit>> = lines.iter().map(|l| parse(l.as_ref())).collect();
        if parsed.iter().flatten().count() * 100 < real * GREP_SHARE {
            return None;
        }
        let mut parts: Vec<Part> = Vec::new();
        for (line, hit) in lines.iter().zip(parsed) {
            match (hit, parts.last_mut()) {
                (Some(h), Some(Part::File(path, hits))) if *path == h.path => hits.push(h),
                (Some(h), _) => parts.push(Part::File(h.path, vec![h])),
                (None, _) => parts.push(Part::Other(line.as_ref())),
            }
        }
        Some(Hits(parts))
    }

    fn show(&self, cap: usize, width: usize, errors: bool) -> Vec<String> {
        let mut out = Vec::new();
        for part in &self.0 {
            part.show(cap, width, errors, &mut out);
        }
        out
    }

    /// Every hit with its whole line.
    pub(crate) fn whole(&self) -> Vec<String> {
        self.show(usize::MAX, usize::MAX, false)
    }

    /// As many hits of each file as fit into `most` characters. Files that still have no room are counted.
    pub(crate) fn fit(&self, most: usize) -> Vec<String> {
        for cap in FIT_CAPS {
            let out = self.show(cap, GREP_TEXT, false);
            if crate::size(&out) <= most {
                return out;
            }
        }
        let (mut out, mut used) = (Vec::new(), 0);
        for (i, part) in self.0.iter().enumerate() {
            let at = out.len();
            part.show(GREP_PER_FILE, GREP_TEXT, false, &mut out);
            used += crate::size(&out[at..]) + 1;
            if used > most {
                out.truncate(at);
                let (hits, files) = self.0[i..].iter().map(Part::hits).fold((0, 0), |(h, f), n| (h + n, f + n.min(1)));
                out.push(format!("... {hits} more hits in {files} files (see the full file)"));
                break;
            }
        }
        out
    }
}

/// Few hits all stay; of many, each file shows its first ones and every hit with an error word.
pub(crate) fn grep<S: AsRef<str>>(lines: &[S]) -> Option<Vec<String>> {
    let hits = Hits::of(lines)?;
    let few = hits.0.iter().map(Part::hits).sum::<usize>() <= GREP_ALL;
    Some(hits.show(if few { usize::MAX } else { GREP_PER_FILE }, GREP_TEXT, true))
}

pub(crate) fn tighten<S: AsRef<str>>(lines: &[S]) -> (Vec<String>, bool) {
    if let Some(grouped) = grep(lines) {
        return (grouped, true);
    }
    let cut = lines
        .iter()
        .map(|l| {
            let l = l.as_ref();
            if len(l) > WIDE_CHARS && !pat::kind(l).hot { clip(l, LINE_CHARS) } else { l.to_string() }
        })
        .collect();
    (cut, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(raw: &str) -> Vec<&str> {
        raw.lines().collect()
    }

    #[test]
    fn grep_lines_parse_with_and_without_columns_and_drives() {
        let h = parse("src/a.rs:12:let x = 1;").expect("hit");
        assert_eq!((h.path, h.num, h.text), ("src/a.rs", "12", "let x = 1;"));
        let h = parse("src/a.rs:12:5:fn main() {").expect("hit");
        assert_eq!((h.path, h.num, h.text), ("src/a.rs", "12:5", "fn main() {"));
        let h = parse("C:\\p\\a.rs:3:x").expect("hit");
        assert_eq!((h.path, h.num, h.text), ("C:\\p\\a.rs", "3", "x"));
        assert!(parse("error: 5: nope").is_none());
        assert!(parse("plain text line").is_none());
        assert!(parse("--").is_none());
        assert!(parse("[12:00:00 INFO]: Player 5: joined").is_none());
        assert!(parse("12:00:01 3: tick").is_none());
    }

    #[test]
    fn matches_group_under_one_path_and_cap_with_a_count() {
        let mut raw: Vec<String> = (1..=60).map(|i| format!("src/long/path/a.rs:{i}:let v{i} = {i};")).collect();
        raw.push("src/long/path/b.rs:4:only one".into());
        raw.push("src/long/path/c.rs:1:x".into());
        raw.push("src/long/path/c.rs:2:y".into());
        let out = grep(&raw).expect("grouped");
        assert_eq!(out[0], "src/long/path/a.rs (60)");
        assert_eq!(out[1], "  1:let v1 = 1;");
        assert_eq!(out[6], "  6:let v6 = 6;");
        assert_eq!(out[7], "  +54 more");
        assert_eq!(out[8], "src/long/path/b.rs:4:only one");
        assert_eq!(&out[9..], ["src/long/path/c.rs (2)", "  1:x", "  2:y"]);
    }

    #[test]
    fn a_few_matches_all_stay_so_the_answer_is_never_cut() {
        let raw: Vec<String> = (1..=20).map(|i| format!("README.md:{i}:line {i} about setup")).collect();
        let out = grep(&raw).expect("grouped");
        assert_eq!(out.len(), 21, "{out:?}");
        assert!(!out.iter().any(|l| l.contains("more")), "{out:?}");
    }

    #[test]
    fn error_hits_are_never_dropped_or_clipped() {
        let long = format!("fatal error {}", "x".repeat(400));
        let mut raw: Vec<String> = (1..=12).map(|i| format!("a.rs:{i}:fine {i}")).collect();
        raw.push(format!("a.rs:13:{long}"));
        raw.push("a.rs:14:ERROR boom".into());
        let out = grep(&raw).expect("grouped");
        assert!(out.iter().any(|l| l.ends_with(&long)));
        assert!(out.iter().any(|l| l == "  14:ERROR boom"));
    }

    #[test]
    fn whole_hits_keep_every_line_in_full_under_one_path() {
        let long = format!("let text = \"{}\";", "x".repeat(900));
        let mut raw: Vec<String> = (1..=90).map(|i| format!("src/long/path/a.rs:{i}:let v{i} = {i};")).collect();
        raw.push(format!("src/long/path/a.rs:91:{long}"));
        raw.push("src/long/path/b.rs:4:only one".into());
        let out = Hits::of(&raw).expect("hits").whole();
        assert_eq!((out.len(), out[0].as_str()), (93, "src/long/path/a.rs (91)"));
        assert_eq!(out[91], format!("  91:{long}"));
        assert_eq!(out[92], "src/long/path/b.rs:4:only one");
    }

    #[test]
    fn a_list_too_long_shows_as_many_hits_per_file_as_fit_and_counts_the_rest() {
        let file = |f: usize, n: usize| (1..=n).map(move |i| format!("src/f{f}.rs:{i}:value {i} is an error"));
        let one: Vec<String> = file(1, 900).collect();
        let out = Hits::of(&one).expect("hits").fit(3000);
        assert_eq!((out.len(), out[60].as_str(), out[61].as_str()), (62, "  60:value 60 is an error", "  +840 more"));
        let many: Vec<String> = (0..200).flat_map(|f| file(f, 9)).collect();
        let out = Hits::of(&many).expect("hits").fit(3000);
        assert!(crate::size(&out) <= 3100, "{}", crate::size(&out));
        assert_eq!((out[0].as_str(), out[7].as_str()), ("src/f0.rs (9)", "  +3 more"));
        let shown = out.iter().filter(|l| l.starts_with("src/")).count();
        let left = 200 - shown;
        assert_eq!(out.last(), Some(&format!("... {} more hits in {left} files (see the full file)", left * 9)));
    }

    #[test]
    fn other_output_is_not_grep() {
        let raw = lines("a\nb\nc\nd\ne\nf\ng\nh");
        assert!(grep(&raw).is_none());
        let few = lines("a.rs:1:x\na.rs:2:y");
        assert!(grep(&few).is_none());
    }

    #[test]
    fn long_lines_are_cut_but_error_lines_stay_whole() {
        let wide = "w".repeat(500);
        let bad = format!("failed: {}", "z".repeat(500));
        let (out, grouped) = tighten(&[wide.as_str(), bad.as_str(), "short"]);
        assert!(!grouped);
        assert_eq!(out[0], format!("{}... (+200 chars)", "w".repeat(300)));
        assert_eq!(out[1], bad);
        assert_eq!(out[2], "short");
    }
}
