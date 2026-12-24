use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use wisply_core::{Call, Fail};

use super::super::words::{FILLER, MSG, WITH, fold, near};
use super::{Found, LOCK, Person, find, load, quoted, save, upsert};

const USAGE: &str = "wisply who <name> | wisply contact add <name> about=\"who that is\" alias=a,b";
const ABOUT_MAX: usize = 160;
const HINT_NAMES: usize = 2;
const READ_CHARS: usize = 2000;
const GUESS_MIN: usize = 5;
const NOT_NAMES: &[&str] = &[
    "das", "dies", "es", "er", "sie", "hier", "da", "was", "wer", "it", "this", "that", "he", "she", "here", "there",
    "what", "who",
];

/// Words that stand before a person. A guess needs one of them: "schreib Stela" may mean Stella, "Stell" never does.
const BEFORE_A_PERSON: &[&str] = &[
    "an", "anrufen", "anruf", "bei", "by", "call", "chat", "erinner", "erinnere", "für", "for", "from", "gruß", "grüß",
    "grüße", "invite", "lad", "lade", "remind", "ruf", "rufe", "to", "von", "vom", "zu", "zum", "zur",
];
/// Between such a word and the name: "schreib mal dem Oscar", "frag bitte meinen Freund Oscar".
const BETWEEN: &[&str] = &[
    "den",
    "dem",
    "der",
    "die",
    "the",
    "mein",
    "meinen",
    "meinem",
    "meiner",
    "meine",
    "my",
    "freund",
    "freundin",
    "kumpel",
    "bruder",
    "schwester",
    "friend",
    "an",
    "to",
];

static FIX: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(?:^|[.!?\n]\s*)(?:nein|nee|ne|falsch|no|nope|wrong)\s*[,:]?\s+(?:(?:der|die|the)\s+)?",
        r"([\p{L}][\p{L}\p{N}_-]{1,30})\s+(?:ist|is)\s+([^.!?\n]{3,})"
    ))
    .expect("fix pattern")
});

pub fn short(about: &str) -> String {
    let flat = about.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(ABOUT_MAX).collect::<String>().trim().to_string()
}

pub fn card(p: &Person) -> String {
    let mut via = Vec::new();
    if !p.discord.is_empty() {
        via.push(format!("discord {}", p.discord));
    }
    if !p.whatsapp.is_empty() && !p.whatsapp.eq_ignore_ascii_case(&p.name) {
        via.push(format!("whatsapp {}", p.whatsapp));
    }
    let mut out = p.name.clone();
    if !via.is_empty() {
        out.push_str(&format!(" ({})", via.join(", ")));
    }
    if !p.about.is_empty() {
        out.push_str(&format!(": {}", p.about));
    }
    out
}

fn names(p: &Person) -> Vec<String> {
    std::iter::once(&p.name).chain(&p.alias).map(|w| fold(w)).filter(|w| !w.is_empty()).collect()
}

fn called(p: &Person, word: &str) -> bool {
    let word = fold(word);
    p.words().iter().any(|w| fold(w) == word)
}

pub fn who(home: &Path, c: &Call) -> Result<String, Fail> {
    let word = c.pos.join(" ");
    let word = word.trim();
    if word.is_empty() {
        return Err(Fail::hint("who needs a name", USAGE));
    }
    let alias = quoted(&word.to_lowercase());
    Ok(match find(&load(home), word) {
        Found::One(p) if called(&p, word) => card(&p),
        Found::One(p) => format!(
            "{word} = probably {} (a guess: say so, and when the user confirms: wisply contact add {} alias={alias})",
            card(&p),
            quoted(&p.name)
        ),
        Found::Maybe(some) => format!(
            "{word} could be: {} (ask which one, then: wisply contact add <name> alias={alias})",
            some.iter().map(card).collect::<Vec<_>>().join(" | ")
        ),
        Found::Nobody => format!(
            "nobody called {word} is known: ask the user once who that is, then: wisply contact add {} about=\"who that is\"",
            quoted(word)
        ),
    })
}

/// The people a typed word names: (indexes, true when it is only a near miss).
fn meant(people: &[Person], index: &[(String, usize)], word: &str, guess: bool) -> (Vec<usize>, bool) {
    let folded = fold(word);
    let mut exact: Vec<usize> = index.iter().filter(|(w, _)| *w == folded).map(|(_, i)| *i).collect();
    exact.dedup();
    if !exact.is_empty() || !guess {
        return (exact, false);
    }
    let first = folded.chars().next();
    let mut close: Vec<usize> = people
        .iter()
        .enumerate()
        .filter(|(_, p)| names(p).iter().any(|n| n.chars().next() == first && near(n, &folded)))
        .map(|(i, _)| i)
        .collect();
    close.dedup();
    (close, true)
}

