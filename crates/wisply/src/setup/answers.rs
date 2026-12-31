use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::{about, claude, claude_env, doubles, models};
use crate::daemon::config;
use crate::statusline;

const TEXT_MAX: usize = 160;
pub const NONE: &str = "none";

enum Kind {
    /// One value; own words count too, they go into the part about the user.
    Own,
    One(&'static [&'static str]),
    Many,
}

const KEYS: [(&str, Kind); 16] = [
    ("name", Kind::Own),
    ("language", Kind::Own),
    ("style", Kind::Own),
    ("level", Kind::Own),
    ("work", Kind::Many),
    ("rights", Kind::One(&["auto", "edits", "ask"])),
    ("ask_first", Kind::Many),
    ("check", Kind::Own),
    ("models", Kind::One(&["split", "keep"])),
    ("saving", Kind::One(&["all", "unused", "off"])),
    ("statusline", Kind::One(&["on", "off"])),
    ("phone", Kind::One(&["on", "off"])),
    ("search", Kind::One(&["on", "off"])),
    ("doubles", Kind::Many),
    ("tidy", Kind::One(&["yes", "no"])),
    ("update", Kind::One(&["auto", "notify", "off"])),
];

/// What the user answered, by the id of the question.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answers(BTreeMap<String, Vec<String>>);

/// One line without signs that would end the list item or the part it stands in.
fn clean(text: &str) -> String {
    let text = text.replace("<!--", " ").replace("-->", " ");
    let words = text.split_whitespace().map(|w| w.chars().filter(|c| !c.is_control()).collect::<String>());
    let line = words.collect::<Vec<_>>().join(" ");
    line.trim_start_matches(['#', '>', '*', '-', '`', ' '])
        .chars()
        .take(TEXT_MAX)
        .collect::<String>()
        .trim()
        .to_string()
}

fn values(key: &str, kind: &Kind, text: &str) -> Result<Vec<String>, String> {
    let texts = match kind {
        Kind::Many => text.split(',').map(clean).filter(|t| !t.is_empty()).collect(),
        Kind::Own => vec![clean(text)],
        Kind::One(allowed) => {
            let value = text.trim().to_lowercase();
            if !allowed.contains(&value.as_str()) {
                return Err(format!("{key} is one of {}, not '{text}'", allowed.join(", ")));
            }
            vec![value]
        }
    };
    if texts.iter().all(String::is_empty) {
        return Err(format!("{key} is empty -> leave it out, or {key}={NONE}"));
    }
    Ok(texts)
}

/// Whether the user may answer this one in their own words.
pub fn own_words(id: &str) -> bool {
    KEYS.iter().any(|(key, kind)| *key == id && !matches!(kind, Kind::One(_)))
}

fn file(home: &Path) -> PathBuf {
    home.join("setup").join("answers.json")
}

/// A yes that is done at once is not kept: what comes later is asked about again. A no counts from then on.
fn once(key: &str, values: &[String]) -> bool {
    match key {
        "tidy" => values != ["no"],
        "doubles" => values != [NONE],
        _ => false,
    }
}

impl Answers {
    /// Reads `id=value` words. One mistake and nothing is taken, so setup never starts on half of the answers.
    pub fn read(words: &[String]) -> Result<Answers, String> {
        let mut all = BTreeMap::new();
        for word in words {
            let Some((key, text)) = word.split_once('=') else {
                return Err(format!("'{word}' has no id -> id=value, in quotes when the value has a space"));
            };
            let Some((_, kind)) = KEYS.iter().find(|(id, _)| *id == key) else {
                let ids: Vec<&str> = KEYS.iter().map(|(id, _)| *id).collect();
                return Err(format!("'{key}' is no question -> one of {}", ids.join(", ")));
            };
            all.insert(key.to_string(), values(key, kind, text)?);
        }
        if all.is_empty() {
            return Err("no answer given -> wisply setup --questions".to_string());
        }
        Ok(Answers(all))
    }

    pub fn kept(home: &Path) -> Answers {
        let saved = wisply_core::settings(file(home)).unwrap_or_default();
        let texts =
            |v: &Value| v.as_array().into_iter().flatten().filter_map(Value::as_str).map(str::to_string).collect();
        Answers(saved.iter().map(|(key, v)| (key.clone(), texts(v))).collect())
    }

    /// These answers, and the ones from before where a question was not asked again.
    pub fn over(&self, before: &Answers) -> Answers {
        let mut all = before.0.clone();
        all.extend(self.0.clone());
        Answers(all)
    }

    fn keep(&self, home: &Path) -> Result<(), String> {
        let path = file(home);
        let all: BTreeMap<_, _> = self.0.iter().filter(|(key, v)| !once(key, v)).collect();
        let text = serde_json::to_string_pretty(&json!(all)).unwrap_or_default() + "\n";
        fs::create_dir_all(home.join("setup"))
            .and_then(|()| wisply_core::save(&path, text))
            .map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn all(&self) -> BTreeMap<&'static str, Vec<String>> {
        KEYS.iter().filter_map(|(id, _)| Some((*id, self.0.get(*id)?.clone()))).collect()
    }

    pub fn many(&self, key: &str) -> &[String] {
        self.0.get(key).map_or(&[], Vec::as_slice)
    }

    pub fn one(&self, key: &str) -> Option<&str> {
        self.many(key).first().map(String::as_str)
    }

    pub fn is(&self, key: &str, value: &str) -> bool {
        self.one(key) == Some(value)
    }

    pub fn has(&self, key: &str) -> bool {
        self.0.contains_key(key)
    }
}

