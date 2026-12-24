//! Gives a thing a new name in every place that means it.

use std::collections::{BTreeMap, HashSet};

use super::book::{Book, Readers, is_file, is_word, line_text, pick, split_name, split_place};
use super::judge::{Aim, At, Kind, Says, def, foreign, groups, kind_of};
use super::scan::{Id, Page, Role, What, scan};
use super::step::{Change, commit};
use super::{Ask, No};

/// So many places are shown of those that were not changed.
const SHOWN: usize = 15;
/// Signs that a type is saved or sent with the names of its fields.
const SAVED: &[&str] = &[
    "Serialize",
    "Deserialize",
    "@SerializedName",
    "@JsonProperty",
    "@Entity",
    "@Column",
    "@Serializable",
    "BaseModel",
    "json:\"",
];

#[derive(Debug, Clone, Copy)]
pub struct Rename<'a> {
    pub to: &'a str,
    /// Several things have the name, and all of them get the new one.
    pub all: bool,
    /// `file:line` or a whole file: places to change that are not sure, or stand in comments and texts.
    pub also: &'a [String],
    /// Only shows what would happen.
    pub dry: bool,
}

/// A place that was left alone, with its line.
struct Left {
    place: String,
    text: String,
}

/// What a rename changes and what it leaves.
#[derive(Default)]
struct Plan {
    /// By the number of the page: where, how long, what comes there.
    edits: BTreeMap<usize, Vec<(usize, usize, String)>>,
    unsure: Vec<Left>,
    others: usize,
}

/// The aims of a rename: members apart from the rest, because `{ name }` is both and splits into them.
pub struct Aims<'a> {
    member: Option<Aim<'a>>,
    rest: Option<Aim<'a>>,
}

impl<'a> Aims<'a> {
    pub fn new(name: &'a str, book: &'a Book, chosen: &[At]) -> Aims<'a> {
        let all = book.defs();
        let (member, rest): (Vec<At>, Vec<At>) =
            chosen.iter().partition(|at| kind_of(&book.pages, **at) == Kind::Member);
        let aim = |defs: Vec<At>| (!defs.is_empty()).then(|| Aim::new(name, &book.pages, &book.owned, defs, &all));
        Aims { member: aim(member), rest: aim(rest) }
    }

    /// Whether a place means one of them: as a member, and as something that stands for itself.
    pub fn judge(&self, page: usize, id: &Id) -> (Says, Says) {
        let ask = |aim: &Option<Aim>| aim.as_ref().map_or(Says::Other, |aim| aim.judge(page, id));
        (ask(&self.member), ask(&self.rest))
    }

    pub fn says(&self, page: usize, id: &Id) -> Says {
        match self.judge(page, id) {
            (Says::Sure, _) | (_, Says::Sure) => Says::Sure,
            (Says::Unsure, _) | (_, Says::Unsure) => Says::Unsure,
            _ => Says::Other,
        }
    }
}

/// `{ name }` keeps the side that does not get the new name.
fn both(old: &str, new: &str, says: (Says, Says)) -> String {
    match says {
        (Says::Sure, Says::Sure) => new.to_string(),
        (Says::Sure, _) => format!("{new}: {old}"),
        _ => format!("{old}: {new}"),
    }
}

fn many(n: usize, one: &str, more: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { more })
}

fn shown(lines: &[Left]) -> String {
    let mut out: Vec<String> = lines.iter().take(SHOWN).map(|l| format!("  {}  {}", l.place, l.text)).collect();
    if lines.len() > SHOWN {
        out.push(format!("  and {} more", lines.len() - SHOWN));
    }
    out.join("\n")
}

