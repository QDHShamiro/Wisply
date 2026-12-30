use serde_json::{Value, json};

use super::model::{Units, cost_of, rate, weighted_median};
use super::scan::{DAY, FAMILIES, OTHER, Session};
use super::short;

pub const MIN_SESSIONS: usize = 20;
const PER: f64 = 1_000_000.0;
const LABEL: usize = 12;
/// Raise when `model::cost_of` counts another way: what was kept before is then no measure for what comes after.
const WEIGHTS: u64 = 2;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shape {
    pub sessions: usize,
    pub start_load: u64,
    pub reqs: [u64; OTHER + 1],
    pub units: Units,
}

pub fn shape(sessions: &[Session], since: u64) -> Shape {
    let picked: Vec<&Session> = sessions.iter().filter(|s| s.reqs.first().is_some_and(|r| r.t > since)).collect();
    let loads = picked.iter().filter_map(|s| s.reqs.first().map(|r| (r.ctx, s.reqs.len()))).collect();
    let start_load = weighted_median(loads).unwrap_or(0);
    let mut one = Shape { sessions: picked.len(), start_load, ..Shape::default() };
    for r in picked.iter().flat_map(|s| &s.reqs) {
        one.reqs[r.family.min(OTHER)] += 1;
        one.units[r.family.min(OTHER)] += cost_of(r);
    }
    one
}

pub fn baseline(sessions: &[Session], now: u64) -> Value {
    let one = shape(sessions, 0);
    json!({"at": now, "weights": WEIGHTS, "sessions": one.sessions, "start_load": one.start_load, "reqs": one.reqs, "units": one.units})
}

fn read(v: &Value) -> Option<(u64, Shape)> {
    let list = |key: &str| v.get(key).and_then(Value::as_array).filter(|l| l.len() == OTHER + 1);
    let (reqs, units) = (list("reqs")?, list("units")?);
    let same = v.get("weights").and_then(Value::as_u64) == Some(WEIGHTS);
    let one = Shape {
        sessions: usize::try_from(v.get("sessions")?.as_u64()?).ok()?,
        start_load: v.get("start_load")?.as_u64()?,
        reqs: std::array::from_fn(|i| reqs[i].as_u64().filter(|_| same).unwrap_or(0)),
        units: std::array::from_fn(|i| units[i].as_f64().unwrap_or(0.0)),
    };
    Some((v.get("at")?.as_u64()?, one))
}

fn change(before: f64, after: f64) -> String {
    if before <= 0.0 {
        return String::new();
    }
    format!(" ({:+.0} %)", (after - before) / before * 100.0)
}

fn family_line(family: usize, before: &Shape, after: &Shape) -> Option<String> {
    if before.reqs[family] == 0 || after.reqs[family] == 0 {
        return None;
    }
    let name = FAMILIES.get(family).copied().unwrap_or("other");
    let (was, is) =
        (before.units[family] / before.reqs[family] as f64, after.units[family] / after.reqs[family] as f64);
    Some(match rate(family) {
        Some(rate) => {
            format!("{name:<LABEL$}${:.4} -> ${:.4} per request{}", was * rate / PER, is * rate / PER, change(was, is))
        }
        None => format!(
            "{name:<LABEL$}{} -> {} weighted tokens per request{} (no list price)",
            short(was as u64),
            short(is as u64),
            change(was, is)
        ),
    })
}

fn pair(sessions: &[Session], stored: &Value) -> Option<(u64, Shape, Shape)> {
    let (at, before) = read(stored)?;
    Some((at, before, shape(sessions, at)))
}

pub fn headline(sessions: &[Session], stored: &Value) -> Option<String> {
    let (_, before, after) = pair(sessions, stored)?;
    (after.sessions >= MIN_SESSIONS).then(|| {
        format!(
            "start load {} -> {} tokens{} since lean",
            short(before.start_load),
            short(after.start_load),
            change(before.start_load as f64, after.start_load as f64)
        )
    })
}

pub fn lines(sessions: &[Session], stored: &Value, now: u64) -> Vec<String> {
    let Some((at, before, after)) = pair(sessions, stored) else {
        return vec!["lean report: nothing applied yet, wisply lean apply <group> starts the measurement".to_string()];
    };
    let days = now.saturating_sub(at) / DAY;
    if after.sessions < MIN_SESSIONS {
        return vec![format!(
            "lean report: too early, {} sessions since lean was applied {days} days ago and it needs {MIN_SESSIONS}",
            after.sessions
        )];
    }
    let mut out = vec![format!("lean report: applied {days} days ago, {} sessions since", after.sessions)];
    out.push(format!(
        "{:<LABEL$}{} -> {} tokens in the first request{}",
        "start load",
        short(before.start_load),
        short(after.start_load),
        change(before.start_load as f64, after.start_load as f64)
    ));
    out.extend((0..=OTHER).filter_map(|family| family_line(family, &before, &after)));
    out.push(
        "counted per request and per model, so a model switch does not count; the work itself still differs"
            .to_string(),
    );
    out
}

#[cfg(test)]
mod tests {
    use super::super::model::tests::req;
    use super::*;

    fn sessions(count: u64, from: u64, load: u64, family: usize) -> Vec<Session> {
        (0..count)
            .map(|i| Session {
                reqs: vec![req(from + i * 100, 0, load, family), req(from + i * 100 + 30, load, 1_000, family)],
                ..Session::default()
            })
            .collect()
    }

    #[test]
    fn the_report_waits_for_enough_sessions_and_compares_per_request() {
        let old = sessions(30, 1_000, 28_000, 0);
        let stored = baseline(&old, 10_000);
        assert_eq!(read(&stored).unwrap().1, shape(&old, 0));
        assert!(lines(&old, &Value::Null, 10_000)[0].contains("nothing applied yet"));
        let mut all = old.clone();
        all.extend(sessions(5, 20_000, 26_000, 0));
        let early = lines(&all, &stored, 10_000 + 3 * DAY);
        assert_eq!(early, ["lean report: too early, 5 sessions since lean was applied 3 days ago and it needs 20"]);
        assert_eq!(headline(&all, &stored), None);
        all.extend(sessions(20, 30_000, 26_000, 0));
        all.extend(sessions(2, 40_000, 26_000, OTHER));
        let report = lines(&all, &stored, 10_000 + 8 * DAY);
        assert_eq!(report[0], "lean report: applied 8 days ago, 27 sessions since");
        assert_eq!(report[1], "start load  28k -> 26k tokens in the first request (-7 %)");
        assert_eq!(report[2], "opus        $0.1188 -> $0.1106 per request (-7 %)");
        assert_eq!(report.len(), 4);
        assert_eq!(headline(&all, &stored).unwrap(), "start load 28k -> 26k tokens (-7 %) since lean");
    }

    #[test]
    fn a_model_without_a_price_is_shown_in_tokens() {
        let old = sessions(30, 1_000, 28_000, OTHER);
        let stored = baseline(&old, 10_000);
        let mut all = old;
        all.extend(sessions(25, 20_000, 14_000, OTHER));
        let mut older = stored.clone();
        older.as_object_mut().unwrap().remove("weights");
        let kept = lines(&all, &older, 10_000 + DAY);
        assert!(!kept[2].contains("->"), "costs counted another way are not compared: {kept:?}");
        let report = lines(&all, &stored, 10_000 + DAY);
        assert_eq!(report[2], "other       30k -> 16k weighted tokens per request (-48 %) (no list price)");
    }
}
