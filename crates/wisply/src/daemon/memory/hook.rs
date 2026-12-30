use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;
use std::time::Duration;

use regex::Regex;
use serde_json::Value;
use wisply_core::{Call, Fail};
use wisply_memory::{DRAFTS_MAX, DbResult, Hit, Store, date, day, now, oneline, project_of, stop_word};

use super::super::ctx::Ctx;
use super::super::{Daemon, config, routines};
use super::{LINE, embed, first, keep, pins, todo_line, todo_list, with_store};
use crate::startrules;

const START_TODOS: usize = 12;
const START_SESSIONS: usize = 3;
const START_RULES: usize = 5;
const START_NOTES: usize = 3;
const GOAL_NOTES: usize = 5;
pub(super) const TITLE_CHARS: usize = 50;
pub(super) const NEXT_CHARS: usize = 90;
const RULE_LINE: usize = 70;
const NOTE_LINE: usize = 50;
const NUMBERED_LINE: usize = 40;
/// A start text longer than this, mostly by its pinned rules, is built short: history makes way for the rules.
const START_ROOM: usize = 1900;
const SHORT_TODOS: usize = 3;
const TYPED_PREFIX: usize = 400;
const HINT_BUDGET: Duration = Duration::from_millis(800);
const HINT_FITS: usize = 40;
const HINT_SIM: f32 = 0.6;
const HINT_POOL: usize = 8;
pub(super) const HINTS: usize = 2;
const HINT_WORDS: usize = 3;
const HINT_TERMS: usize = 2;
const HINT_SHARE: f64 = 0.4;
const SAVED_MIN: usize = 6;
const STEM: usize = 5;
const DRAFTS_SHOWN: &str = "drafts_shown";

static SAY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?is)^\s*(?:(?:bitte|please|hey|ok|okay|also)[\s,:;-]+)*",
        r"(?:merk(?:e)?\s+dir|merk(?:e)?\s+(?:es|das)\s+dir|notier(?:e)?\s+dir|speicher(?:e)?\s+(?:dir|das\s+dir|es\s+dir)|behalte?\s+(?:im\s+kopf|in\s+erinnerung)|denk\s+dran|denk\s+daran|vergiss\s+nicht|",
        r"remember(?:\s+this)?|don'?t\s+forget|keep\s+in\s+mind|note\s+that|make\s+a\s+note)\b",
        r"[\s,:;-]*(.+)"
    ))
    .expect("say pattern")
});
static NOT_TYPED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\[SYSTEM NOTIFICATION|<task-notification>|^\s*<[a-z][a-z0-9]*(?:-[a-z0-9]+)+[\s>]|^\s*This session is being continued from a previous conversation",
    )
    .expect("typed pattern")
});
static WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[@#]|[^\W\d_][\w-]*").expect("word pattern"));
static PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:[A-Za-z]:|~|\.{1,2})?[\\/][^\s"'<>|]*"#).expect("path pattern"));

/// What the user reads at the end of a task: they asked for the outcome, not for the way to it.
const ANSWER_START: &str =
    "Answers to the user: the result first, then only what they must decide or check. No recap, no offers.";

pub(super) fn data_text<'a>(data: &'a Value, key: &str) -> &'a str {
    data.get(key).and_then(Value::as_str).unwrap_or("")
}

fn handoff_before_compact(d: &Daemon, sid: &str, transcript: &Path, cwd: &str, here: &str) {
    let todos = |project: &str| -> Vec<String> {
        if project.is_empty() {
            return Vec::new();
        }
        with_store(d, |s| s.todos(Some(project), true))
            .map(|rows| rows.iter().filter(|t| t.status == "doing").map(|t| todo_line(t, true)).collect())
            .unwrap_or_default()
    };
    let note = super::handoff::for_compact(&d.home, sid, transcript, here, todos);
    super::handoff::save(&d.home, sid, &super::handoff::from_folder(&note, cwd));
}

