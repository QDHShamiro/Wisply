//! The memory side of the prompt pyramid. `wisply pyramid "<goal>"` gathers the notes, the answers
//! the user already gave and the examples the user liked for a new build task in one call;
//! `wisply example` keeps that collection. Interview answers and praised results are learned on
//! their own, so the next task predicts instead of asking again.

use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use wisply_core::{Call, Fail};
use wisply_memory::{DbResult, NewNote, Note, Store, now, oneline, project_of, terms};

use super::super::ctx::Ctx;
use super::super::{Daemon, config};
use super::{LINE, QUERY_BUDGET, TITLE_MAX, embed, first_sentence, ident, line, project, save_note, with_store};

pub(super) const SOURCE: &str = "pyramid";
const EXAMPLE: &str = "example";
const DECISION: &str = "decision";
const NOTES: usize = 4;
const ANSWERS: usize = 5;
const EXAMPLES: usize = 4;
const LISTED: usize = 10;
const HINTS: usize = 3;
const HINT_SIM: f32 = 0.6;
const HINT_TERMS: usize = 2;
const SAME_TITLES: usize = 500;
const PRAISE_WORDS: usize = 25;
const PRAISE_FOR: u64 = 1800;
const TASK_FOR: u64 = 3 * 3600;

const HOW: &str = "how: wisply pyramid \"<goal>\" (notes, known answers and examples in one call) | wisply pyramid ok \"<goal> | <check>\" (goal and check the user agreed to) | wisply example (the user's examples) | off: wisply config pyramid off";
const NEXT: &str = "next: ask with AskUserQuestion only what these do not answer (up to 4 questions, recommended answer first), build to the examples, run the agreed check before you finish (recall <id> = full note)";
const NO_EXAMPLES: &str = "no examples yet: wisply example add <file|url|\"text\"> [\"why\"], or the user praises a finished build task and Wisply keeps it";

static PRAISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\W*(?:(?:wow|oh|ja|yes|yeah|ok|okay|danke|thanks|thank you|richtig|echt|voll|sehr|so|einfach|absolut|really|so|ist|it's|its|that's|thats|das ist|this is)\W+){0,3}(?:perfekt|perfect|super\b|mega\b|geil|klasse\b|toll|genial|stark\b|nice\b|top\b|sehr gut|richtig gut|gut gemacht|well done|good job|great\b|awesome|amazing|excellent|beautiful|wunderschön|schön\b|hammer\b|krass\b|love it|liebe es|gefällt mir|sieht (?:super|gut|geil|mega|toll|perfekt|klasse|stark|nice|schön) aus|looks (?:great|good|amazing|perfect|awesome|nice|beautiful)|genau so|exactly|passt perfekt|bombe\b|insane\b|brutal\b)",
    )
    .expect("praise pattern")
});
static GRUMBLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(?:aber|but|nicht|not|kein\w*|nope|doch|fehlt|missing|falsch\w*|wrong|kaputt|broken|bug\w*|fehler\w*|error\w*|noch|still|statt|instead|außer|ausser|except|leider|however|jedoch|trotzdem|problem\w*|issue\w*|warum|why)\b",
    )
    .expect("grumble pattern")
});
static APPROVAL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)approv|freigabe|freigeben|passt (?:das|so)\b|einverstanden|soll ich (?:los|anfangen|starten|weiter|bauen|shippen|committen|mergen)|(?:shall|should) i (?:start|proceed|continue|go)|go ahead|proceed\b",
    )
    .expect("approval pattern")
});
static RECOMMENDED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s*\((?:empfohlen|recommended)\)").expect("recommended pattern"));

/// `wisply pyramid`: the pyramid of this session; `"<goal>"` researches a task, `ok` agrees on it.
pub fn pyramid(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let agreeing = c.pos.first().is_some_and(|p| p.trim().eq_ignore_ascii_case("ok"));
    if agreeing || c.val("goal").is_some() {
        let said = c.pos.get(usize::from(agreeing)..).unwrap_or_default().join(" ");
        return agree(d, ctx, c, &said);
    }
    let goal = c.pos.join(" ");
    if goal.trim().is_empty() {
        return Ok(state(d, ctx));
    }
    research(d, ctx, c, goal.trim())
}

