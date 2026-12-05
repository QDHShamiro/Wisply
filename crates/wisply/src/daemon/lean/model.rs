use super::scan::{FAMILIES, OTHER, Req, Session};
use crate::daemon::agents::price;

pub const READ: f64 = 0.1;
pub const WRITE_5M: f64 = 1.25;
pub const WRITE_1H: f64 = 2.0;
pub const OUT: f64 = 5.0;
pub const MARGIN: u64 = 32_000;
const PER: f64 = 1_000_000.0;
const POST: f64 = 80_000.0;
const POST_READ: f64 = 20_000.0;
const SUMMARY: f64 = 4_500.0;
const MIN_COMPACTIONS: usize = 3;
const COLD_SHARE: f64 = 0.8;
const GROWN: f64 = 1.2;
const GAP_5M: u64 = 300;
const GAP_1H: u64 = 3600;
const CANDIDATES: [u64; 9] = [120_000, 140_000, 160_000, 180_000, 200_000, 250_000, 300_000, 400_000, 600_000];
const STANDARD_MAX: u64 = 200_000;
const MIN_SAVING: f64 = 3.0;
const MIN_STEP: u64 = 20_000;
const DRIFT: f64 = 0.3;
const DRIFT_FLOOR: f64 = 2.0;
const ROUND: u64 = 10_000;

pub type Units = [f64; OTHER + 1];

pub fn rate(family: usize) -> Option<f64> {
    let name = FAMILIES.get(family)?;
    price::known(name).then(|| price::cost(name, 1_000_000, 0, 0, 0))
}

pub fn usd(units: &Units) -> f64 {
    units.iter().enumerate().filter_map(|(family, u)| Some(u * rate(family)? / PER)).sum()
}

pub fn unpriced(units: &Units) -> bool {
    units.iter().enumerate().any(|(family, u)| *u > 0.0 && rate(family).is_none())
}

pub fn percent(part: &Units, whole: &Units) -> f64 {
    let priced = usd(whole);
    let (p, w) = if priced > 0.0 { (usd(part), priced) } else { (part.iter().sum(), whole.iter().sum()) };
    if w > 0.0 { p / w * 100.0 } else { 0.0 }
}

pub fn minus(a: &Units, b: &Units) -> Units {
    std::array::from_fn(|i| a[i] - b[i])
}

pub fn median(values: &mut [u64]) -> Option<u64> {
    values.sort_unstable();
    values.get(values.len() / 2).copied()
}

pub fn weighted_median(mut values: Vec<(u64, usize)>) -> Option<u64> {
    values.sort_unstable();
    let half = values.iter().map(|(_, weight)| weight).sum::<usize>() / 2;
    let mut held = 0;
    let middle = values.into_iter().find(|(_, weight)| {
        held += weight;
        held > half
    });
    middle.map(|(value, _)| value)
}

pub fn cost_of(r: &Req) -> f64 {
    r.inp as f64 + r.out as f64 * OUT + r.read as f64 * READ + r.w5 as f64 * WRITE_5M + r.w1h as f64 * WRITE_1H
}

fn cold(r: &Req) -> bool {
    r.read == 0 && (r.w5 + r.w1h) as f64 > COLD_SHARE * r.ctx as f64 && !r.compacted
}

pub fn measured(sessions: &[Session]) -> Units {
    let mut units = [0.0; OTHER + 1];
    for r in sessions.iter().flat_map(|s| &s.reqs) {
        units[r.family.min(OTHER)] += cost_of(r);
    }
    units
}

pub fn five_minute(sessions: &[Session]) -> Units {
    let mut units = [0.0; OTHER + 1];
    for s in sessions {
        let mut prev = 0;
        for r in &s.reqs {
            let gap = if prev > 0 && r.t > prev { r.t - prev } else { 0 };
            prev = r.t;
            let writes = (r.w5 + r.w1h) as f64;
            let base = r.inp as f64 + r.out as f64 * OUT;
            let lapsed = gap > GAP_5M && gap <= GAP_1H && r.read > 0;
            units[r.family.min(OTHER)] += if lapsed {
                base + (r.read as f64 + writes) * WRITE_5M
            } else {
                base + r.read as f64 * READ + writes * WRITE_5M
            };
        }
    }
    units
}

#[derive(Clone, Debug, PartialEq)]
pub struct After {
    pub post: f64,
    pub post_read: f64,
    pub summary: f64,
}