/// The things the caller means, or why that is not clear.
fn choose(book: &Book, ask: &Ask, how: &Rename) -> Result<Vec<At>, No> {
    let picks = pick(book, ask)?;
    let all = book.defs();
    let mut chosen: Vec<Vec<At>> = groups(&book.pages, &all);
    chosen.retain(|g| g.iter().any(|at| picks.contains(at)));
    if chosen.len() > 1 && !how.all {
        let firsts: Vec<At> = chosen.iter().map(|g| g[0]).collect();
        return Err(No::new(
            format!("{} different things have the name {}:\n{}", chosen.len(), book.name, book.list(&firsts)),
            "name one with --file <file:line> or Type.name, or take --all",
        ));
    }
    for group in &chosen {
        if group.iter().any(|at| def(&book.pages, *at).what == What::Module) {
            return Err(No::new(
                "a module has its name from its file or folder",
                "move the file and change its imports",
            ));
        }
        if let Some(from) = foreign(&book.pages, group).filter(|_| !ask.yes) {
            return Err(No::new(
                format!("{} gets its name from {from}, which is not in this project", book.place(group[0])),
                "--yes renames it anyway",
            ));
        }
    }
    Ok(chosen.concat())
}

fn wanted(also: &[String]) -> Vec<(String, Option<usize>)> {
    also.iter().map(|place| split_place(place)).collect()
}

fn asked(also: &[(String, Option<usize>)], path: &str, line: usize) -> bool {
    also.iter().any(|(file, at)| is_file(path, file) && at.is_none_or(|at| at == line))
}

fn plan(book: &Book, chosen: &[At], how: &Rename) -> Plan {
    let aims = Aims::new(&book.name, book, chosen);
    let also = wanted(how.also);
    let mut plan = Plan::default();
    for (at, page) in book.pages.iter().enumerate() {
        for id in &page.ids {
            let says = aims.judge(at, id);
            let forced = asked(&also, &page.path, id.line);
            match aims.says(at, id) {
                Says::Sure => {}
                _ if forced => {}
                Says::Unsure => {
                    let place = format!("{}:{}", page.path, id.line);
                    plan.unsure.push(Left { place, text: line_text(&page.text, id.start) });
                    continue;
                }
                Says::Other => {
                    plan.others += 1;
                    continue;
                }
            }
            let new =
                if matches!(id.role, Role::Both(_)) { both(&book.name, how.to, says) } else { how.to.to_string() };
            plan.edits.entry(at).or_default().push((id.start, id.end, new));
        }
    }
    plan
}

/// The text with its edits in it.
fn edited(text: &str, edits: &[(usize, usize, String)]) -> String {
    let mut sorted: Vec<&(usize, usize, String)> = edits.iter().collect();
    sorted.sort();
    sorted.dedup_by_key(|e| e.0);
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for (start, end, new) in sorted {
        out.push_str(&text[done..*start]);
        out.push_str(new);
        done = *end;
    }
    out.push_str(&text[done..]);
    out
}

/// Where the new name already stands for something the old one would get mixed up with.
fn clashes(book: &Book, chosen: &[At], plan: &Plan, to: &str, readers: &mut Readers) -> Vec<Left> {
    let kinds: Vec<Kind> = chosen.iter().map(|at| kind_of(&book.pages, *at)).collect();
    let family: HashSet<&str> = chosen
        .iter()
        .filter(|at| kind_of(&book.pages, **at) == Kind::Member)
        .map(|at| def(&book.pages, *at).parent.as_str())
        .collect();
    let mut out = Vec::new();
    for at in plan.edits.keys() {
        let old = &book.pages[*at];
        let Some(page) = readers.of(old.lang).and_then(|r| scan(r, &old.path, old.lang, old.text.clone(), to)) else {
            continue;
        };
        // Functions that hold a place that changes.
        let busy: HashSet<usize> = old
            .ids
            .iter()
            .filter(|id| plan.edits[at].iter().any(|e| e.0 == id.start) && id.before.is_empty())
            .filter_map(|id| id.funs.last().copied())
            .collect();
        for id in &page.ids {
            let hit = kinds.iter().any(|kind| match kind {
                Kind::Member => match id.role {
                    Role::Def(i) => {
                        kind_of(std::slice::from_ref(&page), (0, i)) == Kind::Member
                            && family.contains(page.defs[i].parent.as_str())
                    }
                    _ => false,
                },
                Kind::Local { page: own, fun } => own == at && is_bare(id) && id.funs.contains(fun),
                Kind::Free => {
                    let own = id.funs.iter().any(|f| page.hidden.contains_key(f));
                    is_bare(id) && (!own || id.funs.last().is_some_and(|f| busy.contains(f)))
                }
            });
            if hit {
                let place = format!("{}:{}", page.path, id.line);
                out.push(Left { place, text: line_text(&page.text, id.start) });
            }
        }
    }
    out.dedup_by(|a, b| a.place == b.place);
    out
}

