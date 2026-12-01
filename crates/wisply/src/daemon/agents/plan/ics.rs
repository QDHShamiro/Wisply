use super::days::from_civil;
use super::{Event, Freq, Rule};

const TITLE_MAX: usize = 160;
const NOTE_MAX: usize = 400;

fn unfold(text: &str) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for raw in text.lines() {
        let raw = raw.trim_end_matches('\r');
        match (raw.strip_prefix([' ', '\t']), lines.last_mut()) {
            (Some(rest), Some(last)) => last.push_str(rest),
            _ => lines.push(raw.to_string()),
        }
    }
    lines
}

fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'N') => out.push(' '),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

struct Prop<'a> {
    name: String,
    params: &'a str,
    value: &'a str,
}

fn prop(line: &str) -> Option<Prop<'_>> {
    let (head, value) = line.split_once(':')?;
    let (name, params) = head.split_once(';').unwrap_or((head, ""));
    Some(Prop { name: name.to_ascii_uppercase(), params, value })
}

#[derive(Clone, Copy)]
struct When {
    day: i64,
    minute: Option<i64>,
}

fn when(params: &str, value: &str) -> Option<When> {
    let v = value.trim();
    let digits = |r: std::ops::Range<usize>| v.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (digits(0..4)?, digits(4..6)?, digits(6..8)?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let whole = params.to_ascii_uppercase().contains("VALUE=DATE") && !v.contains('T');
    if whole || v.len() == 8 {
        return Some(When { day: from_civil(y, m, d), minute: None });
    }
    let (h, mi, s) = (digits(9..11)?, digits(11..13)?, digits(13..15).unwrap_or(0));
    if v.ends_with('Z') {
        let stamp = format!("{y:04}-{m:02}-{d:02} {h:02}:{mi:02}:{s:02}");
        let [ly, lm, ld, lh, lmin, _] = wisply_core::local_parts(wisply_core::stamp_secs(&stamp)? as f64);
        let day = from_civil(i64::from(ly), i64::from(lm), i64::from(ld));
        return Some(When { day, minute: Some(i64::from(lh * 60 + lmin)) });
    }
    Some(When { day: from_civil(y, m, d), minute: Some(h * 60 + mi) })
}

fn amount(part: &str, unit: char) -> i64 {
    let mut digits = String::new();
    for c in part.chars() {
        if c.is_ascii_digit() {
            digits.push(c);
        } else if c == unit {
            return digits.parse().unwrap_or(0);
        } else {
            digits.clear();
        }
    }
    0
}

fn duration(text: &str) -> Option<i64> {
    let rest = text.trim().strip_prefix('P')?;
    let (date, time) = rest.split_once('T').unwrap_or((rest, ""));
    Some(amount(date, 'W') * 7 * 1440 + amount(date, 'D') * 1440 + amount(time, 'H') * 60 + amount(time, 'M'))
}

fn weekday_of(code: &str) -> Option<u8> {
    let letters: String = code.chars().filter(char::is_ascii_alphabetic).collect();
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|d| *d == letters.to_ascii_uppercase()).map(|i| i as u8)
}

fn rule(text: &str, skip: Vec<i64>) -> Option<Rule> {
    let mut freq = None;
    let mut out = Rule { freq: Freq::Daily, interval: 1, until: None, count: None, byday: Vec::new(), skip };
    for part in text.split(';') {
        let Some((k, v)) = part.split_once('=') else { continue };
        match k.to_ascii_uppercase().as_str() {
            "FREQ" => freq = Freq::from_word(v),
            "INTERVAL" => out.interval = v.parse().ok().filter(|n| *n > 0).unwrap_or(1),
            "COUNT" => out.count = v.parse().ok(),
            "UNTIL" => out.until = when("", v).map(|w| w.day),
            "BYDAY" => out.byday = v.split(',').filter_map(weekday_of).collect(),
            _ => {}
        }
    }
    out.freq = freq?;
    if out.freq != Freq::Weekly {
        out.byday.clear();
    }
    Some(out)
}