fn piece(people: &[Person], word: &str, hit: &[usize], guessed: bool) -> Option<String> {
    match hit {
        [] => None,
        [one] => {
            let p = &people[*one];
            if guessed {
                return Some(format!("{word} = probably {}", card(p)));
            }
            let named = fold(word) == fold(&p.name);
            if named && p.about.is_empty() {
                return None;
            }
            Some(if named { card(p) } else { format!("{word} = {}", card(p)) })
        }
        many if guessed => {
            let _ = many;
            None
        }
        many => Some(format!(
            "{word} = {}? (ask which one)",
            many.iter().map(|i| people[*i].name.as_str()).collect::<Vec<_>>().join(" or ")
        )),
    }
}

struct Said<'a> {
    word: &'a str,
    /// A word that stands before a person comes before it in the same sentence.
    person: bool,
}

fn said(head: &str) -> Vec<Said<'_>> {
    let mut out = Vec::new();
    let mut person = false;
    let mut end = 0;
    for word in head.split(|c: char| !(c.is_alphanumeric() || c == '_' || c == '-')).filter(|w| !w.is_empty()) {
        let start = word.as_ptr() as usize - head.as_ptr() as usize;
        if head[end..start].contains(['.', '!', '?', ':', ';', '\n', '/', '\\']) {
            person = false;
        }
        end = start + word.len();
        out.push(Said { word, person });
        let low = word.to_lowercase();
        let low = low.as_str();
        let skipped = FILLER.contains(&low) || BETWEEN.contains(&low);
        person = [BEFORE_A_PERSON, MSG, WITH].iter().any(|list| list.contains(&low)) || (person && skipped);
    }
    out
}

/// One line for the prompt hook: who the names, nicknames and misheard words in a prompt mean.
/// Each person is named once per session.
pub fn hint(home: &Path, prompt: &str, told: &mut HashMap<String, f64>, now: f64) -> Option<String> {
    let people = load(home);
    if people.is_empty() {
        return None;
    }
    let index: Vec<(String, usize)> =
        people.iter().enumerate().flat_map(|(i, p)| p.words().into_iter().map(move |w| (fold(&w), i))).collect();
    let head: String = prompt.chars().take(READ_CHARS).collect();
    let words = said(&head);
    let mut out = Vec::new();
    let mut i = 0;
    while i < words.len() && out.len() < HINT_NAMES {
        let pair = words.get(i + 1).map(|next| format!("{} {}", words[i].word, next.word));
        let (mut word, mut step) = (words[i].word.to_string(), 1);
        let mut found = (Vec::new(), false);
        if let Some(pair) = pair {
            found = meant(&people, &index, &pair, false);
            if !found.0.is_empty() {
                (word, step) = (pair, 2);
            }
        }
        if found.0.is_empty() {
            let guess = words[i].person && word.chars().count() >= GUESS_MIN && word.starts_with(char::is_uppercase);
            found = meant(&people, &index, &word, guess);
        }
        i += step;
        let Some(line) = piece(&people, &word, &found.0, found.1) else { continue };
        let key =
            format!("who:{}", found.0.iter().map(|p| people[*p].name.to_lowercase()).collect::<Vec<_>>().join("+"));
        if told.insert(key, now).is_none() {
            out.push(line);
        }
    }
    (!out.is_empty()).then(|| format!("Wisply names: {}", out.join(" | ")))
}

/// "nein, Oscar ist der aus der Schule" fixes what is known about Oscar on the spot.
pub fn correct(home: &Path, prompt: &str) -> Option<String> {
    let head: String = prompt.chars().take(READ_CHARS).collect();
    let m = FIX.captures(&head)?;
    let (name, about) = (m[1].to_string(), short(&m[2]));
    let _guard = LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut people = load(home);
    let known = match find(&people, &name) {
        Found::One(p) if called(&p, &name) => Some(p.name),
        _ => None,
    };
    let fresh = name.chars().next().is_some_and(char::is_uppercase) && !NOT_NAMES.contains(&fold(&name).as_str());
    if about.is_empty() || (known.is_none() && !fresh) {
        return None;
    }
    let i = upsert(&mut people, known.as_deref().unwrap_or(&name));
    people[i].about = about.clone();
    let shown = quoted(&people[i].name);
    save(home, &people).ok()?;
    Some(format!("Wisply names saved: {shown} = {about} (not meant? wisply contact add {shown} about=\"...\")"))
}

pub fn note(home: &Path, prompt: &str, told: &mut HashMap<String, f64>, now: f64) -> Option<String> {
    correct(home, prompt).or_else(|| hint(home, prompt, told, now))
}

