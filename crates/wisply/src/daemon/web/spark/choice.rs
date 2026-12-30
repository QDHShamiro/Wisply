//! Which control of the page is meant, learned from pages where the right one is known. Every control gets points for
//! a few signs: how close its name is by meaning, whether it is there for the same purpose, whether the words are
//! alike. "None of them" is a choice too, so the share of the best one says how far it can be trusted.

use std::collections::HashSet;

use super::purpose;

/// Words that say nothing about which control is meant.
const FILL: &[&str] = &[
    "the", "a", "an", "to", "of", "for", "in", "on", "and", "or", "my", "your", "this", "that", "me", "show", "open",
    "go", "page", "der", "die", "das", "den", "dem", "ein", "eine", "einen", "zu", "zur", "zum", "von", "fuer", "im",
    "am", "auf", "und", "oder", "mein", "meine", "dein", "deine", "diese", "dieser", "dieses", "mir", "zeig", "zeige",
    "oeffne", "oeffnen", "gehe", "seite", "bitte", "please", "i", "want", "ich", "will", "moechte",
];
/// The best names whose middle says how crowded the page is around the words.
const CROWD: usize = 8;
const SIGNS: usize = 10;
const NONE: usize = 14;
/// What each sign of `signs` counts, learned from 2,726 wordings in English and German for 115 pages. The limit in
/// `spark.rs` and the number of signs come from the same pages, each time from those left out of the learning.
const WEIGHTS: [f32; SIGNS] = [6.8835, 3.4646, 7.9269, 1.6006, 1.0597, -1.4933, 0.1392, -2.9333, -0.1431, 2.5069];
const NOBODY: [f32; NONE] =
    [5.4399, 0.2324, 2.3453, -0.8109, -0.0454, 0.6271, 0.3337, -0.625, 0.0517, 0.5296, 1.4103, -0.8792, 0.0795, 0.7296];

/// A text the way the signs look at it.
struct Text {
    norm: Vec<String>,
    words: Vec<String>,
    grams: HashSet<[char; 3]>,
    exact: purpose::Purposes,
    inside: purpose::Purposes,
}

impl Text {
    fn new(text: &str) -> Text {
        let norm = purpose::norm(text);
        let told: Vec<String> = norm.iter().filter(|w| !FILL.contains(&w.as_str())).cloned().collect();
        let line: Vec<char> = format!(" {} ", norm.join(" ")).chars().collect();
        Text {
            words: if told.is_empty() { norm.clone() } else { told },
            grams: line.windows(3).map(|w| [w[0], w[1], w[2]]).collect(),
            exact: purpose::exact(text),
            inside: purpose::inside(text),
            norm,
        }
    }

    fn purposes(&self) -> &purpose::Purposes {
        if self.exact.is_empty() { &self.inside } else { &self.exact }
    }
}

/// Words that begin alike: six letters, or all of the shorter one from four on.
fn alike(a: &str, b: &str) -> bool {
    let short = a.chars().count().min(b.chars().count());
    a == b || (short >= 4 && a.chars().take(short.min(6)).eq(b.chars().take(short.min(6))))
}

/// The part of `these` that has a word like it among `those`.
fn covered(these: &[String], those: &[String]) -> f32 {
    let hit = these.iter().filter(|a| those.iter().any(|b| alike(a, b))).count();
    hit as f32 / these.len().max(1) as f32
}

fn flag(on: bool) -> f32 {
    f32::from(u8::from(on))
}

/// The highest scores first.
fn sorted(scores: &[f32]) -> Vec<f32> {
    let mut high = scores.to_vec();
    high.sort_by(|a, b| b.total_cmp(a));
    high
}

fn middle(high: &[f32]) -> f32 {
    let top = &high[..high.len().min(CROWD)];
    top.iter().sum::<f32>() / top.len().max(1) as f32
}

