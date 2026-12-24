use std::num::NonZeroU16;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::{Language, Node, Parser, Tree};

const CALLS: &[&str] = &[
    "call",
    "call_expression",
    "method_invocation",
    "invocation_expression",
    "macro_invocation",
    "object_creation_expression",
    "new_expression",
    "function_call",
    "method_call",
    "method_call_expression",
];
/// Where a language gives a value a name; only names in capitals count, the others are everyday variables.
const VALUES: &[&str] =
    &["const_item", "static_item", "variable_declarator", "const_spec", "preproc_def", "assignment", "const_element"];
/// The kind of such a name on the map.
pub const CONST: &str = "const";
const CALLEE_FIELDS: &[&str] = &["name", "function", "type", "constructor", "method", "macro"];
const NAME_KINDS: &[&str] = &["identifier", "type_identifier", "simple_identifier", "constant", "property_identifier"];
const SIG_CHARS: usize = 160;

static DEF: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^(?:function|method|class|interface|enum|struct|trait|record|module|constructor|type_alias|object|protocol|annotation_type|union|namespace|mod)_(?:definition|declaration|item|signature)$|^(?:function_item|struct_item|enum_item|trait_item|mod_item|type_item|macro_definition)$",
    )
    .expect("def")
});
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z_]\w*").expect("word"));

/// What a kind of node is for the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Class {
    Other,
    Def,
    Impl,
    Call,
    Value,
}

pub(crate) fn class_of(kind: &str) -> Class {
    if DEF.is_match(kind) {
        Class::Def
    } else if kind == "impl_item" {
        Class::Impl
    } else if CALLS.contains(&kind) {
        Class::Call
    } else if VALUES.contains(&kind) {
        Class::Value
    } else {
        Class::Other
    }
}

/// A parser that knows every kind of node of its language by number, so a node costs one look into a table.
pub struct Reader {
    parser: Parser,
    classes: Vec<Class>,
    callee: Vec<NonZeroU16>,
}

impl Reader {
    pub fn new(language: &Language) -> Option<Reader> {
        let mut parser = Parser::new();
        parser.set_language(language).ok()?;
        let kinds = 0..u16::try_from(language.node_kind_count()).unwrap_or(u16::MAX);
        let classes = kinds.map(|id| language.node_kind_for_id(id).map_or(Class::Other, class_of)).collect();
        let callee = CALLEE_FIELDS.iter().filter_map(|f| language.field_id_for_name(f)).collect();
        Some(Reader { parser, classes, callee })
    }

    pub(crate) fn parse(&mut self, data: &[u8]) -> Option<Tree> {
        self.parser.parse(data, None)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Def {
    pub name: String,
    pub kind: String,
    pub line: i64,
    pub end: i64,
    pub parent: String,
    pub sig: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Ref {
    pub name: String,
    pub line: i64,
    pub caller: String,
}

fn text<'a>(node: Option<Node>, data: &'a [u8]) -> &'a str {
    node.and_then(|n| n.utf8_text(data).ok()).unwrap_or("")
}

fn name_of(node: Node, data: &[u8]) -> String {
    let named = node.child_by_field_name("name").or_else(|| {
        let mut cursor = node.walk();
        node.children(&mut cursor).find(|c| NAME_KINDS.contains(&c.kind()))
    });
    text(named, data).to_string()
}

/// `MAX_BYTES`, but not `x` or `Store`.
fn in_capitals(name: &str) -> bool {
    name.len() > 2
        && name.starts_with(|c: char| c.is_ascii_uppercase())
        && name.bytes().all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
}

/// The last word of a text, like `load` in `self.store.load`.
fn last_word(text: &str) -> &str {
    if !text.is_ascii() {
        return WORD.find_iter(text).last().map_or("", |m| m.as_str());
    }
    let word = |b: &u8| b.is_ascii_alphanumeric() || *b == b'_';
    let bytes = text.as_bytes();
    let mut end = bytes.len();
    while let Some(last) = bytes[..end].iter().rposition(word) {
        let from = bytes[..last].iter().rposition(|b| !word(b)).map_or(0, |i| i + 1);
        if let Some(skip) = bytes[from..=last].iter().position(|b| !b.is_ascii_digit()) {
            return &text[from + skip..=last];
        }
        end = from;
    }
    ""
}

fn callee(node: Node, data: &[u8], fields: &[NonZeroU16]) -> String {
    let named = fields.iter().find_map(|f| node.child_by_field_id(f.get()));
    named.map(|n| last_word(text(Some(n), data)).to_string()).unwrap_or_default()
}

/// The first line of a node, without reading the rest of a long one.
fn first_line<'a>(node: Node, data: &'a [u8]) -> &'a str {
    let whole = data.get(node.byte_range()).unwrap_or_default();
    let line = whole.split(|b| *b == b'\n').next().unwrap_or_default();
    std::str::from_utf8(line).unwrap_or("").trim()
}