/// What a session leaves behind before a compact, after an answer and at its end.
fn at_event(d: &Daemon, event: &str, data: &Value, sid: &str, cwd: &str, here: &str) {
    let transcript = data_text(data, "transcript_path");
    let path = (!transcript.is_empty()).then(|| Path::new(transcript));
    match (event, path) {
        ("compact", path) => {
            if let Some(path) = path {
                handoff_before_compact(d, sid, path, cwd, here);
            }
            super::index::learn_now();
        }
        ("stop", Some(path)) => {
            let before = super::ledger::load(&d.home, sid).map(|l| l.answers).unwrap_or_default();
            let after = super::ledger::advance(&d.home, sid, path, Some(super::ledger::crons_in(data)));
            super::pyramid::learn(d, sid, here, &before, &after.answers);
        }
        ("end", path) => {
            super::projects::at_end(data, cwd);
            if let Some(path) = path.filter(|_| data_text(data, "reason") == "clear") {
                super::handoff::save_cleared(&d.home, cwd, sid, path);
            }
        }
        _ => {}
    }
}

/// How many kept outputs of the session the resume after a compact lists.
const RESUME_KEPT: usize = 8;

pub fn hook(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    if c.pos.first().is_some_and(|e| e == "places") {
        let data = c.pos.get(1).and_then(|raw| serde_json::from_str(raw).ok()).unwrap_or(Value::Null);
        return Ok(super::places::alone(d, ctx, &data));
    }
    if !config::on(&config::load(&d.home), "memory") {
        return Ok(String::new());
    }
    let event = c.pos.first().map(|e| e.to_lowercase()).unwrap_or_default();
    let data: Value = c.pos.get(1).and_then(|raw| serde_json::from_str(raw).ok()).unwrap_or(Value::Null);
    let cwd = Some(data_text(&data, "cwd")).filter(|c| !c.is_empty()).unwrap_or(ctx.cwd.as_str()).to_string();
    let here = project_of(&cwd);
    let sid = Some(data_text(&data, "session_id")).filter(|s| !s.is_empty()).unwrap_or(ctx.sid.as_str()).to_string();
    let transcript = data_text(&data, "transcript_path");
    with_store(d, |s| s.session_seen(&sid, &here, &cwd, transcript, event == "end"))?;
    at_event(d, &event, &data, &sid, &cwd, &here);
    if event != "start" {
        return Ok(String::new());
    }
    super::index::session_started();
    if ["compact", "resume"].contains(&data_text(&data, "source")) {
        first::settled(ctx);
    }
    if data_text(&data, "source") == "compact" {
        let handoff = super::handoff::take(&d.home, &sid);
        if handoff.is_some() {
            super::ledger::handed_over(&d.home, &sid);
        }
        let told = handoff.as_deref().unwrap_or("");
        let here = if here.is_empty() { super::handoff::project_in(told).unwrap_or_default() } else { here };
        let text = with_store(d, |s| compact_text(s, &here, &super::handoff::goal_in(told), &sid))?;
        return Ok(match handoff {
            Some(handoff) => format!(
                "{handoff}
{text}"
            ),
            None => text,
        }
        .lines()
        .map(str::to_string)
        .chain(crate::kept::resume_lines(&crate::kept::state(&d.home), &sid, RESUME_KEPT))
        .chain(crate::webtest::start_line(&d.home, Path::new(&cwd)))
        .chain(start_rules(d).into_iter().map(str::to_string))
        .collect::<Vec<_>>()
        .join(
            "
",
        ));
    }
    // A resumed session goes on in its transcript: what it was told at its start still stands there.
    let resumed = data_text(&data, "source") == "resume";
    let text = with_store(d, |s| if resumed { resume_text(s, &here, &sid) } else { start_text(s, &here, &sid) })?;
    let cleared =
        if data_text(&data, "source") == "clear" { super::handoff::take_cleared(&d.home, &cwd) } else { None };
    let cleared = cleared.map(|text| first::park(&d.home, &sid, &text));
    let coach = super::coach::line(&d.home, &here);
    let lean = crate::daemon::lean::start_line(&d.home);
    let hinted = !resumed && config::on(&config::load(&d.home), "folder_hint");
    // Next to a long text the folder line keeps what saves the most calls: the kind of project and its test command.
    let folder = hinted.then(|| super::folder::line(&cwd)).flatten().map(|line| {
        let long = text.chars().count() + line.chars().count() > START_ROOM;
        if long { line.split(" | ").next().unwrap_or_default().to_string() } else { line }
    });
    let rules = (!resumed).then(|| start_rules(d).join("\n")).filter(|rules| !rules.is_empty());
    let tests = (!resumed).then(|| crate::webtest::start_line(&d.home, Path::new(&cwd))).flatten();
    // A program that drives Claude has nobody to ask, the offer waits for a session with a user.
    let alone = c.pos.get(2).is_some_and(|by| by == wisply_proto::BY_PROGRAM);
    let offer = (!resumed && !alone).then(|| crate::setup::offer::take(&d.home)).flatten().map(str::to_string);
    let parts: Vec<String> = [
        cleared,
        Some(text),
        folder,
        tests,
        coach,
        lean,
        crate::archive::start_line(&d.home),
        rules,
        crate::update::notice(&d.home),
        offer,
    ]
    .into_iter()
    .flatten()
    .collect();
    Ok(parts.join("\n"))
}