fn state(d: &Daemon, ctx: &Ctx) -> String {
    let time = now() as u64;
    let Some(st) = crate::pyramid::open(&d.home, &ctx.sid).filter(|st| st.running(time)) else {
        return format!(
            "no build task is locked in this session; in Claude Code a new build task locks file edits until it is researched and the user answered, and needs a check before it ends\n{HOW}"
        );
    };
    let phase = st.phase();
    let mut out = vec![format!(
        "prompt pyramid: {} for \"{}\"",
        crate::pyramid::label(phase, false, true),
        oneline(&st.task, LINE)
    )];
    if !st.goal.is_empty() {
        let check = if st.check.is_empty() { String::new() } else { format!(" | check: {}", st.check) };
        out.push(format!("goal: {}{check}", st.goal));
    }
    let yes = |on: bool| if on { "yes" } else { "no" };
    out.push(format!(
        "researched {} | user answered {} | files changed {} | checked after the last change {}",
        yes(st.researched),
        yes(st.agreed),
        st.edits,
        yes(phase == crate::pyramid::Phase::Checked)
    ));
    out.push(HOW.to_string());
    out.join("\n")
}

fn research(d: &Daemon, ctx: &Ctx, c: &Call, goal: &str) -> Result<String, Fail> {
    let here = project(ctx, c);
    let vec = embed::embed(&d.home, &[goal.to_string()], true, QUERY_BUDGET).ok().and_then(|mut v| v.pop());
    let (notes, said, liked) = with_store(d, |s| {
        let answers = s.kind_ids(DECISION, SOURCE)?;
        let examples = s.kind_ids(EXAMPLE, SOURCE)?;
        let mut notes = s.search_in(goal, &here, NOTES * 2, vec.as_deref(), 0.0, None)?;
        notes.retain(|h| !answers.contains(&h.note.id) && !examples.contains(&h.note.id) && h.note.kind != "draft");
        notes.truncate(NOTES);
        let notes: Vec<Note> = notes.into_iter().map(|h| h.note).collect();
        let said: Vec<Note> = s
            .search_in(goal, &here, ANSWERS, vec.as_deref(), 0.0, Some(&answers))?
            .into_iter()
            .map(|h| h.note)
            .collect();
        let mut liked: Vec<Note> = s
            .search_in(goal, &here, EXAMPLES, vec.as_deref(), 0.0, Some(&examples))?
            .into_iter()
            .map(|h| h.note)
            .collect();
        fill(&mut liked, s.of_kind(EXAMPLE, SOURCE, &here, EXAMPLES)?, EXAMPLES);
        let ids: Vec<i64> = notes.iter().chain(&said).chain(&liked).map(|n| n.id).collect();
        s.touch(&ids)?;
        s.used(&ids, &ctx.sid, "search")?;
        Ok((notes, said, liked))
    })?;
    let want = terms(goal);
    let shown = |n: &Note| line(n, !here.is_empty() && !n.project.is_empty() && n.project != here, &want, &[], false);
    let mut out = vec![format!("prompt pyramid research for \"{}\":", oneline(goal, LINE))];
    section(&mut out, "notes", notes.iter().map(shown).collect(), "nothing remembered about it");
    let answers_head = "known answers of the user (decide these yourself, don't ask again)";
    section(&mut out, answers_head, said.iter().map(shown).collect(), "none yet");
    let none = "none yet: ask the user for one; wisply example add <file|url|\"text\"> [\"why\"] keeps it";
    section(&mut out, "examples the user liked (build to these)", liked.iter().map(shown).collect(), none);
    out.push(NEXT.to_string());
    Ok(out.join("\n"))
}

fn section(out: &mut Vec<String>, name: &str, rows: Vec<String>, none: &str) {
    if rows.is_empty() {
        out.push(format!("{name}: {none}"));
    } else {
        out.push(format!("{name}:"));
        out.extend(rows);
    }
}

fn fill(list: &mut Vec<Note>, more: Vec<Note>, max: usize) {
    for n in more {
        if list.len() >= max {
            break;
        }
        if !list.iter().any(|have| have.id == n.id) {
            list.push(n);
        }
    }
}

