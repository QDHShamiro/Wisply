//! What can go into a message: the commands, skills and models an AI itself lists for a folder, and its files.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::source::hash_of;
use super::transcript::claude_home;
use super::{ais, line};
use crate::daemon::claude::claude_answer;
use crate::daemon::grep::files::near;

const AGE: Duration = Duration::from_secs(24 * 3600);
const ASK_WAIT: Duration = Duration::from_secs(90);
/// After a try that failed, the next one waits this long.
const REST: Duration = Duration::from_secs(60);
const ABOUT_MAX: usize = 400;
const FILES_AGE: Duration = Duration::from_secs(20);
const FILES_MAX: usize = 30_000;
const FILES_SHOWN: usize = 30;
/// Listed by Claude Code, but for its own use, gone or renamed.
const INNER: &[&str] = &["workflow-launch-exec", "agents", "extra-usage", "heapdump"];
/// Only the screen of Claude Code knows these: its list for other programs leaves them out.
const SCREEN: &[(&str, &str)] = &[
    ("resume", "Go on with an earlier conversation"),
    ("rewind", "Restore earlier code, conversation, or both"),
    ("permissions", "Manage allow and deny tool permission rules"),
    ("hooks", "View hook configurations for tool events"),
    ("memory", "Edit CLAUDE.md files and memory settings"),
    ("plugin", "Manage Claude Code plugins"),
    ("status", "Show version, account, model, MCP servers, and setup warnings"),
    ("theme", "Change the theme"),
    ("export", "Export this session to a file or clipboard"),
    ("help", "Show help and available commands"),
    ("login", "Sign in with your Anthropic account"),
    ("logout", "Sign out from your Anthropic account"),
    ("ide", "Manage IDE integrations and show status"),
    ("add-dir", "Add a working directory"),
    ("diff", "Toggle the diff panel showing uncommitted changes"),
    ("tasks", "View and manage this session's background work"),
    ("skills", "List available skills"),
    ("keybindings", "Open your keyboard shortcuts file"),
    ("statusline", "Set up the status line"),
    ("terminal-setup", "Set up Shift+Enter for newlines"),
    ("feedback", "Send feedback to Anthropic or report a bug"),
    ("sandbox", "Turn the sandbox on or off"),
    ("privacy-settings", "View and update your privacy settings"),
    ("mobile", "Show QR code to download the Claude mobile app"),
    ("desktop", "Continue the current session in Claude Desktop"),
    ("chrome", "Open Claude in Chrome settings"),
    ("btw", "Ask a side question without interrupting Claude"),
    ("remote-control", "Control this session from your phone or claude.ai/code"),
    ("upgrade", "Upgrade your plan for higher rate limits and more Opus"),
    ("branch", "Create a branch of the current conversation at this point"),
    ("fork", "Copy this conversation into a new background session and keep this one"),
    ("voice", "Toggle voice mode, or call Claude"),
    ("install-github-app", "Set up Claude GitHub Actions for a repository"),
    ("install-slack-app", "Install the Claude Slack app"),
];

/// If only the screen of Claude Code knows this command.
pub fn on_screen(command: &str) -> bool {
    SCREEN.iter().any(|(name, _)| *name == command)
}

type Answers = HashMap<PathBuf, Option<(Instant, String)>>;

/// The lists that are asked for right now, by their files, or when that failed last and why.
static ASKED: LazyLock<Mutex<Answers>> = LazyLock::new(Mutex::default);
type Listing = (Instant, Vec<String>);
static FILES: LazyLock<Mutex<HashMap<PathBuf, Listing>>> = LazyLock::new(Mutex::default);

pub fn short(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(ABOUT_MAX).collect()
}

/// Who brought a command: Claude Code, the user, the project, the account, or a plugin by its name.
fn origin(c: &Value) -> String {
    match c["source"].as_str() {
        Some("user") => "you".into(),
        Some("project") => "project".into(),
        Some("synced") => "account".into(),
        _ if c["builtin"] == true => "claude".into(),
        _ => match c["name"].as_str().and_then(|n| n.split_once(':')) {
            Some((plugin, _)) => format!("plugin {plugin}"),
            None => "claude".into(),
        },
    }
}

fn list_of(answer: &Value) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut commands: Vec<Value> = Vec::new();
    for c in answer["commands"].as_array().into_iter().flatten() {
        let (name, ending) = (text(&c["name"]), text(&c["descriptionEnding"]));
        let about = text(&c["description"]);
        let about = short(about.strip_suffix(ending.as_str()).unwrap_or(&about));
        // One skill under two names: `wisply` and `wisply:wisply`.
        let twin = |o: &Value| {
            let other = o["name"].as_str().unwrap_or("");
            o["about"] == about.as_str()
                && (name.ends_with(&format!(":{other}")) || other.ends_with(&format!(":{name}")))
        };
        if name.is_empty() || name.starts_with("__") || INNER.contains(&name.as_str()) || commands.iter().any(twin) {
            continue;
        }
        commands.push(json!({
            "name": name,
            "about": about,
            "args": short(&text(&c["argumentHint"])),
            "from": origin(c),
            "alias": c["aliases"].as_array().cloned().unwrap_or_default(),
        }));
    }
    let known: Vec<String> = commands.iter().map(|c| text(&c["name"])).collect();
    let screen = SCREEN.iter().filter(|(name, _)| !known.iter().any(|k| k == name));
    commands.extend(
        screen.map(|(name, about)| json!({"name": name, "about": about, "args": "", "from": "screen", "alias": []})),
    );
    let models = answer["models"].as_array().into_iter().flatten().map(|m| {
        json!({
            "value": m["value"],
            "name": m["displayName"],
            "about": m["description"],
            "efforts": m["supportedEffortLevels"].as_array().cloned().unwrap_or_default(),
            "more": m["overflow"] == true,
        })
    });
    json!({"commands": commands, "models": models.collect::<Vec<_>>()})
}

