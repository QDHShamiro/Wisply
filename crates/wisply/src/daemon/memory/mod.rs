pub mod bench;
mod blind;
mod board;
pub mod chain;
pub mod chat;
pub mod coach;
mod coach_read;
pub(crate) mod code;
mod cold;
mod compare;
mod early;
pub mod embed;
mod first;
mod folder;
mod group;
mod growth;
pub(in crate::daemon) mod handoff;
mod heard;
mod hook;
pub mod index;
pub(super) mod insight;
mod keep;
pub mod learn;
mod learner;
mod ledger;
mod list;
mod listview;
mod looks;
mod maps;
mod named;
mod pins;
mod places;
mod projects;
mod pyramid;
pub mod rerank;
pub(super) mod room;
mod seen;
pub(super) mod smart;
mod stale;
mod status;
mod tidy;
pub mod warn;
mod watch;
mod wiki;

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::time::Duration;

use wisply_core::{Call, Fail};
use wisply_memory::{
    DbResult, Hit, Note, Store, Todo, date, day, mentions, oneline, project_of, short, snippet, terms, words,
};

pub use embed::{OWN_HINT, Search, search_mode};
use keep::{TITLE_MAX, keep, remember, save_note};

use super::Daemon;
use super::ctx::Ctx;
use super::web::number;

const RECALL_MAX: usize = 6;
const LINE: usize = 100;
const BODY_LINE: usize = 56;
const TODO_HITS: usize = 2;
const RECALL_COST: usize = 150;
/// The best hit is shown whole up to this many characters, so a short answer needs no second `recall <id>`.
const TOP_WHOLE: usize = 480;
/// So many notes `recall <id> <id> ...` opens at once, and so many digits a bare number of them has.
const IDS_MOST: usize = 12;
const ID_DIGITS: usize = 3;
const SESSION_CHARS: usize = 8;
const FILES_SHOWN: usize = 8;
const TASK_SHORT: usize = 80;
const NEAR_CHARS: usize = 60;
const LONG_TODOS: usize = 15;
const DIGEST_PER_LIST: usize = 5;
const QUERY_BUDGET: Duration = Duration::from_secs(4);

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    match c.name.as_str() {
        "recall" => recall(d, ctx, c),
        "remember" => remember(d, ctx, c),
        "forget" => forget(d, c),
        "pins" => pins::pins(d, ctx, c),
        "group" => group::group(d, c),
        "heard" => heard::command(d, c),
        "todo" => list::todo(d, ctx, c),
        "bug" => list::bug(d, ctx, c),
        "list" => list::list(d, ctx, c),
        "hook" => hook::hook(d, ctx, c),
        "suggest" => hook::suggest(d, ctx, c),
        "memory" => status::memory(d, ctx, c),
        "wiki" => wiki::wiki(d, c),
        "board" => board::board(d, ctx, c),
        "insight" => insight::run(d, c),
        "graph" => looks::run(d, c),
        "pyramid" => pyramid::pyramid(d, ctx, c),
        "example" => pyramid::example(d, ctx, c),
        name => Err(super::route::later(name)),
    }
}

fn with_store<T>(d: &Daemon, f: impl FnOnce(&mut Store) -> DbResult<T>) -> Result<T, Fail> {
    STORE.with(|cell| {
        let mut slot = cell.borrow_mut();
        if slot.is_none() {
            *slot = Some(Store::open(&d.home).map_err(|e| Fail::new(format!("cannot open memory.db ({e})")))?);
        }
        let Some(store) = slot.as_mut() else { return Err(Fail::new("memory.db is not open")) };
        f(store).map_err(|e| Fail::new(format!("memory.db: {e}")))
    })
}

fn project(ctx: &Ctx, c: &Call) -> String {
    if c.on("global") {
        return String::new();
    }
    match c.val("project").filter(|p| !p.is_empty()) {
        Some(p) => p.to_string(),
        None => project_of(&ctx.cwd),
    }
}

pub(super) fn is_ident(text: &str) -> bool {
    let digits = text.trim().trim_start_matches('#');
    !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) && text.trim().matches('#').count() <= 1
}

