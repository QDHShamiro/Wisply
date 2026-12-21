//! A whole HTML page in command output (`curl` of a page) becomes its text: tags and scripts go, every word stays.
//! Folding the raw lines cut the middle of the page, often the table that held the answer, and the agent fetched
//! the page again.

use crate::short::LINE_CHARS;
use crate::text::clip;

const SKIP: [&str; 5] = ["script", "style", "svg", "noscript", "template"];
const BLOCK: [&str; 37] = [
    "p",
    "div",
    "br",
    "tr",
    "li",
    "ul",
    "ol",
    "table",
    "thead",
    "tbody",
    "tfoot",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "section",
    "article",
    "header",
    "footer",
    "nav",
    "main",
    "aside",
    "form",
    "details",
    "summary",
    "label",
    "title",
    "option",
    "dt",
    "dd",
    "hr",
    "blockquote",
    "pre",
    "figure",
    "legend",
];
const FIELDS: [&str; 4] = ["type", "name", "placeholder", "value"];

/// True for output that is one HTML page: it starts with a doctype or an `<html>` tag.
pub(crate) fn page(text: &str) -> bool {
    let start = text.trim_start().as_bytes();
    let head = &start[..start.len().min(14)];
    head.eq_ignore_ascii_case(b"<!doctype html") || head.len() >= 5 && head[..5].eq_ignore_ascii_case(b"<html")
}

/// The value of one attribute: `Some("")` for a bare one like `hidden`.
fn attr<'a>(attrs: &'a str, key: &str) -> Option<&'a str> {
    let mut rest = attrs;
    while let Some(at) = rest.find(|c: char| c.is_ascii_alphabetic()) {
        rest = &rest[at..];
        let end = rest.find(|c: char| c == '=' || c == '>' || c == '/' || c.is_whitespace()).unwrap_or(rest.len());
        let (name, after) = rest.split_at(end);
        let after = after.trim_start();
        let (value, next) = match after.strip_prefix('=').map(str::trim_start) {
            Some(v) if v.starts_with(['"', '\'']) => {
                let q = &v[..1];
                let close = v[1..].find(q).map_or(v.len(), |i| i + 1);
                (&v[1..close], v.get(close + 1..).unwrap_or(""))
            }
            Some(v) => {
                let close = v.find(|c: char| c.is_whitespace() || c == '>').unwrap_or(v.len());
                (&v[..close], &v[close..])
            }
            None => ("", after),
        };
        if name.eq_ignore_ascii_case(key) {
            return Some(value);
        }
        if next.len() == rest.len() {
            return None;
        }
        rest = next;
    }
    None
}

fn decode(text: &str, out: &mut String) {
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let Some(end) = rest[1..].find(';').map(|i| i + 1).filter(|&i| i <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            _ => name
                .strip_prefix("#x")
                .or_else(|| name.strip_prefix("#X"))
                .map_or_else(|| name.strip_prefix('#')?.parse().ok(), |h| u32::from_str_radix(h, 16).ok())
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
}

/// Where `needle` (ASCII) starts in `hay`, any case.
fn find_ci(hay: &str, needle: &str) -> Option<usize> {
    hay.as_bytes().windows(needle.len()).position(|w| w.eq_ignore_ascii_case(needle.as_bytes()))
}

#[derive(Default)]
struct Page {
    out: Vec<String>,
    line: String,
    href: Option<String>,
}

impl Page {
    fn push(&mut self, raw: &str) {
        let mut text = String::new();
        decode(raw, &mut text);
        for word in text.split_whitespace() {
            if !self.line.is_empty() && !self.line.ends_with(' ') {
                self.line.push(' ');
            }
            self.line.push_str(word);
        }
        if text.ends_with(char::is_whitespace) && !self.line.is_empty() {
            self.line.push(' ');
        }
    }

    fn mark(&mut self, text: &str) {
        if !self.line.is_empty() && !self.line.ends_with(' ') {
            self.line.push(' ');
        }
        self.line.push_str(text);
    }

    fn end(&mut self) {
        let line = self.line.trim().trim_end_matches(" |");
        if !line.is_empty() && line != "|" {
            self.out.push(clip(line, LINE_CHARS));
        }
        self.line.clear();
    }

    fn field(&mut self, name: &str, attrs: &str) {
        let shown: Vec<String> = FIELDS
            .iter()
            .filter_map(|k| attr(attrs, k).filter(|v| !v.is_empty()).map(|v| format!("{k}={v}")))
            .collect();
        self.mark(&format!("[{name} {}]", shown.join(" ")));
    }

    fn open(&mut self, name: &str, attrs: &str) {
        let hidden = attr(attrs, "hidden").is_some()
            || attr(attrs, "style").is_some_and(|s| s.replace(' ', "").contains("display:none"));
        if matches!(name, "td" | "th") && !self.line.trim().is_empty() {
            self.mark("|");
        }
        if hidden {
            self.mark("(hidden)");
        }
        match name {
            "a" => {
                self.href =
                    attr(attrs, "href").filter(|h| !h.is_empty() && !h.starts_with(['#', 'j'])).map(str::to_owned)
            }
            "img" => {
                if let Some(alt) = attr(attrs, "alt").filter(|a| !a.is_empty()) {
                    self.mark(&format!("[img: {alt}]"));
                }
            }
            "input" | "textarea" | "select" => self.field(name, attrs),
            _ => {}
        }
    }

    /// One tag from `rest` (which starts at its `<`); returns what follows it.
    fn tag<'h>(&mut self, rest: &'h str) -> &'h str {
        if let Some(body) = rest.strip_prefix("<!--") {
            return body.find("-->").map_or("", |i| &body[i + 3..]);
        }
        let Some(close) = rest.find('>') else { return "" };
        let (tag, after) = (&rest[1..close], &rest[close + 1..]);
        let shut = tag.starts_with('/');
        let tag = tag.trim_start_matches('/');
        let end = tag.find(|c: char| c.is_whitespace() || c == '/').unwrap_or(tag.len());
        let (name, attrs) = (tag[..end].to_ascii_lowercase(), &tag[end..]);
        if !shut && SKIP.contains(&name.as_str()) {
            return find_ci(after, &format!("</{name}")).map_or("", |i| &after[i..]);
        }
        if BLOCK.contains(&name.as_str()) {
            self.end();
        }
        if !shut {
            self.open(&name, attrs);
        } else if name == "a"
            && let Some(link) = self.href.take()
        {
            self.mark(&format!("({link})"));
        }
        after
    }
}

