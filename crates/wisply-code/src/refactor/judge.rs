//! Decides for every place of a name whether it means the thing that is asked for.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use regex::Regex;

use super::scan::{Found, Id, Page, Role, WHOLE_FILE, What};

/// Names many types have, so an unknown receiver says nothing about which one is meant.
const COMMON: &[&str] = &[
    "add_all",
    "as_bytes",
    "as_ref",
    "as_str",
    "child_count",
    "class_name",
    "created_at",
    "display_name",
    "file_name",
    "first_name",
    "for_each",
    "from_json",
    "from_str",
    "get_by_id",
    "get_id",
    "get_key",
    "get_name",
    "get_or_default",
    "get_type",
    "get_value",
    "has_next",
    "hash_code",
    "index_of",
    "into_iter",
    "is_empty",
    "is_valid",
    "last_index_of",
    "last_name",
    "read_line",
    "set_name",
    "set_state",
    "set_value",
    "to_json",
    "to_list",
    "to_lower_case",
    "to_string",
    "to_upper_case",
    "unwrap_or",
    "updated_at",
    "user_id",
    "user_name",
    "write_line",
];
/// A method can be called by its name alone in the type that has it.
const BARE_CALLS: &[&str] = &["java", "kotlin", "scala", "csharp", "cpp", "swift", "dart", "ruby"];

/// Here a dot reaches a member and never into a module.
const DOT_IS_MEMBER: &[&str] = &["rust", "c", "cpp", "php"];

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).expect("pattern")
}

static WORD: LazyLock<Regex> = LazyLock::new(|| re(r"[\w$]+"));
static QUOTED: LazyLock<Regex> = LazyLock::new(|| re(r#"["'`]([^"'`]+)["'`]"#));
static USED: LazyLock<Regex> = LazyLock::new(|| re(r"\b(?:use|crate|import|from)\s+(?:static\s+)?(?:::)?([\w.]+)"));
static PACKAGE: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\s*package\s+([\w.]+)"));
/// `store: &Arc<Store>`, `store?: Store`.
static AFTER: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b([\w$]+)\??\s*:\s*(?:&|\*|mut\s+|'\w+\s+|dyn\s+|impl\s+|readonly\s+|(?:Arc|Rc|Box|Option|Mutex|RwLock|RefCell|Ref|RefMut|Optional|Promise|Readonly)\s*[<\[]\s*)*([\w.:$]+)",
    )
});
/// `Store<Item> store;`
static BEFORE: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b([A-Z]\w*)(?:<[^<>;=()]*(?:<[^<>]*>[^<>;=()]*)*>)?(?:\[\])?[\s*&]+([\w$]+)\s*[;,=):]"));
/// `store = new Store(`, `store := &Store{`, `let store = Store::open(`.
static MADE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b([\w$]+)\s*:?=\s*(?:await\s+|new\s+|&\s*|mut\s+|\*)*(?:[a-z]\w*(?:\.|::))*([A-Z]\w*)\s*(?:<[^<>()]*>)?(?:\(|\{|(?:::|\.)(?:new|default|open|create|getInstance|get_instance|connect|of|from|with_\w+|from_\w+)\b)",
    )
});
/// `func (s *Store) Load(other *Item)`, `store *Store` in a struct.
static GO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(\w+)\s+\*?(?:\w+\.)?([A-Z]\w*)\b"));
static TYPES: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"\b(?:class|interface|struct|enum|record|object|trait|protocol|union)\s+([A-Za-z_]\w*)([^{;\n]*(?:\n[^{;\n]*){0,6})",
    )
});
static GO_FACE: LazyLock<Regex> = LazyLock::new(|| re(r"\btype\s+(\w+)\s+interface\b"));
static IMPL: LazyLock<Regex> = LazyLock::new(|| re(r"(?m)^\s*(?:unsafe\s+)?impl\b([^{;]*)\{"));

/// Languages that can use each other's names.
pub fn kin(lang: &str) -> &str {
    match lang {
        "typescript" | "tsx" | "javascript" => "js",
        "java" | "kotlin" | "scala" => "java",
        "c" | "cpp" => "c",
        lang => lang,
    }
}

fn last_word(text: &str) -> &str {
    WORD.find_iter(text).last().map_or("", |m| m.as_str())
}

