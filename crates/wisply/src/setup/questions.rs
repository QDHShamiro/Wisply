use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};
use std::{env, fs};

use serde_json::{Map, Value, json};

use super::answers::{self, Answers};
use super::{claude, claude_env, doubles, models};
use crate::daemon::memory::embed::{Search, search_mode};
use crate::daemon::{agents, config, lean, local::fill};
use crate::statusline;
use crate::statusline::install::Owner;

/// What one window of AskUserQuestion takes.
const WINDOW: usize = 4;
const OPTIONS: usize = 4;
const RECENT: Duration = Duration::from_secs(14 * 24 * 60 * 60);
const HOW: &str = "Ask each window with one AskUserQuestion call, in the user's language; id and value are for you, leave \
them out of the call. Skip what the user's own CLAUDE.md or this chat answers already. No such tool: ask the same as \
text, four at a time. Then do all of it with one call of the program you just ran: setup --answers \"id=value\" \
\"id=value\" ... (several picks: id=a,b; own words of the user are the value of name, language, style, level, work, \
ask_first and check, else take the closest value; leave out what stayed open).";
const DONE: &str =
    "Everything is answered already. Set up or repair with: setup. Ask all of it again: setup --questions all";

/// What this computer says about the questions, so nothing is asked that is known or cannot work here.
#[derive(Default)]
struct Facts {
    /// Names found here, the best one first.
    names: Vec<String>,
    language: Option<&'static str>,
    claude: bool,
    sessions: bool,
    foreign_line: bool,
    tailscale: bool,
    /// MB the search by meaning has to load; None: it is here already or cannot run here.
    search_mb: Option<u64>,
    /// Name as setup takes it and what it does.
    doubles: Vec<(String, String)>,
    /// Tokens of a CLAUDE.md that is too long.
    long: Option<usize>,
    /// How it is now, by question: from earlier answers and from the settings.
    now: BTreeMap<&'static str, Vec<String>>,
}

struct Choice {
    value: String,
    label: String,
    text: String,
    best: bool,
}

struct Question {
    id: &'static str,
    header: &'static str,
    ask: String,
    multi: bool,
    choices: Vec<Choice>,
}

fn pick(value: &str, label: &str, text: &str) -> Choice {
    Choice { value: value.into(), label: label.into(), text: text.into(), best: false }
}

fn best(value: &str, label: &str, text: &str) -> Choice {
    Choice { best: true, ..pick(value, label, text) }
}

fn one(id: &'static str, header: &'static str, ask: &str, choices: Vec<Choice>) -> Question {
    Question { id, header, ask: ask.into(), multi: false, choices }
}

fn many(id: &'static str, header: &'static str, ask: &str, choices: Vec<Choice>) -> Question {
    Question { multi: true, ..one(id, header, ask, choices) }
}

fn about(f: &Facts) -> Vec<Question> {
    let mut names: Vec<Choice> = f.names.iter().take(2).map(|n| pick(n, n, "Found on this computer")).collect();
    names.push(pick("none", "No name", "I do not use a name"));
    let here = f.language.map(|l| best(l, l, "The language of this computer"));
    let mut languages: Vec<Choice> = here.into_iter().collect();
    if f.language != Some("English") {
        languages.push(pick("English", "English", "Always English"));
    }
    languages.push(pick("same", "As I write", "In the language of your message"));
    let mut all = vec![
        one("name", "Name", "What should I call you?", names),
        one("language", "Language", "In which language should I answer?", languages),
        one(
            "style",
            "Answers",
            "How long should my answers be?",
            vec![
                best("short", "Short", "The result first, then only what you have to decide"),
                pick("normal", "Normal", "The result and the reason in a few sentences"),
                pick("detailed", "Detailed", "Explains how it works and why"),
            ],
        ),
        one(
            "level",
            "Experience",
            "How well do you know computers and code?",
            vec![
                pick("new", "New to it", "Everyday words, and I do it for you"),
                pick("some", "The basics", "I explain only what is unusual"),
                pick("pro", "Experienced", "Straight to files, commands and trade-offs"),
            ],
        ),
        many(
            "work",
            "Used for",
            "What do you want to use me for?",
            vec![
                pick("code", "Programs and websites", "Write, fix and test code"),
                pick("office", "Documents and school", "Texts, slides, tables, homework"),
                pick("games", "Games and 3D", "Mods, plugins, models"),
                pick("daily", "Everyday things", "Research, mails, shopping, forms"),
            ],
        ),
    ];
    if f.claude {
        all.push(one(
            "rights",
            "Rights",
            "How freely may Claude work on this computer?",
            vec![
                best("auto", "On its own", "An automatic check stops risky steps"),
                pick("edits", "Edit files freely", "Asks before it runs commands"),
                pick("ask", "Always ask", "Asks before each change: safest and slowest"),
            ],
        ));
    }
    all.extend([
        many(
            "ask_first",
            "Ask first",
            "What must I always ask you about first?",
            vec![
                best("delete", "Deleting files", "Nothing is gone without your yes"),
                best("pay", "Spending money", "Purchases, bookings, paid services"),
                pick("send", "Sending messages", "Mails, chats and posts in your name"),
                pick("publish", "Publishing", "Pushes, releases, websites going live"),
            ],
        ),
        one(
            "check",
            "Checks",
            "How should I check my work?",
            vec![
                best("prove", "Test it first", "Runs or tests it before saying it is done"),
                pick("tell", "Only say it", "Faster, you look at it yourself"),
            ],
        ),
    ]);
    all
}

