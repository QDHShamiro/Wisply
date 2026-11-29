//! Memory groups: `recall group:<name> "words"` searches one group, `wisply group` lists and fills them.
//! A note can sit in several groups; the folder (project) a note was saved in counts as one too.

use wisply_core::{Call, Fail};
use wisply_memory::{BY_USER, GroupCount, Note, closest_group, day, group_name, group_names, oneline};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::super::web::number;
use super::{LINE, ident, search, with_store};

const PREFIX: &str = "group:";
const LIST_MAX: usize = 20;
const GROUPS_SHOWN: usize = 20;
const MATCH_SHOWN: usize = 5;

/// Where `group:<name>` words count: anywhere (a search), or only before the first other word
/// (a fact to remember, which may well mention `group:` in its text).
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Where {
    Anywhere,
    Lead,
}

/// Takes `group:<name>` (a word of its own or the start of one) and `--group <name>` out of the
/// words. Returns the group as typed (names joined by commas) and the rest as one line.
pub(super) fn split(c: &Call, at: Where) -> (Option<String>, String) {
    let flag = c.val("group").filter(|g| !g.trim().is_empty()).map(String::from);
    let (typed, rest) = split_words(c.pos.iter().flat_map(|p| p.split_whitespace()), at);
    let group = [flag, typed].into_iter().flatten().collect::<Vec<_>>().join(",");
    (Some(group).filter(|g| !g.is_empty()), rest)
}

/// A typed group list: letters, digits, '-', '_' and commas only, so `group:<name>` or
/// `group:` before a sentence stays text.
fn names_only(raw: &str) -> bool {
    !raw.is_empty() && raw.chars().all(|ch| ch.is_alphanumeric() || matches!(ch, '-' | '_' | ','))
}

/// The `group:<name>` words out of a line of words (see `split`).
pub(super) fn split_words<'a>(all: impl Iterator<Item = &'a str>, at: Where) -> (Option<String>, String) {
    let mut names: Vec<String> = Vec::new();
    let mut rest: Vec<&str> = Vec::new();
    let mut words = all.peekable();
    while let Some(w) = words.next() {
        let open = at == Where::Anywhere || rest.is_empty();
        let tail = w.get(..PREFIX.len()).filter(|p| open && p.eq_ignore_ascii_case(PREFIX)).map(|_| &w[PREFIX.len()..]);
        match tail {
            Some("") if words.peek().is_some_and(|next| names_only(next)) => {
                names.extend(words.next().map(String::from))
            }
            Some(name) if names_only(name) => names.push(name.to_string()),
            _ => rest.push(w),
        }
    }
    let group = Some(names.join(",")).filter(|g| !g.is_empty());
    (group, rest.join(" "))
}

/// `recall group:<name> ["words"]`: a misspelled or unknown name takes the closest group; with no
/// hit inside the group (or no such group) it searches every note and each line names its groups.
pub(super) fn recall(d: &Daemon, ctx: &Ctx, c: &Call, raw: &str, text: &str) -> Result<String, Fail> {
    let Some((name, fixed)) = resolve(d, raw)? else {
        if text.is_empty() {
            return Ok(format!("no group \"{raw}\"\n{}", listing(&with_store(d, |s| s.groups())?)));
        }
        let said = format!("no group \"{raw}\", searched everywhere");
        return Ok(search(d, ctx, c, text, None)?.text(text, &said));
    };
    if text.is_empty() {
        return members(d, c, &name, &fixed);
    }
    let ids = with_store(d, |s| s.group_members(&name))?;
    let inside = search(d, ctx, c, text, Some((&name, &ids)))?;
    if !inside.hits.is_empty() {
        return Ok(inside.text(text, &fixed));
    }
    let said = [fixed.as_str(), &format!("nothing in group {name}, searched everywhere")]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join("; ");
    Ok(search(d, ctx, c, text, None)?.text(text, &said))
}

/// The group a typed name means (exact, else the closest), with a note when it was not exact.
pub(super) fn resolve(d: &Daemon, raw: &str) -> Result<Option<(String, String)>, Fail> {
    let typed = group_names(raw).into_iter().next().unwrap_or_default();
    if typed.is_empty() {
        return Ok(None);
    }
    let found = with_store(d, |s| s.group_resolve(&typed))?;
    Ok(found.map(|name| {
        let fixed = if name == typed { String::new() } else { format!("group {typed} -> {name}") };
        (name, fixed)
    }))
}

