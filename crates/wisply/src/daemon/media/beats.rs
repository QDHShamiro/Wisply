//! The beat of the music, the loud spots, and whether the cuts lie on the beat.

use std::path::Path;
use std::time::Duration;

use super::tools::{self, fine_clock};

const RATE: u32 = 11_025;
/// 11.6 ms: a beat is told to about that.
const HOP: usize = 128;
const HOPS_S: f64 = RATE as f64 / HOP as f64;
const SOUND_WAIT: Duration = Duration::from_secs(45);
const SLOWEST: f64 = 70.0;
const FASTEST: f64 = 180.0;
const BPM_STEP: f64 = 0.25;
/// So many beats in a row have to agree.
const ROW: usize = 8;
/// How much of the onsets has to come back beat after beat.
const STEADY: f64 = 0.12;
/// A smaller rise is only how a steady tone falls into the hops.
const HEARD: f64 = 0.05;
const LOUD: usize = 6;
const LOUD_APART_S: f64 = 0.4;
const LOUD_OVER: f64 = 3.0;
const ON_BEAT_S: f64 = 0.08;
const CUTS: usize = 12;

#[derive(Debug, Default, PartialEq)]
pub struct Beats {
    /// Beats per minute and the time of the first one.
    pub beat: Option<(f64, f64)>,
    pub loud: Vec<f64>,
}

/// How much louder each moment is than the one before, in the low, the middle and the high sounds together.
fn onsets(pcm: &[i16]) -> Vec<f64> {
    let keep = |hertz: f64| (-2.0 * std::f64::consts::PI * hertz / f64::from(RATE)).exp();
    let (low_keep, mid_keep) = (keep(150.0), keep(2000.0));
    let (mut low, mut mid) = (0.0, 0.0);
    let mut before = [0.0f64; 3];
    let mut out = Vec::with_capacity(pcm.len() / HOP);
    for hop in pcm.as_chunks::<HOP>().0 {
        let mut power = [0.0f64; 3];
        for v in hop {
            let v = f64::from(*v) / 32768.0;
            low = low * low_keep + v * (1.0 - low_keep);
            mid = mid * mid_keep + v * (1.0 - mid_keep);
            for (sum, band) in power.iter_mut().zip([low, mid - low, v - mid]) {
                *sum += band * band;
            }
        }
        let now = power.map(|p| (1.0 + 1000.0 * p / HOP as f64).ln());
        let rise: f64 = now.iter().zip(&before).map(|(a, b)| (a - b).max(0.0)).sum();
        out.push(if rise < HEARD { 0.0 } else { rise });
        before = now;
    }
    // the start of the sound itself is no beat
    if let Some(first) = out.first_mut() {
        *first = 0.0;
    }
    out
}

fn between(all: &[f64], at: f64) -> f64 {
    let i = at as usize;
    let part = at - i as f64;
    all.get(i).copied().unwrap_or(0.0) * (1.0 - part) + all.get(i + 1).copied().unwrap_or(0.0) * part
}

fn tempo(onsets: &[f64]) -> Option<(f64, f64)> {
    let longest = (60.0 / SLOWEST * HOPS_S * ROW as f64).ceil() as usize + 2;
    if onsets.len() < longest * 3 / 2 {
        return None;
    }
    let mean = onsets.iter().sum::<f64>() / onsets.len() as f64;
    let flat: Vec<f64> = onsets.iter().map(|v| v - mean).collect();
    let same = |lag: usize| flat.iter().zip(&flat[lag..]).map(|(a, b)| a * b).sum::<f64>();
    let whole = same(0);
    if whole <= 0.0 {
        return None;
    }
    // neighbours count too: no player and no encoder hits the same hundredth each time
    let raw: Vec<f64> = (0..longest).map(|lag| same(lag) / whole).collect();
    let near: Vec<f64> = (0..longest)
        .map(|i| {
            let around = &raw[i.saturating_sub(1)..(i + 2).min(longest)];
            around.iter().sum::<f64>() / around.len() as f64
        })
        .collect();
    let steps = ((FASTEST - SLOWEST) / BPM_STEP) as usize;
    let score = |bpm: f64| {
        let period = 60.0 / bpm * HOPS_S;
        (1..=ROW).map(|k| between(&near, period * k as f64)).sum::<f64>() / ROW as f64
    };
    let all = (0..=steps).map(|i| SLOWEST + i as f64 * BPM_STEP).map(|bpm| (score(bpm), bpm));
    let (best, bpm) = all.max_by(|a, b| a.0.total_cmp(&b.0))?;
    if best < STEADY {
        return None;
    }
    let period = 60.0 / bpm * HOPS_S;
    let on = |first: usize| {
        let beats = (onsets.len() as f64 / period) as usize;
        (0..beats).map(|k| between(onsets, first as f64 + k as f64 * period)).sum::<f64>()
    };
    let first = (0..period.ceil() as usize).max_by(|a, b| on(*a).total_cmp(&on(*b)))?;
    Some((bpm, first as f64 / HOPS_S))
}