impl After {
    pub fn of(sessions: &[Session]) -> Self {
        let seen: Vec<_> = sessions.iter().flat_map(|s| &s.compactions).filter(|c| c.ctx > 0).collect();
        if seen.len() < MIN_COMPACTIONS {
            return After { post: POST, post_read: POST_READ, summary: SUMMARY };
        }
        let mid = |pick: fn(&super::scan::Compaction) -> u64| {
            median(&mut seen.iter().map(|c| pick(c)).collect::<Vec<_>>()).unwrap_or(0) as f64
        };
        let post = mid(|c| c.ctx);
        After { post, post_read: mid(|c| c.read).min(post), summary: mid(|c| c.summary) }
    }
}

pub fn growth(sessions: &[Session], window: Option<u64>, after: &After) -> (Units, usize) {
    let mut units = [0.0; OTHER + 1];
    let mut compacts = 0;
    for s in sessions {
        let mut sim: Option<f64> = None;
        let mut last = 0.0;
        for r in &s.reqs {
            let ctx = r.ctx as f64;
            let mut now = match sim {
                None => ctx,
                Some(held) if r.compacted => held,
                Some(held) => held + (ctx - last).max(0.0),
            };
            last = ctx;
            let writes = (r.w5 + r.w1h) as f64;
            let mut cost = r.inp as f64 + r.out as f64 * OUT;
            let limit = window.map(|w| w.saturating_sub(MARGIN) as f64);
            if limit.is_some_and(|l| now > l && now > after.post * GROWN) {
                cost += now * READ + after.summary * OUT;
                cost += (after.post - after.post_read) * WRITE_1H + after.post_read * READ;
                now = after.post;
                compacts += 1;
            }
            if cold(r) {
                cost += now * WRITE_1H;
            } else if r.compacted {
                cost += now * READ;
            } else {
                cost += (now - now.min(writes)) * READ + r.w5 as f64 * WRITE_5M + r.w1h as f64 * WRITE_1H;
            }
            units[r.family.min(OTHER)] += cost;
            sim = Some(now);
        }
    }
    (units, compacts)
}