fn without_generics(text: &str) -> String {
    let mut depth = 0;
    let mut out = String::new();
    for c in text.chars() {
        match c {
            '<' => depth += 1,
            '>' => depth -= 1,
            c if depth <= 0 => out.push(c),
            _ => {}
        }
    }
    out
}

/// What the project calls its own: files, folders, and the names its packages give themselves.
#[derive(Debug, Default)]
pub struct Owned {
    words: HashSet<String>,
    packages: HashSet<String>,
}

impl Owned {
    /// `packages`: the folder of each manifest and the name in it.
    pub fn new(files: &[String], packages: &[String]) -> Owned {
        let mut own = Owned::default();
        for file in files {
            for part in file.split('/') {
                let stem = part.split('.').next().unwrap_or(part);
                if !stem.is_empty() {
                    own.words.insert(stem.to_string());
                }
            }
        }
        for name in packages {
            own.packages.insert(name.clone());
            own.words.insert(name.replace('-', "_"));
        }
        own
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Says {
    Sure,
    Unsure,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Stands for itself in a file: a function, a type, a constant.
    Free,
    /// Belongs to a type.
    Member,
    /// A variable or a parameter, with its page and the number of its function.
    Local { page: usize, fun: usize },
}

/// Variables with their type: where, the variable, the type.
type Typed = Vec<(usize, String, String)>;

/// A definition, by its page and its number there.
pub type At = (usize, usize);

pub fn def(pages: &[Page], at: At) -> &Found {
    &pages[at.0].defs[at.1]
}

pub fn kind_of(pages: &[Page], at: At) -> Kind {
    let d = def(pages, at);
    match d.what {
        // Its name is the one of the type.
        What::Method if d.maker => Kind::Free,
        What::Method | What::Field => Kind::Member,
        What::Variable => Kind::Local { page: at.0, fun: d.inside.unwrap_or(WHOLE_FILE) },
        _ => Kind::Free,
    }
}

/// Does one of the types stand in the head of the other: `class File extends Store`, `impl Store for File`?
fn linked(pages: &[Page], a: &str, b: &str) -> bool {
    let has = |text: &str, word: &str| WORD.find_iter(text).any(|m| m.as_str() == word);
    pages.iter().any(|p| {
        let heads = TYPES.captures_iter(&p.text).any(|c| {
            let (name, head) = (&c[1], c.get(2).map_or("", |m| m.as_str()));
            (name == a && has(head, b)) || (name == b && has(head, a))
        });
        heads
            || (p.lang == "rust"
                && IMPL.captures_iter(&p.text).any(|c| {
                    c[1].split_once(" for ").is_some_and(|(of, by)| {
                        (has(of, a) && has(by, b) && !has(by, a)) || (has(of, b) && has(by, a) && !has(by, b))
                    })
                }))
            // Go says nowhere which types fit an interface.
            || (p.lang == "go" && GO_FACE.captures_iter(&p.text).any(|c| &c[1] == a || &c[1] == b))
    })
}

/// How many files define a type of this name.
fn homes(pages: &[Page], name: &str) -> usize {
    pages.iter().filter(|p| TYPES.captures_iter(&p.text).any(|c| &c[1] == name)).count()
}

/// The definitions that are one thing together: overloads, a method and the ones that override it, a variable that
/// is declared twice in its function.
pub fn groups(pages: &[Page], picks: &[At]) -> Vec<Vec<At>> {
    let makes = |a: &Found, b: &Found| a.maker && b.what == What::Type && b.start <= a.start && a.end <= b.end;
    let same = |a: At, b: At| {
        let (x, y) = (def(pages, a), def(pages, b));
        match (kind_of(pages, a), kind_of(pages, b)) {
            (Kind::Local { page: p, fun: f }, Kind::Local { page: q, fun: g }) => p == q && f == g,
            (Kind::Free, Kind::Free) => a.0 == b.0 && (x.parent == y.parent || makes(x, y) || makes(y, x)),
            (Kind::Member, Kind::Member) if kin(pages[a.0].lang) != kin(pages[b.0].lang) => false,
            (Kind::Member, Kind::Member) if x.parent == y.parent => a.0 == b.0 || homes(pages, &x.parent) < 2,
            (Kind::Member, Kind::Member) => linked(pages, &x.parent, &y.parent),
            _ => false,
        }
    };
    let mut out: Vec<Vec<At>> = Vec::new();
    for pick in picks {
        let (mut mine, rest): (Vec<_>, Vec<_>) = out.into_iter().partition(|g| g.iter().any(|at| same(*at, *pick)));
        let mut group: Vec<At> = mine.drain(..).flatten().collect();
        group.push(*pick);
        out = rest;
        out.push(group);
    }
    out.iter_mut().for_each(|g| g.sort_unstable());
    out.sort();
    out
}

/// The trait or class from outside the project that gives a method its name, if there is one.
pub fn foreign(pages: &[Page], group: &[At]) -> Option<String> {
    let parents: HashSet<&str> = group.iter().map(|at| def(pages, *at).parent.as_str()).collect();
    group.iter().find_map(|at| {
        let (page, d) = (&pages[at.0], def(pages, *at));
        if d.what != What::Method {
            return None;
        }
        if page.lang == "rust" {
            let head =
                IMPL.captures_iter(&page.text).take_while(|c| c.get(0).is_some_and(|m| m.start() < d.start)).last()?;
            let head = without_generics(&head[1]);
            let (of, by) = head.split_once(" for ")?;
            let of = last_word(of).to_string();
            return (last_word(by) == d.parent && !parents.contains(of.as_str())).then_some(of);
        }
        let from = page.text[..d.start].rfind(['}', ';', '{']).map_or(0, |i| i + 1);
        let to = page.text[d.start..].find('(').map_or(d.start, |i| d.start + i);
        let head = &page.text[from..to];
        let over = head.contains("@Override") || WORD.find_iter(head).any(|m| m.as_str() == "override");
        (over && parents.len() == 1).then(|| format!("a type above {}", d.parent))
    })
}

/// One thing with a name, and everything that is needed to know it again.
pub struct Aim<'a> {
    name: &'a str,
    pages: &'a [Page],
    owned: &'a Owned,
    defs: Vec<At>,
    /// The types whose member it is.
    family: HashSet<String>,
    /// The modules it lives in, by the names an import can give them.
    modules: HashSet<String>,
    /// The same for other things of this name and sort.
    others: HashSet<String>,
    alone: bool,
    typed: RefCell<HashMap<usize, Typed>>,
}

fn modules_of(page: &Page) -> Vec<String> {
    let parts: Vec<&str> = page.path.split('/').collect();
    let stem = parts.last().and_then(|f| f.split('.').next()).unwrap_or("");
    let dir = parts.iter().rev().nth(1).copied().unwrap_or("");
    let up = ["index", "mod", "lib", "main", "__init__"].contains(&stem) || page.lang == "go";
    let mut out = vec![if up { dir.to_string() } else { stem.to_string() }];
    if let Some(c) = PACKAGE.captures(&page.text) {
        out.push(last_word(&c[1]).to_string());
    }
    out.retain(|w| !w.is_empty() && w != "src");
    out
}

impl<'a> Aim<'a> {
    /// `all`: every definition of this name.
    pub fn new(name: &'a str, pages: &'a [Page], owned: &'a Owned, defs: Vec<At>, all: &[At]) -> Aim<'a> {
        let member = |at: &At| kind_of(pages, *at) == Kind::Member;
        let family = defs.iter().filter(|at| member(at)).map(|at| def(pages, *at).parent.clone()).collect();
        let free = |at: &&At| kind_of(pages, **at) == Kind::Free;
        let modules: HashSet<String> = defs.iter().filter(free).flat_map(|at| modules_of(&pages[at.0])).collect();
        let sorts: HashSet<bool> = defs.iter().map(member).collect();
        let langs: HashSet<&str> = defs.iter().map(|at| kin(pages[at.0].lang)).collect();
        let rest: Vec<&At> = all
            .iter()
            .filter(|at| !defs.contains(at) && !matches!(kind_of(pages, **at), Kind::Local { .. }))
            .filter(|at| sorts.contains(&member(at)) && langs.contains(kin(pages[at.0].lang)))
            .collect();
        let others = rest.iter().copied().filter(free).flat_map(|at| modules_of(&pages[at.0])).collect();
        let alone = rest.is_empty();
        Aim { name, pages, owned, defs, family, modules, others, alone, typed: RefCell::default() }
    }

    /// The strongest answer any of its definitions gives for a place.
    pub fn judge(&self, at: usize, id: &Id) -> Says {
        let page = &self.pages[at];
        if let Role::Def(i) = id.role {
            return if self.defs.contains(&(at, i)) { Says::Sure } else { Says::Other };
        }
        if !self.defs.iter().any(|d| kin(self.pages[d.0].lang) == kin(page.lang)) {
            return Says::Other;
        }
        let mut best = Says::Other;
        let mut seen: Vec<Kind> = Vec::new();
        for d in &self.defs {
            let kind = kind_of(self.pages, *d);
            if seen.contains(&kind) {
                continue;
            }
            seen.push(kind);
            let says = match kind {
                Kind::Free => self.free(at, id, def(self.pages, *d).what),
                Kind::Member => self.member(at, id, def(self.pages, *d).what),
                Kind::Local { page, fun } => self.local(at, id, (page, fun), def(self.pages, *d)),
            };
            match says {
                Says::Sure => return Says::Sure,
                Says::Unsure => best = Says::Unsure,
                Says::Other => {}
            }
        }
        best
    }

    /// Does a variable of a function have this name here?
    fn is_hidden(&self, page: &Page, id: &Id) -> bool {
        if page.hidden.contains_key(&WHOLE_FILE) {
            return true;
        }
        let Some(fun) = id.funs.iter().rev().find(|f| page.hidden.contains_key(f)) else { return false };
        if page.hidden[fun] || !id.called {
            return true;
        }
        // `let kind = kind(node)`: what is called is still the function, unless the variable holds one.
        page.defs.iter().any(|d| {
            let text = page.text.get(d.start..d.end).unwrap_or("");
            let holds = ["=>", "|", "lambda", "function", "func"].iter().any(|w| text.contains(w));
            d.what == What::Variable && d.inside == Some(*fun) && holds
        })
    }

    fn import_is_ours(&self, page: &Page, text: &str) -> bool {
        match kin(page.lang) {
            "js" => {
                let from = QUOTED.captures_iter(text).last().map_or(String::new(), |c| c[1].to_string());
                let first = from.split('/').next().unwrap_or("");
                from.starts_with(['.', '/', '#', '~'])
                    || first == "@"
                    || self.owned.packages.iter().any(|p| from == *p || from.starts_with(&format!("{p}/")))
                    || (from.contains('/') && !from.starts_with('@') && self.owned.words.contains(first))
            }
            "java" => {
                let from = USED.captures(text).map_or(String::new(), |c| c[1].to_string());
                let package: Vec<&str> = from
                    .split('.')
                    .take_while(|w| w.starts_with(|c: char| c.is_lowercase()) && *w != self.name)
                    .collect();
                let package = package.join(".");
                self.defs.iter().any(|d| {
                    let own = PACKAGE.captures(&self.pages[d.0].text).map_or(String::new(), |c| c[1].to_string());
                    own == package
                })
            }
            "rust" | "python" => {
                let from = USED.captures(text).map_or(String::new(), |c| c[1].to_string());
                let first = from.split('.').next().unwrap_or("");
                first.is_empty() || ["crate", "self", "super"].contains(&first) || self.owned.words.contains(first)
            }
            _ => true,
        }
    }

    fn import(&self, page: &Page, id: &Id, text: &str) -> Says {
        // `use store::fetch as load`: a name of this file only.
        let renamed = page.text[..id.start].trim_end().ends_with(" as");
        if renamed || !self.import_is_ours(page, text) {
            return Says::Other;
        }
        if self.others.is_empty() {
            return Says::Sure;
        }
        let names =
            |set: &HashSet<String>| WORD.find_iter(text).any(|m| m.as_str() != self.name && set.contains(m.as_str()));
        match (names(&self.modules), names(&self.others)) {
            (true, false) => Says::Sure,
            (false, true) => Says::Other,
            _ => Says::Unsure,
        }
    }

    /// Does the bare name in this file mean the aim?
    fn sees(&self, at: usize) -> Says {
        let page = &self.pages[at];
        if self.defs.iter().any(|d| d.0 == at && kind_of(self.pages, *d) == Kind::Free) {
            return Says::Sure;
        }
        let own = (0..page.defs.len()).any(|i| kind_of(self.pages, (at, i)) == Kind::Free);
        if own {
            return Says::Other;
        }
        let imports: Vec<Says> = page
            .ids
            .iter()
            .filter(|id| !id.leads)
            .filter_map(|id| if let Role::Import(text) = &id.role { Some(self.import(page, id, text)) } else { None })
            .collect();
        if imports.contains(&Says::Sure) {
            return Says::Sure;
        }
        if !imports.is_empty() {
            return if imports.contains(&Says::Unsure) { Says::Unsure } else { Says::Other };
        }
        let folder = |path: &str| path.rsplit_once('/').map_or(String::new(), |(dir, _)| dir.to_string());
        let near = self.defs.iter().any(|d| folder(&self.pages[d.0].path) == folder(&page.path));
        let star = |sign: &str| page.text.contains(sign);
        let known = match page.lang {
            "rust" => star("::*"),
            "typescript" | "tsx" | "javascript" => false,
            "python" => star("import *"),
            "go" => return if near { Says::Sure } else { Says::Other },
            "java" => near || (self.alone && star(".*;")),
            "kotlin" | "scala" => near || (self.alone && star(".*")),
            _ => near || self.alone,
        };
        if known && self.alone { Says::Sure } else { Says::Unsure }
    }

    fn free(&self, at: usize, id: &Id, what: What) -> Says {
        let page = &self.pages[at];
        match &id.role {
            Role::Import(_) if id.leads && what != What::Type => return Says::Other,
            Role::Import(text) => return self.import(page, id, text),
            Role::Key(_) | Role::Def(_) => return Says::Other,
            Role::Both(_) | Role::Plain => {}
        }
        if let Some(last) = id.before.last() {
            return self.reached(at, id, last, what);
        }
        if (id.leads && what != What::Type) || (id.typed && what != What::Type) || self.is_hidden(page, id) {
            return Says::Other;
        }
        self.sees(at)
    }

    /// `store::load`, `store.load`: only with the name of its module before it.
    fn reached(&self, at: usize, id: &Id, last: &str, what: What) -> Says {
        let page = &self.pages[at];
        let sure = if self.alone { Says::Sure } else { Says::Unsure };
        if !id.path && (DOT_IS_MEMBER.contains(&page.lang) || self.is_variable(at, id, last)) {
            return Says::Other;
        }
        if self.modules.contains(last) && !self.others.contains(last) {
            return Says::Sure;
        }
        if id.path {
            return match last {
                "self" | "super" | "crate" => sure,
                _ if last.starts_with(|c: char| c.is_uppercase()) => Says::Other,
                _ if self.owned.words.contains(last) => sure,
                _ => Says::Other,
            };
        }
        if last.is_empty() || id.of_self() {
            return Says::Other;
        }
        // `import * as api from "./store"`, then `api.load()`.
        let has = |line: &str, word: &str| WORD.find_iter(line).any(|m| m.as_str() == word);
        let alias = page.text.lines().any(|line| {
            let line = line.trim_start();
            (line.starts_with("import") || line.starts_with("from ") || line.contains("require("))
                && has(line, last)
                && self.modules.iter().any(|m| has(line, m))
        });
        // `dev.shop.Store` in Java, `Outer.Inner`.
        let whole = what == What::Type && page.text.get(id.start..id.end).is_some() && self.owned.words.contains(last);
        if alias || whole { sure } else { Says::Other }
    }

    /// `store.load()` after `store = Store()`: the variable, also where a module has the same name. Go's types are
    /// read loosely, so there the project has to have the type.
    fn is_variable(&self, at: usize, id: &Id, word: &str) -> bool {
        let known = |of: &String| self.pages[at].lang != "go" || homes(self.pages, of) > 0;
        self.type_of(at, id, word).is_some_and(|of| known(&of))
    }

    /// Is it one of the types that have this member, or one that takes it over from them?
    fn has_it(&self, of: &str) -> bool {
        self.family.contains(of) || self.family.iter().any(|f| linked(self.pages, f, of))
    }

    fn is_rare(&self) -> bool {
        let mut plain = String::new();
        for c in self.name.trim_start_matches(['_', '$']).chars() {
            if c.is_uppercase() && !plain.is_empty() && !plain.ends_with('_') {
                plain.push('_');
            }
            plain.extend(c.to_lowercase());
        }
        self.alone && plain.contains('_') && !COMMON.contains(&plain.as_str())
    }

    fn member(&self, at: usize, id: &Id, what: What) -> Says {
        let page = &self.pages[at];
        let guess = if self.is_rare() { Says::Sure } else { Says::Unsure };
        let of = |name: &str| {
            let name = if name == "Self" { id.types.last().map_or("", String::as_str) } else { name };
            match name {
                "" => guess,
                name if self.has_it(name) => Says::Sure,
                _ => Says::Other,
            }
        };
        match &id.role {
            Role::Key(_) | Role::Both(_) if what == What::Method => return Says::Other,
            Role::Key(name) | Role::Both(name) => return of(name),
            Role::Import(_) | Role::Def(_) | Role::Plain => {}
        }
        let own = id.types.last().map(String::as_str);
        let Some(last) = id.before.last() else {
            let bare = matches!(id.role, Role::Plain) && !self.is_hidden(page, id);
            // `use Kind::*` in Rust, and the members of its own type in Java.
            let variant = page.lang == "rust" && self.family.iter().any(|f| page.text.contains(&format!("{f}::*")));
            let inside = BARE_CALLS.contains(&page.lang) && id.types.iter().any(|t| self.has_it(t));
            return if bare && (variant || inside) { Says::Sure } else { Says::Other };
        };
        if id.of_self() {
            return if own.is_some_and(|t| self.has_it(t)) { Says::Sure } else { Says::Other };
        }
        if id.path || last.starts_with(|c: char| c.is_uppercase()) && !last.contains('_') {
            return if self.has_it(last) { Says::Sure } else { Says::Other };
        }
        match self.type_of(at, id, last) {
            Some(name) if self.has_it(&name) => Says::Sure,
            Some(_) => Says::Other,
            None => guess,
        }
    }

    /// The type of a variable, when the file says it in one way only.
    fn type_of(&self, at: usize, id: &Id, word: &str) -> Option<String> {
        if word.is_empty()
            || id.before.len() > 2
            || (id.before.len() == 2 && !["self", "this"].contains(&id.before[0].as_str()))
        {
            return None;
        }
        let page = &self.pages[at];
        let mut typed = self.typed.borrow_mut();
        let all = typed.entry(at).or_insert_with(|| types_in(page));
        let inside = |fun: Option<&usize>| {
            let (from, to) = fun.map_or((0, usize::MAX), |f| page.funs[*f]);
            let mut names: Vec<&str> = all
                .iter()
                .filter(|(i, n, _)| n == word && (from..to).contains(i))
                .map(|(_, _, t)| t.as_str())
                .collect();
            names.sort_unstable();
            names.dedup();
            names
        };
        let steps = id.funs.iter().rev().map(Some).chain([None]);
        let found = steps.map(inside).find(|names| !names.is_empty())?;
        if let [one] = found[..] { Some(one.to_string()) } else { None }
    }

    fn local(&self, at: usize, id: &Id, own: (usize, usize), d: &Found) -> Says {
        let page = &self.pages[at];
        if let Role::Key(of) = &id.role {
            // `load(limit=3)` names the parameter of a function.
            let named = ["python", "kotlin", "swift", "csharp", "php", "scala", "dart", "ruby"].contains(&page.lang);
            return if !named || of != &d.parent || of.is_empty() { Says::Other } else { Says::Unsure };
        }
        if at != own.0 || !id.before.is_empty() || matches!(id.role, Role::Import(_)) {
            return Says::Other;
        }
        let Some(depth) = id.funs.iter().position(|f| *f == own.1) else { return Says::Other };
        let again = id.funs[depth + 1..].iter().any(|f| page.hidden.contains_key(f));
        if again || id.typed || id.leads { Says::Other } else { Says::Sure }
    }
}

/// Every variable whose type the file names.
fn types_in(page: &Page) -> Typed {
    let mut out = Vec::new();
    let mut add = |at: usize, name: &str, of: &str| {
        let of = last_word(of);
        if of.starts_with(|c: char| c.is_uppercase()) && of.len() > 1 {
            out.push((at, name.to_string(), of.to_string()));
        }
    };
    let kin = kin(page.lang);
    for c in AFTER.captures_iter(&page.text).filter(|_| !["java", "c", "csharp", "go"].contains(&page.lang)) {
        add(c.get(1).map_or(0, |m| m.start()), &c[1], &c[2]);
    }
    if ["java", "c", "csharp", "dart", "php"].contains(&kin) {
        for c in BEFORE.captures_iter(&page.text) {
            add(c.get(2).map_or(0, |m| m.start()), &c[2], &c[1]);
        }
    }
    for c in MADE.captures_iter(&page.text) {
        add(c.get(1).map_or(0, |m| m.start()), &c[1], &c[2]);
    }
    if kin == "go" {
        for c in GO.captures_iter(&page.text).filter(|c| !["type", "return", "func", "case"].contains(&&c[1])) {
            add(c.get(1).map_or(0, |m| m.start()), &c[1], &c[2]);
        }
    }
    out
}