fn loud(onsets: &[f64]) -> Vec<f64> {
    let n = onsets.len().max(1) as f64;
    let mean = onsets.iter().sum::<f64>() / n;
    let spread = (onsets.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / n).sqrt();
    let mut order: Vec<usize> = (0..onsets.len()).filter(|i| onsets[*i] > mean + LOUD_OVER * spread).collect();
    order.sort_by(|a, b| onsets[*b].total_cmp(&onsets[*a]));
    let mut out: Vec<f64> = Vec::new();
    for i in order {
        let at = i as f64 / HOPS_S;
        if out.len() < LOUD && out.iter().all(|t| (t - at).abs() >= LOUD_APART_S) {
            out.push(at);
        }
    }
    out.sort_by(f64::total_cmp);
    out
}

pub fn of(pcm: &[i16]) -> Beats {
    let onsets = onsets(pcm);
    Beats { beat: tempo(&onsets), loud: loud(&onsets) }
}

/// Reads the sound of a file or a stream from `lo` on for `span` seconds.
pub fn read(home: &Path, src: &str, heads: Option<&str>, lo: f64, span: f64) -> Option<Beats> {
    let ffmpeg = tools::ffmpeg(home)?;
    let mut args = tools::input(&ffmpeg, src, heads, lo, Some(span));
    args.extend(["-vn", "-sn", "-ac", "1", "-ar", &RATE.to_string(), "-f", "s16le", "-"].map(String::from));
    let ran = tools::run(&ffmpeg, &args, SOUND_WAIT).ok().filter(|r| r.ok)?;
    let pcm: Vec<i16> = ran.bytes.as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
    Some(of(&pcm))
}

/// One line for the answer; the times count from `lo`. `None` when there is nothing to tell.
pub fn line(beats: &Beats, cuts: &[f64], lo: f64) -> Option<String> {
    let mut parts = Vec::new();
    let times = |all: &[f64], by: f64| all.iter().map(|t| fine_clock(t + by)).collect::<Vec<_>>().join(" ");
    if let Some((bpm, first)) = beats.beat {
        parts.push(format!("{bpm:.0} bpm, first beat {}, then every {:.2} s", fine_clock(first + lo), 60.0 / bpm));
    }
    if !beats.loud.is_empty() {
        parts.push(format!("loud at {}", times(&beats.loud, lo)));
    }
    if !cuts.is_empty() {
        let on = beats.beat.map_or(String::new(), |(bpm, first)| {
            let period = 60.0 / bpm;
            let off = |t: f64| ((t - lo - first) / period).fract().abs() * period;
            let hits = cuts.iter().filter(|t| off(**t).min(period - off(**t)) <= ON_BEAT_S).count();
            format!(", {hits} of {} on a beat", cuts.len())
        });
        let more = if cuts.len() > CUTS { format!(" +{}", cuts.len() - CUTS) } else { String::new() };
        parts.push(format!("cuts at {}{more}{on}", times(&cuts[..cuts.len().min(CUTS)], 0.0)));
    }
    (!parts.is_empty()).then(|| format!("sound and cuts: {}", parts.join(" | ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Short hits over a quiet hum, the first one after `first` seconds.
    fn hits(bpm: f64, first: f64, seconds: f64) -> Vec<i16> {
        let every = 60.0 / bpm;
        (0..(seconds * f64::from(RATE)) as usize)
            .map(|i| {
                let t = i as f64 / f64::from(RATE);
                let since = if t < first { 9.0 } else { (t - first) % every };
                let hum = (t * 220.0 * std::f64::consts::TAU).sin() * 400.0;
                let hit = (t * 90.0 * std::f64::consts::TAU).cos() * 20_000.0 * (-since * 30.0).exp();
                (hum + hit) as i16
            })
            .collect()
    }

    #[test]
    fn a_steady_beat_is_measured_and_a_hum_has_none() {
        for (bpm, first) in [(120.0, 0.3), (92.0, 0.1), (150.0, 0.25)] {
            let (got, at) = of(&hits(bpm, first, 20.0)).beat.expect("a beat");
            assert!((got - bpm).abs() <= 1.0, "{bpm}: {got}");
            assert!((at - first).abs() <= 0.04, "{bpm}: {at}");
        }
        assert_eq!(of(&hits(120.0, 99.0, 20.0)).beat, None);
        assert_eq!(of(&[]), Beats::default());
    }

    #[test]
    fn loud_spots_and_cuts_on_the_beat_are_told_in_one_line() {
        let mut pcm = hits(120.0, 99.0, 12.0);
        for at in [3.0, 8.0] {
            let from = (at * f64::from(RATE)) as usize;
            pcm[from..from + 900]
                .iter_mut()
                .enumerate()
                .for_each(|(i, v)| *v = if i % 20 < 10 { 30_000 } else { -30_000 });
        }
        let loud = of(&pcm).loud;
        assert!(loud.len() >= 2 && [3.0, 8.0].iter().all(|t| loud.iter().any(|l| (l - t).abs() < 0.05)), "{loud:?}");
        let beats = Beats { beat: Some((120.0, 0.5)), loud: vec![3.0] };
        assert_eq!(
            line(&beats, &[61.0, 62.26], 60.0).as_deref(),
            Some(
                "sound and cuts: 120 bpm, first beat 1:00.5, then every 0.50 s | loud at 1:03.0 | cuts at 1:01.0 1:02.3, 1 of 2 on a beat"
            )
        );
        assert_eq!(line(&Beats::default(), &[], 0.0), None);
    }
}
