//! Which spots of a video speak of a question. Whoever asked reads them, no model answers.

use std::path::Path;
use std::time::Duration;

use super::super::memory::embed;
use super::super::web;
use super::tell::paragraphs;
use super::tools::Seg;

const WINDOW_S: f64 = 20.0;
/// A long video is cut into longer spots, so that there are at most about so many.
const SPOTS: f64 = 120.0;
const MOST: usize = 6;
const CHARS: usize = 2400;
const MODEL_WAIT: Duration = Duration::from_secs(6);
/// How near a spot has to be to the question for the model, and how near to the best one.
const MEANS: f32 = 0.38;
const BELOW_BEST: f32 = 0.12;
/// Words count this much beside the meaning.
const WORDS: f32 = 0.15;
/// Without the model so much of the question has to be said.
const COVERED: f64 = 0.5;
const NEAR_BEST: f64 = 0.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub lo: f64,
    pub hi: f64,
    pub text: String,
}

pub fn spots(home: &Path, question: &str, segs: &[Seg], lo: f64, hi: Option<f64>) -> Vec<Spot> {
    let end = hi.or(segs.last().map(|s| s.0 + 1.0)).unwrap_or(lo);
    let window = ((end - lo) / SPOTS).max(WINDOW_S);
    let paras = paragraphs(segs, lo, hi, window);
    let texts: Vec<String> = paras.iter().map(|(_, p)| p.clone()).collect();
    if texts.is_empty() {
        return Vec::new();
    }
    let (words, covered) = web::rank_parts(texts.iter().map(|t| (String::new(), t.clone())).collect(), question);
    let chosen = match meant(home, question, &texts) {
        Some(near) => by_meaning(&near, &words),
        None if covered >= COVERED => by_words(&words),
        None => Vec::new(),
    };
    let until = |i: usize| paras.get(i + 1).map_or(end.max(paras[i].0), |p| p.0).min(paras[i].0 + window * 1.5);
    let all: Vec<Spot> =
        paras.iter().enumerate().map(|(i, (at, p))| Spot { lo: *at, hi: until(i), text: p.clone() }).collect();
    joined(&all, chosen)
}

/// How near each text is to the question, when the model for it runs.
fn meant(home: &Path, question: &str, texts: &[String]) -> Option<Vec<f32>> {
    if !embed::ready(home) {
        return None;
    }
    let asked = embed::embed(home, &[question.to_string()], true, MODEL_WAIT).ok()?.pop()?;
    let all = embed::embed(home, texts, false, MODEL_WAIT).ok().filter(|all| all.len() == texts.len())?;
    let len = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>().sqrt().max(f32::EPSILON);
    let near = |v: &Vec<f32>| asked.iter().zip(v).map(|(a, b)| a * b).sum::<f32>() / (len(&asked) * len(v));
    Some(all.iter().map(near).collect())
}

fn best_first(scores: &[f32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..scores.len()).collect();
    order.sort_by(|a, b| scores[*b].total_cmp(&scores[*a]));
    order.truncate(MOST);
    order
}

fn by_meaning(near: &[f32], words: &[f64]) -> Vec<usize> {
    let most = words.iter().copied().fold(0.0, f64::max).max(f64::EPSILON);
    let scores: Vec<f32> = near.iter().zip(words).map(|(n, w)| n + WORDS * (w / most) as f32).collect();
    let best = scores.iter().copied().fold(0.0, f32::max);
    best_first(&scores).into_iter().filter(|i| near[*i] >= MEANS && scores[*i] >= best - BELOW_BEST).collect()
}

fn by_words(words: &[f64]) -> Vec<usize> {
    let best = words.iter().copied().fold(0.0, f64::max);
    let scores: Vec<f32> = words.iter().map(|w| *w as f32).collect();
    best_first(&scores).into_iter().filter(|i| words[*i] > 0.0 && words[*i] >= best * NEAR_BEST).collect()
}

/// The chosen spots in the order of the video, neighbours as one, the best ones first when they are too much text.
fn joined(all: &[Spot], chosen: Vec<usize>) -> Vec<Spot> {
    let mut left = CHARS;
    let mut kept: Vec<usize> = Vec::new();
    for i in chosen {
        let len = all[i].text.len();
        if kept.is_empty() || len <= left {
            left = left.saturating_sub(len);
            kept.push(i);
        }
    }
    kept.sort_unstable();
    let mut out: Vec<Spot> = Vec::new();
    let mut last = None;
    for i in kept {
        match out.last_mut().filter(|_| last.is_some_and(|l| l + 1 == i)) {
            Some(spot) => {
                spot.hi = all[i].hi;
                spot.text = format!("{} {}", spot.text, all[i].text);
            }
            None => out.push(all[i].clone()),
        }
        last = Some(i);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_question_finds_the_spot_that_speaks_of_it() {
        let say = |i: usize| match i {
            12 => "the glow layer gets a gaussian blur of eighty".to_string(),
            _ => format!("welcome back everyone this is number {i} of our little talk"),
        };
        let segs: Vec<Seg> = (0..30).map(|i| (i as f64 * 10.0, say(i))).collect();
        let home = Path::new("no-home");
        let found = spots(home, "gaussian blur glow", &segs, 0.0, None);
        assert!(found.len() == 1 && found[0].lo == 120.0 && found[0].hi == 140.0, "{found:?}");
        assert!(spots(home, "price of a car in berlin", &segs, 0.0, None).is_empty());
        assert!(spots(home, "gaussian blur glow", &segs, 0.0, Some(60.0)).is_empty(), "outside of the part");
    }

    #[test]
    fn meaning_goes_before_words_and_far_spots_are_left_out() {
        assert_eq!(by_meaning(&[0.2, 0.62, 0.3, 0.6], &[9.0, 0.0, 0.0, 1.0]), vec![1, 3]);
        assert!(by_meaning(&[0.2, 0.3], &[1.0, 0.0]).is_empty());
    }

    #[test]
    fn neighbours_become_one_spot() {
        let all: Vec<Spot> =
            (0..5).map(|i| Spot { lo: f64::from(i), hi: f64::from(i) + 1.0, text: i.to_string() }).collect();
        let got = joined(&all, vec![3, 0, 2]);
        assert_eq!(
            got.iter().map(|s| (s.lo, s.hi, s.text.as_str())).collect::<Vec<_>>(),
            vec![(0.0, 1.0, "0"), (2.0, 4.0, "2 3")]
        );
    }
}