/// `wisply pyramid ok "<goal> | <check> [| decisions]"`: the user agreed; the gate opens once the
/// task is researched too, and the goal is kept as a known answer.
fn agree(d: &Daemon, ctx: &Ctx, c: &Call, said: &str) -> Result<String, Fail> {
    let (goal, check, decided) = agreed(said, c.val("goal"), c.val("check"));
    if goal.chars().count() < 3 || goal.starts_with("--") {
        return Err(Fail::hint(
            "pyramid ok needs the goal the user agreed to",
            "wisply pyramid ok \"More preorders | a preorder button on every page\"",
        ));
    }
    let locked = crate::pyramid::agree(&d.home, &ctx.sid, &goal, &check);
    let title = oneline(&format!("Goal: {goal}"), TITLE_MAX);
    let body: Vec<String> = [("Check", check.as_str()), ("Decided", decided.as_str())]
        .into_iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{k}: {v}"))
        .collect();
    let (id, _) = remembered(d, &ctx.sid, &project(ctx, c), DECISION, &title, &body.join("\n"))?;
    let researched = crate::pyramid::open(&d.home, &ctx.sid).is_some_and(|st| st.researched);
    Ok(match (locked, researched) {
        (true, true) => format!("goal and check saved as #{id}; edits are open, run the check before you finish"),
        (true, false) => format!(
            "goal and check saved as #{id}; edits open once you looked at the code (Read, Grep or wisply pyramid \"<goal>\")"
        ),
        (false, _) => format!("goal saved as #{id}; no build task is locked in this session"),
    })
}

/// Goal, check and decisions from `"<goal> | <check> | <decisions>"`; `--goal` and `--check` win.
fn agreed(said: &str, goal: Option<&str>, check: Option<&str>) -> (String, String, String) {
    let parts: Vec<&str> = said.split('|').map(str::trim).collect();
    let (mut rest, goal) = match goal {
        Some(goal) => (parts.as_slice(), goal.trim().to_string()),
        None => (parts.get(1..).unwrap_or_default(), parts.first().copied().unwrap_or_default().to_string()),
    };
    let check = match check {
        Some(check) => check.trim().to_string(),
        None => {
            let first = rest.first().copied().unwrap_or_default().to_string();
            rest = rest.get(1..).unwrap_or_default();
            first
        }
    };
    let decided: Vec<&str> = rest.iter().copied().filter(|p| !p.is_empty()).collect();
    (goal, check, decided.join("; "))
}

/// Saves a pyramid note once: the same title in the same project keeps the older note.
fn remembered(d: &Daemon, sid: &str, here: &str, kind: &str, title: &str, body: &str) -> Result<(i64, bool), Fail> {
    let same = with_store(d, |s| {
        let have = s.of_kind(kind, SOURCE, here, SAME_TITLES)?;
        Ok(have.into_iter().find(|n| n.project == here && n.title.eq_ignore_ascii_case(title)).map(|n| n.id))
    })?;
    if let Some(id) = same {
        return Ok((id, false));
    }
    let text = if body.is_empty() { title.to_string() } else { format!("{title}\n{body}") };
    let new = NewNote { project: here, kind, title, body, source: SOURCE, session: sid };
    Ok((save_note(d, &new, text)?, true))
}

/// `wisply example`: the user's examples of a good result; `add` keeps one, `rm` drops one,
/// other words search them.
pub fn example(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let first = c.pos.first().map(|p| p.trim().to_lowercase()).unwrap_or_default();
    match first.as_str() {
        "add" => add(d, ctx, c),
        "rm" | "remove" | "drop" => drop_example(d, c),
        "" | "list" => list(d, ctx, c, ""),
        _ => list(d, ctx, c, c.pos.join(" ").trim()),
    }
}

fn list(d: &Daemon, ctx: &Ctx, c: &Call, words: &str) -> Result<String, Fail> {
    let here = project(ctx, c);
    let vec = if words.is_empty() {
        None
    } else {
        embed::embed(&d.home, &[words.to_string()], true, QUERY_BUDGET).ok().and_then(|mut v| v.pop())
    };
    let notes = with_store(d, |s| {
        if words.is_empty() {
            return s.of_kind(EXAMPLE, SOURCE, &here, LISTED);
        }
        let ids = s.kind_ids(EXAMPLE, SOURCE)?;
        Ok(s.search_in(words, &here, LISTED, vec.as_deref(), 0.0, Some(&ids))?.into_iter().map(|h| h.note).collect())
    })?;
    if notes.is_empty() {
        return Ok(if words.is_empty() { NO_EXAMPLES.to_string() } else { format!("no example about \"{words}\"") });
    }
    let want = terms(words);
    let rows: Vec<String> = notes
        .iter()
        .map(|n| line(n, !here.is_empty() && !n.project.is_empty() && n.project != here, &want, &[], false))
        .collect();
    Ok(format!(
        "examples the user liked:\n{}\n(recall <id> = full note | wisply example add <file|url|\"text\"> [\"why\"] | wisply example rm <id>)",
        rows.join("\n")
    ))
}

