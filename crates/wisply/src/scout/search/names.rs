//! The files of a project that are named after what a question asks.
use super::TEST;
use std::collections::HashMap;

/// How many files are shown, in how many names a word may stand and how long it has to be.
const SHOWN: usize = 8;
const MOST: usize = 12;
const WORD: usize = 4;

/// What a file is called: its name without the ending, for `mod.rs` or `index.ts` the name of its folder.
fn own(path: &str) -> String {
    let mut parts = path.rsplit('/');
    let file = parts.next().unwrap_or_default();
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let folder = parts.next().filter(|_| matches!(stem, "mod" | "index" | "lib" | "main" | "__init__"));
    folder.unwrap_or(stem).to_lowercase()
}

/// The files with a word of the question in their name, the rarest word first. The code often says it with other words
/// than the question ("cut" for "truncate"), the name of the file mostly does not.
pub fn namesakes(files: &[String], words: &[String]) -> Vec<usize> {
    let names: Vec<(usize, String)> =
        files.iter().enumerate().filter(|(_, f)| !TEST.is_match(f)).map(|(i, f)| (i, own(f))).collect();
    let mut worth: HashMap<usize, f64> = HashMap::new();
    for word in words.iter().filter(|w| w.chars().count() >= WORD) {
        let hits: Vec<usize> = names.iter().filter(|(_, n)| n.contains(word.as_str())).map(|(i, _)| *i).collect();
        for file in hits.iter().filter(|_| hits.len() <= MOST) {
            *worth.entry(*file).or_default() += 1.0 / hits.len() as f64;
        }
    }
    let mut best: Vec<(usize, f64)> = worth.into_iter().collect();
    best.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| (files[a.0].len(), a.0).cmp(&(files[b.0].len(), b.0))));
    best.into_iter().take(SHOWN).map(|(file, _)| file).collect()
}
