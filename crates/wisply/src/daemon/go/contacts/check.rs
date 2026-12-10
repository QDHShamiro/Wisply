use std::path::Path;

use wisply_core::{Call, Fail};

use super::{APPS, Found, LOCK, Person, find, folded, load, pairs, quoted, row, save};
use crate::daemon::go::words::fold;

/// A name this short inside another one says nothing ("lu" sits in many names).
const INSIDE_MIN: usize = 4;
const SHOWN_MAX: usize = 20;
const MERGE: &str = "wisply contact merge <keep> <other> | contact apart <a> <b>";

fn own<'a>(p: &'a Person, app: &str) -> &'a str {
    if app == "discord" { &p.discord } else { &p.whatsapp }
}

fn own_mut<'a>(p: &'a mut Person, app: &str) -> &'a mut String {
    if app == "discord" { &mut p.discord } else { &mut p.whatsapp }
}

fn shown_app(app: &str) -> &'static str {
    if app == "discord" { "Discord" } else { "WhatsApp" }
}

/// Why two contacts look like one person, or None when they look like two (or were marked apart).
fn why_double(a: &Person, b: &Person) -> Option<String> {
    if a.apart.contains(&b.name.to_lowercase()) || b.apart.contains(&a.name.to_lowercase()) {
        return None;
    }
    for app in APPS {
        let (x, y) = (fold(own(a, app)), fold(own(b, app)));
        if !x.is_empty() && x == y {
            return Some(format!("the same {} handle", shown_app(app)));
        }
    }
    let (wa, wb) = (folded(a), folded(b));
    if let Some(w) = wa.iter().find(|w| wb.contains(w)) {
        return Some(format!("both answer to \"{w}\""));
    }
    let inside = |x: &String, y: &String| x.chars().count() >= INSIDE_MIN && x != y && y.contains(x.as_str());
    for x in &wa {
        if let Some(y) = wb.iter().find(|y| inside(x, y) || inside(y, x)) {
            return Some(format!("\"{x}\" and \"{y}\", one name holds the other"));
        }
    }
    None
}

pub fn check(people: &[Person]) -> String {
    let mut pairs = Vec::new();
    for (i, a) in people.iter().enumerate() {
        for b in &people[i + 1..] {
            if let Some(why) = why_double(a, b) {
                // The one written to more often stays, the other folds into it.
                let (keep, other) = if b.sent > a.sent { (b, a) } else { (a, b) };
                pairs.push((keep, other, why));
            }
        }
    }
    let dead: Vec<(&Person, &str)> = people
        .iter()
        .flat_map(|p| {
            p.missed
                .iter()
                .filter(|app| APPS.contains(&app.as_str()) && !own(p, app).is_empty())
                .map(move |app| (p, app.as_str()))
        })
        .collect();
    if pairs.is_empty() && dead.is_empty() {
        return format!("no doubled contacts and no dead handles in {} contacts", people.len());
    }
    let looks = if pairs.len() == 1 { "1 pair looks".to_string() } else { format!("{} pairs look", pairs.len()) };
    let lost = if dead.len() == 1 { "1 handle was".to_string() } else { format!("{} handles were", dead.len()) };
    let mut out = vec![format!(
        "{looks} like one person, {lost} not found. Nothing changes until a line below runs: ask per pair."
    )];
    for (n, (keep, other, why)) in pairs.iter().take(SHOWN_MAX).enumerate() {
        let (k, o) = (quoted(&keep.name), quoted(&other.name));
        out.push(format!("{}. {} and {}: {why}", n + 1, row(keep), row(other)));
        out.push(format!("   one person: wisply contact merge {k} {o}   two people: wisply contact apart {k} {o}"));
    }
    if pairs.len() > SHOWN_MAX {
        out.push(format!("+{} more pairs, merge or part the ones above first", pairs.len() - SHOWN_MAX));
    }
    for (p, app) in &dead {
        out.push(format!(
            "- {} {app}={}: {} found nobody under it, set the right one: wisply contact add {} {app}=<name it shows>",
            p.name,
            quoted(own(p, app)),
            shown_app(app),
            quoted(&p.name)
        ));
    }
    out.join("\n")
}

fn named(people: &[Person], word: &str) -> Result<usize, Fail> {
    let low = word.to_lowercase();
    if let Some(i) = people.iter().position(|p| p.name.to_lowercase() == low) {
        return Ok(i);
    }
    match find(people, word) {
        Found::One(p) => Ok(people.iter().position(|q| q.name == p.name).unwrap_or_default()),
        Found::Maybe(list) => Err(Fail::hint(
            format!("{word}? {}", list.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(" / ")),
            "use the full contact name",
        )),
        Found::Nobody => Err(Fail::hint(format!("no contact called {word}"), "wisply contacts")),
    }
}