fn is_bare(id: &Id) -> bool {
    id.before.is_empty() && !matches!(id.role, Role::Key(_))
}

/// A class in Java has its file named after it.
fn moved(book: &Book, chosen: &[At], page: &Page, to: &str) -> Option<String> {
    let (dir, file) = page.path.rsplit_once('/').map_or(("", page.path.as_str()), |(d, f)| (d, f));
    let (stem, end) = file.rsplit_once('.')?;
    let own = |at: &At| {
        let d = def(&book.pages, *at);
        d.what == What::Type && d.parent.is_empty() && book.pages[at.0].path == page.path
    };
    if !["java", "kotlin"].contains(&page.lang) || stem != book.name || !chosen.iter().any(own) {
        return None;
    }
    Some(if dir.is_empty() { format!("{to}.{end}") } else { format!("{dir}/{to}.{end}") })
}

/// The changes of the places in comments, texts and files without a parser that the caller asked for.
fn with_mentions(book: &Book, plan: &mut Plan, how: &Rename) -> (Vec<Left>, Vec<Change>) {
    let also = wanted(how.also);
    let mut left = Vec::new();
    let mut plain: BTreeMap<&str, Vec<(usize, usize, String)>> = BTreeMap::new();
    for m in &book.mentions {
        let edit = (m.start, m.start + book.name.len(), how.to.to_string());
        let page = book.pages.iter().position(|p| p.path == m.path);
        if asked(&also, &m.path, m.line) {
            match page {
                Some(at) => plan.edits.entry(at).or_default().push(edit),
                None => plain.entry(&m.path).or_default().push(edit),
            }
        } else {
            let text = page.map(|at| &book.pages[at].text).or_else(|| book.plain_text(&m.path));
            let text = text.map_or(String::new(), |t| line_text(t, m.start));
            left.push(Left { place: format!("{}:{}", m.path, m.line), text });
        }
    }
    let changes = plain
        .into_iter()
        .filter_map(|(path, edits)| {
            let before = book.plain_text(path)?;
            Some(Change { path: path.to_string(), before: Some(before.clone()), after: Some(edited(before, &edits)) })
        })
        .collect();
    (left, changes)
}

/// The line numbers of the edits of a file: `src/a.rs  3, 17, 40`.
fn lines_of(path: &str, text: &str, edits: &[(usize, usize, String)]) -> String {
    let mut lines: Vec<usize> = edits.iter().map(|e| super::book::line_at(text, e.0)).collect();
    lines.sort_unstable();
    lines.dedup();
    let mut said: Vec<String> = lines.iter().take(20).map(ToString::to_string).collect();
    if lines.len() > 20 {
        said.push(format!("+{}", lines.len() - 20));
    }
    format!("  {path}  {}", said.join(", "))
}

fn is_saved(book: &Book, chosen: &[At]) -> bool {
    chosen.iter().any(|at| {
        let page = &book.pages[at.0];
        def(&book.pages, *at).what == What::Field && SAVED.iter().any(|sign| page.text.contains(sign))
    })
}