fn ask(dir: &Path) -> Result<Value, Fail> {
    let args = [
        "-p",
        "--input-format",
        "stream-json",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--settings",
        r#"{"disableAllHooks":true}"#,
    ];
    let line = json!({"type": "control_request", "request_id": "1", "request": {"subtype": "initialize"}});
    let answer = claude_answer(&args, dir, &[], &line.to_string(), ASK_WAIT, |v| v["type"] == "control_response")?;
    let list = list_of(&answer["response"]["response"]);
    if list["commands"].as_array().is_none_or(|c| c.len() <= SCREEN.len()) {
        return Err(Fail::new("Claude Code did not list its commands"));
    }
    Ok(list)
}

/// When something that brings commands last changed.
fn changed(dir: &Path) -> Option<SystemTime> {
    let claude = claude_home();
    let own = dir.join(".claude");
    let places = [
        claude.join("skills"),
        claude.join("commands"),
        claude.join("plugins").join("installed_plugins.json"),
        own.join("skills"),
        own.join("commands"),
    ];
    places.iter().filter_map(|p| fs::metadata(p).ok()?.modified().ok()).max()
}

/// The commands and models of a folder, as far as known: what is missing or old is asked for in the background.
pub fn commands(home: &Path, dir: &Path, fresh: bool) -> Value {
    let file = home.join("agents").join("commands").join(format!("{:016x}.json", hash_of(dir)));
    let (of, to) = (dir.to_path_buf(), file.clone());
    let mut v = kept(file, changed(dir), fresh, list_of(&Value::Null), move || save(&to, &ask(&of)?));
    v["usual"] = usual(&read(&claude_home().join("settings.json")).unwrap_or_default());
    v
}

/// What Claude Code takes when nobody chooses, from its settings. "" for what it does not say.
fn usual(set: &Value) -> Value {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    json!({
        "model": text(&set["model"]),
        "effort": text(&set["effortLevel"]),
        "mode": text(&set["permissions"]["defaultMode"]),
    })
}

fn read(file: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(file).ok()?).ok()
}

fn save(file: &Path, list: &Value) -> Result<(), Fail> {
    let _ = fs::create_dir_all(file.parent().unwrap_or(file));
    wisply_core::save(file, list.to_string()).map_err(|e| Fail::new(e.to_string()))
}

fn offer_file(ai: &str) -> PathBuf {
    wisply_proto::home().join("agents").join("ais").join(format!("{ai}.json"))
}

/// What another AI offers, as a running session of it hears that.
pub fn keep(ai: &str, offer: &Value) -> Result<(), Fail> {
    let (file, mut new) = (offer_file(ai), offer.clone());
    // The parts come one after another.
    if let Some(mut old) = read(&file) {
        for key in ["commands", "models", "modes"] {
            if new[key].as_array().is_none_or(Vec::is_empty) {
                new[key] = old[key].take();
            }
        }
    }
    save(&file, &new)
}

/// The modes another AI has, as far as it has told by now.
pub fn modes(ai: &str) -> Vec<String> {
    let told = read(&offer_file(ai)).unwrap_or_default();
    let modes = told["modes"].as_array().into_iter().flatten();
    modes.filter_map(|m| m["value"].as_str().map(String::from)).collect()
}

/// The same as `commands` for another AI, with its modes. It has to start for that, so one that is signed out is not
/// asked.
pub fn offered(ai: &str, dir: &Path, fresh: bool) -> Result<Value, Fail> {
    let ai = ais::get(ai)?;
    let (file, none) = (offer_file(&ai.id), json!({"commands": [], "models": [], "modes": []}));
    let state = ais::state(&ai, false);
    let fix = match state["state"].as_str() {
        Some("missing") => "install",
        Some("signin") => "login",
        Some("unknown") if state["asking"] == true => "",
        _ => {
            let (id, dir) = (ai.id.clone(), dir.to_path_buf());
            let mut v = kept(file, None, fresh, none, move || keep(&id, &line::look(&ai, &dir)?));
            if let Some(why) = v["error"].as_str().and_then(|e| e.strip_prefix("err: ")) {
                v["error"] = json!(why);
            }
            return Ok(v);
        }
    };
    let mut v = read(&file).unwrap_or(none);
    if fix.is_empty() {
        v["asking"] = json!(true);
    } else {
        v["error"] = json!(line::unfit(&ai.name, fix).msg);
    }
    Ok(v)
}