/// The rules every session starts with; each has a switch of its own.
fn start_rules(d: &Daemon) -> Vec<&'static str> {
    let cfg = config::load(&d.home);
    let rules =
        [("codemode", startrules::CODEMODE), ("scout_hint", startrules::SCOUT), ("short_answers", ANSWER_START)];
    rules.into_iter().filter(|(switch, _)| config::on(&cfg, switch)).map(|(_, rule)| rule).collect()
}

fn listed(head: &str, rows: Vec<(i64, String)>, width: usize, ids: &mut Vec<i64>) -> Vec<String> {
    ids.extend(rows.iter().map(|(id, _)| *id));
    if rows.is_empty() {
        return Vec::new();
    }
    let mut out = vec![head.to_string()];
    out.extend(rows.into_iter().map(|(id, title)| format!("  #{id} {}", oneline(&title, width))));
    out
}

fn crowded(lines: &[String]) -> bool {
    lines.iter().map(|l| l.chars().count() + 1).sum::<usize>() > START_ROOM
}

fn compact_text(s: &mut Store, here: &str, goal: &str, sid: &str) -> DbResult<String> {
    let mut ids = Vec::new();
    let mut lines = compact_lines(s, here, goal, false, &mut ids)?;
    if crowded(&lines) {
        ids.clear();
        lines = compact_lines(s, here, goal, true, &mut ids)?;
    }
    s.count_uses(&ids, sid, "start")?;
    Ok(lines.join("\n"))
}

fn compact_lines(s: &mut Store, here: &str, goal: &str, short: bool, ids: &mut Vec<i64>) -> DbResult<Vec<String>> {
    let rules = s.titles(here, true, START_RULES)?;
    let mut lines = vec![format!(
        "Wisply after the summary ({}): wisply recall \"<words, also in English>\" searches your notes{}, wisply todo tracks work.",
        if here.is_empty() { "no project" } else { here },
        if short && !rules.is_empty() { " and project rules" } else { "" }
    )];
    lines.extend(pinned(s, here, short, ids));
    if !short {
        lines.extend(listed("Project rules:", rules, RULE_LINE, ids));
    }
    let mut notes: Vec<(i64, String)> = Vec::new();
    if !goal.trim().is_empty() {
        let hits = s.search(goal, here, GOAL_NOTES, None, 0.0)?;
        notes.extend(
            hits.into_iter()
                .map(|h| h.note)
                .filter(|n| here.is_empty() || n.project == here || n.project.is_empty())
                .map(|n| (n.id, n.title)),
        );
    }
    notes.extend(s.titles(here, false, START_NOTES)?);
    notes.retain(|(id, _)| !ids.contains(id));
    let notes = distinct(notes, START_NOTES);
    // With a goal from the handoff the session goes on: its summary has the words, so the numbers are enough.
    if goal.trim().is_empty() {
        lines.extend(listed("Remembered:", notes, NOTE_LINE, ids));
    } else if !notes.is_empty() {
        ids.extend(notes.iter().map(|(id, _)| *id));
        let row: Vec<String> = notes
            .iter()
            .map(
                |(id, title)| if short { format!("#{id}") } else { format!("#{id} {}", oneline(title, NUMBERED_LINE)) },
            )
            .collect();
        let between = if short { ", " } else { " | " };
        lines.push(format!("Notes for this task (wisply recall <id>): {}", row.join(between)));
    }
    Ok(lines)
}

/// The pinned rules, all of them; a short text leaves their indent out.
fn pinned(s: &Store, here: &str, short: bool, ids: &mut Vec<i64>) -> Vec<String> {
    let lines = pins::block(s, here, ids);
    if short { lines.iter().map(|l| l.trim_start().to_string()).collect() } else { lines }
}

