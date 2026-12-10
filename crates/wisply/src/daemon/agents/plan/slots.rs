use super::Occ;

const ASSUMED: i64 = 60;
const ROUND: i64 = 15;

pub fn free(day: &[Occ], window: (i64, i64), least: i64, now: Option<i64>) -> Vec<(i64, i64)> {
    let mut busy: Vec<(i64, i64)> = day
        .iter()
        .filter_map(|o| {
            let from = o.from?;
            Some((from, o.to.unwrap_or(from + ASSUMED).max(from)))
        })
        .collect();
    busy.sort_unstable();
    let mut start = window.0;
    if let Some(n) = now {
        start = start.max((n + ROUND - 1) / ROUND * ROUND);
    }
    let mut out = Vec::new();
    for (from, to) in busy {
        if from > start && from.min(window.1) - start >= least {
            out.push((start, from.min(window.1)));
        }
        start = start.max(to);
    }
    if window.1 - start >= least {
        out.push((start, window.1));
    }
    out
}
