//! Every place of one name in a file, and what it is there: a definition, a key, a part of an import, a use.

use std::collections::HashMap;
use std::sync::LazyLock;

use regex::Regex;
use tree_sitter::Node;

use crate::extract::{Class, Reader, class_of};

const LEAVES: &[&str] = &["constant", "name"];
const UNNAMED: &[&str] = &[
    "arrow_function",
    "function_expression",
    "generator_function",
    "closure_expression",
    "lambda",
    "lambda_expression",
    "lambda_literal",
    "func_literal",
    "anonymous_function",
    "anonymous_method_expression",
];
/// Kinds that hold several names of one declaration or stand around one.
const HOLDERS: &[&str] = &[
    "expression_list",
    "pattern_list",
    "identifier_list",
    "variable_declaration",
    "pointer_declarator",
    "reference_declarator",
    "array_declarator",
    "init_declarator",
];
/// Where a name begins to stand for something: the kind around it and the field it has there, empty for any.
const BINDS: &[(&str, &str)] = &[
    ("let_declaration", "pattern"),
    ("let_condition", "pattern"),
    ("for_expression", "pattern"),
    ("match_pattern", ""),
    ("variable_declarator", "name"),
    ("for_in_statement", "left"),
    ("enhanced_for_statement", "name"),
    ("foreach_statement", "left"),
    ("catch_clause", "parameter"),
    ("resource", "name"),
    ("assignment", "left"),
    ("named_expression", "name"),
    ("for_statement", "left"),
    ("for_in_clause", "left"),
    ("as_pattern_target", ""),
    ("short_var_declaration", "left"),
    ("range_clause", "left"),
    ("var_spec", "name"),
    ("const_spec", "name"),
    ("const_item", "name"),
    ("static_item", "name"),
    ("declaration", "declarator"),
    ("property_declaration", ""),
];
/// The same for the fields of a type.
const FIELDS: &[&str] = &[
    "field_declaration",
    "public_field_definition",
    "field_definition",
    "property_signature",
    "enum_variant",
    "enum_constant",
    "enum_assignment",
];
/// A name in one of these fields is used there, never declared.
const USED_IN: &[&str] = &["type", "value", "default_value", "right", "body", "return_type", "size", "arguments"];
const SELF: &[&str] = &["self", "this", "Self", "super", "cls", "base"];
/// Definitions the code map leaves out, because it reads them in another way or not at all.
const ALSO_DEFS: &[&str] = &[
    "function_signature_item",
    "generator_function_declaration",
    "abstract_class_declaration",
    "abstract_method_signature",
    "union_item",
    "type_spec",
    "method_spec",
    "method_elem",
    "class_specifier",
    "struct_specifier",
    "enum_specifier",
];
/// The key in `Page::hidden` for a name that stands for something else in the whole file.
pub const WHOLE_FILE: usize = usize::MAX;

static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[\w$]+").expect("word"));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    Type,
    Module,
    Function,
    Method,
    Field,
    Value,
    /// A parameter or a variable of a function; its parent is that function.
    Variable,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub what: What,
    pub parent: String,
    pub line: usize,
    pub start: usize,
    pub end: usize,
    /// The function it lies in, by its number in `Page::funs`.
    pub inside: Option<usize>,
    /// A constructor with the name of its type: `Dog() {}` in `class Dog`.
    pub maker: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Role {
    /// The name of a definition, by its number in `Page::defs`.
    Def(usize),
    /// In an import, with the text of the whole import.
    Import(String),
    /// A key of an object or a named argument, with the type or the function it belongs to if the code says it.
    Key(String),
    /// `{ name }`, key and value in one word, with the type it belongs to if the code says it.
    Both(String),
    Plain,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Id {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub role: Role,
    /// What stands before it with a dot or `::`: `["self", "store"]` for `self.store.name`, `[""]` after a call.
    pub before: Vec<String>,
    /// `::` before it and not a dot.
    pub path: bool,
    pub called: bool,
    /// `::` or, in an import, a dot after it: it names the way to something.
    pub leads: bool,
    /// The syntax says that it names a type.
    pub typed: bool,
    pub types: Vec<String>,
    pub funs: Vec<usize>,
}

impl Id {
    pub fn of_self(&self) -> bool {
        self.before.len() == 1 && SELF.contains(&self.before[0].as_str())
    }
}

#[derive(Debug, Default)]
pub struct Page {
    pub path: String,
    pub lang: &'static str,
    pub text: String,
    pub defs: Vec<Found>,
    pub ids: Vec<Id>,
    pub funs: Vec<(usize, usize)>,
    /// Functions in which the name stands for something of their own: true when it is a parameter.
    pub hidden: HashMap<usize, bool>,
    pub errors: usize,
}

enum Around {
    Type(String),
    Fun(usize, String),
    Import(usize, usize),
}

fn said<'a>(node: Node, text: &'a str) -> &'a str {
    text.get(node.byte_range()).unwrap_or("")
}

