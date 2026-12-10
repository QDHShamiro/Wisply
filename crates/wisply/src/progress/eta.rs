use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

pub const FOLDER: &str = "learned";
pub const HISTORY: &str = "history.tsv";
pub const ACCURACY: &str = "accuracy.tsv";
pub const TURN: &str = "turn";
pub const HISTORY_KEEP: usize = 6000;
const ACCURACY_KEEP: usize = 900;
const LINE_ROOM: u64 = 48;
const POOL_MIN: usize = 20;
const LEFT_MIN: usize = 5;
const PACE_FROM: u64 = 20;
const FACTOR_MIN: usize = 5;
const SPREAD_MIN: usize = 10;
const RECENT: usize = 60;
const FACTOR_LOW: f64 = 0.25;
const FACTOR_HIGH: f64 = 4.0;
const HISTORY_ERROR: f64 = 1.2;
const STEPS_ERROR: f64 = 0.8;
const ERROR_FLOOR: f64 = 0.2;

pub const BY_HISTORY: char = 'h';
pub const BY_STEPS: char = 's';
pub const SHOWN: char = 'b';

#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub kind: String,
    pub word: String,
    pub size: u8,
    pub secs: u64,
}

impl Past {
    fn parse(line: &str) -> Option<Past> {
        let mut parts = line.split('\t');
        let (kind, word, size, secs) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
        Some(Past { kind: kind.into(), word: word.into(), size: size.parse().ok()?, secs: secs.trim().parse().ok()? })
    }

    pub fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}", self.kind, self.word, self.size, self.secs)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub source: char,
    pub predicted: u64,
    pub max: u64,
    pub actual: u64,
}

impl Sample {
    fn parse(line: &str) -> Option<Sample> {
        let mut parts = line.split('\t');
        let source = parts.next()?.chars().next()?;
        let mut number = || parts.next()?.trim().parse::<u64>().ok();
        Some(Sample { source, predicted: number()?, max: number()?, actual: number()? })
    }

    pub fn line(&self) -> String {
        format!("{}\t{}\t{}\t{}", self.source, self.predicted, self.max, self.actual)
    }

    fn ratio(&self) -> f64 {
        seconds(self.actual) / seconds(self.predicted)
    }
}

#[derive(Default)]
pub struct Book {
    pub past: Vec<Past>,
    pub samples: Vec<Sample>,
}

pub fn dir(progress: &Path) -> PathBuf {
    progress.join(FOLDER)
}

impl Book {
    pub fn load(progress: &Path) -> Book {
        let read = |name: &str| fs::read_to_string(dir(progress).join(name)).unwrap_or_default();
        Book {
            past: read(HISTORY).lines().filter_map(Past::parse).collect(),
            samples: read(ACCURACY).lines().filter_map(Sample::parse).collect(),
        }
    }

    fn recent(&self, source: char) -> Vec<Sample> {
        let own = self.samples.iter().rev().filter(|s| s.source == source && s.predicted > 0 && s.actual > 0);
        own.take(RECENT).copied().collect()
    }
}

fn append(progress: &Path, name: &str, line: &str, keep: usize) {
    let folder = dir(progress);
    let file = folder.join(name);
    let open = || OpenOptions::new().create(true).append(true).open(&file);
    let handle = open().or_else(|_| fs::create_dir_all(&folder).and_then(|()| open()));
    let Ok(mut handle) = handle else { return };
    if handle.write_all(format!("{line}\n").as_bytes()).is_err() {
        return;
    }
    let big = handle.metadata().is_ok_and(|m| m.len() > keep as u64 * LINE_ROOM);
    if big && let Ok(text) = fs::read_to_string(&file) {
        let lines: Vec<&str> = text.lines().collect();
        let tail = &lines[lines.len().saturating_sub(keep * 3 / 4)..];
        let _ = fs::write(&file, tail.join("\n") + "\n");
    }
}

pub fn remember(progress: &Path, past: &Past) {
    append(progress, HISTORY, &past.line(), HISTORY_KEEP);
}

pub fn score(progress: &Path, sample: &Sample) {
    append(progress, ACCURACY, &sample.line(), ACCURACY_KEEP);
}

fn seconds(value: u64) -> f64 {
    f64::from(u32::try_from(value.max(1)).unwrap_or(u32::MAX))
}

fn whole(value: f64) -> u64 {
    value.round().clamp(1.0, f64::from(u32::MAX)) as u64
}

