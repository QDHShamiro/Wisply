//! Replaces, adds and deletes a whole definition by its name.

use std::ops::Range;

use tree_sitter::Node;

use super::book::{Book, Readers, line_at, pick, split_name};
use super::judge::{At, Says, def};
use super::rename::Aims;
use super::scan::What;
use super::step::{Change, commit};
use super::{Ask, No};

/// Nodes that only stand around a definition and belong to it.
const WRAPS: &[&str] = &["export_statement", "decorated_definition", "template_declaration"];
/// Places of use that are shown.
const SHOWN: usize = 10;

/// A definition with the lines above that belong to it.
struct Block {
    /// From its first word, `export` included.
    start: usize,
    end: usize,
    docs: Vec<Range<usize>>,
    attrs: Vec<Range<usize>>,
}

impl Block {
    fn top(&self) -> usize {
        self.docs.iter().chain(&self.attrs).map(|r| r.start).min().unwrap_or(self.start).min(self.start)
    }
}

fn node_at(root: Node, range: Range<usize>) -> Option<Node> {
    let mut node = root.descendant_for_byte_range(range.start, range.end)?;
    while let Some(up) = node.parent().filter(|up| up.parent().is_some()) {
        if up.byte_range() == node.byte_range() || WRAPS.contains(&up.kind()) {
            node = up;
        } else {
            break;
        }
    }
    Some(node)
}

/// The definition and what stands directly above it: comments and attributes.
fn block(readers: &mut Readers, lang: &str, text: &str, range: Range<usize>, exported: bool) -> Block {
    let mut block = Block { start: range.start, end: range.end, docs: Vec::new(), attrs: Vec::new() };
    let Some(tree) = readers.of(lang).and_then(|r| r.parse(text.as_bytes())) else { return block };
    let Some(node) = node_at(tree.root_node(), range) else { return block };
    if node.kind() != "export_statement" || exported {
        block.start = node.start_byte().min(block.start);
        block.end = node.end_byte().max(block.end);
    }
    if node.kind() == "decorated_definition" {
        let mut cursor = node.walk();
        block.attrs.extend(node.children(&mut cursor).filter(|c| c.kind() == "decorator").map(|c| c.byte_range()));
        block.start = node.child_by_field_name("definition").map_or(block.start, |d| d.start_byte());
    }
    let mut below = node.start_byte();
    let mut above = node.prev_sibling();
    while let Some(one) = above {
        let kind = one.kind();
        let said = text.get(one.byte_range()).unwrap_or("").trim_end();
        let end = one.start_byte() + said.len();
        let gap = text.get(end..below).unwrap_or("");
        // A comment behind other code on its line belongs to that code.
        let line = text[..one.start_byte()].rfind('\n').map_or(0, |i| i + 1);
        let alone = text[line..one.start_byte()].trim().is_empty();
        if !alone || gap.matches('\n').count() > 1 || said.starts_with("//!") || said.starts_with("/*!") {
            break;
        }
        if kind.contains("comment") {
            block.docs.push(one.byte_range().start..end);
        } else if ["attribute_item", "decorator", "annotation", "attribute_list"].contains(&kind) {
            block.attrs.push(one.byte_range().start..end);
        } else {
            break;
        }
        below = one.start_byte();
        above = one.prev_sibling();
    }
    block
}

/// Whether a new text brings its own comment and its own attributes.
fn brings(new: &str) -> (bool, bool) {
    let (mut docs, mut attrs, mut inside) = (false, false, false);
    for line in new.lines().map(str::trim) {
        if inside || line.starts_with("/*") {
            docs = true;
            inside = !line.contains("*/");
        } else if line.starts_with("#[") || line.starts_with('@') {
            attrs = true;
        } else if line.starts_with("//") || line.starts_with("# ") || line.starts_with("## ") {
            docs = true;
        } else if !line.is_empty() {
            break;
        }
    }
    (docs, attrs)
}