fn add(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let what = c.pos.get(1).map_or("", |w| w.trim());
    if what.chars().count() < 3 {
        return Err(Fail::hint(
            "what is the example?",
            "wisply example add site/index.html \"one big photo, short text\" | wisply example add \"replies in one short line\"",
        ));
    }
    let why = c.val("why").map_or_else(|| c.pos.get(2..).unwrap_or_default().join(" "), String::from);
    let (title, body) = described(&ctx.cwd, what, why.trim());
    let (id, new) = remembered(d, &ctx.sid, &project(ctx, c), EXAMPLE, &title, &body)?;
    Ok(if new {
        format!("example #{id} saved (wisply example rm {id} undoes it)")
    } else {
        format!("already saved as example #{id}")
    })
}

/// Title and body of an example: a file or folder by its full path, a link, or the text itself.
fn described(cwd: &str, what: &str, why: &str) -> (String, String) {
    let link = what.starts_with("http://") || what.starts_with("https://");
    let path = Path::new(what);
    let path = if path.is_absolute() || cwd.is_empty() { path.to_path_buf() } else { Path::new(cwd).join(path) };
    let where_ = if link {
        Some(("link", what.to_string()))
    } else if path.is_absolute() && path.exists() {
        Some(("file", path.to_string_lossy().replace('\\', "/")))
    } else {
        None
    };
    if let Some((kind, full)) = where_ {
        let title = if why.is_empty() { full.clone() } else { format!("{why}: {full}") };
        return (oneline(&title, TITLE_MAX), format!("{kind}: {full}"));
    }
    let first = first_sentence(what);
    let title = if first.chars().count() <= TITLE_MAX { first.to_string() } else { oneline(what, TITLE_MAX) };
    let mut body = if what == title { String::new() } else { what.to_string() };
    if !why.is_empty() {
        body = [body, format!("why: {why}")].into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n");
    }
    (title, body)
}

fn drop_example(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let Some(raw) = c.pos.get(1) else { return Err(Fail::hint("which example?", "wisply example rm 42")) };
    let id = ident(raw)?;
    match with_store(d, |s| s.note(id))? {
        None => Ok(format!("no note #{id}")),
        Some(n) if n.kind != EXAMPLE => {
            Err(Fail::hint(format!("#{id} is a {} note, not an example", n.kind), format!("wisply forget {id}")))
        }
        Some(_) => {
            with_store(d, |s| s.forget(id))?.map_err(Fail::new)?;
            Ok(format!("example #{id} removed"))
        }
    }
}

/// Lines for the prompt of a new build task: answers the user gave before and examples the user
/// liked, close to the task, each once per session.
pub(super) fn hint(d: &Daemon, ctx: &mut Ctx, prompt: &str, vec: Option<&[f32]>) -> Vec<String> {
    let here = project_of(&ctx.cwd);
    let told = |id: i64| ctx.told.contains_key(&format!("m:{id}"));
    let found = with_store(d, |s| {
        let answers = s.kind_ids(DECISION, SOURCE)?;
        let said = near(s, prompt, &here, vec, &answers)?;
        let examples = s.kind_ids(EXAMPLE, SOURCE)?;
        let mut liked = near(s, prompt, &here, vec, &examples)?;
        if liked.is_empty() && !here.is_empty() {
            liked = s.of_kind(EXAMPLE, SOURCE, &here, HINTS)?.into_iter().filter(|n| n.project == here).collect();
        }
        Ok((said, liked))
    });
    let Ok((mut said, mut liked)) = found else { return Vec::new() };
    said.retain(|n| !told(n.id));
    liked.retain(|n| !told(n.id));
    let ids: Vec<i64> = said.iter().chain(&liked).map(|n| n.id).collect();
    for id in &ids {
        ctx.told.insert(format!("m:{id}"), now());
    }
    let _ = with_store(d, |s| s.used(&ids, &ctx.sid, "hint"));
    let row = |n: &Note| format!("#{} {}", n.id, oneline(&n.title, LINE));
    let mut out = Vec::new();
    if !said.is_empty() {
        let rows: Vec<String> = said.iter().map(row).collect();
        out.push(format!("Wisply known answers of the user (predict them, don't ask again): {}", rows.join(" | ")));
    }
    if !liked.is_empty() {
        let rows: Vec<String> = liked.iter().map(row).collect();
        out.push(format!("Wisply examples the user liked (build to these, wisply recall <id>): {}", rows.join(" | ")));
    }
    out
}

