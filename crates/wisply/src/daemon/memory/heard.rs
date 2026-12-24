//! Project names as speech recognition writes them: "Whisplay" for Wisply. A sound key finds the project, and what
//! the user corrects ("not Respray, I mean Wisply") is kept.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use regex::Regex;
use wisply_core::{Call, Fail};
use wisply_memory::now;

use super::super::ctx::Ctx;
use super::super::{Daemon, go};
use super::with_store;

const FILE: &str = "heard.json";
const HELP: &str = "wisply heard | heard <word> <project> | heard rm <word>";
/// A project with fewer notes is too often a folder somebody opened once.
const NOTES_MIN: i64 = 20;
const NAMES_KEPT: Duration = Duration::from_secs(600);
const READ_CHARS: usize = 2000;
const WORD_MIN: usize = 5;
/// A shorter sound key fits too many plain words.
const KEY_MIN: usize = 4;
/// One different letter in this many: the word is most likely the name, whatever stands before it.
const CLEAR: usize = 4;
const SHOWN: usize = 2;
const PLAIN_NAMES: &[&str] = &[
    "agent",
    "agents",
    "backend",
    "client",
    "clients",
    "command",
    "commands",
    "config",
    "content",
    "desktop",
    "document",
    "documents",
    "download",
    "downloads",
    "example",
    "examples",
    "frontend",
    "library",
    "logs",
    "marketing",
    "master",
    "memory",
    "module",
    "modules",
    "notes",
    "plugin",
    "plugins",
    "project",
    "projects",
    "projekt",
    "projekte",
    "release",
    "script",
    "scripts",
    "server",
    "servers",
    "service",
    "services",
    "source",
    "sources",
    "store",
    "stores",
    "system",
    "tests",
    "tools",
    "users",
    "video",
    "videos",
    "website",
    "work",
];
const BEFORE_A_NAME: &[&str] = &[
    "about", "am", "an", "at", "auf", "aus", "bei", "beim", "by", "for", "from", "für", "im", "in", "mit", "of", "on",
    "projekt", "project", "the", "to", "über", "um", "von", "with", "zu", "zum", "zur",
];

static MEANT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)\b(?:nicht|not|kein|no)\s+(?P<no>\p{L}{4,30})\s*[,.;:!-]*\s*(?:sondern\s+|but\s+)?",
        r"(?:ich\s+)?(?:meine?|meinte|i\s+mean|i\s+meant)\s+(?P<yes>\p{L}[\p{L}\p{N}_-]{2,40})"
    ))
    .expect("meant pattern")
});
static NAMES: Mutex<Option<(PathBuf, Instant, Vec<String>)>> = Mutex::new(None);

/// A word by its consonants, with those that are easily misheard for each other as one: R, L and W; S, Z and C ...
fn sound(word: &str) -> String {
    let flat = word.to_lowercase().replace("sch", "s").replace("ch", "s").replace("ck", "k").replace("ph", "f");
    let chars: Vec<char> = flat.chars().collect();
    let mut key = String::new();
    let mut add = |class: char| {
        if !key.ends_with(class) {
            key.push(class);
        }
    };
    for (i, c) in chars.iter().enumerate() {
        match c {
            'l' | 'r' | 'w' => add('L'),
            'c' if chars.get(i + 1).is_some_and(|next| "aoukltr".contains(*next)) => add('K'),
            's' | 'z' | 'c' | 'ß' => add('S'),
            'x' => {
                add('K');
                add('S');
            }
            'p' | 'b' | 'f' | 'v' => add('P'),
            't' | 'd' => add('T'),
            'k' | 'g' | 'q' => add('K'),
            'm' | 'n' => add('N'),
            _ => {}
        }
    }
    key
}

fn steps(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut before = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let same = before + usize::from(x != *y);
            before = row[j + 1];
            row[j + 1] = same.min(row[j] + 1).min(before + 1);
        }
    }
    row[b.len()]
}

fn letters(word: &str) -> Vec<char> {
    let mut all: Vec<char> = word.chars().collect();
    all.sort_unstable();
    all
}

/// Two words of which one can be the other, heard wrongly: at most three of five letters differ.
fn alike(a: &str, b: &str) -> Option<usize> {
    let far = steps(a, b);
    (far * 5 <= a.chars().count().max(b.chars().count()) * 3).then_some(far)
}

fn plain(word: &str) -> bool {
    PLAIN_NAMES.contains(&word)
}

fn file(home: &Path) -> PathBuf {
    home.join(FILE)
}

