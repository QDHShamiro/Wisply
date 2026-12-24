//! What the search found with one line for each piece of code. A helper that reads the code of two answers anyway
//! decides as well by the names of the rest, and that is half as much to read.

use super::{RANGE, SHOWN_CHARS, block, cut};

/// `path:12-30  fn name(…)` for a piece of code; what is a list already stays as it is.
pub fn by_name(found: &str) -> String {
    let mut parts = found.split("\n== ");
    let first = parts.next().unwrap_or_default();
    let pieces = first.strip_prefix("== ").map(piece).into_iter().chain(parts.map(piece));
    let before = (!first.starts_with("== ")).then(|| first.trim().to_string());
    before.into_iter().chain(pieces).filter(|text| !text.is_empty()).collect::<Vec<_>>().join("\n")
}

fn piece(text: &str) -> String {
    let (head, code) = text.split_once('\n').unwrap_or((text, ""));
    let place = head.split_whitespace().next().unwrap_or_default();
    let Some(caps) = RANGE.captures(place) else { return format!("== {}", text.trim_end()) };
    if code.trim().is_empty() {
        return head.trim_end().to_string();
    }
    let number = |at: usize| caps.get(at).and_then(|m| m.as_str().parse::<usize>().ok());
    let from = number(2).unwrap_or(1);
    let range = from..=number(3).unwrap_or(from);
    // The constants before the code stand elsewhere in the file.
    let lines = code.lines().filter_map(|line| {
        let (at, line) = line.split_once(':')?;
        at.parse::<usize>().is_ok_and(|at| range.contains(&at)).then_some(line.trim())
    });
    let lines: Vec<&str> = lines.filter(|line| !line.is_empty()).collect();
    let told = lines.iter().find(|line| block::defines(line)).or_else(|| lines.iter().find(|l| !block::is_comment(l)));
    let told = told.map_or("", |line| line.trim_end_matches('{').trim_end());
    format!("{place}  {}", cut(told, SHOWN_CHARS)).trim_end().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_becomes_one_line_and_lists_stay() {
        let hits = "== src/a.rs:10-12\n3: const MOST: usize = 4;\n  …\n10: /// Cuts it.\n11: pub fn cut(text: &str) \
                    {\n12: }\n\n== src/a.rs:20-22  (called there)\n20: fn low() {\n\n== src/b.rs:5-90  view, called \
                    there, not shown\n\n== more hits, names only\nsrc/c.rs:1-2  fn c()";
        let told = "src/a.rs:10-12  pub fn cut(text: &str)\nsrc/a.rs:20-22  fn low()\nsrc/b.rs:5-90  view, called \
                    there, not shown\n== more hits, names only\nsrc/c.rs:1-2  fn c()";
        assert_eq!(by_name(hits), told);
        let map = "== a.toml:1-3\n1: # set\n2: [bin]\n\n== closest names per file\nsrc/a.rs\n  11 cut";
        assert_eq!(by_name(map), "a.toml:1-3  [bin]\n== closest names per file\nsrc/a.rs\n  11 cut");
        assert_eq!(by_name("none"), "none");
        assert_eq!(by_name(""), "");
    }
}
