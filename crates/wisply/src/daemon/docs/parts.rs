//! The files of a library as small parts to choose from: chapters of its texts, and every public name with its
//! comment and its signature. Bodies are left out, so an answer costs the documentation and not the code.

use std::path::Path;

use super::super::web;

/// A comment longer than this is split at its paragraphs.
const LONG: usize = 1500;
const NAME: usize = 80;
/// A signature ends after this many lines at the latest.
const SIGNATURE: usize = 10;
const SKIP_DIRS: &[&str] = &[
    "test",
    "tests",
    "__tests__",
    "testing",
    "testdata",
    "bench",
    "benches",
    "benchmarks",
    "node_modules",
    "target",
    "vendor",
    "_vendor",
    "locale",
    "locales",
    "__pycache__",
    "fixtures",
    "third_party",
    "meta-inf",
];
const TEXTS: &[&str] = &["md", "mdx", "markdown", "rst", "adoc"];
const CODE: &[&str] = &["rs", "ts", "mts", "cts", "js", "mjs", "java", "kt", "go", "py", "pyi"];

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    /// `src/lib.rs:12` for code, the path alone for a text.
    pub place: String,
    /// The public name, or the heading.
    pub name: String,
    pub text: String,
}

/// Is there something to read in this folder?
pub fn enters(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    !name.starts_with('.') && !SKIP_DIRS.contains(&name.as_str())
}

fn ending(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, e)| e)
}

/// Is this a file with documentation in it? `types`: the library brings `.d.ts` files, which then speak for the
/// JavaScript.
pub fn wanted(path: &str, types: bool) -> bool {
    let low = path.to_lowercase();
    let mut dirs: Vec<&str> = low.split('/').collect();
    let file = dirs.pop().unwrap_or("");
    if dirs.iter().any(|d| !enters(d)) {
        return false;
    }
    if file == "metadata" && dirs.last().is_some_and(|d| d.ends_with(".dist-info")) {
        return true;
    }
    if dirs.is_empty() && (file == "package.json" || file == "cargo.toml") {
        return true;
    }
    let end = ending(file);
    if TEXTS.contains(&end) {
        return !["license", "contributing", "code_of_conduct", "security", "authors"]
            .iter()
            .any(|w| file.starts_with(w));
    }
    if !CODE.contains(&end) || file.contains(".min.") || file.contains(".test.") || file.contains(".spec.") {
        return false;
    }
    match end {
        "js" | "mjs" => !types,
        "ts" | "mts" | "cts" => !types || file.contains(".d."),
        "go" => !file.ends_with("_test.go"),
        "py" => !file.starts_with("test_") && file != "setup.py",
        _ => true,
    }
}

pub fn is_types(path: &str) -> bool {
    path.ends_with(".d.ts") || path.ends_with(".d.mts") || path.ends_with(".d.cts")
}

/// The parts of one file.
pub fn of(path: &str, text: &str) -> Vec<Part> {
    let end = ending(path);
    let mut out = Vec::new();
    match end {
        "json" | "toml" => {}
        "py" | "pyi" => python(path, text, &mut out),
        e if CODE.contains(&e) => code(path, e, text, &mut out),
        _ => chapters(path, body_of(path, text), &mut out),
    }
    out
}

/// A wheel keeps its README under the headers of METADATA.
fn body_of<'a>(path: &str, text: &'a str) -> &'a str {
    if path.ends_with("METADATA") { text.split_once("\n\n").map_or("", |(_, body)| body) } else { text }
}

fn chapters(place: &str, text: &str, out: &mut Vec<Part>) {
    let text: String = text.lines().filter(|l| !badge(l)).flat_map(|l| [l, "\n"]).collect();
    out.extend(
        web::chapters(&text)
            .into_iter()
            .filter(|(_, t)| t.chars().filter(|c| c.is_alphanumeric()).count() > 20)
            .map(|(name, text)| Part { place: place.into(), name: one_line(&name), text }),
    );
}

/// A heading that runs over several lines, as its first one.
fn one_line(name: &str) -> String {
    name.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(NAME).collect()
}