/// Notes among `ids` close to the prompt: by meaning when there is a vector, else by shared words;
/// only this project's and global ones.
fn near(s: &mut Store, prompt: &str, here: &str, vec: Option<&[f32]>, ids: &HashSet<i64>) -> DbResult<Vec<Note>> {
    let asked: HashSet<String> = terms(prompt).into_iter().collect();
    let hits = s.search_in(prompt, here, HINTS, vec, HINT_SIM, Some(ids))?;
    let close = |sim: Option<f32>, n: &Note| match (vec, sim) {
        (Some(_), sim) => sim.is_some_and(|sim| sim >= HINT_SIM),
        (None, _) => {
            terms(&format!("{} {}", n.title, n.body)).iter().filter(|t| asked.contains(*t)).count() >= HINT_TERMS
        }
    };
    Ok(hits
        .into_iter()
        .filter(|h| (h.note.project.is_empty() || h.note.project == here) && close(h.sim, &h.note))
        .map(|h| h.note)
        .collect())
}

/// The user praised the result of the session's build task: it becomes an example for the next ones.
pub(super) fn praised(d: &Daemon, ctx: &Ctx, prompt: &str) -> Option<String> {
    if !praise(prompt) {
        return None;
    }
    let time = now() as u64;
    let st = crate::pyramid::open(&d.home, &ctx.sid)?;
    let fresh = time.saturating_sub(st.armed) < TASK_FOR && (st.done == 0 || time.saturating_sub(st.done) < PRAISE_FOR);
    if st.armed == 0 || st.edits == 0 || st.task.is_empty() || !fresh {
        return None;
    }
    let what = if st.goal.is_empty() { &st.task } else { &st.goal };
    let title = oneline(&format!("Liked: {what}"), TITLE_MAX);
    let files = st.files.join(", ");
    let body: Vec<String> =
        [("Task", st.task.as_str()), ("Check", st.check.as_str()), ("Files", &files), ("User said", prompt)]
            .into_iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| format!("{k}: {}", oneline(v, TITLE_MAX * 2)))
            .collect();
    let (id, new) = remembered(d, &ctx.sid, &project_of(&ctx.cwd), EXAMPLE, &title, &body.join("\n")).ok()?;
    new.then(|| {
        format!("Wisply kept the result the user liked as example #{id} for the next build tasks (wisply example rm {id} undoes it)")
    })
}

/// Short praise with nothing to fix and no new task in it.
fn praise(prompt: &str) -> bool {
    let words = prompt.split_whitespace().count();
    (1..=PRAISE_WORDS).contains(&words)
        && PRAISE.is_match(prompt)
        && !GRUMBLE.is_match(prompt)
        && !prompt.contains('?')
        && !crate::pyramid::words::build_task(prompt)
}

/// Answers the user gave in a session with a build task become known answers for the next ones.
pub(super) fn learn(d: &Daemon, sid: &str, here: &str, before: &[String], after: &[String]) {
    if crate::pyramid::open(&d.home, sid).is_none() || !config::on(&config::load(&d.home), "pyramid") {
        return;
    }
    for answer in after.iter().filter(|a| !before.contains(a)) {
        let Some((title, body)) = known_answer(answer) else { continue };
        let _ = remembered(d, sid, here, DECISION, &title, &body);
    }
}

/// Title and body of a known answer from a ledger line `question -> answer`; approvals carry
/// nothing to predict.
fn known_answer(line: &str) -> Option<(String, String)> {
    let (asked, given) = line.split_once(" -> ")?;
    let given = RECOMMENDED.replace_all(given, "");
    let (asked, given) = (asked.trim(), given.trim());
    if asked.is_empty() || given.is_empty() || APPROVAL.is_match(asked) {
        return None;
    }
    let whole = format!("{asked} -> {given}");
    let title = oneline(&whole, TITLE_MAX);
    let body = if title == whole { String::new() } else { whole };
    Some((title, body))
}

#[cfg(test)]
#[path = "pyramid_tests.rs"]
mod tests;