pub fn effective_window(sessions: &[Session]) -> Option<u64> {
    let mut pre: Vec<u64> =
        sessions.iter().flat_map(|s| &s.compactions).filter(|c| c.auto && c.pre > 0).map(|c| c.pre).collect();
    if pre.len() < MIN_COMPACTIONS {
        return None;
    }
    let edge = median(&mut pre)? + MARGIN;
    Some((edge + ROUND / 2) / ROUND * ROUND)
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Advice {
    pub replay: usize,
    pub real: usize,
    pub trusted: bool,
    pub rows: Vec<(u64, f64)>,
    pub best: Option<(u64, f64)>,
}

pub fn window_advice(sessions: &[Session], current: Option<u64>) -> Advice {
    let after = After::of(sessions);
    let (base, replay) = growth(sessions, current, &after);
    let real: usize = sessions.iter().map(|s| s.compactions.len()).sum();
    let trusted = (replay as f64 - real as f64).abs() <= (DRIFT * real as f64).max(DRIFT_FLOOR);
    let top = current.map_or(STANDARD_MAX, |c| c + c / 2).max(STANDARD_MAX);
    let near = |c: &u64| *c <= top && current.is_none_or(|now| c.abs_diff(now) >= MIN_STEP && *c >= now / 2);
    let rows: Vec<(u64, f64)> = CANDIDATES
        .iter()
        .filter(|c| near(c))
        .map(|c| (*c, percent(&minus(&base, &growth(sessions, Some(*c), &after).0), &base)))
        .collect();
    let allowed = current.unwrap_or(0).max(STANDARD_MAX);
    let best = rows
        .iter()
        .filter(|(c, saving)| trusted && *c <= allowed && *saving >= MIN_SAVING)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .copied();
    Advice { replay, real, trusted, rows, best }
}

pub fn load_units(sessions: &[Session], tokens: f64) -> Units {
    let mut units = [0.0; OTHER + 1];
    for s in sessions {
        for (i, r) in s.reqs.iter().enumerate() {
            let write = if r.w5 > r.w1h { WRITE_5M } else { WRITE_1H };
            let fresh = i == 0 || r.compacted || cold(r);
            units[r.family.min(OTHER)] += tokens * if fresh { write } else { READ };
        }
    }
    units
}

#[cfg(test)]
pub mod tests {
    use super::super::scan::Compaction;
    use super::*;

    pub fn req(t: u64, read: u64, w1h: u64, family: usize) -> Req {
        Req { t, ctx: read + w1h, read, w1h, family, effort: 5, ..Req::default() }
    }

    pub fn growing() -> Session {
        Session {
            reqs: vec![req(1000, 0, 50_000, 0), req(1600, 50_000, 50_000, 0), req(1660, 100_000, 50_000, 0)],
            ..Session::default()
        }
    }

    fn total(units: &Units) -> f64 {
        units.iter().sum()
    }

    #[test]
    fn a_request_costs_its_parts_and_only_priced_families_get_dollars() {
        let r = Req { inp: 10, out: 2, read: 100, w5: 8, w1h: 50, ..Req::default() };
        assert!((cost_of(&r) - 140.0).abs() < 1e-9);
        let units: Units = [1_000_000.0, 1_000_000.0, 0.0, 9_000_000.0, 0.0];
        assert!((usd(&units) - 8.0).abs() < 1e-9);
        assert!(unpriced(&units) && !unpriced(&[1.0, 0.0, 0.0, 0.0, 0.0]));
        let part: Units = [100_000.0, 0.0, 0.0, 5_000_000.0, 0.0];
        assert!((percent(&part, &units) - 6.25).abs() < 1e-9);
        let fable: Units = [0.0, 0.0, 0.0, 200.0, 0.0];
        assert!((percent(&[0.0, 0.0, 0.0, 50.0, 0.0], &fable) - 25.0).abs() < 1e-9);
        assert_eq!(median(&mut [9, 1, 5]), Some(5));
        assert_eq!(weighted_median(vec![(9, 1), (1, 1), (5, 10)]), Some(5));
        assert_eq!(weighted_median(vec![(900, 3), (0, 200), (700, 1)]), Some(0));
        assert_eq!(weighted_median(vec![(0, 2), (7, 2)]), Some(7));
        assert_eq!(weighted_median(vec![(4, 0)]), None);
    }

    #[test]
    fn the_measured_cost_matches_a_replay_without_a_window() {
        let sessions = [growing()];
        assert!((total(&measured(&sessions)) - 315_000.0).abs() < 1e-6);
        let after = After { post: 40_000.0, post_read: 10_000.0, summary: 1_000.0 };
        let (units, compacts) = growth(&sessions, None, &after);
        assert!((total(&units) - 315_000.0).abs() < 1e-6);
        assert_eq!(compacts, 0);
    }

    #[test]
    fn a_small_window_compacts_more_often_and_pays_for_it() {
        let after = After { post: 40_000.0, post_read: 10_000.0, summary: 1_000.0 };
        let (units, compacts) = growth(&[growing()], Some(120_000), &after);
        assert_eq!(compacts, 2);
        assert!((total(&units) - 451_000.0).abs() < 1e-6);
    }

    #[test]
    fn a_five_minute_cache_pays_again_after_a_pause() {
        assert!((total(&five_minute(&[growing()])) - 260_000.0).abs() < 1e-6);
    }

    #[test]
    fn the_window_comes_from_real_compactions_and_advice_needs_a_matching_replay() {
        let squeeze = |pre: u64| Compaction {
            auto: true,
            pre,
            ctx: 40_000,
            read: 10_000,
            summary: 1_000,
            ..Compaction::default()
        };
        let mut one = growing();
        one.compactions = vec![squeeze(167_000), squeeze(168_400), squeeze(169_000)];
        assert_eq!(effective_window(&[one.clone()]), Some(200_000));
        assert_eq!(effective_window(&[growing()]), None);
        assert_eq!(After::of(&[one.clone()]), After { post: 40_000.0, post_read: 10_000.0, summary: 1_000.0 });
        let advice = window_advice(&[one], Some(200_000));
        assert_eq!((advice.replay, advice.real, advice.trusted, advice.best), (0, 3, false, None));
        let calm = window_advice(&[growing()], None);
        assert_eq!((calm.replay, calm.real, calm.trusted, calm.best), (0, 0, true, None));
        assert!(calm.rows.iter().all(|(window, saving)| *window <= 200_000 && *saving <= 0.0));
    }

    #[test]
    fn extra_start_load_is_written_once_and_read_after_that() {
        let units = load_units(&[growing()], 1_000.0);
        assert!((total(&units) - 2_200.0).abs() < 1e-9);
    }
}
