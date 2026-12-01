use std::collections::BTreeMap;
use std::sync::LazyLock;

use regex::Regex;
use wisply_core::{Call, Fail};
use wisply_memory::{Todo, date, now, oneline};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::list::set;
use super::{TASK_SHORT, ident, with_store};

const DAY_S: f64 = 86_400.0;
const IDLE_DAYS: f64 = 14.0;
const DOING_DAYS: f64 = 7.0;
const CENTURY: u32 = 2000;
const CLOSE: [(&str, &str); 2] = [("done", "done"), ("drop", "dropped")];
const CLOSE_HINT: &str =
    "single ones: wisply todo tidy --done 3,7, --drop 4 or --keep 5 (wisply todo undo <id> puts a closed one back)";
const KEPT: &str = "kept by tidy";
const NO_PROJECT: &str = "no project";
const ASK: &str = "Nothing closed. Do not run these lines yourself: ask the user once per project whether the whole group stays or goes (up to 4 projects in one question), then run only the line they chose";

static DUE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:bis|bis zum|until|by|am|on|frist|deadline|due|spätestens|before)\s+",
        r"(?:(\d{4})-(\d{1,2})-(\d{1,2})|(\d{1,2})\.(\d{1,2})\.(\d{2,4})?)"
    ))
    .expect("due pattern")
});

type Day = (u32, u32, u32);

