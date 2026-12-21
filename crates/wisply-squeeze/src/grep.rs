//! Grep output with context lines (`-C`, `-A`, `-B`): every match line stays, only context is cut.
//! A match line is the answer the agent searched for; folding it away sends the agent to read the file.

const SHARE: usize = 90;
const MIN_LINES: usize = 8;
const SEP: &str = "--";

struct Row<'a> {
    path: &'a str,
    num: usize,
    hit: bool,
}

/// Digits at `at` closed by `:` (a match) or `-` (context): the line number and whether it is a match.
fn number(b: &[u8], at: usize) -> Option<(usize, bool)> {
    let digits = b[at..].iter().take_while(|c| c.is_ascii_digit()).count();
    let end = *b.get(at + digits)?;
    if digits == 0 || digits > 9 || (end != b':' && end != b'-') {
        return None;
    }
    let num = std::str::from_utf8(&b[at..at + digits]).ok()?.parse().ok()?;
    Some((num, end == b':'))
}

/// `path:12:text` / `12:text` is a match, `path-12-text` / `12-text` is context.
fn row(line: &str) -> Option<Row<'_>> {
    let b = line.as_bytes();
    if let Some((num, hit)) = number(b, 0) {
        return Some(Row { path: "", num, hit });
    }
    (1..b.len()).filter(|&i| b[i] == b':' || b[i] == b'-').find_map(|i| {
        let (num, hit) = number(b, i + 1)?;
        Some(Row { path: &line[..i], num, hit })
    })
}

/// Match lines plus the line right after each (a sentence often goes on there), `--` between gaps.
/// None when the text is not grep output with context.
pub(crate) fn context<S: AsRef<str>>(lines: &[S]) -> Option<Vec<String>> {
    let real: Vec<&str> = lines.iter().map(AsRef::as_ref).filter(|l| !l.is_empty() && *l != SEP).collect();
    if real.len() < MIN_LINES {
        return None;
    }
    let rows: Vec<Option<Row>> = real.iter().map(|l| row(l)).collect();
    let parsed = rows.iter().flatten().count();
    let hits = rows.iter().flatten().filter(|r| r.hit).count();
    if parsed * 100 < real.len() * SHARE || hits == 0 || hits == parsed {
        return None;
    }
    let mut out: Vec<String> = Vec::new();
    let mut last: Option<(&str, usize)> = None;
    let mut after_hit = false;
    for (line, r) in real.iter().zip(&rows) {
        let Some(r) = r else {
            out.push((*line).to_string());
            last = None;
            continue;
        };
        let keep = r.hit || after_hit;
        after_hit = r.hit;
        if !keep {
            continue;
        }
        if last.is_some_and(|(p, n)| p != r.path || n + 1 != r.num) && out.last().is_none_or(|l| l != SEP) {
            out.push(SEP.to_string());
        }
        out.push((*line).to_string());
        last = Some((r.path, r.num));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn readme() -> Vec<String> {
        let mut lines = Vec::new();
        for (hit, around) in
            [(65, "AI setups tend to grow"), (817, "wisply install cursor"), (832, "setup --undo puts back")]
        {
            for n in hit - 3..=hit + 3 {
                let text =
                    if n == hit { format!("{n}:{around}") } else { format!("{n}-filler line {n} of the readme") };
                lines.push(text);
            }
            lines.push(SEP.to_string());
        }
        lines
    }

    #[test]
    fn every_match_line_stays_and_only_context_goes() {
        let out = context(&readme()).expect("grep with context");
        let hits: Vec<&String> = out.iter().filter(|l| row(l).is_some_and(|r| r.hit)).collect();
        assert_eq!(hits.len(), 3, "{out:?}");
        assert!(out.contains(&"817:wisply install cursor".to_string()), "{out:?}");
        assert!(
            out.contains(&"833-filler line 833 of the readme".to_string()),
            "the line after a match stays: {out:?}"
        );
        assert!(!out.iter().any(|l| l.starts_with("814-") || l.starts_with("816-")), "{out:?}");
        assert_eq!(out.iter().filter(|l| *l == SEP).count(), 2, "{out:?}");
    }

    #[test]
    fn paths_with_dashes_and_drives_parse_and_plain_text_is_left_alone() {
        let r = row("wisply-src/README.md-62-text").expect("context");
        assert_eq!((r.path, r.num, r.hit), ("wisply-src/README.md", 62, false));
        let r = row("C:\\p\\a.rs:3:x 10:30").expect("match");
        assert_eq!((r.path, r.num, r.hit), ("C:\\p\\a.rs", 3, true));
        let prose: Vec<String> = (0..20).map(|i| format!("plain line {i}")).collect();
        assert!(context(&prose).is_none());
        let only_hits: Vec<String> = (1..20).map(|i| format!("src/a.rs:{i}:x")).collect();
        assert!(context(&only_hits).is_none(), "no context lines: the path grouping handles it");
    }

    #[test]
    fn the_squeeze_of_a_readme_grep_keeps_the_answer() {
        let mut lines = readme();
        for n in 900..1000 {
            lines.push(format!("{n}-a long context line that only fills the output and holds nothing asked {n}"));
        }
        lines.push("1000:the last match".into());
        let text = lines.join("\n");
        let s = crate::squeeze(&text).expect("worth a cut");
        for want in ["817:wisply install cursor", "832:setup --undo puts back", "1000:the last match"] {
            assert!(s.body.contains(want), "{want} lost: {}", s.body);
        }
    }
}