fn callee_type(node: Node, data: &[u8]) -> String {
    let Some(n) = node.child_by_field_name("type") else { return String::new() };
    WORD.find_iter(text(Some(n), data)).next().map(|m| m.as_str().to_string()).unwrap_or_default()
}

pub fn extract(reader: &mut Reader, data: &[u8]) -> (Vec<Def>, Vec<Ref>) {
    let (mut defs, mut refs) = (Vec::new(), Vec::new());
    let Some(tree) = reader.parser.parse(data, None) else { return (defs, refs) };
    let mut cursor = tree.walk();
    // The definitions around the place the walk is at, each with how deep it lies.
    let mut around: Vec<(usize, String)> = Vec::new();
    let mut depth = 0;
    loop {
        let node = cursor.node();
        let class = reader.classes.get(usize::from(node.kind_id())).copied().unwrap_or(Class::Other);
        let owner = || around.last().map(|(_, name)| name.clone()).unwrap_or_default();
        let line = |row: usize| row as i64 + 1;
        let def = |name: &str, kind: &str| Def {
            name: name.to_string(),
            kind: kind.to_string(),
            line: line(node.start_position().row),
            end: line(node.end_position().row),
            parent: owner(),
            sig: first_line(node, data).chars().take(SIG_CHARS).collect(),
        };
        let inside = match class {
            Class::Other => String::new(),
            Class::Impl => callee_type(node, data),
            Class::Def => {
                let (name, kind) = (name_of(node, data), node.kind());
                if !name.is_empty() {
                    defs.push(def(&name, kind.split('_').next().unwrap_or(kind)));
                }
                name
            }
            Class::Value => {
                let name = name_of(node, data);
                if in_capitals(&name) {
                    defs.push(def(&name, CONST));
                }
                String::new()
            }
            Class::Call => {
                let name = callee(node, data, &reader.callee);
                if !name.is_empty() {
                    refs.push(Ref { name, line: line(node.start_position().row), caller: owner() });
                }
                String::new()
            }
        };
        if !inside.is_empty() {
            around.push((depth, inside));
        }
        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            around.pop_if(|(at, _)| *at == depth);
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return (defs, refs);
            }
            depth -= 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn definitions_match_2x_node_names() {
        for kind in ["function_definition", "class_declaration", "function_item", "method_declaration", "mod_item"] {
            assert_eq!(class_of(kind), Class::Def, "{kind}");
        }
        for (kind, class) in [
            ("call_expression", Class::Call),
            ("impl_item", Class::Impl),
            ("identifier", Class::Other),
            ("function_type", Class::Other),
            ("class_body", Class::Other),
            ("const_item", Class::Value),
        ] {
            assert_eq!(class_of(kind), class, "{kind}");
        }
    }

    #[test]
    fn a_value_with_a_name_in_capitals_is_kept() {
        for (name, kept) in [("MAX_BYTES", true), ("H264", true), ("Store", false), ("OK", false), ("_A_B", false)] {
            assert_eq!(in_capitals(name), kept, "{name}");
        }
    }

    #[test]
    fn the_last_word_is_the_one_the_pattern_finds() {
        for text in [
            "self.store.load",
            "load",
            "Vec::<u8>::new",
            "a.b2",
            "x.2y",
            "f(1)(22)",
            "a . b \n",
            "_",
            "7_a",
            "42",
            "",
            "größe.lies",
            "obj.größe",
        ] {
            let slow = WORD.find_iter(text).last().map_or("", |m| m.as_str());
            assert_eq!(last_word(text), slow, "{text}");
        }
    }
}