/// Pictures and page layout at the top of a README.
fn badge(line: &str) -> bool {
    let t = line.trim();
    [
        "[![",
        "![",
        "<img",
        "<p",
        "</p",
        "<a ",
        "</a",
        "<div",
        "</div",
        "<br",
        "<picture",
        "</picture",
        "<source",
        "<h1",
        "</h1",
        "<!--",
    ]
    .iter()
    .any(|w| t.starts_with(w))
}

fn put(out: &mut Vec<Part>, path: &str, line: usize, doc: &str, signature: &str, name: String) {
    let place = if line == 0 { path.to_string() } else { format!("{path}:{line}") };
    let doc = doc.trim();
    if doc.chars().count() <= LONG {
        let text = match (doc.is_empty(), signature.is_empty()) {
            (true, _) => signature.to_string(),
            (_, true) => doc.to_string(),
            _ => format!("{signature}\n{doc}"),
        };
        if !text.is_empty() {
            out.push(Part { place, name, text });
        }
        return;
    }
    for (i, (_, piece)) in web::chapters(doc).into_iter().enumerate() {
        let text = if signature.is_empty() || i > 0 { piece } else { format!("{signature}\n{piece}") };
        out.push(Part { place: place.clone(), name: name.clone(), text });
    }
}

/// Rust, TypeScript, JavaScript, Java, Kotlin and Go: the comment above a name, then its signature.
fn code(path: &str, lang: &str, text: &str, out: &mut Vec<Part>) {
    let lines: Vec<&str> = text.lines().collect();
    let types = is_types(path);
    let mut top = String::new();
    let mut i = 0;
    while i < lines.len() {
        let t = lines[i].trim();
        if lang == "rs" && t.starts_with("#[cfg(test)]") {
            break;
        }
        if let Some(rest) = t.strip_prefix("//!") {
            top.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            top.push('\n');
            i += 1;
            continue;
        }
        let start = i;
        let doc = comment(&lines, &mut i, lang);
        while i < lines.len() && mark(lines[i].trim()) {
            i += 1;
        }
        let Some(first) = lines.get(i).map(|l| l.trim()) else { break };
        let open = is_open(first, lang, types);
        if open || (!doc.is_empty() && documented(first, lang)) {
            let at = i;
            let signature = signature(&lines, &mut i);
            let name = name_of(&signature);
            // A name without a comment says little, unless the file is a list of types.
            if !name.is_empty() && (!doc.is_empty() || types) {
                put(out, path, at + 1, &doc, &signature, name);
            }
        } else if i == start {
            i += 1;
        }
    }
    chapters(path, &top, out);
}

/// Annotations and attributes between a comment and its name.
fn mark(line: &str) -> bool {
    (line.starts_with("#[") && line.ends_with(']'))
        || (line.starts_with('@') && !line.contains('{') && !line.ends_with(';'))
}

/// The comment that starts at line `i`; `i` moves behind it.
fn comment(lines: &[&str], i: &mut usize, lang: &str) -> String {
    let mut doc = String::new();
    let mut add = |s: &str| {
        doc.push_str(s);
        doc.push('\n');
    };
    let first = lines[*i].trim();
    if first.starts_with("/**") && !first.starts_with("/***") {
        loop {
            let l = lines[*i].trim();
            *i += 1;
            let body = l.trim_start_matches("/**");
            let body = body.strip_suffix("*/").unwrap_or(body);
            let body = if l.starts_with("/**") { body.trim() } else { body.trim_start_matches('*') };
            add(body.strip_prefix(' ').unwrap_or(body).trim_end());
            if l.ends_with("*/") || l.contains("*/") || *i >= lines.len() {
                break;
            }
        }
        return doc.trim().to_string();
    }
    let lead = if lang == "go" { "//" } else { "///" };
    while let Some(rest) = lines.get(*i).and_then(|l| l.trim().strip_prefix(lead)) {
        add(rest.strip_prefix(' ').unwrap_or(rest));
        *i += 1;
    }
    doc.trim().to_string()
}