/// The signs of every control, and those for "none of them".
fn signs(said: &Text, names: &[Text], scores: &[f32]) -> (Vec<[f32; SIGNS]>, [f32; NONE]) {
    let high = sorted(scores);
    let (top, next, crowd) = (high[0], high.get(1).copied().unwrap_or(0.0), middle(&high));
    let first = (0..scores.len()).reduce(|a, b| if scores[b] > scores[a] { b } else { a });
    let same: Vec<bool> = names.iter().map(|n| purpose::share(&said.exact, &n.exact)).collect();
    let alone = same.iter().filter(|s| **s).count() == 1;
    let rows = names.iter().zip(scores).enumerate().map(|(i, (name, &score))| {
        let shared = said.grams.intersection(&name.grams).count() as f32;
        [
            score,
            score - if first == Some(i) { next } else { top },
            score - crowd,
            flag(same[i]),
            flag(purpose::share(&said.inside, &name.inside)),
            flag(purpose::clash(said.purposes(), name.purposes())),
            covered(&said.words, &name.words),
            covered(&name.words, &said.words),
            2.0 * shared / (said.grams.len() + name.grams.len()).max(1) as f32,
            flag(same[i] && alone),
        ]
    });
    let rows: Vec<[f32; SIGNS]> = rows.collect();
    let near = |span: f32| scores.iter().filter(|s| **s > top - span).count() as f32;
    let lead = first.map_or([0.0; SIGNS], |i| rows[i]);
    let none = [
        1.0,
        top,
        top - next,
        top - crowd,
        said.words.len().min(5) as f32 / 5.0,
        flag(!said.exact.is_empty()),
        flag(!said.inside.is_empty()),
        (names.len() as f32).ln() / 5.0,
        near(0.1) / 10.0,
        near(0.2) / 20.0,
        lead[3],
        lead[6],
        lead[8],
        top * top,
    ];
    (rows, none)
}

/// The control that is meant most likely, and its share from 0 to 1. Controls with the very same name count together.
/// `scores` says how close each name is by meaning, from 0 to 1.
pub fn best(said: &str, names: &[&str], scores: &[f32]) -> Option<(usize, f32)> {
    if names.is_empty() || names.len() != scores.len() {
        return None;
    }
    let texts: Vec<Text> = names.iter().map(|n| Text::new(n)).collect();
    let (rows, none) = signs(&Text::new(said), &texts, scores);
    let points: Vec<f32> = rows.iter().map(|r| dot(r, &WEIGHTS)).collect();
    let nobody = dot(&none, &NOBODY);
    let most = points.iter().copied().fold(nobody, f32::max);
    let part = |p: f32| (p - most).exp();
    let all: f32 = points.iter().copied().map(part).sum::<f32>() + part(nobody);
    let pick = (0..points.len()).max_by(|a, b| points[*a].total_cmp(&points[*b]).then(b.cmp(a)))?;
    let same = points.iter().zip(&texts).filter(|(_, t)| t.norm == texts[pick].norm);
    Some((pick, same.map(|(p, _)| part(*p)).sum::<f32>() / all))
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Pages with the scores of the model and what the learning said about them.
    const CASES: &str = include_str!("choice-cases.json");

    #[test]
    fn the_choice_says_what_was_learned() {
        let cases: serde_json::Value = serde_json::from_str(CASES).unwrap();
        for case in cases.as_array().unwrap() {
            let said = case["said"].as_str().unwrap();
            let names: Vec<&str> = case["names"].as_array().unwrap().iter().filter_map(|n| n.as_str()).collect();
            let scores: Vec<f32> =
                case["scores"].as_array().unwrap().iter().filter_map(|n| n.as_f64()).map(|n| n as f32).collect();
            let (pick, share) = best(said, &names, &scores).unwrap();
            assert_eq!(names[pick], case["pick"].as_str().unwrap(), "{said}");
            let want = case["share"].as_f64().unwrap() as f32;
            assert!((share - want).abs() < 0.01, "{said}: {share} instead of {want}");
        }
    }

    #[test]
    fn the_signs_of_words_and_letters() {
        let of = |a: &str, b: &str| {
            let (rows, none) = signs(&Text::new(a), &[Text::new(b), Text::new("Home")], &[0.75, 0.25]);
            (rows[0], none)
        };
        let (row, none) = of("show my settings", "Setting overview");
        assert_eq!((row[0], row[1], row[2], row[6], row[7]), (0.75, 0.5, 0.25, 1.0, 0.5));
        assert_eq!((none[1], none[2], none[3], none[4]), (0.75, 0.5, 0.25, 0.2));
        assert_eq!((none[8], none[9], none[11], none[12]), (0.1, 0.05, 1.0, row[8]));
        assert_eq!(of("Docs", "docs!").0[8], 1.0);
        assert!(alike("download", "downloads") && !alike("log", "login") && !alike("sign", "side"));
        assert_eq!(of("log in", "Sign up").0[5], 1.0, "a new account is the opposite of logging in");
    }

    #[test]
    fn the_same_name_twice_is_one_choice() {
        let twice = best("Docs", &["Docs", "docs", "Home"], &[0.99, 0.99, 0.1]).unwrap();
        let once = best("Docs", &["Docs", "Home"], &[0.99, 0.1]).unwrap();
        assert_eq!((twice.0, once.0), (0, 0));
        assert!(twice.1 > 0.5 && once.1 > 0.5, "{twice:?} {once:?}");
        assert_eq!(best("Docs", &[], &[]), None);
    }
}
