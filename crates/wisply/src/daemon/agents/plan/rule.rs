use super::days::{MINUTES, add_months, weekday};
use super::{Event, Freq, Occ, Rule};

const STEPS: i64 = 20_000;

fn monday(day: i64) -> i64 {
    day - i64::from(weekday(day))
}

pub fn starts(ev: &Event, lo: i64, hi: i64) -> Vec<i64> {
    let Some(rule) = &ev.rule else { return vec![ev.day] };
    let last = rule.until.map_or(hi, |u| u.min(hi));
    let mut found = Vec::new();
    let mut made = 0u32;
    let mut take = |day: i64, found: &mut Vec<i64>| -> bool {
        if day > last || rule.count.is_some_and(|c| made >= c) {
            return false;
        }
        made += 1;
        if day >= lo && !rule.skip.contains(&day) {
            found.push(day);
        }
        true
    };
    let step = rule.interval.max(1);
    match rule.freq {
        Freq::Daily => {
            let first = if rule.count.is_none() { ((lo - ev.day) / step).max(0) } else { 0 };
            for n in first..STEPS {
                if !take(ev.day + n * step, &mut found) {
                    break;
                }
            }
        }
        Freq::Weekly => weekly(ev, rule, lo, &mut found, &mut take),
        Freq::Monthly | Freq::Yearly => {
            let per = if rule.freq == Freq::Yearly { 12 } else { 1 };
            for n in 0..STEPS {
                let Some(day) = add_months(ev.day, n * step * per) else {
                    if ev.day + n * step * 28 * per > last {
                        break;
                    }
                    continue;
                };
                if !take(day, &mut found) {
                    break;
                }
            }
        }
    }
    found
}

fn weekly(ev: &Event, rule: &Rule, lo: i64, found: &mut Vec<i64>, take: &mut impl FnMut(i64, &mut Vec<i64>) -> bool) {
    let mut days = rule.byday.clone();
    if days.is_empty() {
        days.push(weekday(ev.day));
    }
    days.sort_unstable();
    days.dedup();
    let step = rule.interval.max(1);
    let base = monday(ev.day);
    let first = if rule.count.is_none() { ((monday(lo) - base) / 7 / step - 1).max(0) } else { 0 };
    for w in first..STEPS {
        for wd in &days {
            let day = base + w * 7 * step + i64::from(*wd);
            if day < ev.day {
                continue;
            }
            if !take(day, found) {
                return;
            }
        }
    }
}

fn repeat_word(ev: &Event) -> String {
    ev.rule.as_ref().map_or("none", |r| r.freq.word()).to_string()
}

pub fn spread(ev: &Event, lo: i64, hi: i64) -> Vec<Occ> {
    let span = (ev.end_day - ev.day).max(0);
    let mut out = Vec::new();
    for start in starts(ev, lo - span, hi) {
        for day in start.max(lo)..=(start + span).min(hi) {
            let (from, to) = match ev.from {
                None => (None, None),
                Some(f) => {
                    let last = day == start + span;
                    let to = match ev.to {
                        Some(t) if last => Some(t),
                        Some(_) => Some(MINUTES),
                        None if last => None,
                        None => Some(MINUTES),
                    };
                    (Some(if day == start { f } else { 0 }), to)
                }
            };
            out.push(Occ {
                id: ev.id.clone(),
                title: ev.title.clone(),
                note: ev.note.clone(),
                day,
                from,
                to,
                source: ev.source.clone(),
                repeat: repeat_word(ev),
                todo: ev.todo,
            });
        }
    }
    out
}

pub fn between(events: &[Event], lo: i64, hi: i64) -> Vec<Occ> {
    let mut all: Vec<Occ> = events.iter().flat_map(|e| spread(e, lo, hi)).collect();
    all.sort_by(|a, b| (a.day, a.from.unwrap_or(-1), &a.title).cmp(&(b.day, b.from.unwrap_or(-1), &b.title)));
    all
}