/// What stands in the file, and what `ask` writes there when it is missing or old.
fn kept(
    file: PathBuf,
    changed: Option<SystemTime>,
    fresh: bool,
    none: Value,
    ask: impl FnOnce() -> Result<(), Fail> + Send + 'static,
) -> Value {
    let kept = read(&file);
    let written = fs::metadata(&file).and_then(|m| m.modified()).ok();
    let old = written.is_none_or(|w| w.elapsed().is_ok_and(|a| a > AGE) || changed.is_some_and(|c| c > w));
    let mut v = kept.clone().unwrap_or(none);
    let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
    let failed = |a: &Option<(Instant, String)>| a.as_ref().filter(|f| f.0.elapsed() < REST).map(|f| f.1.clone());
    match asked.get(&file) {
        Some(None) => v["asking"] = json!(true),
        Some(last) if !fresh && failed(last).is_some() => v["error"] = json!(failed(last)),
        _ if !fresh && !old && kept.is_some() => {}
        _ => {
            v["asking"] = json!(true);
            asked.insert(file.clone(), None);
            thread::spawn(move || {
                let got = ask();
                let mut asked = ASKED.lock().unwrap_or_else(PoisonError::into_inner);
                match got {
                    Ok(()) => drop(asked.remove(&file)),
                    Err(e) => drop(asked.insert(file, Some((Instant::now(), e.text())))),
                }
            });
        }
    }
    v
}

fn rank(path: &str, words: &[String]) -> Option<(usize, usize)> {
    let low = path.to_lowercase();
    if !words.iter().all(|w| low.contains(w)) {
        return None;
    }
    let name = low.rsplit('/').next().unwrap_or("");
    let first = words.first().map_or("", String::as_str);
    let place = if name.starts_with(first) { 0 } else { 1 + usize::from(!name.contains(first)) };
    Some((place, path.len()))
}

/// The files of a folder that fit the typed words, best first.
pub fn files(dir: &Path, query: &str) -> Value {
    let mut kept = FILES.lock().unwrap_or_else(PoisonError::into_inner);
    kept.retain(|_, (at, _)| at.elapsed() < FILES_AGE);
    let (_, all) = kept.entry(dir.to_path_buf()).or_insert_with(|| (Instant::now(), near(dir, FILES_MAX)));
    let words: Vec<String> = query.to_lowercase().replace('\\', "/").split_whitespace().map(String::from).collect();
    let mut fit: Vec<_> = all.iter().filter_map(|p| Some((rank(p, &words)?, p))).collect();
    fit.sort();
    json!(fit.iter().take(FILES_SHOWN).map(|(_, p)| p).collect::<Vec<_>>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_of_claude_is_cleaned_up() {
        let v = list_of(&json!({
            "commands": [
                {"name": "compact", "description": "Free up\n context", "argumentHint": "<text>", "builtin": true},
                {"name": "git-flow", "description": "Per feature (user)", "descriptionEnding": " (user)", "source": "user"},
                {"name": "wisply:wisply", "description": "Drives apps", "aliases": ["wisply"]},
                {"name": "wisply", "description": "Drives apps"},
                {"name": "__remote-workflow", "description": "x", "builtin": true},
                {"name": "agents", "description": "(removed)", "builtin": true},
                {"name": "status", "description": "now listed", "builtin": true}
            ],
            "models": [{"value": "opus", "displayName": "Opus 5.6", "description": "d", "supportedEffortLevels": ["low"]}]
        }));
        let all = v["commands"].as_array().unwrap();
        let brief = |c: &Value| {
            format!("{}|{}|{}", c["name"].as_str().unwrap(), c["about"].as_str().unwrap(), c["from"].as_str().unwrap())
        };
        let first: Vec<String> = all.iter().take(4).map(brief).collect();
        let want = [
            "compact|Free up context|claude",
            "git-flow|Per feature|you",
            "wisply:wisply|Drives apps|plugin wisply",
            "status|now listed|claude",
        ];
        assert_eq!(first, want);
        assert_eq!(all.len(), 4 + SCREEN.len() - 1);
        assert_eq!((&v["models"][0]["name"], &v["models"][0]["more"]), (&json!("Opus 5.6"), &json!(false)));
    }

    #[test]
    fn a_file_is_found_by_its_name_first() {
        let words = |t: &str| t.split(' ').map(String::from).collect::<Vec<_>>();
        let mut all = ["src/main/other.rs", "docs/the-main.md", "src/main.rs", "src/deep/main.rs", "x.rs"];
        all.sort_by_key(|p| rank(p, &words("main")).unwrap_or((9, 0)));
        assert_eq!(all, ["src/main.rs", "src/deep/main.rs", "docs/the-main.md", "src/main/other.rs", "x.rs"]);
        assert_eq!(rank("src/main.rs", &words("main deep")), None);
        assert_eq!(rank("a.rs", &[]), Some((0, 4)));
    }
}