fn claude_code(f: &Facts) -> Vec<Question> {
    let mut all = vec![one(
        "models",
        "Models",
        "Which models should Claude Code use?",
        vec![
            best(
                "split",
                "Fitting model per task",
                "Sonnet writes, Opus advises, Haiku searches: your plan lasts longer",
            ),
            pick("keep", "Leave as it is", "The model you picked does everything"),
        ],
    )];
    if f.sessions {
        all.push(one(
            "saving",
            "Saving",
            "What may I leave out to save tokens?",
            vec![
                best("unused", "Only unused things", "Skills and tools nobody used for 14 days"),
                pick("all", "As much as possible", "Also less thinking and earlier summaries where it pays off"),
                pick("off", "Nothing", "Everything stays loaded"),
            ],
        ));
    }
    let on = "Model, limits and cost at a glance";
    let line = if f.foreign_line {
        vec![
            best("off", "Keep mine", "Your own status line stays"),
            pick("on", "Take Wisply's", &format!("{on}; yours is saved")),
        ]
    } else {
        vec![best("on", "Show it", on), pick("off", "Leave it out", "Nothing below the chat")]
    };
    let ask =
        if f.foreign_line { "Keep your own status line below the chat?" } else { "Show a status line below the chat?" };
    all.push(one("statusline", "Status line", ask, line));
    all
}

fn wisply(f: &Facts) -> Vec<Question> {
    let on = "See and steer your sessions there; setup shows a link";
    let phone = if f.tailscale {
        vec![best("on", "Yes, connect it", on), pick("off", "No", "Only this computer")]
    } else {
        vec![
            best("off", "Not now", "It can be added later"),
            pick("on", "Yes, connect it", &format!("{on}. Needs the free app Tailscale on both")),
        ]
    };
    let mut all = vec![one("phone", "Phone", "Use Wisply from your phone too?", phone)];
    if let Some(mb) = f.search_mb {
        let text = format!("Loads {mb} MB once in the background, all of it stays on this computer");
        all.push(one(
            "search",
            "Search",
            "Find notes and old chats by meaning, not only by word?",
            vec![best("on", "By meaning", &text), pick("off", "By words", "Nothing to load")],
        ));
    }
    if let [(first, does), rest @ ..] = &f.doubles[..] {
        let mut choices = vec![pick(first, first, &format!("Does the same: {does}"))];
        if rest.len() > OPTIONS - 2 {
            let names: Vec<&str> = f.doubles.iter().map(|(name, _)| name.as_str()).collect();
            choices = vec![pick("all", "All of them", &names.join(", "))];
        } else {
            choices.extend(rest.iter().map(|(name, does)| pick(name, name, &format!("Does the same: {does}"))));
        }
        choices.push(pick("none", "Keep them", "They cost tokens in every request"));
        let ask = "These do the same as Wisply and cost tokens. Which ones should I switch off?";
        all.push(many("doubles", "Same tools", ask, choices));
    }
    if let Some(tokens) = f.long {
        let ask = format!("Your CLAUDE.md is long ({tokens} tokens in each session). Shorten and sort it?");
        let choices = vec![
            best("yes", "Yes, tidy it", "Same rules in fewer words, the original is saved first"),
            pick("no", "No", "Not one word changes"),
        ];
        all.push(one("tidy", "CLAUDE.md", &ask, choices));
    }
    all.push(one(
        "update",
        "Updates",
        "How should Wisply update itself?",
        vec![
            best("auto", "By itself", "New versions install in the background"),
            pick("notify", "Tell me", "Only says that there is a new one"),
            pick("off", "Never", "You update by hand"),
        ],
    ));
    all
}