/// `board group <id> <name> [--drop]` from the note page: puts the note in a group or takes it out.
pub(super) fn board(d: &Daemon, c: &Call) -> Result<serde_json::Value, Fail> {
    let usage = "wisply board group <note id> <group> [--drop]";
    let id = c.pos.get(1).map(|p| ident(p)).transpose()?.ok_or_else(|| Fail::hint("which note?", usage))?;
    let name = group_name(c.pos.get(2).map_or("", String::as_str));
    if name.is_empty() {
        return Err(Fail::hint("which group? letters, digits, - and _", usage));
    }
    let groups = with_store(d, |s| {
        if c.on("drop") {
            s.group_drop(&[id], &name)?;
        } else {
            s.group_add(&[id], std::slice::from_ref(&name), BY_USER)?;
        }
        Ok(s.groups_of(&[id])?.remove(&id).unwrap_or_default())
    })?;
    Ok(serde_json::json!({"id": id, "groups": groups}))
}

/// The newest notes of one group, titles only.
fn members(d: &Daemon, c: &Call, name: &str, said: &str) -> Result<String, Fail> {
    let max = number(c, "max")?.filter(|n| *n > 0).map_or(LIST_MAX, |n| usize::try_from(n).unwrap_or(LIST_MAX));
    let (total, notes) = with_store(d, |s| s.group_notes(name, max))?;
    let fixed = if said.is_empty() { String::new() } else { format!(" ({said})") };
    let more = if total > notes.len() { format!(", newest {}", notes.len()) } else { String::new() };
    let mut lines = vec![format!("group {name}: {}{more}{fixed}", notes_word(total))];
    lines.extend(notes.iter().map(title_line));
    lines.push(format!("(recall group:{name} \"words\" searches them, recall <id> = full note)"));
    Ok(lines.join("\n"))
}

fn notes_word(n: usize) -> String {
    if n == 1 { "1 note".into() } else { format!("{n} notes") }
}

fn title_line(n: &Note) -> String {
    format!("#{} {} {}: {}", n.id, day(n.updated), n.kind, oneline(&n.title, LINE))
}

fn listing(all: &[GroupCount]) -> String {
    if all.is_empty() {
        return "no groups yet (wisply group <name> <ids> | --match \"words\" sorts notes in)".into();
    }
    let folders = all.iter().filter(|g| g.folder).count();
    let of_them = if folders > 0 { format!(", {folders} of them project folders") } else { String::new() };
    let mut lines = vec![format!("{} groups{of_them} (recall group:<name> \"words\" searches one):", all.len())];
    lines.extend(all.iter().take(GROUPS_SHOWN).map(|g| {
        let folder = if g.folder { " (folder)" } else { "" };
        format!("  {} {}{folder}", g.name, g.notes)
    }));
    if all.len() > GROUPS_SHOWN {
        lines.push(format!("  +{} more", all.len() - GROUPS_SHOWN));
    }
    lines.join("\n")
}

/// `wisply group` lists the groups; `wisply group <name>` lists one; `<name> <ids>` or
/// `<name> --match "words"` sorts notes in; `--drop` takes them out again.
pub(super) fn group(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let Some(raw) = c.pos.first() else {
        return Ok(listing(&with_store(d, |s| s.groups())?));
    };
    let name = group_name(raw);
    if name.is_empty() {
        return Err(Fail::hint(
            format!("'{raw}' is no group name"),
            "letters, digits, - and _, e.g. wisply group unstable 12 13",
        ));
    }
    let ids = chosen(d, c)?;
    if let Some(words) = c.val("match").filter(|_| ids.is_empty()) {
        return Ok(format!("no note has every word of \"{words}\", nothing sorted into {name}"));
    }
    if ids.is_empty() {
        if c.on("drop") {
            return Err(Fail::hint("which notes should leave the group?", "wisply group <name> --drop 12 13"));
        }
        return match resolve(d, &name)? {
            Some((found, fixed)) => members(d, c, &found, &fixed),
            None => Ok(format!("no group \"{raw}\"\n{}", listing(&with_store(d, |s| s.groups())?))),
        };
    }
    if c.on("drop") {
        let gone = with_store(d, |s| s.group_drop(&ids, &name))?;
        return Ok(format!("took {} out of group {name}", notes_word(gone)));
    }
    sort_in(d, c, &name, &ids)
}