fn last_of(text: &str) -> String {
    WORD.find_iter(text).last().map(|m| m.as_str().to_string()).unwrap_or_default()
}

/// The type a text names, without what it holds: `Store` in `a::Store<Item>`.
fn type_in(text: &str) -> String {
    last_of(text.split(['<', '[', '(']).next().unwrap_or(""))
}

/// The node with the name of a definition. C keeps it in a chain of declarators.
fn name_node<'t>(node: Node<'t>) -> Option<Node<'t>> {
    if let Some(name) = node.child_by_field_name("name") {
        return Some(name);
    }
    let mut at = node;
    while let Some(inner) = at.child_by_field_name("declarator") {
        at = inner;
    }
    if at != node {
        return Some(at.child_by_field_name("name").unwrap_or(at));
    }
    let mut cursor = node.walk();
    node.children(&mut cursor).find(|c| is_name(c.kind()))
}

fn is_name(kind: &str) -> bool {
    kind.contains("identifier") || LEAVES.contains(&kind)
}

fn field_of<'t>(node: Node<'t>, parent: Node<'t>) -> &'t str {
    (0..parent.child_count())
        .find(|i| parent.child(*i) == Some(node))
        .and_then(|i| parent.field_name_for_child(i))
        .unwrap_or("")
}

/// How a name is declared: where, and whether as a parameter.
struct Bind<'t> {
    at: Node<'t>,
    param: bool,
    field: bool,
}

fn bind<'t>(leaf: Node<'t>, text: &str) -> Option<Bind<'t>> {
    let mut node = leaf;
    for _ in 0..8 {
        let parent = node.parent()?;
        let (kind, field) = (parent.kind(), field_of(node, parent));
        if USED_IN.contains(&field) {
            return None;
        }
        if FIELDS.contains(&kind) {
            return Some(Bind { at: parent, param: false, field: true });
        }
        if kind.contains("parameter") && !kind.contains("type_param") {
            // Kotlin declares a field in the head of a class.
            let own = kind == "class_parameter"
                && WORD.find_iter(said(parent, text)).any(|w| ["val", "var"].contains(&w.as_str()));
            return Some(Bind { at: parent, param: true, field: own });
        }
        if UNNAMED.contains(&kind) && field.starts_with("parameter") {
            return Some(Bind { at: parent, param: true, field: false });
        }
        if BINDS.iter().any(|(k, f)| *k == kind && (f.is_empty() || *f == field)) {
            // An arm with a name in capitals compares with it, and declares nothing.
            if kind == "match_pattern" && !said(leaf, text).starts_with(|c: char| c.is_lowercase() || c == '_') {
                return None;
            }
            let field = parent.parent().is_some_and(|p| {
                FIELDS.contains(&p.kind())
                    || p.parent().is_some_and(|g| p.kind() == "variable_declaration" && FIELDS.contains(&g.kind()))
            });
            return Some(Bind { at: parent, param: false, field });
        }
        if !(kind.ends_with("pattern") || HOLDERS.contains(&kind)) {
            return None;
        }
        node = parent;
    }
    None
}

fn is_import(node: Node) -> bool {
    let kind = node.kind();
    ["use_declaration", "using_directive", "extern_crate_declaration", "package_declaration", "package_clause"]
        .contains(&kind)
        || (kind.contains("import") && node.is_named() && node.child_count() > 0)
        || (kind == "export_statement" && node.child_by_field_name("source").is_some())
}

/// Python writes the module it takes from as a name too: `from store import load`, `import store`.
fn is_module(leaf: Node, lang: &str) -> bool {
    let Some(dotted) = leaf.parent().filter(|p| lang == "python" && p.kind() == "dotted_name") else { return false };
    dotted.parent().is_some_and(|p| p.kind() == "import_statement" || field_of(dotted, p) == "module_name")
}

