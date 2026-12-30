//! What a control is for: "Datenschutz" and "Privacy policy" are the same button, "Log in" and "Sign up" never are.
//! `controls.txt` holds one purpose per line with the words people and pages use for it, in English and German.
//! `world.txt.zst` adds what free programs call the same things in about 110 more languages (sources: NOTICE), one line
//! per purpose, its phrases already in the form `norm` gives. Neither needs a model, so the answer is there at once.

use std::collections::HashMap;
use std::sync::LazyLock;

use unicode_normalization::UnicodeNormalization;

const LIST: &str = include_str!("controls.txt");
const WORLD: &[u8] = include_bytes!("world.txt.zst");
const FILL: &[&str] = &[
    "the", "a", "an", "to", "my", "your", "our", "this", "der", "die", "das", "den", "dem", "ein", "eine", "einen",
    "zu", "zum", "zur", "im", "in", "am", "auf", "bitte", "please", "button", "link", "seite", "page", "icon",
];
// A longer name says more than one thing, so a purpose inside it proves little.
const LONG_NAME: usize = 7;

static BOOK: LazyLock<Book> = LazyLock::new(|| Book::parse(LIST, &world()));

/// The purposes a text names, as numbers of their lines.
pub type Purposes = Vec<usize>;

fn world() -> String {
    zstd::stream::decode_all(WORLD).ok().and_then(|b| String::from_utf8(b).ok()).unwrap_or_default()
}

struct Book {
    phrases: HashMap<String, Purposes>,
    /// Purposes that must never be taken for each other.
    apart: Vec<Purposes>,
    longest: usize,
}

impl Book {
    fn parse(text: &str, world: &str) -> Book {
        let mut ids: HashMap<&str, usize> = HashMap::new();
        let mut book = Book { phrases: HashMap::new(), apart: Vec::new(), longest: 1 };
        for (id, line) in text.lines().enumerate().filter(|(_, l)| !l.starts_with('#')) {
            let Some((key, rest)) = line.split_once(':') else { continue };
            if key == "!" {
                book.apart.push(rest.split_whitespace().filter_map(|k| ids.get(k).copied()).collect());
                continue;
            }
            ids.insert(key, id);
            for phrase in rest.split('|') {
                let words = norm(phrase);
                book.longest = book.longest.max(words.len());
                let at = book.phrases.entry(words.join(" ")).or_default();
                if !at.contains(&id) {
                    at.push(id);
                }
            }
        }
        for line in world.lines() {
            let Some((keys, rest)) = line.split_once(':') else { continue };
            let on: Purposes = keys.split(' ').filter_map(|k| ids.get(k).copied()).collect();
            for phrase in rest.split('|') {
                book.longest = book.longest.max(phrase.split(' ').count());
                book.phrases.entry(phrase.to_string()).or_insert_with(|| on.clone());
            }
        }
        book
    }
}

// Lower case, without accents, umlauts spelled out; other scripts keep their letters and vowel signs.
fn fold(text: &str) -> String {
    let mut plain = String::with_capacity(text.len() + 8);
    for c in text.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => plain.push_str("ae"),
            'ö' => plain.push_str("oe"),
            'ü' => plain.push_str("ue"),
            'ß' => plain.push_str("ss"),
            '&' => plain.push_str(" and "),
            '\'' | '’' => {}
            c => plain.push(c),
        }
    }
    let mut out = String::with_capacity(plain.len());
    for c in plain.nfkd().filter(|c| !('\u{300}'..='\u{36f}').contains(c)).nfc() {
        match c {
            'ı' => out.push('i'),
            'ł' => out.push('l'),
            'đ' => out.push('d'),
            'ø' => out.push('o'),
            'æ' => out.push_str("ae"),
            c => out.push(c),
        }
    }
    out
}

// Letters, digits and the vowel signs that belong to a word in Hebrew, Arabic, Indic, Thai, Burmese and Khmer.
fn in_word(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(c, '\u{590}'..='\u{5ff}' | '\u{610}'..='\u{65f}' | '\u{900}'..='\u{dff}' | '\u{e00}'..='\u{eff}'
            | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}')
}