fn load(home: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(file(home)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

fn save(home: &Path, words: &BTreeMap<String, String>) -> Result<(), Fail> {
    let text = serde_json::to_string_pretty(words).map_err(|e| Fail::new(e.to_string()))?;
    wisply_core::save(file(home), text).map_err(|e| Fail::new(format!("could not save {FILE} ({e})")))
}

fn projects(d: &Daemon) -> Vec<String> {
    let mut kept = NAMES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some((home, at, names)) = kept.as_ref()
        && *home == d.home
        && at.elapsed() < NAMES_KEPT
    {
        return names.clone();
    }
    let names = with_store(d, |s| s.projects_from(NOTES_MIN)).unwrap_or_default();
    *kept = Some((d.home.clone(), Instant::now(), names.clone()));
    names
}

/// "mache nicht Respray, ich meine Wisply": the wrong word and the project, when they can be one heard name.
fn corrected(prompt: &str, names: &[String]) -> Option<(String, String)> {
    let head: String = prompt.chars().take(READ_CHARS).collect();
    let found = MEANT.captures(&head)?;
    let wrong = found["no"].to_lowercase();
    let right = found["yes"].trim_end_matches(['-', '_']).to_lowercase();
    let name = names.iter().find(|n| n.to_lowercase() == right)?;
    let known = names.iter().any(|n| n.to_lowercase() == wrong);
    (!known && !plain(&wrong) && alike(&wrong, &right).is_some()).then(|| (wrong, name.clone()))
}

struct Typed<'a> {
    word: &'a str,
    before: String,
}

/// The words of a prompt with the word before each in the same sentence. Paths, addresses and code stay out.
fn typed(head: &str) -> Vec<Typed<'_>> {
    let mut out = Vec::new();
    let mut before = String::new();
    for raw in head.split_whitespace() {
        let ends = raw.ends_with(['.', '!', '?', ':', ';']);
        let bare = raw.trim_matches(|c: char| !c.is_alphanumeric());
        if bare.contains(|c: char| !(c.is_alphabetic() || c == '-')) {
            before.clear();
            continue;
        }
        for word in bare.split('-').filter(|w| !w.is_empty()) {
            out.push(Typed { word, before: before.clone() });
        }
        before = if ends { String::new() } else { bare.to_lowercase() };
    }
    out
}

/// The project a typed word sounds like, and whether that is clear.
fn meant<'a>(said: &Typed, names: &'a [String], known: &[String]) -> Option<(&'a str, bool)> {
    let word = said.word.to_lowercase();
    if word.chars().count() < WORD_MIN || !said.word.starts_with(char::is_uppercase) || plain(&word) {
        return None;
    }
    let part = |name: &String| name.chars().count() >= 4 && (name.contains(&word) || word.contains(name.as_str()));
    if known.iter().any(part) {
        return None;
    }
    let key = sound(&word);
    if key.len() < KEY_MIN {
        return None;
    }
    let spelled = letters(&word);
    let (far, name) = names
        .iter()
        .filter_map(|name| {
            let low = name.to_lowercase();
            // The same letters in another order are a typo of a plain word more often than a name.
            let fits = low.chars().all(char::is_alphabetic) && !plain(&low) && sound(&low) == key;
            let far = if fits && letters(&low) != spelled { alike(&word, &low)? } else { return None };
            Some((far, name))
        })
        .min_by_key(|(far, _)| *far)?;
    let clear = far * CLEAR <= word.chars().count();
    (clear || BEFORE_A_NAME.contains(&said.before.as_str())).then_some((name.as_str(), clear))
}

fn heard(
    prompt: &str,
    names: &[String],
    people: &[String],
    own: &BTreeMap<String, String>,
    told: &mut HashMap<String, f64>,
) -> Option<String> {
    let head: String = prompt.chars().take(READ_CHARS).collect();
    let known: Vec<String> = names.iter().map(|n| n.to_lowercase()).chain(people.iter().cloned()).collect();
    let mut out: Vec<String> = Vec::new();
    for said in typed(&head) {
        let low = said.word.to_lowercase();
        let line = match own.get(&low) {
            Some(name) => format!("{} = {name}", said.word),
            None => match meant(&said, names, &known) {
                Some((name, true)) => format!("{} = probably {name}", said.word),
                Some((name, false)) => format!("{} = maybe {name} (ask if it does not fit)", said.word),
                None => continue,
            },
        };
        if out.len() < SHOWN && told.insert(format!("heard:{low}"), now()).is_none() {
            out.push(line);
        }
    }
    (!out.is_empty()).then(|| format!("Wisply projects: {}", out.join(" | ")))
}

