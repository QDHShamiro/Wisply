//! What a text is about, as a direction in 64 numbers: texts about the same thing point the same way, also when they
//! share no word. The table behind it is small enough to be a part of the program, see `scripts/code-model.py`.

use std::collections::HashMap;
use std::sync::LazyLock;

pub const DIMS: usize = 64;
const DATA: &[u8] = include_bytes!("model.bin");
const HEAD: usize = 12;
/// A token is its scale as four bytes and then one byte per number.
const ROW: usize = 4 + DIMS;
/// Longer words are keys and hashes, not language.
const LONGEST_WORD: usize = 100;
/// So many English words stand in for one the table does not know.
const STAND_INS: usize = 2;
const ACCENTS: &[(&str, char)] =
    &[("äáàâãå", 'a'), ("öóòôõ", 'o'), ("üúùû", 'u'), ("éèêë", 'e'), ("íìîï", 'i'), ("ç", 'c'), ("ñ", 'n')];

pub type Sum = [f32; DIMS];

struct Model {
    rows: &'static [u8],
    /// The tokens a word can begin with, and those it goes on with.
    first: HashMap<&'static str, u32>,
    inner: HashMap<&'static str, u32>,
    longest: usize,
}

static MODEL: LazyLock<Model> = LazyLock::new(|| {
    let number = |at: usize| DATA[at..at + 4].iter().rev().fold(0usize, |n, b| n << 8 | usize::from(*b));
    let (text, rows) = DATA[HEAD..].split_at(number(8));
    let text = std::str::from_utf8(text).unwrap_or_default();
    let (mut first, mut inner) = (HashMap::with_capacity(number(0)), HashMap::new());
    for (at, token) in text.split('\n').enumerate() {
        match token.strip_prefix("##").filter(|rest| !rest.is_empty()) {
            Some(rest) => inner.insert(rest, at as u32),
            None => first.insert(token, at as u32),
        };
    }
    let longest = first.keys().chain(inner.keys()).map(|t| t.len()).max().unwrap_or(1);
    Model { rows, first, inner, longest }
});

/// Words of other languages the table does not know, with English ones of the same meaning.
static STANDS_FOR: LazyLock<HashMap<String, Vec<&'static str>>> = LazyLock::new(|| {
    let known = |word: &str| MODEL.first.contains_key(word.to_lowercase().as_str());
    let mut all = HashMap::new();
    for group in wisply_memory::word_groups() {
        let english: Vec<&'static str> = group.iter().copied().filter(|w| known(w)).take(STAND_INS).collect();
        for word in group.iter().filter(|w| !english.is_empty() && !known(w)) {
            let low = word.to_lowercase();
            all.entry(wisply_memory::fold(&low)).or_insert_with(|| english.clone());
            all.entry(low).or_insert_with(|| english.clone());
        }
    }
    all
});

impl Model {
    /// Adds the tokens of a word; one it cannot put together from its tokens says nothing.
    fn add(&self, word: &str, sum: &mut Sum) {
        if word.len() > LONGEST_WORD || !word.is_ascii() {
            return;
        }
        let (mut tokens, mut count, mut from) = ([0u32; LONGEST_WORD], 0, 0);
        while from < word.len() {
            let known = if from == 0 { &self.first } else { &self.inner };
            let mut ends = (from + 1..=word.len().min(from + self.longest)).rev();
            let Some((to, token)) = ends.find_map(|to| Some((to, *known.get(&word[from..to])?))) else {
                return;
            };
            (tokens[count], count, from) = (token, count + 1, to);
        }
        for token in &tokens[..count] {
            let row = &self.rows[*token as usize * ROW..][..ROW];
            let scale = f32::from_le_bytes([row[0], row[1], row[2], row[3]]);
            for (s, cell) in sum.iter_mut().zip(&row[4..]) {
                *s += scale * f32::from(*cell as i8);
            }
        }
    }
}