fn hash(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.bytes() {
        h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", h & 0xffff_ffff)
}

#[derive(Default)]
struct Raw {
    uid: String,
    title: String,
    note: String,
    start: Option<When>,
    end: Option<When>,
    length: Option<i64>,
    rrule: String,
    skip: Vec<i64>,
    moved: Option<i64>,
    cancelled: bool,
}

struct Done {
    event: Event,
    uid: String,
    moved: Option<i64>,
}

fn finish(raw: Raw, source: &str) -> Option<Done> {
    let start = raw.start?;
    if raw.cancelled {
        return None;
    }
    let (end_day, to) = match (start.minute, raw.end, raw.length) {
        (None, Some(e), _) => ((e.day - 1).max(start.day), None),
        (None, None, _) => (start.day, None),
        (Some(f), Some(e), _) if e.minute.is_some() => {
            (e.day.max(start.day), e.minute.filter(|m| e.day > start.day || *m > f))
        }
        (Some(f), None, Some(len)) => ((start.day * 1440 + f + len).div_euclid(1440), Some((f + len).rem_euclid(1440))),
        (Some(_), _, _) => (start.day, None),
    };
    let repeat = if raw.rrule.is_empty() { None } else { rule(&raw.rrule, raw.skip) };
    let id = format!("{}~{}", source, hash(&format!("{}{}{:?}", raw.uid, start.day, raw.moved)));
    let title = cut(&raw.title, TITLE_MAX);
    let event = Event {
        id,
        title: if title.is_empty() { "(no title)".into() } else { title },
        note: cut(&raw.note, NOTE_MAX),
        day: start.day,
        from: start.minute,
        end_day,
        to,
        rule: repeat,
        source: source.to_string(),
        todo: None,
    };
    Some(Done { event, uid: raw.uid, moved: raw.moved })
}

pub fn parse(text: &str, source: &str) -> Vec<Event> {
    let mut done: Vec<Done> = Vec::new();
    let mut cur: Option<Raw> = None;
    for line in unfold(text) {
        let up = line.trim().to_ascii_uppercase();
        if up == "BEGIN:VEVENT" {
            cur = Some(Raw::default());
            continue;
        }
        if up == "END:VEVENT" {
            if let Some(found) = cur.take().and_then(|raw| finish(raw, source)) {
                done.push(found);
            }
            continue;
        }
        let (Some(raw), Some(p)) = (cur.as_mut(), prop(&line)) else { continue };
        match p.name.as_str() {
            "UID" => raw.uid = p.value.trim().to_string(),
            "SUMMARY" => raw.title = unescape(p.value),
            "DESCRIPTION" => raw.note = unescape(p.value),
            "DTSTART" => raw.start = when(p.params, p.value),
            "DTEND" => raw.end = when(p.params, p.value),
            "DURATION" => raw.length = duration(p.value),
            "RRULE" => raw.rrule = p.value.trim().to_string(),
            "EXDATE" => raw.skip.extend(p.value.split(',').filter_map(|v| when(p.params, v)).map(|w| w.day)),
            "RECURRENCE-ID" => raw.moved = when(p.params, p.value).map(|w| w.day),
            "STATUS" => raw.cancelled = p.value.trim().eq_ignore_ascii_case("CANCELLED"),
            _ => {}
        }
    }
    let moved: Vec<(String, i64)> = done.iter().filter_map(|d| d.moved.map(|m| (d.uid.clone(), m))).collect();
    done.into_iter()
        .map(|mut d| {
            if d.moved.is_none()
                && let Some(rule) = d.event.rule.as_mut()
            {
                rule.skip.extend(moved.iter().filter(|(u, _)| *u == d.uid).map(|(_, day)| *day));
            }
            d.event
        })
        .collect()
}