/// Does this line start something users of the library may call?
fn is_open(line: &str, lang: &str, types: bool) -> bool {
    let starts = |words: &[&str]| words.iter().any(|w| line.starts_with(w));
    match lang {
        "rs" => starts(&[
            "pub fn",
            "pub struct",
            "pub enum",
            "pub trait",
            "pub type",
            "pub const",
            "pub static",
            "pub async",
            "pub unsafe",
            "pub mod",
            "pub macro",
            "macro_rules!",
            "pub use",
        ]),
        "ts" | "mts" | "cts" | "js" | "mjs" => {
            starts(&["export "]) && !starts(&["export {", "export *", "export default {"])
                || types && starts(&["declare ", "interface ", "type ", "class ", "function "])
        }
        "java" | "kt" => starts(&["public ", "protected ", "interface ", "@interface "]),
        "go" => {
            let word = line.split(' ').nth(1).unwrap_or("");
            starts(&["func ", "type ", "var ", "const "])
                && (line.starts_with("func (") || word.starts_with(|c: char| c.is_uppercase()))
        }
        _ => false,
    }
}

/// With a comment above it, a member of a type or a trait counts too.
fn documented(line: &str, lang: &str) -> bool {
    if line.is_empty() || line.starts_with(['}', '/', '*', '"', '\'']) || line.starts_with("return") {
        return false;
    }
    match lang {
        "rs" => {
            let hidden = ["impl", "mod ", "use ", "let ", "static ", "struct ", "enum ", "trait "];
            !hidden.iter().any(|w| line.starts_with(w)) && !line.starts_with("pub(")
        }
        "go" => false,
        "java" | "kt" => !line.starts_with("private ") && !line.starts_with("package ") && !line.starts_with("import "),
        _ => !["private ", "import ", "const _", "let ", "var _", "if ", "this."].iter().any(|w| line.starts_with(w)),
    }
}

/// The lines up to the body or the end of the statement; `i` moves behind them.
fn signature(lines: &[&str], i: &mut usize) -> String {
    let mut out = String::new();
    let mut depth = 0i32;
    for _ in 0..SIGNATURE {
        let Some(line) = lines.get(*i) else { break };
        *i += 1;
        let t = line.trim();
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(t);
        depth += t.matches(['(', '[', '<']).count() as i32
            - t.replace("=>", "").replace("->", "").matches([')', ']', '>']).count() as i32;
        if t.ends_with(['{', ';', '}'])
            || (depth <= 0 && !t.ends_with([',', '=', '|', '&', ':']))
            || (depth <= 0 && t.ends_with(','))
        {
            break;
        }
    }
    let cut = out.trim_end_matches([' ', '{', ';', ',']);
    let cut = if cut.starts_with("pub fn") || cut.starts_with("fn ") {
        cut.split(" where ").next().unwrap_or(cut)
    } else {
        cut
    };
    cut.chars().take(500).collect()
}

/// A signature up to its first bracket, colon or equals sign, without what stands in `<...>`:
/// `CompletableFuture<Boolean> teleportAsync(` is named after the method, not after what it returns.
fn head_of(text: &str) -> String {
    let mut out = String::new();
    let mut depth = 0;
    for c in text.chars() {
        match c {
            '<' => {
                depth += 1;
                out.push(' ');
            }
            '>' if depth > 0 => depth -= 1,
            _ if depth > 0 => {}
            '(' | '=' | '{' | ':' => break,
            c => out.push(c),
        }
    }
    out
}

/// The name a signature declares: the word before the first bracket, colon or equals sign.
fn name_of(signature: &str) -> String {
    const WORDS: &[&str] = &[
        "pub",
        "fn",
        "struct",
        "enum",
        "trait",
        "type",
        "const",
        "static",
        "async",
        "unsafe",
        "mod",
        "use",
        "export",
        "declare",
        "default",
        "function",
        "interface",
        "class",
        "abstract",
        "let",
        "var",
        "public",
        "protected",
        "final",
        "synchronized",
        "void",
        "func",
        "readonly",
        "get",
        "set",
        "namespace",
        "macro_rules",
        "record",
        "sealed",
        "open",
        "override",
        "fun",
        "val",
        "native",
        "extern",
        "impl",
    ];
    // A method in Go names its receiver first: `func (c *Client) Do(`.
    let text = match signature.strip_prefix("func (") {
        Some(rest) => rest.split_once(')').map_or("", |r| r.1),
        None => signature,
    };
    let word = |c: char| c.is_alphanumeric() || c == '_' || c == '$';
    let head = head_of(text);
    let mut names: Vec<&str> = head.split(|c| !word(c)).filter(|w| !w.is_empty() && !WORDS.contains(w)).collect();
    // `class Foo extends Bar`, `pub struct Foo<T>`: the first word is the name; in `int size(` it is the last.
    let first = ["struct ", "enum ", "trait ", "type ", "class ", "interface ", "fn ", "function ", "record "]
        .iter()
        .find_map(|w| text.find(w).map(|at| &text[at + w.len()..]));
    if let Some(rest) = first {
        return rest.trim_start().chars().take_while(|c| word(*c)).collect();
    }
    names.pop().unwrap_or("").to_string()
}