/// The questions that are open; with `again` all of them, each with what holds now first.
fn open(f: &Facts, again: bool) -> Vec<Question> {
    let mut all = about(f);
    if f.claude {
        all.extend(claude_code(f));
    }
    all.extend(wisply(f));
    all.retain(|q| again || !f.now.contains_key(q.id));
    for q in &mut all {
        let Some(now) = f.now.get(q.id) else { continue };
        for value in now.iter().rev() {
            let choice = match q.choices.iter().position(|c| c.value == *value) {
                Some(at) => q.choices.remove(at),
                None if value == answers::NONE => pick(value, "Nothing", "None of these"),
                None if answers::own_words(q.id) => pick(value, value, "Your own words"),
                // Set by hand to something setup does not offer, like a start mode without any check.
                None => continue,
            };
            q.choices.insert(0, Choice { label: format!("{} (now)", choice.label), best: false, ..choice });
        }
        q.choices.iter_mut().for_each(|c| c.best = false);
        q.choices.truncate(OPTIONS);
    }
    all
}

fn shown(q: &Question) -> Value {
    let label = |c: &Choice| if c.best { format!("{} (Recommended)", c.label) } else { c.label.clone() };
    let options: Vec<Value> =
        q.choices.iter().map(|c| json!({"value": c.value, "label": label(c), "description": c.text})).collect();
    json!({"id": q.id, "header": q.header, "question": q.ask, "multiSelect": q.multi, "options": options})
}

fn windows(questions: &[Question]) -> Value {
    let windows: Vec<Vec<Value>> = questions.chunks(WINDOW).map(|w| w.iter().map(shown).collect()).collect();
    json!({"how": if windows.is_empty() { DONE } else { HOW }, "windows": windows})
}

const LANGUAGES: [(&str, &str); 28] = [
    ("ar", "Arabic"),
    ("bg", "Bulgarian"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("el", "Greek"),
    ("en", "English"),
    ("es", "Spanish"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hu", "Hungarian"),
    ("it", "Italian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("nb", "Norwegian"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sv", "Swedish"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh", "Chinese"),
];

fn language_of(locale: &str) -> Option<&'static str> {
    let short = locale.split(['-', '_', '.']).next()?.to_lowercase();
    LANGUAGES.iter().find(|(code, _)| *code == short).map(|(_, name)| *name)
}

fn language() -> Option<&'static str> {
    #[cfg(windows)]
    if let Some(name) = super::reg::locale().as_deref().and_then(language_of) {
        return Some(name);
    }
    ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|key| language_of(&env::var(key).ok()?))
}

/// `name` under `[user]` in a git config.
fn git_name(text: &str) -> Option<String> {
    let mut user = false;
    for line in text.lines().map(str::trim) {
        if line.starts_with('[') {
            user = line.eq_ignore_ascii_case("[user]");
        } else if user
            && let Some((key, value)) = line.split_once('=')
            && key.trim().eq_ignore_ascii_case("name")
        {
            let name = value.trim().trim_matches('"').trim();
            return (!name.is_empty()).then(|| name.to_string());
        }
    }
    None
}

fn names() -> Vec<String> {
    let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).unwrap_or_default();
    let files = [home.join(".gitconfig"), home.join(".config").join("git").join("config")];
    let git = files.iter().find_map(|file| git_name(&fs::read_to_string(file).ok()?));
    let login = env::var(if cfg!(windows) { "USERNAME" } else { "USER" }).ok().filter(|n| !n.trim().is_empty());
    let mut all: Vec<String> = git.into_iter().chain(login).collect();
    all.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    all
}

fn worked_lately(claude: &Path) -> bool {
    let inside = |dir: &Path| fs::read_dir(dir).into_iter().flatten().flatten();
    let fresh = |at: SystemTime| at.elapsed().map_or(true, |age| age < RECENT);
    inside(&claude.join("projects")).any(|project| {
        inside(&project.path()).any(|file| {
            file.path().extension().is_some_and(|e| e == "jsonl")
                && file.metadata().and_then(|m| m.modified()).is_ok_and(fresh)
        })
    })
}