fn ident(text: &str) -> Result<i64, Fail> {
    let fail = || Fail::hint(format!("'{text}' is not a note or to-do number"), "the number after # in recall or todo");
    if !is_ident(text) {
        return Err(fail());
    }
    text.trim().trim_start_matches('#').parse().map_err(|_| fail())
}

/// Several note numbers in one call. Short bare numbers are words of a question ("29 12"), not notes.
fn idents(text: &str) -> Option<Vec<i64>> {
    let parts: Vec<&str> = text.split([' ', ',']).filter(|p| !p.is_empty()).collect();
    let number = |p: &&str| is_ident(p) && (p.starts_with('#') || p.len() >= ID_DIGITS);
    if !(2..=IDS_MOST).contains(&parts.len()) || !parts.iter().all(number) {
        return None;
    }
    let mut ids: Vec<i64> = Vec::new();
    for p in parts {
        let id = ident(p).ok()?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Some(ids)
}

fn whole(n: &Note) -> bool {
    n.kind != "session" && n.title.chars().count() + n.body.chars().count() <= TOP_WHOLE
}

fn line(n: &Note, other: bool, want: &[String], groups: &[String], all: bool) -> String {
    let body = if n.body.is_empty() || n.kind == "session" {
        String::new()
    } else if all {
        oneline(&n.body, TOP_WHOLE)
    } else {
        snippet(&n.body, &n.title, want, BODY_LINE)
    };
    let tag = match n.source.as_str() {
        "vault" => " (vault)",
        "claude" => " (claude memory)",
        _ => "",
    };
    let place = if other && !n.project.is_empty() { format!(" [{}]", n.project) } else { String::new() };
    let sets = if groups.is_empty() { String::new() } else { format!(" {{{}}}", groups.join(",")) };
    let title = oneline(&n.title, if all { TOP_WHOLE } else { LINE });
    let lower = body.to_lowercase();
    let stem = title.trim_end_matches('…').to_lowercase();
    let title = if all && !body.is_empty() && lower.starts_with(&stem) { body.clone() } else { title };
    let mut out = format!("#{} {} {}{place}{sets}{tag}: {title}", n.id, day(n.updated), n.kind);
    if !body.is_empty() && !out.to_lowercase().contains(&lower) {
        out.push_str(&format!(" | {body}"));
    }
    let full = (n.title.chars().count() + n.body.chars().count()) / 4;
    if !all && full >= RECALL_COST {
        out.push_str(&format!(" ~{}t", short(full)));
    }
    out
}

/// A long note takes its title from the start of its text, so the text alone says both.
fn title_and_body(n: &Note) -> String {
    let title = n.title.trim_end_matches('…').trim_end();
    let start = oneline(&n.body, n.title.chars().count() + 2);
    let rest = start.strip_prefix(title);
    if n.body.is_empty() {
        n.title.clone()
    } else if rest.is_some_and(|r| title != n.title || !r.starts_with(char::is_alphanumeric)) {
        n.body.clone()
    } else {
        format!("{}\n{}", n.title, n.body)
    }
}

fn full_note(n: &Note, groups: &[String]) -> String {
    let files = n.path().map(String::from).unwrap_or_else(|| {
        let list: Vec<String> = serde_json::from_str(&n.files).unwrap_or_default();
        list.into_iter().take(FILES_SHOWN).collect::<Vec<_>>().join(", ")
    });
    let session: String = n.session.chars().take(SESSION_CHARS).collect();
    format!(
        "#{} {} {} [{}, {}, {}]\n{}{}{}{}{}",
        n.id,
        date(n.updated),
        n.kind,
        if n.project.is_empty() { "global" } else { &n.project },
        n.source,
        if session.is_empty() { "-" } else { &session },
        title_and_body(n),
        if files.is_empty() { String::new() } else { format!("\nfiles: {files}") },
        if groups.is_empty() { String::new() } else { format!("\ngroups: {}", groups.join(", ")) },
        if n.pinned { "\npinned" } else { "" },
        if n.superseded_by == 0 { String::new() } else { format!("\nreplaced by #{}", n.superseded_by) },
    )
}

fn recall(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let (group, text) = group::split(c, group::Where::Anywhere);
    if text.is_empty() && group.is_none() {
        return Err(Fail::hint(
            "recall needs words or a number",
            "wisply recall \"how did we deploy\" | wisply recall group:<name> \"words\" | wisply recall 42",
        ));
    }
    if group.is_none() && is_ident(&text) {
        return open_note(d, ctx, ident(&text)?);
    }
    if let Some(ids) = idents(&text).filter(|_| group.is_none())
        && let Some(all) = open_notes(d, ctx, &ids)?
    {
        return Ok(all);
    }
    match group {
        Some(raw) => group::recall(d, ctx, c, &raw, &text),
        None => {
            let found = search(d, ctx, c, &text, None)?;
            let kept = (!found.answers()).then(|| crate::archive::recalled(&d.home, &text)).flatten();
            let shown = found.text(&text, "");
            Ok(kept.map_or_else(|| shown.clone(), |kept| format!("{shown}\n{kept}")))
        }
    }
}

fn open_note(d: &Daemon, ctx: &Ctx, id: i64) -> Result<String, Fail> {
    let found = with_store(d, |s| {
        let Some(n) = s.note(id)? else { return Ok(None) };
        s.count_uses(&[id], &ctx.sid, "open")?;
        let groups = s.groups_of(&[id])?.remove(&id).unwrap_or_default();
        Ok(Some(full_note(&n, &groups)))
    })?;
    found.ok_or_else(|| Fail::hint(format!("no note #{id}"), "wisply recall \"<words>\""))
}

/// Every note of the list in full, and which are missing; None when not one of them is there.
fn open_notes(d: &Daemon, ctx: &Ctx, ids: &[i64]) -> Result<Option<String>, Fail> {
    with_store(d, |s| {
        let mut there = Vec::new();
        let mut out = Vec::new();
        for &id in ids {
            let Some(n) = s.note(id)? else {
                out.push(format!("no note #{id}"));
                continue;
            };
            let groups = s.groups_of(&[id])?.remove(&id).unwrap_or_default();
            out.push(full_note(&n, &groups));
            there.push(id);
        }
        if there.is_empty() {
            return Ok(None);
        }
        s.count_uses(&there, &ctx.sid, "open")?;
        Ok(Some(out.join("\n\n")))
    })
}

/// One search: the notes found, the to-dos that name the words, and the groups each note is in.
struct Found {
    hits: Vec<Hit>,
    todos: Vec<Todo>,
    groups: HashMap<i64, Vec<String>>,
    /// The project of the folder, so notes of other projects say theirs; empty inside a group.
    here: String,
    /// Why only words were used (no meaning search), empty when both ran.
    why: String,
    /// The group searched, so its name is not repeated on every line.
    inside: Option<String>,
}

impl Found {
    fn answers(&self) -> bool {
        !self.todos.is_empty() || fits(&self.hits)
    }

    fn text(&self, words: &str, said: &str) -> String {
        let why = if self.why.is_empty() { String::new() } else { format!("words only, {}", self.why) };
        let note: Vec<&str> = [said, why.as_str()].into_iter().filter(|x| !x.is_empty()).collect();
        shown(self, words, &note.join("; "))
    }
}

/// Searches every note, or only the members of one group (`only` = its name and note numbers).
fn search(d: &Daemon, ctx: &Ctx, c: &Call, text: &str, only: Option<(&str, &HashSet<i64>)>) -> Result<Found, Fail> {
    let here = if only.is_some() { String::new() } else { project(ctx, c) };
    let limit = number(c, "max")?.filter(|n| *n > 0).map_or(RECALL_MAX, |n| usize::try_from(n).unwrap_or(RECALL_MAX));
    let scope = if c.on("all") { "" } else { here.as_str() };
    let find = |s: &mut Store, vec: Option<&[f32]>| {
        let only = only.map(|(_, ids)| ids);
        if c.on("all") {
            s.search_every(text, scope, limit, vec, 0.0, only)
        } else {
            s.search_in(text, scope, limit, vec, 0.0, only)
        }
    };
    let mut hits = with_store(d, |s| find(s, None))?;
    let mut why = String::new();
    if !sure(&hits, SURE) {
        match embed::ask(&d.home, text, QUERY_BUDGET) {
            Ok(v) => hits = with_store(d, |s| find(s, Some(&v)))?,
            Err(e) => why = e,
        }
    }
    let (groups, mut todos) = with_store(d, |s| {
        let ids: Vec<i64> = hits.iter().map(|h| h.note.id).collect();
        if fits(&hits) {
            s.count_uses(&ids, &ctx.sid, "search")?;
        }
        Ok((s.groups_of(&ids)?, todo_hits(s, text)?))
    })?;
    rerank::resort(&d.home, text, &mut hits);
    let inside = only.map(|(name, _)| name.to_string());
    if let Some(name) = &inside {
        todos.retain(|t| wisply_memory::group_name(&t.project) == *name);
    }
    Ok(Found { hits, todos, groups, here, why, inside })
}

pub(in crate::daemon) fn recall_in(s: &mut Store, text: &str) -> DbResult<(String, Option<String>)> {
    let hits = s.search(text, "", RECALL_MAX, None, 0.0)?;
    let first = hits.first().map(|h| full_note(&h.note, &[]));
    let found = Found {
        hits,
        todos: Vec::new(),
        groups: HashMap::new(),
        here: String::new(),
        why: String::new(),
        inside: None,
    };
    Ok((found.text(text, ""), first))
}

/// A note that answers less of the question than this was never the right one on the memory bench: none of 169 right
/// answers is lost, and more than half of the questions without an answer get none.
const FITS: f64 = 0.3;

fn fits(hits: &[Hit]) -> bool {
    hits.iter().any(|h| h.cover >= FITS)
}

/// From here the words alone answer: the model that finds by meaning takes most of the time of a search. Of 3,910
/// written questions 48 % need no model with this, and 83.8 % instead of 84.6 % have the right note in the first three.
const SURE: f64 = 0.7;

fn sure(hits: &[Hit], from: f64) -> bool {
    hits.first().is_some_and(|h| h.cover >= from)
}

fn shown(f: &Found, text: &str, note: &str) -> String {
    if f.todos.is_empty() && !fits(&f.hits) {
        let place = f.inside.as_ref().map_or(String::new(), |g| format!(" in group {g}"));
        let tail = if note.is_empty() { String::new() } else { format!(" ({note})") };
        let near = f.hits.first().map_or(String::new(), |h| {
            format!("; closest, but hardly fits: #{} {}", h.note.id, oneline(&h.note.title, NEAR_CHARS))
        });
        return format!("nothing remembered about \"{text}\"{place}{near}{tail}");
    }
    let want = terms(text);
    let mut lines: Vec<String> = f.todos.iter().map(|t| format!("to-do {}", todo_line(t, true))).collect();
    for (i, h) in f.hits.iter().enumerate() {
        let other = !f.here.is_empty() && h.note.project != f.here;
        let sets: Vec<String> =
            f.groups.get(&h.note.id).into_iter().flatten().filter(|g| f.inside.as_ref() != Some(*g)).cloned().collect();
        lines.push(line(&h.note, other, &want, &sets, i == 0 && whole(&h.note)));
    }
    let tail = if note.is_empty() { String::new() } else { format!("; {note}") };
    format!("{}\n(recall <id> <id> = full notes, ~Nt = size{tail})", lines.join("\n"))
}

fn todo_hits(s: &Store, text: &str) -> DbResult<Vec<Todo>> {
    let raw = words(text);
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    let all = s.todos(None, true)?;
    Ok(all.into_iter().filter(|t| mentions(&format!("{} {}", t.task, t.note), &raw)).take(TODO_HITS).collect())
}

fn first_sentence(text: &str) -> &str {
    let mut prev = ' ';
    for (i, ch) in text.char_indices() {
        if ch.is_whitespace() && matches!(prev, '.' | '!' | '?') {
            return &text[..i];
        }
        prev = ch;
    }
    text
}

fn forget(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let Some(first) = c.pos.first() else { return Err(Fail::hint("forget needs a note number", "wisply forget 42")) };
    let id = ident(first)?;
    match with_store(d, |s| s.forget(id))? {
        Err(msg) => Err(Fail::new(msg)),
        Ok(0) => Ok(format!("no note #{id}")),
        Ok(_) => Ok(format!("forgot #{id}")),
    }
}

fn todo_line(t: &Todo, short: bool) -> String {
    let last = t.note.trim().split('\n').next_back().unwrap_or("");
    let doing = if t.status == "doing" { "[doing] " } else { "" };
    let note = if last.is_empty() || short { String::new() } else { format!(" ({})", oneline(last, TASK_SHORT)) };
    format!("#{} {doing}{}{note}", t.id, oneline(&t.task, if short { TASK_SHORT } else { LINE }))
}

fn todo_list(rows: &[Todo], short: bool) -> String {
    let mut out = Vec::new();
    let mut last: Option<&str> = None;
    for t in rows {
        if last != Some(t.list.as_str()) {
            out.push(format!("{}:", if t.list.is_empty() { "to-dos" } else { &t.list }));
            last = Some(t.list.as_str());
        }
        out.push(format!("  {}", todo_line(t, short)));
    }
    if !short && (out.iter().any(|l| l.contains('…')) || rows.iter().any(|t| t.note.trim().contains('\n'))) {
        out.push("(wisply todo <id> shows one in full)".into());
    }
    out.join("\n")
}

fn todo_digest(rows: &[Todo]) -> String {
    let mut out = Vec::new();
    let mut rest = rows;
    while let Some(first) = rest.first() {
        let name = first.list.as_str();
        let n = rest.iter().take_while(|t| t.list == name).count();
        let (group, tail) = rest.split_at(n);
        rest = tail;
        let keep = if name.is_empty() { n } else { DIGEST_PER_LIST };
        out.push(format!("{}:", if name.is_empty() { "to-dos" } else { name }));
        out.extend(group.iter().take(keep).map(|t| format!("  {}", todo_line(t, true))));
        if n > keep {
            out.push(format!("  +{} more: wisply todo list {name}", n - keep));
        }
    }
    out.push("(wisply todo <id> shows one in full, --full lists every line)".into());
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_best_short_hit_is_shown_whole_so_no_second_recall_is_needed() {
        let text = "CraftShop: SQLite statt MySQL, weil der Server klein ist und kein eigener DB-Dienst laufen soll. \
                    MySQL erst ab 200 gleichzeitigen Spielern.";
        let n = Note { id: 1, kind: "decision".into(), title: oneline(text, 90), body: text.into(), ..Note::default() };
        assert!(whole(&n));
        let all = line(&n, false, &[], &[], true);
        assert!(
            all.ends_with("ab 200 gleichzeitigen Spielern.") && !all.contains('…') && !all.contains(" | "),
            "{all}"
        );
        assert!(line(&n, false, &[], &[], false).contains('…'));
        let long = Note { body: "x ".repeat(400), ..n.clone() };
        assert!(!whole(&long));
        let session = Note { kind: "session".into(), ..n };
        assert!(!whole(&session));
    }

    #[test]
    fn notes_that_hardly_fit_are_named_in_one_line_and_never_listed() {
        let hit = |id: i64, title: &str, cover: f64| Hit {
            note: Note { id, kind: "fact".into(), title: title.into(), ..Note::default() },
            score: 0.1,
            sim: None,
            cover,
        };
        let found = |hits: Vec<Hit>| Found {
            hits,
            todos: Vec::new(),
            groups: HashMap::new(),
            here: String::new(),
            why: String::new(),
            inside: None,
        };
        let far = found(vec![hit(111, "Anti-ESP overhaul", 0.2), hit(60, "rustfmt before a release", 0.1)]);
        assert_eq!(
            far.text("coupon limit", ""),
            "nothing remembered about \"coupon limit\"; closest, but hardly fits: #111 Anti-ESP overhaul"
        );
        let near = found(vec![hit(111, "Anti-ESP overhaul", 0.2), hit(7, "Coupon limit is 30 percent", 0.9)]);
        let text = near.text("coupon limit", "");
        assert!(text.contains("#7 ") && text.contains("#111 "), "{text}");
        assert_eq!(found(Vec::new()).text("coupon limit", ""), "nothing remembered about \"coupon limit\"");
    }

    #[test]
    fn a_full_note_says_its_first_sentence_once() {
        let note = |title: &str, body: &str| Note { title: title.into(), body: body.into(), ..Note::default() };
        let long = "Prices are kept in cents as a long, never as a double. ".repeat(6);
        assert_eq!(title_and_body(&note("Brave only.", "Brave only. Never Chrome.")), "Brave only. Never Chrome.");
        assert_eq!(title_and_body(&note(&oneline(&long, 90), &long)), long);
        assert_eq!(title_and_body(&note("one two…", "one\n  two three")), "one\n  two three");
        assert_eq!(title_and_body(&note("Port", "The server listens on 8787.")), "Port\nThe server listens on 8787.");
        assert_eq!(title_and_body(&note("Port", "Portland is a city.")), "Port\nPortland is a city.");
        assert_eq!(title_and_body(&note("Only a title", "")), "Only a title");
        let full = full_note(&note("Brave only.", "Brave only. Never Chrome."), &["browser".into()]);
        assert!(full.ends_with("]\nBrave only. Never Chrome.\ngroups: browser"), "{full}");
    }

    #[test]
    fn numbers_sentences_and_lines_read_like_2x() {
        assert_eq!(ident("#42").ok(), Some(42));
        assert_eq!(ident(" 7 ").ok(), Some(7));
        assert_eq!(idents("29271 #7, 29271,28808"), Some(vec![29271, 7, 28808]));
        assert!(idents("29271").is_none() && idents("29 12 2026").is_none() && idents("port 8787 8788").is_none());
        assert!(ident("4a").is_err() && ident("##4").is_err() && ident("").is_err());
        assert_eq!(first_sentence("Brave only. Never Chrome!"), "Brave only.");
        assert_eq!(first_sentence("no stop here"), "no stop here");
        let n = Note {
            id: 3,
            kind: "fact".into(),
            title: "Deploy with ship.sh".into(),
            body: "ship.sh does it all\nsecond line".into(),
            project: "web".into(),
            source: "vault".into(),
            updated: 0.0,
            ..Note::default()
        };
        let shown = line(&n, true, &[], &[], false);
        assert!(shown.starts_with("#3 ") && shown.contains(" fact [web] (vault): Deploy with ship.sh"), "{shown}");
        assert!(shown.ends_with(" | ship.sh does it all"), "{shown}");
        assert!(line(&n, true, &[], &[], true).ends_with(" | ship.sh does it all second line"));
        let t = Todo {
            id: 5,
            task: "ship it".into(),
            status: "doing".into(),
            note: "a\n10-30 12:00 halfway".into(),
            ..Todo::default()
        };
        assert_eq!(todo_line(&t, false), "#5 [doing] ship it (10-30 12:00 halfway)");
        assert_eq!(todo_line(&t, true), "#5 [doing] ship it");
        let rows = vec![Todo { list: String::new(), ..t.clone() }, Todo { id: 6, list: "release".into(), ..t }];
        let list = todo_list(&rows, false);
        assert!(list.starts_with("to-dos:\n  #5 ") && list.contains("\nrelease:\n  #6 "));
        let mut many: Vec<Todo> = (0..3).map(|i| Todo { id: i, task: "loose".into(), ..Todo::default() }).collect();
        many.extend((10..18).map(|i| Todo {
            id: i,
            list: "big".into(),
            task: "x".into(),
            note: "n".into(),
            ..Todo::default()
        }));
        let digest = todo_digest(&many);
        assert!(digest.starts_with("to-dos:\n  #0 loose\n  #1 loose\n  #2 loose\nbig:\n  #10 x\n"), "{digest}");
        assert!(digest.contains("  #14 x\n  +3 more: wisply todo list big\n") && !digest.contains("#15"), "{digest}");
        assert!(!digest.contains("(n)"), "{digest}");
    }
}
