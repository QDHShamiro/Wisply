use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

use serde_json::Value;
use wisply_core::stamp_secs;

const CHARS_MAX: usize = 80;
const WORDS_MAX: usize = 14;
const LABEL_WORDS: usize = 5;
const TYPO_FROM: usize = 5;
const TAIL: u64 = 512 * 1024;
const QUIET: u64 = 20 * 60;
const STAMP: usize = 19;
const TERMINAL: &str = "cli";
const INTERRUPTED: &str = "[Request interrupted";

const GERMAN: &str = "wie lange lang langen wann wo wobei woran was an bist bis du sind wir ihr ist das es dies der die \
den dem dein stand fertig durch dran stehen stehst weit dauert dauerts brauchst brauchts braucht noch ca circa \
ungefähr ungefaehr etwa rund jetzt jz jtz grade grad gerade hier da dann denn und also kurz mal bitte alles ganze \
ganz schon eigentlich usw machst arbeitest sieht siehts aus warum wieso weshalb solange minuten zeit viel wird werden \
sag voraussichtlich wahrscheinlich insgesamt zusammen";
const ENGLISH: &str = "how long much longer left will it take does this is are you we done finished ready when what whats \
doing where far along progress taking the at yet still more time roughly about please why now be s re";
const BOTH: &str = "status eta so ok okay okey hey ey in";

fn sorted(word: &str) -> String {
    let mut letters: Vec<char> = word.chars().collect();
    letters.sort_unstable();
    letters.into_iter().collect()
}

fn words(prompt: &str) -> Option<Vec<&'static str>> {
    let known: Vec<&'static str> = [GERMAN, ENGLISH, BOTH].iter().flat_map(|list| list.split_whitespace()).collect();
    let mut found = Vec::new();
    for word in prompt.to_lowercase().split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()) {
        let exact = known.iter().find(|k| **k == word);
        let typo = || {
            let letters = sorted(word);
            known.iter().find(|k| word.chars().count() >= TYPO_FROM && sorted(k) == letters)
        };
        found.push(*exact.or_else(typo)?);
        if found.len() > WORDS_MAX {
            return None;
        }
    }
    (!found.is_empty()).then_some(found)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tongue {
    German,
    English,
    Open,
}

pub fn status(prompt: &str) -> Option<Tongue> {
    if prompt.chars().count() > CHARS_MAX || prompt.chars().any(|c| c.is_ascii_digit() || c == '/') {
        return None;
    }
    let words = words(prompt)?;
    let set: HashSet<&str> = words.iter().copied().collect();
    let any = |list: &[&str]| list.iter().any(|w| set.contains(w));
    let both = |a: &[&str], b: &[&str]| any(a) && any(b);
    let when = both(&["wie"], &["lange", "lang", "langen"])
        || both(&["wann"], &["fertig", "durch"])
        || both(&["wie"], &["viel"]) && any(&["zeit"])
        || both(&["how"], &["long", "longer"])
        || both(&["how"], &["much"]) && any(&["left", "more"])
        || both(&["when"], &["done", "finished", "ready"])
        || any(&["eta"]);
    let slow = both(&["warum", "wieso", "weshalb", "was"], &["dauert", "dauerts"])
        || both(&["why", "what", "whats"], &["taking", "take"]);
    let place = both(&["wo", "wobei", "woran"], &["bist", "stehen", "stehst", "arbeitest"])
        || both(&["wo"], &["sind"]) && any(&["wir"])
        || both(&["wie"], &["weit"])
        || both(&["bist"], &["fertig", "durch", "dran"])
        || both(&["was"], &["machst"])
        || both(&["how"], &["far"])
        || both(&["where"], &["you", "we"])
        || both(&["are"], &["done", "finished"])
        || both(&["what", "how"], &["doing"]);
    let label = words.len() <= LABEL_WORDS && any(&["status", "stand", "progress"]);
    let count = |list: &str| list.split_whitespace().filter(|w| set.contains(w)).count();
    let tongue = match count(GERMAN).cmp(&count(ENGLISH)) {
        Ordering::Greater => Tongue::German,
        Ordering::Less => Tongue::English,
        Ordering::Equal => Tongue::Open,
    };
    (when || slow || place || label).then_some(tongue)
}

fn text(content: &Value) -> &str {
    let first = || content.as_array().into_iter().flatten().find_map(|part| part["text"].as_str());
    content.as_str().or_else(first).unwrap_or_default().trim()
}

pub fn live(transcript: &Path, prompt: &str, now: u64) -> bool {
    let Ok(mut file) = fs::File::open(transcript) else { return false };
    let from = file.metadata().map_or(0, |m| m.len()).saturating_sub(TAIL);
    let mut raw = Vec::new();
    if file.seek(SeekFrom::Start(from)).is_err() || file.read_to_end(&mut raw).is_err() {
        return false;
    }
    let tail = String::from_utf8_lossy(&raw);
    for line in tail.lines().rev() {
        if !line.contains(r#""type":"assistant""#) && !line.contains(r#""type":"user""#) {
            continue;
        }
        let Ok(row) = serde_json::from_str::<Value>(line) else { continue };
        if row["isSidechain"].as_bool().unwrap_or(false) {
            continue;
        }
        let message = &row["message"];
        let working = match row["type"].as_str() {
            Some("assistant") => matches!(message["stop_reason"].as_str(), None | Some("tool_use")),
            Some("user") if text(&message["content"]) == prompt.trim() => continue,
            Some("user") => !text(&message["content"]).starts_with(INTERRUPTED),
            _ => continue,
        };
        let stamp = row["timestamp"].as_str().and_then(|t| t.get(..STAMP)).and_then(stamp_secs);
        let at = stamp.and_then(|at| u64::try_from(at).ok()).unwrap_or(0);
        return working && row["entrypoint"].as_str() == Some(TERMINAL) && now.saturating_sub(at) <= QUIET;
    }
    false
}

#[cfg(test)]
#[path = "asked_tests.rs"]
mod tests;