fn start_mode(settings: &Map<String, Value>) -> Option<String> {
    let mode = settings.get("permissions")?.get("defaultMode")?.as_str()?;
    Some(match mode {
        "acceptEdits" => "edits".to_string(),
        "default" => "ask".to_string(),
        other => other.to_string(),
    })
}

/// What holds now, from the settings first and from earlier answers where the settings say nothing.
fn now(home: &Path, settings: &Path, line: &Owner) -> BTreeMap<&'static str, Vec<String>> {
    let map = claude_env::load(settings).unwrap_or_default();
    let (cfg, kept) = (config::load(home), Answers::kept(home));
    let set = |key: &str| config::is_set(home, key);
    let phone = if crate::permit::paired(home) && config::on(&cfg, "phone_api") {
        Some("on")
    } else {
        (set("phone_api") && !config::on(&cfg, "phone_api")).then_some("off")
    };
    let line = match line {
        Owner::Ours => Some("on"),
        _ => (!statusline::config::Config::load(home).enabled).then_some("off"),
    };
    let split = settings.with_file_name(models::BEFORE).is_file();
    let models = if split { Some("split") } else { kept.has("models").then_some("keep") };
    let found = [
        ("rights", start_mode(&map)),
        ("models", models.map(str::to_string)),
        ("statusline", line.map(str::to_string)),
        ("phone", phone.map(str::to_string)),
        ("update", cfg.get("update").and_then(Value::as_str).filter(|_| set("update")).map(str::to_string)),
    ];
    let mut all = kept.all();
    all.remove("rights");
    all.extend(found.into_iter().filter_map(|(id, value)| Some((id, vec![value?]))));
    all
}

fn facts(home: &Path) -> Facts {
    let settings = claude_env::settings_file();
    let dir = settings.parent().unwrap_or(Path::new(""));
    let line = statusline::install::owner(&settings).unwrap_or(Owner::Nobody);
    let to_load = matches!(search_mode(home), Search::Words(_)) && !fill::wanted(home) && fill::unfit(home).is_none();
    Facts {
        names: names(),
        language: language(),
        claude: dir.is_dir(),
        sessions: worked_lately(dir),
        foreign_line: matches!(line, Owner::Foreign(_)),
        tailscale: agents::tailscale_here(),
        search_mb: to_load.then(|| fill::missing_mb(home)),
        doubles: doubles::found().into_iter().map(|d| (d.name.clone(), d.does.to_string())).collect(),
        long: lean::too_long(&claude::memory_file()),
        now: now(home, &settings, &line),
    }
}

