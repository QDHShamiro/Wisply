//! A question in German, in the English words code is written in. Only this way round: what stands in the code stays
//! as it is, so a German word never makes two English ones mean the same.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use wisply_memory::fold;

use super::model;

/// German words and what they are in English, the closest word first.
const LIST: &str = include_str!("german.txt");
const SMALL: &str = "der die das den dem des und oder ist ein eine einen einem einer eines nicht mit von zu wie was \
    wo wir ich wird werden wurde worden auf aus bei bis für im in ins am an als auch dass damit denn doch durch er es \
    sie sich so um vom vor wann warum weil wenn wer welche welcher welches welchen über unter nach noch nur ob ohne \
    seine seiner seinen ihre ihren man zum zur zwischen statt gegen ab hat haben sind war etwas sein seit überhaupt \
    danach davon woher wodurch diese dieser dieses diesen alle allen gibt bevor nachdem während";
/// The small words of an English question, without those that are German ones too.
const SMALL_ENGLISH: &str = "the a of is are how what where when which does do we to for and or that with";
const ENDINGS: &[&str] = &["ten", "tet", "en", "er", "es", "em", "et", "te", "st", "e", "n", "t", "s"];
/// What the words of the list lose, so that another form of them is found.
const PLAIN: &[&str] = &["en", "n", "e"];
/// A word keeps this many letters without its ending, and so does each part of a joined one.
const ROOT: usize = 4;
const MOST: usize = 3;
const MOST_OF_PART: usize = 2;

#[derive(Default)]
struct Words {
    whole: HashMap<String, Vec<&'static str>>,
    roots: HashMap<String, Vec<&'static str>>,
}

impl Words {
    /// Of two meanings the first one stays.
    fn put(&mut self, word: &str, english: &[&'static str]) {
        let word = fold(&word.to_lowercase());
        if let Some(root) = PLAIN.iter().find_map(|e| rooted(&word, e)) {
            self.roots.entry(root.to_string()).or_insert_with(|| english.to_vec());
        }
        self.whole.entry(word).or_insert_with(|| english.to_vec());
    }
}

static WORDS: LazyLock<Words> = LazyLock::new(|| {
    let mut words = Words::default();
    for (german, english) in LIST.lines().filter_map(|line| line.split_once(':')) {
        let english: Vec<&'static str> = english.split_whitespace().take(MOST).collect();
        german.split_whitespace().for_each(|word| words.put(word, &english));
    }
    for group in wisply_memory::word_groups() {
        let english: Vec<&'static str> = group.iter().copied().filter(|w| model::known(w)).take(MOST).collect();
        let german = group.iter().filter(|w| !english.is_empty() && !model::known(w));
        german.for_each(|word| words.put(word, &english));
    }
    words
});

static SMALL_WORDS: LazyLock<HashSet<&'static str>> = LazyLock::new(|| SMALL.split_whitespace().collect());

fn rooted<'a>(word: &'a str, ending: &str) -> Option<&'a str> {
    word.strip_suffix(ending).filter(|root| root.chars().count() >= ROOT)
}

fn find(word: &str) -> Option<&'static [&'static str]> {
    let words = &*WORDS;
    let look = |w: &str| words.whole.get(w).or_else(|| words.roots.get(w)).map(Vec::as_slice);
    look(word).or_else(|| ENDINGS.iter().filter_map(|e| rooted(word, e)).find_map(look))
}

/// A word that says nothing on its own.
pub fn small(low: &str) -> bool {
    SMALL_WORDS.contains(low)
}

/// Whether a question is in German: by its small words, and without any by a word only German has.
pub fn asked(question: &str) -> bool {
    let (mut german, mut english, mut only) = (0, 0, false);
    for word in question.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()) {
        let low = word.to_lowercase();
        german += usize::from(small(&low));
        english += usize::from(SMALL_ENGLISH.split(' ').any(|w| w == low));
        only |= !model::known(&low) && WORDS.whole.contains_key(&fold(&low));
    }
    german > english || german == english && only
}

/// A German word in English, the closest word first; nothing for one that is not known. A joined word is told by its
/// two parts, cut where both are longest.
pub fn english(word: &str) -> Vec<&'static str> {
    let word = fold(&word.to_lowercase());
    if let Some(known) = find(&word) {
        return known.to_vec();
    }
    let long = word.chars().count();
    let cuts = word.char_indices().enumerate().filter(|(n, _)| (ROOT..=long.saturating_sub(ROOT)).contains(n));
    let parts = cuts.filter_map(|(n, (at, _))| {
        let (first, second) = word.split_at(at);
        Some((n.min(long - n), find(first)?, find(second)?))
    });
    let best = parts.max_by_key(|(shorter, ..)| *shorter);
    let some = |words: &'static [&'static str]| words.iter().take(MOST_OF_PART).copied();
    best.map(|(_, first, second)| some(first).chain(some(second)).collect()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_words_are_told_in_english_in_every_form() {
        for (word, told) in [
            ("schreibt", "write"),
            ("Geschrieben", "write"),
            ("loeschen", "delete"),
            ("gelöscht", "delete"),
            ("findet", "find"),
            ("Zeilenumbruch", "newline"),
            ("Dateigröße", "size"),
            ("Zustandsdatei", "file"),
        ] {
            assert!(english(word).contains(&told), "{word}: {:?}", english(word));
        }
        assert!(english("xylqwertz").is_empty() && english("").is_empty());
    }

    #[test]
    fn only_a_german_question_is_german() {
        for question in ["wo wird das Passwort gespeichert", "Passwort verschlüsseln", "wie startet der Daemon"] {
            assert!(asked(question), "{question}");
        }
        for question in ["where is the rest of the art stored", "retry after a timeout", "read_view", ""] {
            assert!(!asked(question), "{question}");
        }
    }

    #[test]
    fn every_line_of_the_list_has_both_sides() {
        for line in LIST.lines() {
            let (german, english) = line.split_once(':').unwrap_or_default();
            assert!(!german.trim().is_empty() && !english.trim().is_empty(), "{line}");
        }
    }
}