#[cfg(test)]
mod tests {
    use super::super::command;
    use super::super::tests::{call, home};
    use super::*;

    fn seeded(tag: &str) -> std::path::PathBuf {
        let h = home(tag);
        let add = |args: &[&str]| command(&h, &call("contact", args)).expect("add");
        add(&["add", "Albion", "discord=xALBIONx", "alias=albi", "about=partner on CpvpGens, DM only"]);
        add(&["add", "Oskar", "whatsapp=Oskar"]);
        add(&["add", "QDHShamiro", "alias=kodashi miro"]);
        add(&["add", "Ben", "alias=lu"]);
        add(&["add", "Lea", "alias=lu"]);
        h
    }

    #[test]
    fn who_names_guesses_and_admits_not_knowing() {
        let h = seeded("who");
        let ask = |w: &[&str]| who(&h, &call("who", w)).expect("who");
        assert_eq!(ask(&["albi"]), "Albion (discord xALBIONx): partner on CpvpGens, DM only");
        assert_eq!(ask(&["kodashi", "miro"]), "QDHShamiro");
        assert!(ask(&["Oscar"]).starts_with("Oscar = probably Oskar (a guess"), "{}", ask(&["Oscar"]));
        assert!(ask(&["lu"]).starts_with("lu could be: Ben | Lea"), "{}", ask(&["lu"]));
        assert!(ask(&["Zed"]).starts_with("nobody called Zed is known"));
        assert!(who(&h, &call("who", &[])).is_err());
        assert_eq!(command(&h, &call("who", &["Albion"])).expect("routed"), ask(&["Albion"]));
    }

    #[test]
    fn the_hook_names_each_person_once_and_stays_quiet_otherwise() {
        let h = seeded("hint");
        let mut told = HashMap::new();
        let line = hint(&h, "schick Albi und Kodashi Miro den Plan", &mut told, 1.0).expect("line");
        assert_eq!(
            line,
            "Wisply names: Albi = Albion (discord xALBIONx): partner on CpvpGens, DM only | Kodashi Miro = QDHShamiro"
        );
        assert_eq!(hint(&h, "nochmal an Albi", &mut told, 2.0), None);
        assert_eq!(hint(&h, "frag Oscar", &mut told, 3.0).as_deref(), Some("Wisply names: Oscar = probably Oskar"));
        assert_eq!(
            hint(&h, "frag lu", &mut told, 4.0).as_deref(),
            Some("Wisply names: lu = Ben or Lea? (ask which one)")
        );
        let quiet = [
            "schreib Oskar",
            "oscar klein geschrieben",
            "bau das Feature ein",
            "Der Server läuft",
            "Oscar steht am Anfang",
            "Ich sag dir was. Oscar ist da",
            "mach das Oscar mal weg",
        ];
        for said in quiet {
            assert_eq!(hint(&h, said, &mut HashMap::new(), 5.0), None, "{said}");
        }
        for said in ["schreib mal bitte dem Oscar", "Telefonat mit Oscar", "tell my friend Oscar hi"] {
            let line = hint(&h, said, &mut HashMap::new(), 5.0);
            assert_eq!(line.as_deref(), Some("Wisply names: Oscar = probably Oskar"), "{said}");
        }
        assert_eq!(hint(&home("hint-empty"), "frag Albi", &mut HashMap::new(), 6.0), None);
    }

    #[test]
    fn a_no_sentence_corrects_what_is_known() {
        let h = seeded("fix");
        let out = correct(&h, "Nein, Oskar ist der aus der Schule,   nicht der vom Server.").expect("fixed");
        assert!(out.starts_with("Wisply names saved: Oskar = der aus der Schule, nicht der vom Server"), "{out}");
        assert_eq!(who(&h, &call("who", &["oskar"])).expect("who"), "Oskar: der aus der Schule, nicht der vom Server");
        assert!(correct(&h, "ok. falsch: der Don ist ein Admin auf DonutVanilla").is_some());
        assert_eq!(who(&h, &call("who", &["don"])).expect("who"), "Don: ein Admin auf DonutVanilla");
        for said in ["nein, das ist falsch", "Nein, es ist kaputt", "Albion ist gerade online", "no, this is wrong"] {
            assert_eq!(correct(&h, said), None, "{said}");
        }
        let long = format!("nein, Albion ist {}", "x".repeat(400));
        correct(&h, &long).expect("long");
        let people = load(&h);
        assert_eq!(people.iter().find(|p| p.name == "Albion").expect("albion").about.chars().count(), ABOUT_MAX);
    }
}