/// The words of a text that carry its meaning, lower case and without accents; all of them when it has only fillers.
pub fn norm(text: &str) -> Vec<String> {
    let low = fold(text);
    let words = || low.split(|c: char| !in_word(c)).filter(|w| !w.is_empty());
    let kept: Vec<String> = words().filter(|w| !FILL.contains(w)).map(str::to_string).collect();
    if kept.is_empty() { words().map(str::to_string).collect() } else { kept }
}

/// The purposes the whole text stands for, empty when the list does not know it.
pub fn exact(text: &str) -> Purposes {
    BOOK.phrases.get(&norm(text).join(" ")).cloned().unwrap_or_default()
}

/// The purposes named anywhere in a short text.
pub fn inside(text: &str) -> Purposes {
    let words = norm(text);
    let mut out = Purposes::new();
    if words.len() > LONG_NAME {
        return out;
    }
    for from in 0..words.len() {
        for to in from + 1..=words.len().min(from + BOOK.longest) {
            for &id in BOOK.phrases.get(&words[from..to].join(" ")).into_iter().flatten() {
                if !out.contains(&id) {
                    out.push(id);
                }
            }
        }
    }
    out
}

pub fn share(a: &[usize], b: &[usize]) -> bool {
    a.iter().any(|x| b.contains(x))
}

/// Whether the two name purposes that must never be taken for each other, like logging in and signing up.
pub fn clash(a: &[usize], b: &[usize]) -> bool {
    !share(a, b) && BOOK.apart.iter().any(|set| share(a, set) && share(b, set))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_purpose_in_both_languages() {
        for (said, name) in [
            ("Datenschutz", "Privacy Policy"),
            ("Anmelden", "Sign in"),
            ("zur Startseite", "Home"),
            ("Über uns", "About us"),
            ("häufige Fragen", "FAQ"),
            ("what's new", "Changelog"),
        ] {
            assert!(share(&exact(said), &exact(name)), "{said} = {name}");
        }
        assert!(exact("the purple gnarf").is_empty());
        assert!(exact("").is_empty());
    }

    #[test]
    fn the_same_purpose_in_other_languages() {
        for (said, name) in [
            ("Ayarlar", "Settings"),
            ("Настройки", "Einstellungen"),
            ("設定", "Settings"),
            ("Paramètres", "Settings"),
            ("Cerrar sesión", "Log out"),
            ("الإعدادات", "Settings"),
        ] {
            assert!(share(&exact(said), &exact(name)), "{said} = {name}");
        }
    }

    #[test]
    fn the_world_list_is_whole_and_in_the_form_norm_gives() {
        let text = world();
        let mut phrases = 0;
        let mut off = Vec::new();
        for line in text.lines() {
            let (keys, rest) = line.split_once(':').expect("purpose:phrases");
            assert!(
                keys.split(' ').all(|k| LIST.lines().any(|l| l.split(':').next() == Some(k))),
                "unknown purpose {keys}"
            );
            for phrase in rest.split('|') {
                phrases += 1;
                if norm(phrase).join(" ") != phrase {
                    off.push(phrase);
                }
            }
        }
        assert!(phrases > 25_000, "{phrases}");
        assert!(off.len() * 200 < phrases, "{} phrases can never be found: {:?}", off.len(), &off[..off.len().min(20)]);
    }

    #[test]
    fn opposites_clash_and_a_shared_purpose_never_does() {
        assert!(clash(&exact("log in"), &exact("Register")));
        assert!(clash(&exact("größer"), &exact("Smaller")));
        assert!(clash(&exact("alle ablehnen"), &exact("Accept all")));
        assert!(!clash(&exact("log in"), &exact("Anmelden")));
        assert!(!clash(&exact("log in"), &exact("Privacy")), "two things that are simply different");
        assert!(!clash(&exact("log in"), &[]));
    }

    #[test]
    fn a_purpose_inside_a_short_name() {
        assert!(share(&inside("Download Python 3.14"), &exact("herunterladen")));
        assert!(inside("read how our download of the day changed the lives of many people").is_empty());
    }

    #[test]
    fn every_line_of_the_list_is_read_and_every_name_apart_exists() {
        let lines = LIST.lines().filter(|l| l.starts_with("!:"));
        for (set, line) in BOOK.apart.iter().zip(lines) {
            assert_eq!(set.len(), line.split_whitespace().count() - 1, "a name nobody knows in: {line}");
        }
        assert!(BOOK.phrases.len() > 900, "{}", BOOK.phrases.len());
    }
}