fn distinct(rows: Vec<(i64, String)>, n: usize) -> Vec<(i64, String)> {
    let mut seen: HashSet<String> = HashSet::new();
    rows.into_iter()
        .filter(|(_, title)| {
            let key = oneline(title, LINE).to_lowercase();
            !key.trim().is_empty() && seen.insert(key.trim_end_matches(['.', ':', ' ', '(']).to_string())
        })
        .take(n)
        .collect()
}

pub(super) fn todo_lines(s: &Store, here: &str, short: bool) -> DbResult<Vec<String>> {
    let mut open = s.todos(Some(here).filter(|h| !h.is_empty()), true)?;
    if open.is_empty() {
        return Ok(Vec::new());
    }
    let stale = super::stale::count(&open);
    let tidy = (stale > 0).then(|| format!("{stale} look stale: wisply todo tidy"));
    if here.is_empty() {
        let extra = tidy.map(|t| format!(", {t}")).unwrap_or_default();
        return Ok(vec![format!("Open to-dos: {} (wisply todo --all lists them{extra})", open.len())]);
    }
    let mut lines = vec!["Open to-dos:".to_string()];
    if short {
        // What is being worked on is always named, the rest is one call away.
        open.sort_by_key(|t| t.status != "doing");
        let named = open.iter().filter(|t| t.status == "doing").count().clamp(SHORT_TODOS, START_TODOS);
        lines.extend(open.iter().take(named).map(|t| format!("  {}", todo_line(t, true))));
        if open.len() > named {
            lines.push(format!("  +{} more: wisply todo", open.len() - named));
        }
    } else {
        open.truncate(START_TODOS);
        lines.extend(todo_list(&open, true).lines().map(|l| format!("  {l}")));
    }
    lines.extend(tidy.map(|t| format!("  {t}")));
    Ok(lines)
}

fn header(s: &Store, here: &str, rules_unlisted: bool) -> DbResult<String> {
    Ok(format!(
        "Wisply memory ({}): wisply recall \"<words, also in English>\" searches {} notes{}, wisply remember \"<fact>\" keeps one, \
         wisply todo tracks work.",
        if here.is_empty() { "no project" } else { here },
        s.note_count()?,
        if rules_unlisted { " and project rules" } else { "" }
    ))
}

/// How many to-dos wait: which of them matter is known with the first message.
fn todo_count(s: &Store, here: &str) -> DbResult<Vec<String>> {
    if here.is_empty() {
        return todo_lines(s, here, true);
    }
    let open = s.todos(Some(here), true)?.len();
    Ok((open > 0).then(|| format!("Open to-dos: {open} (wisply todo)")).into_iter().collect())
}

/// The newest session by name; an older one matters while something in it is still open. A short text names only
/// what is still open. `wisply recall` has the rest.
pub(super) fn session_lines(s: &Store, here: &str, short: bool) -> DbResult<Vec<String>> {
    let mut rows = Vec::new();
    for (i, r) in s.sessions(here, START_SESSIONS)?.into_iter().enumerate() {
        if r.next.is_empty() && (short || i > 0) {
            continue;
        }
        let name = if r.title.is_empty() { r.summary.as_str() } else { r.title.as_str() };
        let next = if r.next.is_empty() { String::new() } else { format!(". Open: {}", oneline(&r.next, NEXT_CHARS)) };
        rows.push(format!("  {} {}{next}", day(r.last), oneline(name, TITLE_CHARS)));
    }
    if !rows.is_empty() {
        rows.insert(0, "Last sessions:".into());
    }
    Ok(rows)
}

fn resume_text(s: &mut Store, here: &str, sid: &str) -> DbResult<String> {
    let mut ids = Vec::new();
    let mut lines = vec![header(s, here, false)?];
    lines.extend(todo_lines(s, here, false)?);
    lines.extend(pins::block(s, here, &mut ids));
    s.count_uses(&ids, sid, "start")?;
    Ok(lines.join("\n"))
}

fn start_lines(s: &mut Store, here: &str, short: bool, ids: &mut Vec<i64>) -> DbResult<Vec<String>> {
    let rules = s.titles(here, true, START_RULES)?;
    let mut lines = vec![header(s, here, short && !rules.is_empty())?];
    lines.extend(todo_count(s, here)?);
    lines.extend(pinned(s, here, short, ids));
    if !short {
        lines.extend(listed("Project rules:", rules, RULE_LINE, ids));
    }
    Ok(lines)
}