fn two(c: &Call, what: &str) -> Result<(String, String), Fail> {
    match (c.pos.get(1), c.pos.get(2)) {
        (Some(a), Some(b)) => Ok((a.clone(), b.clone())),
        _ => Err(Fail::hint(format!("contact {what} needs two names"), MERGE)),
    }
}

/// Folds `other` into `keep`: empty fields fill up, a handle `keep` could not be found under gives way to a working one.
fn fold_into(keep: &mut Person, other: Person) -> Vec<String> {
    let mut notes = Vec::new();
    let mut took_discord = false;
    for app in APPS {
        let theirs = own(&other, app).to_string();
        let mine = own(keep, app).to_string();
        if theirs.is_empty() || theirs.eq_ignore_ascii_case(&mine) {
            continue;
        }
        let mine_dead = keep.missed.iter().any(|m| m == app);
        let theirs_dead = other.missed.iter().any(|m| m == app);
        if mine.is_empty() || (mine_dead && !theirs_dead) {
            *own_mut(keep, app) = theirs;
            keep.missed.retain(|m| m != app);
            if theirs_dead {
                keep.missed.push(app.to_string());
            }
            took_discord |= *app == "discord";
        } else {
            notes.push(format!(
                "kept {app}={}, dropped {theirs} (wisply contact add {} {app}={} switches)",
                quoted(&mine),
                quoted(&keep.name),
                quoted(&theirs)
            ));
        }
    }
    if keep.about.is_empty() {
        keep.about = other.about.clone();
    }
    let same_dm = keep.dm.is_empty() && keep.discord.eq_ignore_ascii_case(&other.discord);
    if (took_discord || same_dm) && !other.dm.is_empty() {
        keep.dm = other.dm.clone();
    }
    let own_low = keep.name.to_lowercase();
    for a in other.alias.into_iter().chain(std::iter::once(other.name.to_lowercase())) {
        if a != own_low && !keep.alias.contains(&a) {
            keep.alias.push(a);
        }
    }
    if keep.app.is_empty() {
        keep.app = other.app;
    }
    keep.sent += other.sent;
    keep.apart.extend(other.apart.into_iter().filter(|a| *a != own_low));
    keep.apart.sort();
    keep.apart.dedup();
    notes
}

pub fn merge(home: &Path, c: &Call) -> Result<String, Fail> {
    let (a, b) = two(c, "merge")?;
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut people = load(home);
    let (k, o) = (named(&people, &a)?, named(&people, &b)?);
    if k == o {
        return Err(Fail::hint(format!("{a} and {b} are the same contact already"), "wisply contacts check"));
    }
    let other = people.remove(o);
    let k = if o < k { k - 1 } else { k };
    let gone = other.name.clone();
    let notes = fold_into(&mut people[k], other);
    let line = row(&people[k]);
    save(home, &people)?;
    let mut out = format!("merged {gone} into {line}");
    for n in notes {
        out.push_str(&format!("\n{n}"));
    }
    Ok(out)
}

pub fn apart(home: &Path, c: &Call) -> Result<String, Fail> {
    let (a, b) = two(c, "apart")?;
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut people = load(home);
    let (i, j) = (named(&people, &a)?, named(&people, &b)?);
    if i == j {
        return Err(Fail::hint(format!("{a} and {b} are one contact"), "wisply contacts check"));
    }
    let (ni, nj) = (people[i].name.to_lowercase(), people[j].name.to_lowercase());
    for (p, name) in [(i, nj), (j, ni)] {
        if !people[p].apart.contains(&name) {
            people[p].apart.push(name);
        }
    }
    let said =
        format!("noted: {} and {} are two people, contacts check skips the pair", people[i].name, people[j].name);
    save(home, &people)?;
    Ok(said)
}

/// The send routine reports a handle the app could not find; a later send that works clears it again.
pub fn miss(home: &Path, c: &Call) -> Result<String, Fail> {
    let name = c.pos.get(1).ok_or_else(|| Fail::hint("contact miss needs a name", MERGE))?;
    let kv = pairs(c);
    let get = |k: &str| kv.iter().find(|(key, _)| key == k).map(|(_, v)| v.as_str());
    let app = get("app").unwrap_or("").to_lowercase();
    if !APPS.contains(&app.as_str()) {
        return Err(Fail::hint(format!("contact miss needs app={}", APPS.join("|")), MERGE));
    }
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut people = load(home);
    let low = name.to_lowercase();
    let Some(p) = people.iter_mut().find(|p| p.name.to_lowercase() == low) else {
        return Ok(format!("{name} is no contact, nothing noted"));
    };
    let handle = get("handle").unwrap_or("");
    if !handle.is_empty() && !own(p, &app).eq_ignore_ascii_case(handle) {
        return Ok(format!("{name} has another {app} handle now, nothing noted"));
    }
    if !p.missed.contains(&app) {
        p.missed.push(app.clone());
    }
    save(home, &people)?;
    Ok(format!("noted: {app} did not find {name}"))
}