fn day_of(t: f64) -> Option<Day> {
    let text = date(t);
    let mut parts = text.split('-').map(|p| p.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

fn due(task: &str, created: Day) -> Option<Day> {
    let caps = DUE.captures(task)?;
    let num = |i: usize| caps.get(i).and_then(|m| m.as_str().parse::<u32>().ok());
    let (y, m, d) = match (num(1), num(2), num(3)) {
        (Some(y), Some(m), Some(d)) => (y, m, d),
        _ => {
            let (d, m) = (num(4)?, num(5)?);
            let y = match num(6) {
                Some(y) if y < 100 => CENTURY + y,
                Some(y) => y,
                None if (m, d) < (created.1, created.2) => created.0 + 1,
                None => created.0,
            };
            (y, m, d)
        }
    };
    ((1..=12).contains(&m) && (1..=31).contains(&d)).then_some((y, m, d))
}

pub fn stale(t: &Todo, at: f64) -> Option<String> {
    let today = day_of(at)?;
    let touched = if t.updated > 0.0 { t.updated } else { t.created };
    let seen_after = |day: Day| t.updated > t.created && day_of(touched).is_some_and(|at| at > day);
    if let Some((y, m, d)) = due(&t.task, day_of(t.created).unwrap_or(today))
        && (y, m, d) < today
        && !seen_after((y, m, d))
    {
        return Some(format!("date {y:04}-{m:02}-{d:02} passed"));
    }
    let idle = (at - touched) / DAY_S;
    if t.status == "doing" && t.note.trim().is_empty() && idle >= DOING_DAYS {
        return Some(format!("doing for {idle:.0} days without a note"));
    }
    (t.status != "waiting" && idle >= IDLE_DAYS).then(|| format!("untouched for {idle:.0} days"))
}

pub fn count(todos: &[Todo]) -> usize {
    let at = now();
    todos.iter().filter(|t| stale(t, at).is_some()).count()
}

fn numbers(c: &Call, flag: &str) -> Vec<String> {
    let ids = c.val(flag).map_or_else(|| c.pos.get(1..).unwrap_or_default().join(","), str::to_string);
    ids.split([',', ' ']).map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect()
}

fn keep(d: &Daemon, ids: &[String]) -> Result<String, Fail> {
    let mut lines = Vec::new();
    for id in ids {
        let n = ident(id)?;
        let t = with_store(d, |s| s.todo_note(n, KEPT))?
            .ok_or_else(|| Fail::hint(format!("no to-do #{}", id.trim_start_matches('#')), "wisply todo"))?;
        lines.push(format!("#{} kept: {}", t.id, oneline(&t.task, TASK_SHORT)));
    }
    lines.push(format!("kept ones come back to tidy after {IDLE_DAYS:.0} quiet days"));
    Ok(lines.join("\n"))
}

type Group<'a> = (&'a str, Vec<(i64, String)>);

/// Stale to-dos by project, biggest group first, each with one line that keeps or drops the whole group.
fn grouped(open: &[Todo], at: f64) -> Option<String> {
    let mut groups: BTreeMap<&str, Vec<(i64, String)>> = BTreeMap::new();
    for t in open {
        if let Some(why) = stale(t, at) {
            let name = if t.project.trim().is_empty() { NO_PROJECT } else { t.project.as_str() };
            groups
                .entry(name)
                .or_default()
                .push((t.id, format!("  #{} {why}: {}", t.id, oneline(&t.task, TASK_SHORT))));
        }
    }
    let stale: usize = groups.values().map(Vec::len).sum();
    if stale == 0 {
        return None;
    }
    let mut order: Vec<Group> = groups.into_iter().collect();
    order.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    let projects = if order.len() == 1 { "1 project".to_string() } else { format!("{} projects", order.len()) };
    let mut out = vec![format!("{stale} of {} open to-dos look stale, in {projects}. {ASK}:", open.len())];
    for (name, rows) in order {
        let ids: Vec<String> = rows.iter().map(|(id, _)| id.to_string()).collect();
        let ids = ids.join(",");
        out.push(format!("{name} ({}):", rows.len()));
        out.extend(rows.into_iter().map(|(_, line)| line));
        out.push(format!("  keep: wisply todo tidy --keep {ids}   drop: wisply todo tidy --drop {ids}"));
    }
    out.push(CLOSE_HINT.to_string());
    Some(out.join("\n"))
}

pub fn tidy(d: &Daemon, ctx: &Ctx, c: &Call, here: &str) -> Result<String, Fail> {
    for (flag, status) in CLOSE {
        if c.on(flag) {
            let ids = numbers(c, flag);
            if ids.is_empty() {
                return Err(Fail::hint(format!("tidy --{flag} needs to-do numbers"), CLOSE_HINT));
            }
            let mut lines = Vec::new();
            for id in &ids {
                let t = set(d, ctx, id, "status", status, "")?;
                lines.push(format!("#{} is {}: {}", t.id, t.status, oneline(&t.task, TASK_SHORT)));
            }
            return Ok(lines.join("\n"));
        }
    }
    if c.on("keep") {
        let ids = numbers(c, "keep");
        if ids.is_empty() {
            return Err(Fail::hint("tidy --keep needs to-do numbers", CLOSE_HINT));
        }
        return keep(d, &ids);
    }
    let open = with_store(d, |s| s.todos(Some(here).filter(|h| !h.is_empty()), true))?;
    Ok(grouped(&open, now()).unwrap_or_else(|| format!("no stale to-dos among {} open", open.len())))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOON: f64 = 1_795_435_200.0;

    fn todo(task: &str, status: &str, note: &str, days_old: f64) -> Todo {
        let created = NOON - days_old * DAY_S;
        Todo {
            task: task.into(),
            status: status.into(),
            note: note.into(),
            created,
            updated: created,
            ..Todo::default()
        }
    }

    #[test]
    fn dates_in_the_text_and_idle_time_make_a_todo_stale() {
        assert_eq!(date(NOON), "2026-11-23");
        let fresh = |task: &str| stale(&todo(task, "todo", "", 2.0), NOON);
        assert_eq!(fresh("Abgabe bis 22.11.").as_deref(), Some("date 2026-11-22 passed"));
        assert_eq!(fresh("deadline 2026-01-05 report").as_deref(), Some("date 2026-01-05 passed"));
        assert_eq!(fresh("Termin am 3.12.25").as_deref(), Some("date 2025-12-03 passed"));
        assert!(fresh("seit 22.11. kaputt").is_none());
        assert!(fresh("bis 30.11. fertig").is_none());
        assert!(fresh("bis 05.01.").is_none());
        assert!(fresh("bis 45.13.").is_none());
        assert_eq!(stale(&todo("x", "todo", "", 15.0), NOON).as_deref(), Some("untouched for 15 days"));
        assert!(stale(&todo("x", "waiting", "", 20.0), NOON).is_none());
        assert_eq!(stale(&todo("x", "doing", "", 8.0), NOON).as_deref(), Some("doing for 8 days without a note"));
        assert!(stale(&todo("x", "doing", "half done", 8.0), NOON).is_none());
        let mut touched = todo("x", "todo", "", 30.0);
        touched.updated = NOON - DAY_S;
        assert!(stale(&touched, NOON).is_none());
        let mut kept = todo("Abgabe bis 22.11.", "todo", KEPT, 2.0);
        kept.updated = NOON - 0.1 * DAY_S;
        assert!(stale(&kept, NOON).is_none(), "touched after the date passed means it was seen");
        kept.updated = kept.created + 0.1 * DAY_S;
        assert_eq!(stale(&kept, NOON).as_deref(), Some("date 2026-11-22 passed"), "touched before the date counts not");
    }

    #[test]
    fn stale_ones_come_grouped_by_project_with_one_line_per_group() {
        let mut rows = Vec::new();
        for (id, project, days) in
            [(3, "sniper", 30.0), (4, "Wisply", 20.0), (7, "sniper", 40.0), (8, "", 15.0), (9, "Wisply", 1.0)]
        {
            let mut t = todo(&format!("task {id}"), "todo", "", days);
            t.id = id;
            t.project = project.into();
            rows.push(t);
        }
        let text = grouped(&rows, NOON).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("4 of 5 open to-dos look stale, in 3 projects. Nothing closed."), "{text}");
        assert_eq!(lines[1], "sniper (2):", "{text}");
        assert!(lines[2].starts_with("  #3 untouched for 30 days: task 3"), "{text}");
        assert_eq!(lines[4], "  keep: wisply todo tidy --keep 3,7   drop: wisply todo tidy --drop 3,7", "{text}");
        assert_eq!(lines[5], "Wisply (1):", "{text}");
        assert!(text.contains("no project (1):\n  #8 untouched for 15 days"), "{text}");
        assert!(!text.contains("#9"), "a fresh to-do stays out: {text}");
        assert!(grouped(&rows[4..], NOON).is_none());
    }
}