pub(super) fn start_text(s: &mut Store, here: &str, sid: &str) -> DbResult<String> {
    let mut ids = Vec::new();
    let mut lines = start_lines(s, here, false, &mut ids)?;
    if crowded(&lines) {
        ids.clear();
        lines = start_lines(s, here, true, &mut ids)?;
    }
    s.count_uses(&ids, sid, "start")?;
    let drafts = s.drafts()?;
    let today = date(now());
    if drafts > 0 && s.meta(DRAFTS_SHOWN)?.as_deref() != Some(today.as_str()) {
        s.set_meta(DRAFTS_SHOWN, &today)?;
        let paused =
            if drafts >= DRAFTS_MAX { &format!(", no new ones until fewer than {DRAFTS_MAX} are open") } else { "" };
        lines.push(format!("{drafts} wiki drafts wait for a yes or no: wisply wiki{paused}"));
    }
    Ok(lines.join("\n"))
}

fn words(text: &str) -> Vec<String> {
    WORD.find_iter(&text.to_lowercase())
        .map(|m| m.as_str().to_string())
        .filter(|t| t == "@" || t == "#" || (t.chars().count() > 2 && !stop_word(t)))
        .collect()
}

pub(super) fn without_paths(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut at = 0;
    while let Some(m) = PATH.find_at(text, at) {
        let before = text[..m.start()].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '/' | '.' | ':')) {
            at = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        out.push_str(&text[last..m.start()]);
        out.push(' ');
        last = m.end();
        at = m.end().max(m.start() + 1);
        if at > text.len() {
            break;
        }
    }
    out.push_str(&text[last..]);
    out
}

fn stem(w: &str) -> String {
    w.chars().take(STEM).collect()
}

pub(super) fn stems(text: &str) -> HashSet<String> {
    words(text).iter().map(|w| stem(w)).collect()
}

pub fn suggest(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let raw = c.pos.join(" ");
    let data: Value = serde_json::from_str(&raw).unwrap_or(Value::Null);
    let prompt = data.get("prompt").and_then(Value::as_str).map(String::from).unwrap_or(raw);
    let head: String = prompt.chars().take(TYPED_PREFIX).collect();
    if prompt.is_empty() || NOT_TYPED.is_match(&head) {
        return Ok(String::new());
    }
    if let Some(stop) = super::cold::check(&d.home, &data, &prompt, now() as u64) {
        return Ok(stop);
    }
    let cwd = Some(data_text(&data, "cwd")).filter(|c| !c.is_empty()).unwrap_or(ctx.cwd.as_str()).to_string();
    let places = super::places::begin(d, ctx, &cwd, &prompt);
    let mut lines = Vec::new();
    if let Some(version) = crate::update::waiting(&d.home)
        && !ctx.sid.is_empty()
        && ctx.told.insert(format!("update:{version}"), now()).is_none()
    {
        lines.push(crate::update::offer_line(&version, &ctx.sid));
    }
    let mut typed = routines::words(&without_paths(&prompt));
    typed.extend(routines::values_in(&prompt));
    lines.extend(routines::offer(d, ctx, typed));
    if config::on(&config::load(&d.home), "memory") {
        lines.extend(super::super::go::names_line(&d.home, &prompt, ctx));
        lines.extend(super::heard::note(d, ctx, &prompt));
        lines.extend(first::note(d, ctx, &data, &prompt));
        let notes = super::projects::hint(ctx, &data, &prompt);
        if !notes.is_empty() {
            lines.push(notes);
        }
    }
    let cfg = config::load(&d.home);
    let pyramid = config::on(&cfg, "memory") && config::on(&cfg, "pyramid");
    if pyramid && let Some(kept) = super::pyramid::praised(d, ctx, &prompt) {
        lines.push(kept);
    }
    let build = pyramid && crate::pyramid::words::build_task(&prompt) && !crate::pyramid::words::skipped(&prompt);
    let (tip, vec) = memory_tip(d, ctx, prompt.clone(), build).unwrap_or_default();
    if !tip.trim().is_empty() {
        lines.push(tip.trim().to_string());
    }
    if build {
        let vec = vec.or_else(|| embed::query(&d.home, &prompt, HINT_BUDGET));
        lines.extend(super::pyramid::hint(d, ctx, &prompt, vec.as_deref()));
    }
    let weekly = super::super::brain::weekly_tip(&d.home);
    if !weekly.is_empty() {
        lines.push(weekly);
    }
    lines.extend(places.and_then(|search| search.end(ctx, &cwd)));
    Ok(lines.join("\n"))
}