#[cfg(test)]
mod tests {
    use super::super::tests::{call, home};
    use super::*;

    fn person(name: &str, discord: &str, whatsapp: &str, sent: u64) -> Person {
        Person { name: name.into(), discord: discord.into(), whatsapp: whatsapp.into(), sent, ..Person::default() }
    }

    #[test]
    fn check_names_the_double_and_the_dead_handle_and_changes_nothing() {
        let mut luis = person("Luis", "itsluiss", "Luis", 4);
        luis.missed.push("discord".into());
        let people = vec![
            luis,
            person("ItsLuis", "ItsLuis", "", 1),
            person("Mario", "mario_k", "", 0),
            person("Marie", "", "Marie", 0),
            person("Lu", "lu", "", 0),
        ];
        let out = check(&people);
        assert!(out.starts_with("1 pair looks like one person, 1 handle was not found"), "{out}");
        assert!(
            out.contains("1. Luis discord=itsluiss whatsapp=Luis sent=4 and ItsLuis discord=ItsLuis sent=1"),
            "{out}"
        );
        assert!(out.contains("wisply contact merge Luis ItsLuis") && out.contains("wisply contact apart Luis ItsLuis"));
        assert!(out.contains("- Luis discord=itsluiss: Discord found nobody under it"), "{out}");
        assert!(!out.contains("Mario") && !out.contains("2."), "near names and short words are no doubles: {out}");
        let same_handle = [person("Anna", "anna_99", "", 0), person("Annie", "ANNA_99", "", 0)];
        assert!(check(&same_handle).contains("the same Discord handle"));
        assert_eq!(check(&people[2..4]), "no doubled contacts and no dead handles in 2 contacts");
    }

    #[test]
    fn merge_keeps_the_working_handle_and_apart_silences_a_pair() {
        let h = home("merge");
        let add = |args: &[&str]| super::super::command(&h, &call("contact", args)).expect("add");
        add(&["add", "Luis", "discord=itsluiss", "whatsapp=Luis"]);
        add(&["add", "ItsLuis", "discord=ItsLuis", "alias=lui", "dm=https://discord.com/channels/@me/5"]);
        add(&["add", "Lena", "whatsapp=Lena"]);
        add(&["add", "Lenard", "discord=lenard"]);
        super::super::command(&h, &call("contact", &["miss", "Luis", "app=discord", "handle=itsluiss"])).expect("miss");
        let out = super::super::command(&h, &call("contact", &["merge", "Luis", "ItsLuis"])).expect("merge");
        assert!(
            out.starts_with("merged ItsLuis into Luis discord=ItsLuis whatsapp=Luis alias=lui,itsluis dm"),
            "{out}"
        );
        let people = load(&h);
        let luis = people.iter().find(|p| p.name == "Luis").expect("luis");
        assert!(luis.missed.is_empty() && luis.dm.ends_with("/5") && people.len() == 3, "{luis:?}");
        let before = check(&people);
        assert!(before.contains("Lena") && before.contains("Lenard"), "{before}");
        super::super::command(&h, &call("contacts", &["check"])).expect("check runs");
        super::super::command(&h, &call("contact", &["apart", "Lena", "Lenard"])).expect("apart");
        assert!(check(&load(&h)).starts_with("no doubled contacts"), "{}", check(&load(&h)));
        assert!(super::super::command(&h, &call("contact", &["merge", "Luis"])).is_err());
        assert!(super::super::command(&h, &call("contact", &["merge", "Luis", "nobody"])).is_err());
        let _ = std::fs::remove_dir_all(&h);
    }

    #[test]
    fn a_send_that_works_clears_the_miss() {
        let h = home("miss");
        super::super::command(&h, &call("contact", &["add", "Tom", "discord=xTOMx"])).expect("add");
        let miss = |handle: &str| {
            super::super::command(&h, &call("contact", &["miss", "Tom", "app=discord", handle])).expect("miss")
        };
        assert!(miss("handle=other").contains("another discord handle"));
        assert!(miss("handle=xTOMx").starts_with("noted"));
        assert_eq!(load(&h)[0].missed, ["discord"]);
        super::super::learn(&h, "Tom", "discord", "xTOMx", None);
        assert!(load(&h)[0].missed.is_empty());
        let _ = std::fs::remove_dir_all(&h);
    }
}