/// The note numbers after the name, or the notes that hold every word of `--match`.
fn chosen(d: &Daemon, c: &Call) -> Result<Vec<i64>, Fail> {
    if let Some(words) = c.val("match").filter(|w| !w.trim().is_empty()) {
        return with_store(d, |s| s.notes_with(words));
    }
    c.pos[1..].iter().flat_map(|p| p.split([',', ' '])).filter(|p| !p.trim().is_empty()).map(ident).collect()
}

fn sort_in(d: &Daemon, c: &Call, name: &str, ids: &[i64]) -> Result<String, Fail> {
    let (added, total, near, titles) = with_store(d, |s| {
        let before = s.groups()?;
        let near = closest_group(name, &before).filter(|g| g != name && !before.iter().any(|b| b.name == name));
        let added = s.group_add(ids, &[name.to_string()], BY_USER)?;
        let (total, _) = s.group_notes(name, 0)?;
        let mut titles = Vec::new();
        for id in ids.iter().take(MATCH_SHOWN) {
            titles.extend(s.note(*id)?.map(|n| format!("#{} {}", n.id, oneline(&n.title, LINE / 2))));
        }
        Ok((added, total, near, titles))
    })?;
    let hint = near.map_or(String::new(), |g| format!(" (new group; did you mean {g}?)"));
    let mut out = format!("added {} to group {name}, it has {total} now{hint}", notes_word(added));
    if c.val("match").is_some() {
        out.push_str(&format!("\nmatched {}: {}", ids.len(), titles.join(" | ")));
        if ids.len() > MATCH_SHOWN {
            out.push_str(&format!(" | +{} more", ids.len() - MATCH_SHOWN));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn call(pos: &[&str], group: Option<&str>) -> Call {
        let mut c = Call { name: "recall".into(), pos: pos.iter().map(|p| p.to_string()).collect(), ..Call::default() };
        if let Some(g) = group {
            c.flags.insert("group".into(), wisply_core::Flag::Val(g.into()));
        }
        c
    }

    fn any(pos: &[&str], group: Option<&str>) -> (Option<String>, String) {
        split(&call(pos, group), Where::Anywhere)
    }

    fn lead(pos: &[&str]) -> (Option<String>, String) {
        split(&call(pos, None), Where::Lead)
    }

    #[test]
    fn the_group_comes_out_of_the_words_in_every_spelling() {
        assert_eq!(any(&["group:unstable", "who died"], None), (Some("unstable".into()), "who died".into()));
        assert_eq!(any(&["Group:Unstable who  died"], None), (Some("Unstable".into()), "who died".into()));
        assert_eq!(any(&["who died", "group:", "lore"], None), (Some("lore".into()), "who died".into()));
        assert_eq!(any(&["who died"], Some("unstable")), (Some("unstable".into()), "who died".into()));
        assert_eq!(any(&["group:a", "x"], Some("b")), (Some("b,a".into()), "x".into()));
        assert_eq!(any(&["groups are fine"], None), (None, "groups are fine".into()));
        assert_eq!(any(&["group:unstable"], None), (Some("unstable".into()), String::new()));
        assert_eq!(any(&["group:unstable,lore x"], None), (Some("unstable,lore".into()), "x".into()));
    }

    #[test]
    fn a_fact_that_mentions_group_keeps_its_words() {
        let fact = "Groups: recall group:<name> \"words\" searches one";
        assert_eq!(lead(&[fact]), (None, fact.into()), "no group name after group:");
        assert_eq!(lead(&["use group:unstable to search"]), (None, "use group:unstable to search".into()));
        assert_eq!(
            lead(&["group:lore", "Leo died, group:x is text"]),
            (Some("lore".into()), "Leo died, group:x is text".into())
        );
        assert_eq!(
            lead(&["group: Leo died"]),
            (Some("Leo".into()), "died".into()),
            "a bare group: takes the next name"
        );
        assert_eq!(any(&["group: (who)"], None), (None, "group: (who)".into()));
        assert_eq!(any(&["who is group:<name>"], None), (None, "who is group:<name>".into()));
    }

    #[test]
    fn the_group_list_is_short_and_says_what_is_hidden() {
        assert!(listing(&[]).starts_with("no groups yet"));
        let all: Vec<GroupCount> =
            (0..25).map(|i| GroupCount { name: format!("g{i}"), notes: 30 - i, folder: i == 0 }).collect();
        let text = listing(&all);
        assert!(
            text.starts_with("25 groups, 1 of them project folders (")
                && text.contains("\n  g0 30 (folder)\n  g1 29\n")
        );
        assert!(text.ends_with("\n  +5 more") && !text.contains("g20"), "{text}");
    }
}