/// The page as text lines: a block tag starts a line, table cells join with ` | `, links keep their address,
/// form fields show their name, hidden parts are marked `(hidden)` and kept.
pub(crate) fn text(html: &str) -> Vec<String> {
    let mut page = Page::default();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        page.push(&rest[..at]);
        rest = page.tag(&rest[at..]);
    }
    page.push(rest);
    page.end();
    page.out
}

/// The text up to `budget` chars, then one line naming what was left out.
pub(crate) fn fit(lines: Vec<String>, budget: usize) -> Vec<String> {
    let (mut used, mut out) = (0, Vec::new());
    let total = lines.len();
    for line in lines {
        used += crate::text::len(&line) + 1;
        if used > budget {
            out.push(format!("... {} more lines of the page (see the full file)", total - out.len()));
            break;
        }
        out.push(line);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHOP: &str = r##"<!doctype html><html lang="de"><head><meta charset="utf-8"><title>CraftShop Preise</title>
<style>td { color: red }</style></head><body>
<nav><a href="/">Start</a> · <a href="/shop.html">Preise</a> · <a href="#faq">FAQ</a></nav>
<h1>Preise</h1><p>W&auml;hle deinen Tarif &amp; spare.</p>
<table><thead><tr><th>Tarif</th><th>Preis</th><th></th></tr></thead><tbody>
<tr><td>Basic</td><td class="m">4,99 € / Monat</td><td class="y" hidden>49,90 € / Jahr</td><td><button>Basic wählen</button></td></tr>
<tr><td>Pro</td><td class="m">15,99 € / Monat</td><td class="y" hidden>159,90 € / Jahr</td><td><button>Pro wählen</button></td></tr>
</tbody></table>
<!-- <p>old price 199</p> -->
<form><input type="email" name="mail" placeholder="du@example.com"><img src="x.png" alt="Logo"></form>
<script>document.querySelectorAll('.y').forEach(e => e.hidden = false); if (a < b) {}</script></body></html>"##;

    #[test]
    fn a_page_becomes_its_text_and_keeps_every_table_row() {
        assert!(page(SHOP));
        let lines = text(SHOP);
        let all = lines.join("\n");
        assert!(lines.contains(&"Pro | 15,99 € / Monat | (hidden) 159,90 € / Jahr | Pro wählen".to_string()), "{all}");
        assert!(lines.contains(&"Start (/) · Preise (/shop.html) · FAQ".to_string()), "{all}");
        assert!(all.contains("Tarif & spare."), "{all}");
        assert!(all.contains("[input type=email name=mail placeholder=du@example.com] [img: Logo]"), "{all}");
        for gone in ["querySelectorAll", "color: red", "old price", "<td"] {
            assert!(!all.contains(gone), "{gone} stayed: {all}");
        }
    }

    #[test]
    fn only_a_whole_page_counts_and_attributes_parse() {
        assert!(page("  <HTML><body>x</body></HTML>"));
        assert!(!page("<div>part of a template</div>"));
        assert!(!page("error: <html> expected"));
        assert_eq!(attr(r#" class="y" hidden"#, "hidden"), Some(""));
        assert_eq!(attr(r#" data-x='a b' href=/x"#, "href"), Some("/x"));
        assert_eq!(attr(r#" class="hidden""#, "hidden"), None);
    }

    #[test]
    fn a_curled_page_squeezes_to_text_with_the_answer_in_it() {
        let filler: String = (0..30)
            .map(|i| {
                format!("<details><summary>Frage {i}: Wie geht das?</summary><p>{}</p></details>\n", "Text ".repeat(40))
            })
            .collect();
        let script = format!("<script>{}</script>", "track(event, {id: 1});\n".repeat(300));
        let page = SHOP.replace("</form>", &format!("</form>\n{filler}{script}"));
        let s = crate::squeeze_command(&page).expect("worth a cut");
        assert!(s.body.contains("159,90 € / Jahr"), "{}", s.body);
        assert!(!s.body.contains("<tr>") && !s.body.contains("track(event"), "{}", s.body);
        let long = fit((0..500).map(|i| format!("line {i}")).collect(), 100);
        assert_eq!(long.last().map(String::as_str), Some("... 487 more lines of the page (see the full file)"));
    }
}