fn indent_of(line: &str) -> &str {
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

/// The space before the line of a place.
fn indent_at(text: &str, at: usize) -> &str {
    let from = text[..at].rfind('\n').map_or(0, |i| i + 1);
    indent_of(&text[from..at])
}

/// Moves a text to the depth of the place it goes to. Its first line goes where the old one began.
fn fitted(new: &str, base: &str, lang: &str) -> String {
    let new = new.replace("\r\n", "\n");
    let new = new.trim_matches('\n').trim_end();
    let lines: Vec<&str> = new.lines().collect();
    let depth = |l: &&&str| indent_of(l).len();
    let first = lines.first().map_or(0, |l| indent_of(l).len());
    let rest = lines.iter().skip(1).filter(|l| !l.trim().is_empty()).map(|l| depth(&l)).min();
    // Taken out of the file with only its first line cut short.
    let deep = |rest: usize| if lang == "python" { rest > base.len() } else { rest >= base.len() };
    if first == 0 && !base.is_empty() && rest.is_some_and(deep) {
        return new.to_string();
    }
    let cut = rest.map_or(first, |r| r.min(first));
    let moved = lines.iter().enumerate().map(|(i, line)| match (line.trim().is_empty(), i) {
        (true, _) => String::new(),
        (_, 0) => line[cut..].to_string(),
        _ => format!("{base}{}", &line[cut..]),
    });
    moved.collect::<Vec<_>>().join("\n")
}

fn like(text: &str, new: String) -> String {
    if text.contains("\r\n") { new.replace('\n', "\r\n") } else { new }
}

fn one(book: &Book, ask: &Ask) -> Result<At, No> {
    let picks = pick(book, ask)?;
    match picks[..] {
        [at] => Ok(at),
        _ => Err(No::new(
            format!("{} definitions have the name {}:\n{}", picks.len(), book.name, book.list(&picks)),
            "name one with --file <file:line> or Type.name",
        )),
    }
}

/// The place of a definition in its file, ready to be changed.
struct Spot<'a> {
    ask: &'a Ask<'a>,
    book: Book,
    at: At,
    readers: Readers,
}

impl<'a> Spot<'a> {
    fn find(ask: &'a Ask<'a>) -> Result<Spot<'a>, No> {
        let (_, name) = split_name(ask.name);
        let book = Book::open(ask.home, ask.root, name);
        let at = one(&book, ask)?;
        Ok(Spot { ask, book, at, readers: Readers::default() })
    }

    fn text(&self) -> &str {
        &self.book.pages[self.at.0].text
    }

    fn lang(&self) -> &'static str {
        self.book.pages[self.at.0].lang
    }

    fn block(&mut self, exported: bool) -> Block {
        let (page, d) = (&self.book.pages[self.at.0], def(&self.book.pages, self.at));
        block(&mut self.readers, page.lang, &page.text, d.start..d.end, exported)
    }

    /// Writes the file with a range of it changed.
    fn write(&mut self, title: &str, range: Range<usize>, new: &str) -> Result<(), No> {
        let page = &self.book.pages[self.at.0];
        let after = format!("{}{new}{}", &page.text[..range.start], &page.text[range.end..]);
        if after == page.text {
            return Err(No::new("it already looks like that", ""));
        }
        if !self.ask.yes && self.readers.errors(page.lang, &after) > page.errors {
            let line = line_at(&page.text, range.start);
            return Err(No::new(
                format!("{}:{line} would not be valid {} with it, nothing was changed", page.path, page.lang),
                "look for a missing bracket, or --yes",
            ));
        }
        let change = Change { path: page.path.clone(), before: Some(page.text.clone()), after: Some(after) };
        commit(self.ask.home, self.ask.root, &format!("{title} {}", self.ask.name), &[change])
    }

    /// Where it is used: for sure, and maybe. `own`: places inside of it, which do not count.
    fn uses(&self, own: &Range<usize>) -> (Vec<String>, Vec<String>) {
        let aims = Aims::new(&self.book.name, &self.book, &[self.at]);
        let (mut sure, mut maybe) = (Vec::new(), Vec::new());
        for (at, page) in self.book.pages.iter().enumerate() {
            for id in page.ids.iter().filter(|id| at != self.at.0 || !own.contains(&id.start)) {
                let place = format!("{}:{}", page.path, id.line);
                match aims.says(at, id) {
                    Says::Sure => sure.push(place),
                    Says::Unsure => maybe.push(place),
                    Says::Other => {}
                }
            }
        }
        sure.dedup();
        maybe.dedup();
        (sure, maybe)
    }
}