/// Python: `def` and `class` with their docstring, and the docstring of the module.
fn python(path: &str, text: &str, out: &mut Vec<Part>) {
    let lines: Vec<&str> = text.lines().collect();
    let mut i = lines.iter().position(|l| !l.trim().is_empty() && !l.starts_with('#')).unwrap_or(lines.len());
    if i < lines.len() && quote_of(lines[i].trim()).is_some() {
        let doc = docstring(&lines, &mut i);
        chapters(path, &doc, out);
    }
    let stub = path.ends_with(".pyi");
    let mut class = (0, String::new());
    while i < lines.len() {
        let t = lines[i].trim();
        let depth = lines[i].len() - lines[i].trim_start().len();
        let def = ["def ", "async def ", "class "].iter().find_map(|w| t.strip_prefix(w));
        let Some(rest) = def else {
            i += 1;
            continue;
        };
        let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
        let at = i;
        let mut signature = String::new();
        while i < lines.len() && i < at + 30 {
            let l = lines[i].split(" #").next().unwrap_or("").trim();
            i += 1;
            signature.push_str(l);
            if l.ends_with(':') || l.ends_with(": ...") {
                break;
            }
            signature.push(' ');
        }
        let signature: String =
            signature.trim_end_matches("...").trim_end().trim_end_matches(':').chars().take(500).collect();
        let is_class = t.starts_with("class ");
        if is_class {
            class = (depth, name.clone());
        } else if depth <= class.0 {
            class.1.clear();
        }
        let hidden = name.starts_with('_') && name != "__init__" && name != "__call__" || class.1.starts_with('_');
        let doc = if i < lines.len() && quote_of(lines[i].trim()).is_some() {
            docstring(&lines, &mut i)
        } else {
            String::new()
        };
        if hidden || (doc.is_empty() && !stub) {
            continue;
        }
        let full = if is_class || class.1.is_empty() { name } else { format!("{}.{name}", class.1) };
        put(out, path, at + 1, &doc, &signature, full);
    }
}

fn quote_of(line: &str) -> Option<&'static str> {
    let line = line.trim_start_matches(['r', 'R', 'u', 'b']);
    ["\"\"\"", "'''"].into_iter().find(|q| line.starts_with(q))
}

fn docstring(lines: &[&str], i: &mut usize) -> String {
    let Some(q) = quote_of(lines[*i].trim()) else { return String::new() };
    let first = lines[*i].trim().split_once(q).map_or("", |(_, rest)| rest);
    *i += 1;
    if let Some((doc, _)) = first.split_once(q) {
        return doc.trim().to_string();
    }
    let mut body = Vec::new();
    while *i < lines.len() {
        let l = lines[*i];
        *i += 1;
        if let Some((last, _)) = l.split_once(q) {
            body.push(last);
            break;
        }
        body.push(l);
    }
    let indent =
        body.iter().filter(|l| !l.trim().is_empty()).map(|l| l.len() - l.trim_start().len()).min().unwrap_or(0);
    let mut out = first.to_string();
    for l in body {
        out.push('\n');
        out.push_str(l.get(indent..).unwrap_or("").trim_end());
    }
    out.trim().to_string()
}

/// The path of a file inside a library, with `/`.
pub fn inside(root: &Path, file: &Path) -> String {
    file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/")
}