/// Adds everything a text says.
pub fn add(text: &str, sum: &mut Sum) {
    let mut word = String::new();
    let end = |word: &mut String, sum: &mut Sum| {
        if !word.is_empty() {
            MODEL.add(word, sum);
            word.clear();
        }
    };
    for c in text.chars() {
        if c.is_ascii_alphanumeric() {
            word.push(c.to_ascii_lowercase());
        } else if c.is_ascii() || !c.is_alphanumeric() {
            end(&mut word, sum);
            if c.is_ascii_punctuation() {
                MODEL.add(c.encode_utf8(&mut [0; 4]), sum);
            }
        } else {
            for low in c.to_lowercase() {
                word.push(ACCENTS.iter().find(|(from, _)| from.contains(low)).map_or(low, |(_, to)| *to));
            }
        }
    }
    end(&mut word, sum);
}

/// The direction of a sum with one byte per number, the way a map keeps it; nothing for a text that says nothing.
pub fn packed(sum: &Sum) -> Vec<u8> {
    let most = sum.iter().fold(0.0f32, |most, v| most.max(v.abs()));
    if most == 0.0 {
        return Vec::new();
    }
    sum.iter().map(|v| (v / most * 127.0).round() as i8 as u8).collect()
}

/// The direction of a question, of length 1.
pub fn asked(question: &str) -> Option<Sum> {
    let mut sum = [0.0; DIMS];
    for word in question.split(|c: char| !(c.is_alphanumeric() || c == '_')).filter(|w| !w.is_empty()) {
        let low = word.to_lowercase();
        let known = MODEL.first.contains_key(low.as_str());
        match STANDS_FOR.get(&low).or_else(|| STANDS_FOR.get(&wisply_memory::fold(&low)).filter(|_| !known)) {
            Some(english) => english.iter().for_each(|w| add(w, &mut sum)),
            None => add(word, &mut sum),
        }
    }
    let long = sum.iter().map(|v| v * v).sum::<f32>().sqrt();
    (long > 0.0).then(|| sum.map(|v| v / long))
}

/// How far the numbers of a name, as `packed` keeps them, go in the direction of a question.
pub fn along(name: &[i8], asked: &Sum) -> f32 {
    let mut lanes = [0.0f32; 8];
    for (name, asked) in name.as_chunks::<8>().0.iter().zip(asked.as_chunks::<8>().0) {
        for ((lane, n), a) in lanes.iter_mut().zip(name).zip(asked) {
            *lane += f32::from(*n) * a;
        }
    }
    lanes.iter().sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How much two texts are about the same, from -1 to 1.
    fn alike(question: &str, code: &str) -> f32 {
        let mut sum = [0.0; DIMS];
        add(code, &mut sum);
        let name: Vec<i8> = packed(&sum).into_iter().map(|b| b as i8).collect();
        let long = name.iter().map(|v| f32::from(*v).powi(2)).sum::<f32>().sqrt();
        along(&name, &asked(question).unwrap()) / long
    }

    #[test]
    fn the_table_is_whole() {
        assert_eq!(MODEL.rows.len(), (MODEL.first.len() + MODEL.inner.len()) * ROW);
        assert!(MODEL.first.contains_key("function") && MODEL.inner.contains_key("ing"));
    }

    #[test]
    fn code_is_closer_to_a_question_about_it_than_other_code() {
        let password = "fn hash_password(password: &str) -> String { bcrypt::hash(password, COST) }";
        let image = "fn resize(image: &Image, width: u32, height: u32) -> Image { image.scale(width, height) }";
        for (question, near, far) in [
            ("where are user credentials encrypted", password, image),
            ("make a picture smaller", image, password),
            ("wo wird das Passwort verschlüsselt", password, image),
        ] {
            let (near, far) = (alike(question, near), alike(question, far));
            assert!(near > far + 0.05, "{question}: {near} {far}");
        }
        assert!((alike("resize the image", "resize the image") - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_text_without_known_words_has_no_direction() {
        let mut sum = [0.0; DIMS];
        add("  \n\t 漢字 ", &mut sum);
        add(&"x".repeat(200), &mut sum);
        assert!(packed(&sum).is_empty() && asked("").is_none());
        let (mut plain, mut accents) = ([0.0; DIMS], [0.0; DIMS]);
        add("cafe", &mut plain);
        add("Café", &mut accents);
        assert_eq!(plain, accents);
    }
}