pub fn rename(ask: &Ask, how: &Rename) -> Result<String, No> {
    let (_, name) = split_name(ask.name);
    let to = how.to.trim();
    let how = &Rename { to, ..*how };
    if !is_word(name) || !is_word(to) {
        let bad = if is_word(name) { to } else { name };
        return Err(No::new(format!("{bad} is no name"), "letters, digits and _, and no digit first"));
    }
    if name == to {
        return Err(No::new("the new name is the old one", ""));
    }
    let book = Book::open(ask.home, ask.root, name);
    // After a rename, the places that were not sure are named one by one.
    let late =
        !how.also.is_empty() && pick(&book, ask).is_err() && !Book::open(ask.home, ask.root, to).defs().is_empty();
    let chosen = if late { Vec::new() } else { choose(&book, ask, how)? };
    let mut plan = plan(&book, &chosen, how);
    let (mut mentions, mut changes) = with_mentions(&book, &mut plan, how);
    if late {
        mentions.clear();
        plan.unsure.clear();
        plan.others = 0;
    }
    let mut readers = Readers::default();
    if !ask.yes && !late {
        let hits = clashes(&book, &chosen, &plan, to, &mut readers);
        if !hits.is_empty() {
            return Err(No::new(
                format!("{to} already stands for something there, nothing was changed:\n{}", shown(&hits)),
                "take another name, or --yes",
            ));
        }
    }
    let mut said = Vec::new();
    let mut moves = Vec::new();
    let mut places = 0;
    for change in &changes {
        said.push(format!("  {}", change.path));
        places += 1;
    }
    for (at, edits) in &plan.edits {
        let page = &book.pages[*at];
        let after = edited(&page.text, edits);
        if !ask.yes && readers.errors(page.lang, &after) > page.errors {
            return Err(No::new(
                format!("{} would not be valid {} any more with {to}, nothing was changed", page.path, page.lang),
                "take another name, or --yes",
            ));
        }
        said.push(lines_of(&page.path, &page.text, edits));
        places += edits.len();
        let before = Some(page.text.clone());
        match moved(&book, &chosen, page, to) {
            Some(path) => {
                moves.push(format!("  {} is now {path}", page.path));
                changes.push(Change { path: page.path.clone(), before, after: None });
                changes.push(Change { path, before: None, after: Some(after) });
            }
            None => changes.push(Change { path: page.path.clone(), before, after: Some(after) }),
        }
    }
    if changes.is_empty() {
        return Err(No::new(format!("no place of {name} fits"), format!("wisply code {name}")));
    }
    if !how.dry {
        commit(ask.home, ask.root, &format!("rename {} to {to}", ask.name), &changes)?;
    }
    let word = if how.dry { "would rename" } else { "renamed" };
    let (sum, files) = (many(places, "place", "places"), many(said.len(), "file", "files"));
    let mut out = vec![format!("{word} {} to {to}: {sum} in {files}", ask.name)];
    out.extend(said);
    out.extend(moves);
    if !plan.unsure.is_empty() {
        let first: Vec<&str> = plan.unsure.iter().take(3).map(|l| l.place.as_str()).collect();
        out.push(format!("not sure, not changed (change them with --also {}):", first.join(",")));
        out.push(shown(&plan.unsure));
    }
    if !mentions.is_empty() {
        out.push(format!(
            "{} in comments, texts and other files, not changed:",
            many(mentions.len(), "place", "places")
        ));
        out.push(shown(&mentions));
    }
    if plan.others > 0 {
        out.push(format!("{} of {name} mean something else", many(plan.others, "place", "places")));
    }
    if is_saved(&book, &chosen) {
        out.push(format!(
            "saved data still calls it {name}: keep that name for reading, like serde(alias = \"{name}\")"
        ));
    }
    if !how.dry {
        out.push("take it back: wisply refactor undo".to_string());
    }
    Ok(out.join("\n"))
}