fn at(mut values: Vec<f64>, tenths: usize) -> Option<f64> {
    values.sort_by(f64::total_cmp);
    values.get((values.len() * tenths / 10).min(values.len().saturating_sub(1))).copied()
}

pub struct Ask<'a> {
    pub kind: &'a str,
    pub word: &'a str,
    pub size: u8,
    pub elapsed: u64,
    pub steps: Option<(usize, usize)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Guess {
    pub left: u64,
    pub max: u64,
    pub by_history: u64,
    pub by_steps: u64,
}

pub fn from_history(book: &Book, ask: &Ask) -> Option<(u64, u64)> {
    let alive = |fits: &dyn Fn(&Past) -> bool| -> Vec<f64> {
        let own = book.past.iter().filter(|p| p.kind == ask.kind && p.secs > ask.elapsed && fits(p));
        own.map(|p| seconds(p.secs - ask.elapsed)).collect()
    };
    let mut left = alive(&|p| p.word == ask.word && p.size == ask.size);
    if left.len() < POOL_MIN {
        left = alive(&|p| p.size == ask.size);
    }
    if left.len() < POOL_MIN {
        left = alive(&|_| true);
    }
    if left.len() < LEFT_MIN {
        return None;
    }
    let half = at(left.clone(), 5)?;
    Some((whole(half), whole(at(left, 9)?)))
}

fn from_steps(ask: &Ask) -> Option<u64> {
    let (done, left) = ask.steps?;
    let known = done > 0 && left > 0 && ask.elapsed >= PACE_FROM;
    known.then(|| whole(seconds(ask.elapsed) * seconds(left as u64) / seconds(done as u64)))
}

fn factor(samples: &[Sample]) -> f64 {
    if samples.len() < FACTOR_MIN {
        return 1.0;
    }
    at(samples.iter().map(Sample::ratio).collect(), 5).unwrap_or(1.0).clamp(FACTOR_LOW, FACTOR_HIGH)
}

fn error(samples: &[Sample], factor: f64, unknown: f64) -> f64 {
    if samples.len() < FACTOR_MIN {
        return unknown;
    }
    let off = samples.iter().map(|s| (s.ratio() / factor).ln().abs()).collect();
    at(off, 5).unwrap_or(unknown).max(ERROR_FLOOR)
}

pub fn guess(book: &Book, ask: &Ask) -> Option<Guess> {
    let history = from_history(book, ask);
    let steps = from_steps(ask);
    let learned = |source: char, unknown: f64| {
        let samples = book.recent(source);
        let by = factor(&samples);
        (by, error(&samples, by, unknown))
    };
    let mut parts: Vec<(f64, f64)> = Vec::new();
    let mut ceiling = None;
    if let Some((half, high)) = history {
        let (by, off) = learned(BY_HISTORY, HISTORY_ERROR);
        parts.push((seconds(half) * by, off.powi(-2)));
        ceiling = Some(seconds(high) * by);
    }
    if let Some(pace) = steps {
        let (by, off) = learned(BY_STEPS, STEPS_ERROR);
        parts.push((seconds(pace) * by, off.powi(-2)));
    }
    let weight: f64 = parts.iter().map(|(_, w)| w).sum();
    if weight <= 0.0 {
        return None;
    }
    let left = (parts.iter().map(|(value, w)| value.max(1.0).ln() * w).sum::<f64>() / weight).exp();
    let shown = book.recent(SHOWN);
    let spread = (shown.len() >= SPREAD_MIN).then(|| at(shown.iter().map(Sample::ratio).collect(), 9)).flatten();
    let max = spread.map(|s| left * s).or(ceiling).unwrap_or(left * 2.0).max(left * 1.2);
    Some(Guess {
        left: whole(left),
        max: whole(max),
        by_history: history.map_or(0, |(half, _)| half),
        by_steps: steps.unwrap_or(0),
    })
}

pub fn quality(book: &Book) -> Option<(usize, usize, usize)> {
    let shown = book.recent(SHOWN);
    if shown.is_empty() {
        return None;
    }
    let share = |hit: &dyn Fn(&Sample) -> bool| shown.iter().filter(|s| hit(s)).count() * 100 / shown.len();
    let near = share(&|s| (0.5..=2.0).contains(&s.ratio()));
    Some((shown.len(), near, share(&|s| s.actual <= s.max)))
}