fn key_of(leaf: Node, text: &str) -> Option<String> {
    let parent = leaf.parent()?;
    let (kind, field) = (parent.kind(), field_of(leaf, parent));
    let next = text[leaf.end_byte()..].trim_start();
    let named = |node: Option<Node>, field: &str| {
        node.and_then(|n| n.child_by_field_name(field)).map(|n| type_in(said(n, text))).unwrap_or_default()
    };
    let up = |n: usize| (0..n).try_fold(parent, |at, _| at.parent());
    match kind {
        "field_initializer" if field != "value" => Some(named(up(2), "name")),
        "keyword_argument" if field == "name" => Some(named(up(2), "function")),
        "literal_element" if next.starts_with(':') => Some(named(up(3), "type")),
        "value_argument" | "argument"
            if next.starts_with(':') || (next.starts_with('=') && !next.starts_with("==")) =>
        {
            Some(up(3).map(|call| type_in(said(call, text))).unwrap_or_default())
        }
        _ => ["property_identifier", "field_identifier"].contains(&leaf.kind()).then(String::new),
    }
}

/// The type around `{ name }`: `Item { name }` in Rust, as a value and as a pattern.
fn both_of(leaf: Node, text: &str) -> String {
    let mut at = leaf;
    for _ in 0..4 {
        let Some(up) = at.parent() else { break };
        let field = match up.kind() {
            "struct_expression" => "name",
            "struct_pattern" => "type",
            _ => "",
        };
        if let Some(of) = up.child_by_field_name(field) {
            return type_in(said(of, text));
        }
        at = up;
    }
    String::new()
}

/// `self.name = value` in Python and `this.name = value` in JavaScript, where no other line declares the field.
fn is_set(leaf: Node) -> bool {
    let Some(access) = leaf.parent().filter(|p| ["attribute", "member_expression"].contains(&p.kind())) else {
        return false;
    };
    access
        .parent()
        .is_some_and(|p| ["assignment", "assignment_expression"].contains(&p.kind()) && field_of(access, p) == "left")
}

/// The names before a place, back to where the chain begins, and whether the last sign was `::`.
fn chain(text: &str, start: usize) -> (Vec<String>, bool) {
    let (mut before, mut path) = (Vec::new(), false);
    let mut rest = text[..start].trim_end();
    loop {
        let (cut, colons) = if let Some(cut) = rest.strip_suffix("::") {
            (cut, true)
        } else if let Some(cut) =
            rest.strip_suffix("->").or_else(|| rest.strip_suffix("?.")).or_else(|| rest.strip_suffix("!!."))
        {
            (cut, false)
        } else if let Some(cut) = rest.strip_suffix('.').filter(|cut| !cut.ends_with('.')) {
            (cut, false)
        } else {
            return (before, path);
        };
        if before.is_empty() {
            path = colons;
        }
        let cut = cut.trim_end();
        let from = cut.char_indices().rev().take_while(|(_, c)| c.is_alphanumeric() || *c == '_' || *c == '$').last();
        let word = from.map_or("", |(i, _)| &cut[i..]);
        before.insert(0, word.to_string());
        if word.is_empty() {
            return (before, path);
        }
        rest = cut[..cut.len() - word.len()].trim_end();
    }
}

struct Walk<'a> {
    page: Page,
    name: &'a str,
    /// Where a definition of the name has its name.
    named: HashMap<usize, usize>,
    around: Vec<(usize, Around)>,
}