/// `wisply setup --questions [all]`: what to ask the user before setup, as JSON for an AI. Changes nothing.
pub fn command(home: &Path, args: &[String]) -> String {
    windows(&open(&facts(home), args.first().is_some_and(|a| a == "all"))).to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    fn full() -> Facts {
        Facts {
            names: vec!["Max M.".into(), "max".into()],
            language: Some("German"),
            claude: true,
            sessions: true,
            foreign_line: false,
            tailscale: true,
            search_mb: Some(320),
            doubles: vec![("playwright@x".into(), "browser".into()), ("claude-mem@y".into(), "memory".into())],
            long: Some(5200),
            now: BTreeMap::new(),
        }
    }

    fn ids(questions: &[Question]) -> Vec<&'static str> {
        questions.iter().map(|q| q.id).collect()
    }

    /// Every question fits the window of AskUserQuestion, and every value is one that `--answers` takes.
    fn sound(questions: &[Question]) {
        for q in questions {
            assert!(q.header.chars().count() <= 12, "{}", q.header);
            assert!((2..=OPTIONS).contains(&q.choices.len()), "{}: {}", q.id, q.choices.len());
            let values: BTreeSet<&str> = q.choices.iter().map(|c| c.value.as_str()).collect();
            assert_eq!(values.len(), q.choices.len(), "{}", q.id);
            assert!(q.choices.iter().all(|c| c.label.split(' ').count() <= 5 && !c.text.is_empty()), "{}", q.id);
            assert!(q.multi || q.choices.iter().filter(|c| c.best).count() <= 1, "{}", q.id);
            for value in values {
                let got = Answers::read(&[format!("{}={value}", q.id)]).unwrap_or_else(|e| panic!("{e}"));
                assert_eq!(got.many(q.id), [value]);
            }
        }
    }

    #[test]
    fn a_new_user_gets_sixteen_questions_in_four_windows() {
        let all = open(&full(), false);
        sound(&all);
        assert_eq!(all.len(), 16);
        let shown = windows(&all);
        let sizes: Vec<usize> =
            shown["windows"].as_array().unwrap().iter().map(|w| w.as_array().unwrap().len()).collect();
        assert_eq!(sizes, [4, 4, 4, 4]);
        assert_eq!(shown["windows"][0][1]["options"][0]["label"], "German (Recommended)");
        assert!(!shown.to_string().contains("bypass"), "never offered");
    }

    #[test]
    fn what_cannot_work_here_or_is_known_is_not_asked() {
        let bare = open(&Facts { names: vec!["max".into()], ..Facts::default() }, false);
        sound(&bare);
        assert_eq!(ids(&bare), ["name", "language", "style", "level", "work", "ask_first", "check", "phone", "update"]);
        let mut known = full();
        let set = |id, value: &str| (id, vec![value.to_string()]);
        known.now = BTreeMap::from([set("name", "Mia"), set("rights", "plan"), set("models", "split")]);
        let left = open(&known, false);
        assert!(!ids(&left).iter().any(|id| ["name", "rights", "models"].contains(id)) && left.len() == 13);
        known.now = open(&full(), false).iter().map(|q| set(q.id, "x")).collect();
        let done = windows(&open(&known, false));
        assert_eq!((&done["windows"], done["how"].as_str()), (&json!([]), Some(DONE)));
    }

    #[test]
    fn asking_again_starts_with_what_holds_now() {
        let mut f = full();
        let two = vec!["pay".to_string(), "call anyone".to_string()];
        f.now =
            BTreeMap::from([("name", vec!["Mia".to_string()]), ("style", vec!["detailed".into()]), ("ask_first", two)]);
        let all = open(&f, true);
        sound(&all);
        let labels = |id: &str| -> Vec<&str> {
            all.iter().find(|q| q.id == id).unwrap().choices.iter().map(|c| c.label.as_str()).collect()
        };
        assert_eq!(all.len(), 16);
        assert_eq!(labels("name"), ["Mia (now)", "Max M.", "max", "No name"]);
        assert_eq!(labels("style"), ["Detailed (now)", "Short", "Normal"]);
        assert_eq!(labels("ask_first")[..2], ["Spending money (now)", "call anyone (now)"]);
        f.now = BTreeMap::from([("rights", vec!["bypassPermissions".into()]), ("ask_first", vec!["none".into()])]);
        let all = open(&f, true);
        sound(&all);
        assert!(!windows(&all).to_string().contains("bypass"), "an answer setup would refuse is not shown");
    }

    #[test]
    fn many_doubles_become_one_choice_and_a_foreign_line_is_kept_first() {
        let mut f = full();
        f.doubles = (0..5).map(|n| (format!("tool{n}"), "browser".to_string())).collect();
        (f.foreign_line, f.tailscale) = (true, false);
        let all = open(&f, false);
        sound(&all);
        let first = |id: &str| all.iter().find(|q| q.id == id).unwrap().choices[0].value.clone();
        assert_eq!((first("doubles"), first("statusline"), first("phone")), ("all".into(), "off".into(), "off".into()));
    }

    #[test]
    fn name_and_language_are_read_from_the_computer() {
        let text = "[core]\n\tname = no\n[user]\n\temail = a@b.c\n\tname = \"Max M.\"\n[x]\n";
        assert_eq!(git_name(text).as_deref(), Some("Max M."));
        assert_eq!(git_name("[user]\n name =\n"), None);
        assert_eq!((language_of("de-AT"), language_of("en_US.UTF-8")), (Some("German"), Some("English")));
        assert_eq!((language_of("C"), language_of("")), (None, None));
        let mode = |text: &str| start_mode(&serde_json::from_str(text).unwrap());
        assert_eq!(mode(r#"{"permissions":{"defaultMode":"acceptEdits"}}"#).as_deref(), Some("edits"));
        assert_eq!(mode(r#"{"permissions":{}}"#), None);
    }
}