/// The files the answers may change besides those of every setup.
pub fn files(home: &Path) -> Vec<PathBuf> {
    let settings = claude_env::settings_file();
    let mut all = vec![file(home), home.join("config.json"), statusline::config::file(home)];
    all.extend([settings.clone(), claude::memory_file(), claude::agents_file()]);
    all.extend(models::written(&settings));
    all
}

/// The part about the user goes to Claude Code and Codex, to each that is on this computer.
fn about_user(new: &Answers, before: &Answers) -> Vec<String> {
    let (lines, old) = (about::lines(&new.over(before)), about::lines(before));
    if lines.is_empty() {
        return Vec::new();
    }
    let all = [claude::memory_file(), claude::agents_file()];
    let here: Vec<&PathBuf> = all.iter().filter(|f| f.parent().is_some_and(Path::is_dir)).collect();
    if here.is_empty() {
        return vec!["neither Claude Code nor Codex is here yet: run setup again after installing one".to_string()];
    }
    here.into_iter()
        .filter_map(|file| match about::put(file, &lines, &old) {
            Ok(true) => Some(format!("wrote how you like to work to {} ({} lines)", file.display(), lines.len())),
            Ok(false) => None,
            Err(e) => Some(e),
        })
        .collect()
}

fn claude_code(new: &Answers, settings: &Path) -> Vec<Result<String, String>> {
    let mut done = Vec::new();
    let mode = new.one("rights").map(|rights| match rights {
        "auto" => ("auto", "it works on its own, a check looks at risky steps"),
        "edits" => ("acceptEdits", "it edits files freely and asks before commands"),
        _ => ("default", "it asks before each change"),
    });
    if let Some((mode, what)) = mode {
        done.push(
            claude::start_mode(settings, mode).map(|new| if new { format!("rights: {what}") } else { String::new() }),
        );
    }
    let split = settings.with_file_name(models::BEFORE).is_file();
    match new.one("models") {
        Some("split") => {
            done.push(models::command(settings, &["on".to_string()]).map(|_| {
                "models: Sonnet writes code, Opus advises and takes hard tasks, Haiku searches (back: wisply config models off)"
                    .to_string()
            }));
        }
        Some(_) if split => done.push(models::command(settings, &["off".to_string()])),
        _ => {}
    }
    let twice = new.many("doubles");
    if !twice.is_empty() && twice != [NONE] {
        done.push(
            doubles::off(&doubles::found(), twice)
                .map(|names| format!("off from the next session on: {}", names.join(", "))),
        );
    }
    done
}

/// Does what the answers say, besides what setup does anyway, and keeps them for the next time.
pub fn apply(home: &Path, exe: &Path, new: &Answers) -> Vec<String> {
    let before = Answers::kept(home);
    let settings = claude_env::settings_file();
    let claude = settings.parent().is_some_and(Path::is_dir);
    let mut done = Vec::new();
    if claude && let Some(line) = new.one("statusline") {
        done.push(statusline::choose(home, exe, line == "on"));
    }
    if claude {
        done.extend(claude_code(new, &settings));
    }
    if let Some(mode) = new.one("update") {
        let set = config::command(home, &["update".to_string(), mode.to_string()]);
        done.push(set.map(|(line, _)| format!("updates: {line}")).map_err(|e| e.text()));
    }
    let mut lines = about_user(new, &before);
    lines.extend(done.into_iter().map(|one| one.unwrap_or_else(|why| format!("not done: {why}"))));
    lines.extend(new.over(&before).keep(home).err());
    lines.retain(|line| !line.is_empty());
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(words: &[&str]) -> Result<Answers, String> {
        Answers::read(&words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn one_wrong_answer_stops_all_of_them_and_says_what_is_right() {
        let why = |words: &[&str]| read(words).unwrap_err();
        assert_eq!(why(&["name=Max", "rights=bypass"]), "rights is one of auto, edits, ask, not 'bypass'");
        assert!(why(&["rights=bypassPermissions"]).starts_with("rights is one of"));
        assert!(why(&["colour=red"]).starts_with("'colour' is no question -> one of name, language, "));
        assert!(why(&["name=Max", "Muster"]).starts_with("'Muster' has no id"));
        assert!(why(&["name= "]).starts_with("name is empty"));
        assert!(why(&[]).contains("wisply setup --questions"));
    }

    #[test]
    fn own_words_become_one_harmless_line() {
        let got = read(&["name=## Max\n<!-- x -->\tM.", "work=code, my  band ,", "language=Deutsch = gern"]).unwrap();
        assert_eq!(got.one("name"), Some("Max x M."));
        assert_eq!(got.many("work"), ["code", "my band"]);
        assert_eq!(got.one("language"), Some("Deutsch = gern"));
        assert_eq!(read(&[&format!("name={}", "x".repeat(900))]).unwrap().one("name").unwrap().len(), TEXT_MAX);
    }

    #[test]
    fn answers_are_kept_and_new_ones_win() {
        let home = std::env::temp_dir().join(format!("wisply-answers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert_eq!(Answers::kept(&home), Answers::default());
        read(&["name=Max", "style=short", "tidy=yes", "doubles=x"]).unwrap().keep(&home).unwrap();
        let kept = Answers::kept(&home);
        assert!(kept.is("name", "Max") && !kept.has("tidy") && !kept.has("doubles"));
        assert_eq!(kept.all().keys().copied().collect::<Vec<_>>(), ["name", "style"]);
        assert!(!once("tidy", &["no".into()]) && !once("doubles", &[NONE.into()]));
        let now = read(&["name=Mia"]).unwrap().over(&kept);
        assert!(now.is("name", "Mia") && now.is("style", "short"));
        let _ = fs::remove_dir_all(&home);
    }
}