/// One line for the prompt hook: which project a misheard word means. Each word is explained once per session.
pub(super) fn note(d: &Daemon, ctx: &mut Ctx, prompt: &str) -> Option<String> {
    let names = projects(d);
    let mut own = load(&d.home);
    if let Some((wrong, name)) = corrected(prompt, &names) {
        let line = format!("Wisply projects saved: {wrong} = {name} (not meant? wisply heard rm {wrong})");
        ctx.told.insert(format!("heard:{wrong}"), now());
        own.insert(wrong, name);
        return save(&d.home, &own).ok().map(|()| line);
    }
    if names.is_empty() && own.is_empty() {
        return None;
    }
    heard(prompt, &names, &go::people_words(&d.home), &own, &mut ctx.told)
}

pub(super) fn command(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let mut own = load(&d.home);
    let words: Vec<&str> = c.pos.iter().map(String::as_str).collect();
    match words[..] {
        [] if own.is_empty() => Ok(format!("no misheard words saved ({HELP})")),
        [] => Ok(own.iter().map(|(word, name)| format!("{word} = {name}")).collect::<Vec<_>>().join("\n")),
        ["rm", word] => match own.remove(&word.to_lowercase()) {
            Some(name) => save(&d.home, &own).map(|()| format!("removed: {word} = {name}")),
            None => Err(Fail::hint(format!("'{word}' is not saved"), HELP)),
        },
        [word, name] if word.chars().all(char::is_alphabetic) => {
            own.insert(word.to_lowercase(), name.to_string());
            save(&d.home, &own).map(|()| format!("saved: {word} = {name}"))
        }
        _ => Err(Fail::hint("one word and the project it means", HELP)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names() -> Vec<String> {
        ["Wisply", "LuckPerms", "CpvpGens", "Stores", "Traps", "Server", "Framewave"].map(String::from).to_vec()
    }

    fn say(prompt: &str) -> Option<String> {
        heard(prompt, &names(), &["stella".into()], &BTreeMap::new(), &mut HashMap::new())
    }

    #[test]
    fn a_misheard_project_name_is_found_by_its_sound() {
        for (said, line) in [
            ("arbeite bei Whisplay AI weiter", "Whisplay = probably Wisply"),
            ("nutzt Risply und frag Albion", "Risply = probably Wisply"),
            ("mach Whisply-Tests an", "Whisply = probably Wisply"),
            ("gib sie mir per Lackperms.", "Lackperms = probably LuckPerms"),
            ("was man bei Respray verbessern kann", "Respray = maybe Wisply (ask if it does not fit)"),
        ] {
            assert_eq!(say(said), Some(format!("Wisply projects: {line}")), "{said}");
        }
    }

    #[test]
    fn plain_words_paths_and_known_names_stay_quiet() {
        for said in [
            "Respray sagt man so",
            "mach das bei wisply fertig",
            "der Stress ist weg",
            "keine FPS Drops mehr",
            "starte den Server neu",
            "schau in C:/x/Whisplay/a.rs",
            "https://Whisplay.com ist es",
            "schreib Stella",
            "das Whisplay2 da",
            "whisplay klein",
            "",
        ] {
            assert_eq!(say(said), None, "{said}");
        }
    }

    #[test]
    fn a_word_is_explained_once_and_a_saved_one_always_counts() {
        let own = BTreeMap::from([("respray".to_string(), "Wisply".to_string())]);
        let mut told = HashMap::new();
        let first = heard("respray geht nicht", &names(), &[], &own, &mut told);
        assert_eq!(first.as_deref(), Some("Wisply projects: respray = Wisply"));
        assert_eq!(heard("und Respray hier", &names(), &[], &own, &mut told), None);
    }

    #[test]
    fn a_correction_is_learned_only_for_a_word_that_sounds_like_the_project() {
        let is = |said: &str| corrected(said, &names());
        let want = Some(("respray".to_string(), "Wisply".to_string()));
        assert_eq!(is("mache nicht Respray ich meine wisply"), want);
        assert_eq!(is("Not Respray, I mean Wisply!"), want);
        assert_eq!(is("nicht Respray, sondern ich meinte Wisply-"), want);
        for said in [
            "nicht Framewave ich meine Wisply",
            "nicht heute ich meine morgen",
            "nicht Minecraft ich meine Wisply",
            "nicht Server ich meine Stores",
            "ich meine Wisply",
        ] {
            assert_eq!(is(said), None, "{said}");
        }
    }

    #[test]
    fn letters_that_sound_alike_make_one_key() {
        assert_eq!((sound("Wisply").as_str(), sound("Respray").as_str()), ("LSPL", "LSPL"));
        assert_eq!(sound("LuckPerms"), sound("Lackperms"));
        assert_eq!((steps("whisplay", "wisply"), steps("", "ab"), steps("ab", "ab")), (2, 2, 0));
    }
}