fn short(places: &[String]) -> String {
    let more = if places.len() > SHOWN { format!(" and {} more", places.len() - SHOWN) } else { String::new() };
    format!("{}{more}", places[..places.len().min(SHOWN)].join(", "))
}

/// The head of a definition, up to its body.
fn head(text: &str) -> String {
    let code = text
        .lines()
        .map(str::trim)
        .skip_while(|l| l.is_empty() || ["//", "/*", "*", "#", "@"].iter().any(|sign| l.starts_with(sign)));
    let mut out = String::new();
    for line in code {
        out.push_str(line);
        out.push(' ');
        if line.ends_with(['{', ':', ';']) || line.contains("=>") {
            break;
        }
    }
    let out = out.split('{').next().unwrap_or("");
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn replace(ask: &Ask, new: &str) -> Result<String, No> {
    let mut spot = Spot::find(ask)?;
    let name = spot.book.name.clone();
    if new.trim().is_empty() {
        return Err(No::new("there is no new text", format!("wisply refactor delete {}", ask.name)));
    }
    if !new.contains(&name) && !ask.yes {
        return Err(No::new(
            format!("the new text has no {name} in it"),
            format!("wisply refactor rename {} <new name> changes every place", ask.name),
        ));
    }
    let (docs, attrs) = brings(new);
    let code = new.lines().map(str::trim).find(|l| !l.is_empty() && !l.starts_with(['/', '*', '#', '@']));
    let block = spot.block(code.is_some_and(|l| l.starts_with("export ")));
    let text = spot.text().to_string();
    let base = indent_at(&text, block.start).to_string();
    let gone = |r: &Range<usize>, all: &Block| (docs && all.docs.contains(r)) || (attrs && all.attrs.contains(r));
    let mut above: Vec<Range<usize>> = block.docs.iter().chain(&block.attrs).cloned().collect();
    above.sort_by_key(|r| r.start);
    let start = above.iter().find(|r| gone(r, &block)).map_or(block.start, |r| r.start);
    let mut out = String::new();
    for r in above.iter().filter(|r| r.start > start && !gone(r, &block)) {
        out.push_str(&text[r.clone()]);
        out.push('\n');
        out.push_str(&base);
    }
    let fresh = fitted(new, &base, spot.lang());
    // The end of a field or a statement stays, the text may bring its own.
    let tail = text[block.end..].chars().next().filter(|c| [',', ';'].contains(c) && fresh.ends_with(*c));
    let end = block.end + tail.map_or(0, char::len_utf8);
    out.push_str(&fresh);
    let out = like(&text, out.replace("\r\n", "\n"));
    let (from, to) = (line_at(&text, start), line_at(&text, block.end));
    let old_head = head(&text[block.start..block.end]);
    let (sure, maybe) = if head(&fresh) == old_head { Default::default() } else { spot.uses(&(start..end)) };
    let place = spot.book.place(spot.at);
    spot.write("replace", start..end, &out)?;
    let lines = |n: usize| if n == 1 { "1 line".to_string() } else { format!("{n} lines") };
    let mut said =
        vec![format!("replaced {place}: {} became {}", lines(to - from + 1), lines(out.matches('\n').count() + 1))];
    if !sure.is_empty() {
        said.push(format!("its head changed, it is used at {}", short(&sure)));
    }
    if !maybe.is_empty() {
        said.push(format!("maybe used at {}", short(&maybe)));
    }
    said.push("take it back: wisply refactor undo".to_string());
    Ok(said.join("\n"))
}

/// Puts a text next to a definition: after it, or before it and what belongs to it.
pub fn insert(ask: &Ask, new: &str, before: bool) -> Result<String, No> {
    let mut spot = Spot::find(ask)?;
    if new.trim().is_empty() {
        return Err(No::new("there is no text to add", ""));
    }
    let block = spot.block(true);
    let text = spot.text().to_string();
    let d = def(&spot.book.pages, spot.at);
    let (small, top_level) = (matches!(d.what, What::Field | What::Value | What::Variable), d.parent.is_empty());
    let base = indent_at(&text, block.top()).to_string();
    let fresh = fitted(new, &base, spot.lang());
    let long = fresh.contains('\n') || text[block.start..block.end].contains('\n');
    // One line next to one line stays together, a block gets an empty line.
    let gap = match (small && !long, spot.lang() == "python" && top_level && !small) {
        (true, _) => "\n",
        (_, true) => "\n\n\n",
        _ => "\n\n",
    };
    let (at, out) = if before {
        (block.top(), format!("{fresh}{gap}{base}"))
    } else {
        let line_end = text[block.end..].find('\n').map_or(text.len(), |i| block.end + i);
        let tail = text[block.end..line_end].trim();
        let sign = tail.starts_with([',', ';']);
        let rest = tail.trim_start_matches([',', ';']).trim_start();
        let whole = rest.is_empty() || rest.starts_with("//") || rest.starts_with('#');
        let comma = if d.what == What::Field && spot.lang() == "rust" && !sign { "," } else { "" };
        let end =
            if whole { block.end + text[block.end..line_end].trim_end().len() } else { block.end + usize::from(sign) };
        (end, format!("{comma}{gap}{base}{fresh}"))
    };
    let place = spot.book.place(spot.at);
    let out = like(&text, out);
    let line = line_at(&text, at) + if before { 0 } else { gap.len() };
    let path = spot.book.pages[spot.at.0].path.clone();
    spot.write("insert next to", at..at, &out)?;
    let side = if before { "before" } else { "after" };
    Ok(format!("added at {path}:{line}, {side} {place}\ntake it back: wisply refactor undo"))
}

pub fn delete(ask: &Ask) -> Result<String, No> {
    let mut spot = Spot::find(ask)?;
    let block = spot.block(true);
    let (sure, maybe) = spot.uses(&(block.top()..block.end));
    let place = spot.book.place(spot.at);
    if !ask.yes && !(sure.is_empty() && maybe.is_empty()) {
        let word = if sure.is_empty() { "maybe used" } else { "still used" };
        let places = if sure.is_empty() { &maybe } else { &sure };
        return Err(No::new(
            format!("{place} is {word} at {}, nothing was deleted", short(places)),
            "change those places first, or --yes",
        ));
    }
    let text = spot.text().to_string();
    let top = block.top();
    let line = text[..top].rfind('\n').map_or(0, |i| i + 1);
    let line_end = text[block.end..].find('\n').map_or(text.len(), |i| block.end + i + 1);
    let rest = text[block.end..line_end].trim().trim_start_matches([',', ';']).trim();
    let own_lines =
        text[line..top].trim().is_empty() && (rest.is_empty() || rest.starts_with("//") || rest.starts_with('#'));
    let range = if own_lines {
        // One of the two gaps around it goes with it.
        let blank = |from: usize| {
            let end = text[from..].find('\n').map(|i| from + i + 1)?;
            text[from..end].trim().is_empty().then_some(end)
        };
        let above = line == 0
            || text[..line].trim_end_matches([' ', '\t']).ends_with("\n\n")
            || text[..line].ends_with("\r\n\r\n");
        let opens = text[..line].trim_end().ends_with(['{', ':', '(', '[']);
        let mut end = line_end;
        while (above || opens)
            && let Some(next) = blank(end)
        {
            end = next;
        }
        let last = text[end..].trim_start().starts_with(['}', ')', ']']) || text[end..].trim().is_empty();
        let start = if last { text[..line].trim_end().len() } else { line };
        let start =
            if last && start < line { start + text[start..line].find('\n').map_or(0, |i| i + 1) } else { start };
        start..end
    } else {
        top..block.end + usize::from(text[block.end..].starts_with([',', ';']))
    };
    let count = line_at(&text, block.end) - line_at(&text, top) + 1;
    spot.write("delete", range, "")?;
    Ok(format!(
        "deleted {place}, {count} {}\ntake it back: wisply refactor undo",
        if count == 1 { "line" } else { "lines" }
    ))
}