impl Walk<'_> {
    fn types(&self) -> Vec<String> {
        self.around
            .iter()
            .filter_map(|(_, a)| if let Around::Type(name) = a { Some(name.clone()) } else { None })
            .collect()
    }

    fn funs(&self) -> Vec<usize> {
        self.around.iter().filter_map(|(_, a)| if let Around::Fun(i, _) = a { Some(*i) } else { None }).collect()
    }

    fn define(&mut self, what: What, node: Node, name: Node, parent: String) {
        self.named.insert(name.start_byte(), self.page.defs.len());
        let maker = what == What::Method && self.page.text.get(name.byte_range()) == Some(parent.as_str());
        self.page.defs.push(Found {
            what,
            parent,
            maker,
            line: name.start_position().row + 1,
            start: node.start_byte(),
            end: node.end_byte(),
            inside: self.funs().last().copied(),
        });
    }

    /// Notes a definition and answers what it puts around the nodes below it.
    fn enter(&mut self, node: Node) -> Option<Around> {
        let kind = node.kind();
        if is_import(node) {
            let inside = self.around.iter().any(|(_, a)| matches!(a, Around::Import(..)));
            return (!inside).then(|| Around::Import(node.start_byte(), node.end_byte()));
        }
        if UNNAMED.contains(&kind) {
            return Some(self.fun(node, String::new()));
        }
        let class = if ALSO_DEFS.contains(&kind) { Class::Def } else { class_of(kind) };
        match class {
            // `struct Item *next` in C only names the type.
            Class::Def if kind.ends_with("_specifier") && node.child_by_field_name("body").is_none() => None,
            Class::Impl => {
                let of = node.child_by_field_name("type").map(|t| type_in(said(t, &self.page.text)));
                Some(Around::Type(of.unwrap_or_default()))
            }
            Class::Def => {
                let label = name_node(node)?;
                let name = said(label, &self.page.text).to_string();
                let word = kind.trim_start_matches("abstract_").trim_start_matches("generator_");
                let word = word.split('_').next().unwrap_or("");
                let receiver = node.child_by_field_name("receiver").map(|r| {
                    let words: Vec<&str> = WORD.find_iter(said(r, &self.page.text)).map(|m| m.as_str()).collect();
                    words.get(1).or(words.first()).map_or(String::new(), |w| (*w).to_string())
                });
                // `void Store::load()` in C++.
                let receiver = receiver.or_else(|| {
                    let (mut before, path) = chain(&self.page.text, label.start_byte());
                    before.pop().filter(|of| path && !of.is_empty() && self.page.lang != "rust")
                });
                let (what, parent) = match (word, self.around.last()) {
                    ("function" | "method" | "constructor", _) if receiver.is_some() => {
                        (What::Method, receiver.unwrap_or_default())
                    }
                    ("function" | "method" | "constructor", Some((_, Around::Type(of)))) => (What::Method, of.clone()),
                    ("function" | "method" | "constructor", Some((_, Around::Fun(_, of)))) => {
                        (What::Function, of.clone())
                    }
                    ("function" | "method" | "constructor", _) => (What::Function, String::new()),
                    ("module" | "namespace" | "mod", _) => (What::Module, String::new()),
                    ("macro", _) => (What::Function, String::new()),
                    (_, Some((_, Around::Type(of) | Around::Fun(_, of)))) => (What::Type, of.clone()),
                    _ => (What::Type, String::new()),
                };
                if name == self.name {
                    self.define(what, node, label, parent);
                }
                match what {
                    What::Function | What::Method => Some(self.fun(node, name)),
                    What::Type => Some(Around::Type(name)),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn fun(&mut self, node: Node, name: String) -> Around {
        self.page.funs.push((node.start_byte(), node.end_byte()));
        Around::Fun(self.page.funs.len() - 1, name)
    }

    fn leaf(&mut self, node: Node) {
        let (start, end) = (node.start_byte(), node.end_byte());
        let import =
            self.around.iter().find_map(|(_, a)| if let Around::Import(a, b) = a { Some((*a, *b)) } else { None });
        let both = node.kind().starts_with("shorthand")
            || node.parent().is_some_and(|p| p.kind() == "shorthand_field_initializer");
        let (before, path) = chain(&self.page.text, start);
        let role = if let Some(at) = self.named.get(&start) {
            Role::Def(*at)
        } else if let Some((a, b)) = import {
            Role::Import(self.page.text[a..b].to_string())
        } else if both {
            // A pattern gives the name to a variable, a literal takes it from one.
            if node.kind().ends_with("_pattern") || node.kind() == "shorthand_field_identifier" {
                let fun = self.funs().last().copied();
                self.page.hidden.entry(fun.unwrap_or(WHOLE_FILE)).or_insert(false);
                if fun.is_some() {
                    let of = self.owner();
                    self.define(What::Variable, node, node, of);
                }
            }
            Role::Both(both_of(node, &self.page.text))
        } else if before.is_empty()
            && let Some(bind) = bind(node, &self.page.text)
        {
            self.declare(node, &bind)
        } else if before.len() == 1 && SELF.contains(&before[0].as_str()) && self.is_new_field(node) {
            let of = self.types().pop().unwrap_or_default();
            self.define(What::Field, node, node, of);
            Role::Def(self.page.defs.len() - 1)
        } else {
            key_of(node, &self.page.text).filter(|_| before.is_empty()).map_or(Role::Plain, Role::Key)
        };
        let next = self.page.text[end..].trim_start();
        let leads = (next.starts_with("::") && !next.starts_with("::<"))
            || (import.is_some() && next.starts_with('.'))
            || is_module(node, self.page.lang);
        self.page.ids.push(Id {
            start,
            end,
            line: node.start_position().row + 1,
            role,
            before,
            path,
            called: next.starts_with('(')
                || next.starts_with("::<")
                || next.starts_with('!') && !next.starts_with("!="),
            leads,
            typed: node.kind().contains("type"),
            types: self.types(),
            funs: self.funs(),
        });
    }

    /// The name of the function around, empty for one without a name.
    fn owner(&self) -> String {
        let of = |a: &(usize, Around)| if let Around::Fun(_, of) = &a.1 { Some(of.clone()) } else { None };
        self.around.iter().rev().find_map(of).unwrap_or_default()
    }

    fn is_new_field(&self, node: Node) -> bool {
        let of = self.types().pop();
        of.is_some_and(|of| is_set(node) && !self.page.defs.iter().any(|d| d.what == What::Field && d.parent == of))
    }

    fn declare(&mut self, node: Node, bind: &Bind) -> Role {
        let (what, parent) = match self.around.last() {
            Some((_, Around::Type(of))) => (What::Field, of.clone()),
            _ if bind.field => (What::Field, self.types().pop().unwrap_or_default()),
            Some((_, Around::Fun(fun, of))) => {
                let hidden = self.page.hidden.entry(*fun).or_insert(false);
                *hidden |= bind.param;
                (What::Variable, of.clone())
            }
            _ => {
                let does = bind.at.child_by_field_name("value").is_some_and(|v| UNNAMED.contains(&v.kind()));
                (if does { What::Function } else { What::Value }, String::new())
            }
        };
        // `const load = () => ...` is one declaration with the words before it.
        let whole = bind.at.parent().filter(|p| ["lexical_declaration", "variable_declaration"].contains(&p.kind()));
        self.define(what, whole.unwrap_or(bind.at), node, parent);
        Role::Def(self.page.defs.len() - 1)
    }

    /// Rust takes a variable into a text by its name alone: `format!("{name}")`.
    fn in_text(&mut self, node: Node) {
        let text = said(node, &self.page.text).to_string();
        for (at, _) in text.match_indices(self.name) {
            let (head, tail) = (&text[..at], &text[at + self.name.len()..]);
            if !head.ends_with('{') || head.ends_with("{{") || !tail.starts_with(['}', ':']) {
                continue;
            }
            let start = node.start_byte() + at;
            self.page.ids.push(Id {
                start,
                end: start + self.name.len(),
                line: node.start_position().row + 1 + head.matches('\n').count(),
                role: Role::Plain,
                before: Vec::new(),
                path: false,
                called: false,
                leads: false,
                typed: false,
                types: self.types(),
                funs: self.funs(),
            });
        }
    }
}

/// Reads a file and finds every place of `name` in its code.
pub fn scan(reader: &mut Reader, path: &str, lang: &'static str, text: String, name: &str) -> Option<Page> {
    let tree = reader.parse(text.as_bytes())?;
    let page = Page { path: path.to_string(), lang, text, ..Page::default() };
    let mut walk = Walk { page, name, named: HashMap::new(), around: Vec::new() };
    let mut cursor = tree.walk();
    let mut depth = 0;
    loop {
        let node = cursor.node();
        walk.page.errors += usize::from(node.is_error() || node.is_missing());
        if node.child_count() == 0 {
            if is_name(node.kind()) && said(node, &walk.page.text) == name {
                walk.leaf(node);
            } else if lang == "rust" && node.kind() == "string_content" {
                walk.in_text(node);
            }
        } else if let Some(around) = walk.enter(node) {
            walk.around.push((depth, around));
        }
        if cursor.goto_first_child() {
            depth += 1;
            continue;
        }
        loop {
            walk.around.pop_if(|(at, _)| *at == depth);
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                return Some(walk.page);
            }
            depth -= 1;
        }
    }
}

/// How many places of a text its language cannot read.
pub fn errors(reader: &mut Reader, text: &str) -> usize {
    scan(reader, "", "", text.to_string(), "\0").map_or(usize::MAX, |page| page.errors)
}