/// The memory hint for a prompt, and the prompt's vector when it was made, so other hints reuse it.
/// On a build task the pyramid names its own notes, as answers and examples, so they are left to it.
fn memory_tip(d: &Daemon, ctx: &mut Ctx, prompt: String, build: bool) -> Result<(String, Option<Vec<f32>>), Fail> {
    if !config::on(&config::load(&d.home), "memory") {
        return Ok((String::new(), None));
    }
    if let Some(m) = SAY.captures(&prompt)
        && wisply_memory::fact(&m[1]).chars().count() >= SAVED_MIN
    {
        let said = wisply_memory::scrub(&wisply_memory::fact(&m[1]));
        let shown = oneline(&said, 90);
        // The prompt hook has 3 s, so only the cheap same-text check runs here.
        let id = keep(d, ctx, said, "preference", &project_of(&ctx.cwd))?.id();
        return Ok((
            format!("Wisply memory saved #{id}: \"{shown}\" (wisply forget {id} if that was not meant to be kept)"),
            None,
        ));
    }
    if stems(&without_paths(&prompt)).len() < HINT_WORDS {
        return Ok((String::new(), None));
    }
    let here = project_of(&ctx.cwd);
    // The words decide first, they take no time. For most prompts no note fits, and the model is not asked at all.
    let fits = with_store(d, |s| worded(s, &prompt, &here, None, HINT_FITS))?;
    if fits.iter().all(|h| ctx.told.contains_key(&format!("m:{}", h.note.id))) {
        return Ok((String::new(), None));
    }
    let vec = embed::query(&d.home, &prompt, HINT_BUDGET);
    let hits = with_store(d, |s| hints(s, &prompt, &here, vec.as_deref()))?;
    let (mut out, mut ids) = (Vec::new(), Vec::new());
    for n in hits.iter().map(|h| &h.note) {
        let key = format!("m:{}", n.id);
        if ctx.told.contains_key(&key) || (build && n.source == super::pyramid::SOURCE) {
            continue;
        }
        ctx.told.insert(key, now());
        out.push(format!("#{} {}", n.id, oneline(&n.title, 100)));
        ids.push(n.id);
        if out.len() >= HINTS {
            break;
        }
    }
    with_store(d, |s| s.count_uses(&ids, &ctx.sid, "hint"))?;
    let tip = if out.is_empty() {
        String::new()
    } else {
        format!("Wisply memory may help (wisply recall <id>): {}", out.join(" | "))
    };
    Ok((tip, vec))
}

/// Notes that share enough words with the prompt and mean the same: nothing without a vector.
pub(super) fn hints(s: &mut Store, prompt: &str, here: &str, vec: Option<&[f32]>) -> DbResult<Vec<Hit>> {
    if vec.is_none() {
        return Ok(Vec::new());
    }
    let mut hits = worded(s, prompt, here, vec, HINT_POOL)?;
    hits.retain(|h| h.sim.unwrap_or(0.0) >= HINT_SIM);
    Ok(hits)
}

fn worded(s: &mut Store, prompt: &str, here: &str, vec: Option<&[f32]>, pool: usize) -> DbResult<Vec<Hit>> {
    let asked = stems(&without_paths(prompt));
    if asked.len() < HINT_WORDS {
        return Ok(Vec::new());
    }
    let mut hits = s.search(prompt, here, pool, vec, HINT_SIM)?;
    hits.retain(|h| {
        let n = &h.note;
        if n.kind == "session" || n.kind == "draft" || (n.project != here && !n.project.is_empty()) {
            return false;
        }
        let have = stems(&format!("{} {}", n.title, n.body));
        let hit = asked.intersection(&have).count();
        let words_ok = hit >= HINT_TERMS && hit as f64 / asked.len() as f64 >= HINT_SHARE;
        words_ok && !asked.is_disjoint(&stems(&n.title))
    });
    Ok(hits)
}

#[cfg(test)]
#[path = "hook_tests.rs"]
mod tests;
