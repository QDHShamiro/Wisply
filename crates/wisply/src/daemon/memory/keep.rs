use std::thread;
use std::time::Duration;

use wisply_core::{Call, Fail};
use wisply_memory::{Kept, NewNote, Note, Store, note_hash, oneline, scrub};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::{embed, first_sentence, group, ident, project, with_store};

pub(super) const TITLE_MAX: usize = 160;
const EMBED_BUDGET: Duration = Duration::from_secs(10);
const CLASH_LINE: usize = 90;

fn clash_lines(found: &[Note]) -> String {
    found
        .iter()
        .map(|n| format!("  #{} {} {}", n.id, n.kind, oneline(&n.title, CLASH_LINE)))
        .collect::<Vec<_>>()
        .join("\n")
}

fn split(text: &str) -> (String, &str) {
    let first = first_sentence(text);
    let title = if first.chars().count() <= TITLE_MAX { first.to_string() } else { oneline(text, TITLE_MAX) };
    let body = if text == title { "" } else { text };
    (title, body)
}

pub(super) fn remember(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let (group, said) = group::split(c, group::Where::Lead);
    let text = scrub(&said);
    if text.chars().count() < 4 {
        return Err(Fail::hint("what should Wisply remember?", "wisply remember \"Brave is the only browser\""));
    }
    let kind = c.val("kind").filter(|k| !k.is_empty()).unwrap_or("fact");
    let here = project(ctx, c);
    let old = checked(d, c, &here, kind, &text)?;
    let kept = keep(d, ctx, text, kind, &here)?;
    let id = kept.id();
    let groups = wisply_memory::group_names(group.as_deref().unwrap_or(""));
    if !groups.is_empty() {
        with_store(d, |s| s.group_add(&[id], &groups, wisply_memory::BY_USER))?;
    }
    let place = if groups.is_empty() { String::new() } else { format!(" in {}", groups.join(", ")) };
    let out = match kept {
        Kept::New(_) => format!("remembered #{id}{place} (wisply forget {id} undoes it)"),
        Kept::Same(_) => format!("already remembered #{id}{place}"),
    };
    Ok(out + &settled(d, c, old, id)?)
}

/// The note `--replace` names, after checking it can go; without it, stops when similar notes exist
/// (unless `--also`).
fn checked(d: &Daemon, c: &Call, here: &str, kind: &str, text: &str) -> Result<Option<i64>, Fail> {
    if let Some(old) = c.val("replace").map(ident).transpose()? {
        let n = with_store(d, |s| s.note(old))?.ok_or_else(|| Fail::new(format!("no note #{old} to replace")))?;
        return match n.path() {
            Some(path) => Err(Fail::new(format!("#{old} is the file {path}: edit or delete the file itself"))),
            None => Ok(Some(old)),
        };
    }
    if c.on("also") {
        return Ok(None);
    }
    let (title, body) = split(text);
    let same = note_hash(&title, body);
    // The same text is no clash: it is kept once.
    let found: Vec<Note> = with_store(d, |s| s.clashes(here, kind, &title))?
        .into_iter()
        .filter(|n| note_hash(&n.title, &n.body) != same)
        .collect();
    match found.first() {
        Some(first) => Err(Fail::hint(
            format!("not saved, similar notes exist:\n{}", clash_lines(&found)),
            format!("the same command with --replace #{} (retires it) or --also (keeps both)", first.id),
        )),
        None => Ok(None),
    }
}

/// Retires the replaced note and pins the new one when asked; says what happened.
fn settled(d: &Daemon, c: &Call, old: Option<i64>, id: i64) -> Result<String, Fail> {
    let mut out = String::new();
    if let Some(old) = old.filter(|old| *old != id) {
        match with_store(d, |s| s.supersede(old, id))? {
            Ok(_) => out.push_str(&format!("; #{old} is replaced")),
            Err(why) => out.push_str(&format!("; #{old} stays ({why})")),
        }
    }
    if c.on("pin") {
        match with_store(d, |s| s.pin(id, true))? {
            Ok(_) => out.push_str("; pinned"),
            Err(why) => out.push_str(&format!("; not pinned ({why})")),
        }
    }
    Ok(out)
}

/// Keeps a note the user said, once per project, and embeds it in the background.
pub(super) fn keep(d: &Daemon, ctx: &Ctx, text: String, kind: &str, here: &str) -> Result<Kept, Fail> {
    let (title, body) = split(&text);
    let new = NewNote { project: here, kind, title: &title, body, source: "user", session: &ctx.sid };
    let kept = with_store(d, |s| s.add_unique(&new))?.ok_or_else(|| Fail::new("nothing to remember"))?;
    if let Kept::New(id) = kept {
        embed_later(d, id, text);
    }
    Ok(kept)
}

/// Saves a note and embeds `text` for it in the background.
pub(super) fn save_note(d: &Daemon, new: &NewNote, text: String) -> Result<i64, Fail> {
    let id = with_store(d, |s| s.add_note(new))?.ok_or_else(|| Fail::new("nothing to remember"))?;
    embed_later(d, id, text);
    Ok(id)
}

fn embed_later(d: &Daemon, id: i64, text: String) {
    let home = d.home.clone();
    let _ = thread::Builder::new().name("embed".into()).spawn(move || {
        if let Ok((mut vecs, by)) = embed::notes(&home, std::slice::from_ref(&text), EMBED_BUDGET)
            && let Some(v) = vecs.pop()
            && let Ok(mut s) = Store::open(&home)
            && embed::settle(&home, &mut s).is_ok_and(|same| same)
            && s.read_by().is_ok_and(|was| was == Some(by))
        {
            let _ = s.save_vecs(&[(id, v)]);
        }
    });
}
