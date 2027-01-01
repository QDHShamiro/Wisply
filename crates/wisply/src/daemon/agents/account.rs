//! More than one login of the same AI. Each account has a folder of its own, where its program keeps the login. The user
//! signs in there with the program itself: Wisply never sees a password and never reads the login.

use std::env;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
#[cfg(windows)]
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::transcript::claude_home;
#[cfg(windows)]
use crate::daemon::claude::alone;

/// What all accounts of Claude share, so that a talk stays where Wisply and Claude Code look for it.
const SHARED: &[&str] =
    &["projects", "sessions", "plans", "tasks", "file-history", "skills", "plugins", "commands", "agents"];
/// Without these no talk is found: they have to be there, also before the first one.
const NEEDED: &[&str] = &["projects", "sessions"];
/// What the first start would ask again, and the tools the user added.
const KNOWN: &[&str] =
    &["hasCompletedOnboarding", "lastOnboardingVersion", "theme", "mcpServers", "bypassPermissionsModeAccepted"];
/// The same for each folder: what the user trusted and allowed there.
const FOLDER: &[&str] = &[
    "hasTrustDialogAccepted",
    "allowedTools",
    "enabledMcpjsonServers",
    "disabledMcpjsonServers",
    "hasClaudeMdExternalIncludesApproved",
    "hasClaudeMdExternalIncludesWarningShown",
];
/// A key counts more than a login, so the one of this PC would pay for every account.
const CLAUDE_KEYS: &[&str] = &["ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN", "CLAUDE_CODE_OAUTH_TOKEN"];

pub fn folder(id: &str) -> PathBuf {
    wisply_proto::home().join("agents").join("accounts").join(id)
}

/// If the folder belongs to an account and not to the main login.
pub fn is_folder(home: &Path, dir: &Path) -> bool {
    dir.starts_with(home.join("agents").join("accounts"))
}

/// What makes this program keep its login in the folder. Nothing for one that only knows a single login.
pub fn env(of: &str, dir: &Path) -> Option<Vec<(String, String)>> {
    let (name, keys): (&str, &[&str]) = match of {
        "claude" => ("CLAUDE_CONFIG_DIR", CLAUDE_KEYS),
        "codex" => ("CODEX_HOME", &["OPENAI_API_KEY", "CODEX_API_KEY"]),
        "gemini" => ("GEMINI_CLI_HOME", &["GEMINI_API_KEY", "GOOGLE_API_KEY"]),
        "copilot" => ("COPILOT_HOME", &["COPILOT_GITHUB_TOKEN"]),
        "qwen" => ("QWEN_HOME", &[]),
        // It has no word of its own for that and looks where every program keeps its settings.
        "cursor" if cfg!(windows) => ("APPDATA", &["CURSOR_API_KEY"]),
        "cursor" if cfg!(target_os = "linux") => ("XDG_CONFIG_HOME", &["CURSOR_API_KEY"]),
        _ => return None,
    };
    let there = keys.iter().filter(|k| env::var_os(k).is_some()).map(|k| ((*k).to_string(), String::new()));
    Some([(name.to_string(), dir.display().to_string())].into_iter().chain(there).collect())
}

fn is_link(path: &Path) -> bool {
    fs::read_link(path).is_ok()
}

#[cfg(windows)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    let mut cmd = Command::new("cmd");
    cmd.args(["/c", "mklink", "/J"]).arg(from).arg(to).stdout(Stdio::null()).stderr(Stdio::null());
    alone(&mut cmd);
    if cmd.status()?.success() { Ok(()) } else { Err(io::Error::other(format!("no link to {}", to.display()))) }
}

#[cfg(unix)]
fn link(from: &Path, to: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, from)
}

/// Takes the link away, never what it leads to.
fn unlink(path: &Path) -> io::Result<()> {
    if cfg!(windows) { fs::remove_dir(path) } else { fs::remove_file(path) }
}

fn share(main: &Path, dir: &Path, name: &str) -> io::Result<()> {
    let (to, from) = (main.join(name), dir.join(name));
    if is_link(&from) || !to.is_dir() {
        return Ok(());
    }
    // An empty one the program made itself is in the way. One with something in it stays.
    let _ = fs::remove_dir(&from);
    if from.exists() { Ok(()) } else { link(&from, &to) }
}

/// Writes only what is new: the program may read it right now.
fn put(file: &Path, new: &[u8]) -> io::Result<()> {
    if fs::read(file).is_ok_and(|old| old == new) { Ok(()) } else { wisply_core::save(file, new) }
}

fn copy(main: &Path, dir: &Path, name: &str) -> io::Result<()> {
    fs::read(main.join(name)).map_or(Ok(()), |text| put(&dir.join(name), &text))
}

fn read(file: &Path) -> Option<Value> {
    serde_json::from_slice(&fs::read(file).ok()?).ok()
}

/// The settings of the main login without what would sign in as somebody else.
fn own_settings(mut v: Value) -> Value {
    if let Some(all) = v.as_object_mut() {
        all.remove("apiKeyHelper");
    }
    if let Some(vars) = v["env"].as_object_mut() {
        CLAUDE_KEYS.iter().for_each(|k| drop(vars.remove(*k)));
    }
    v
}

fn claude(main: &Path, state: &Path, dir: &Path) -> io::Result<()> {
    for name in NEEDED {
        fs::create_dir_all(main.join(name))?;
    }
    for name in SHARED {
        share(main, dir, name)?;
    }
    // CLAUDE.md can name others beside it.
    for file in fs::read_dir(main)?.flatten() {
        let name = file.file_name().to_string_lossy().into_owned();
        if name.ends_with(".md") {
            copy(main, dir, &name)?;
        }
    }
    if let Some(v) = read(&main.join("settings.json")) {
        put(&dir.join("settings.json"), serde_json::to_string_pretty(&own_settings(v)).unwrap_or_default().as_bytes())?;
    }
    let (Some(from), file) = (read(state), dir.join(".claude.json")) else { return Ok(()) };
    // One that cannot be read is being written right now.
    let Some(mut own) = read(&file).or_else(|| (!file.exists()).then(|| json!({}))) else { return Ok(()) };
    let before = own.clone();
    let carry = |own: &mut Value, from: &Value, keys: &[&str]| {
        keys.iter().filter(|k| !from[**k].is_null()).for_each(|k| own[*k] = from[*k].clone());
    };
    carry(&mut own, &from, KNOWN);
    for (dir, set) in from["projects"].as_object().into_iter().flatten() {
        // A folder that is not trusted there stays as it is here.
        if set["hasTrustDialogAccepted"] == true {
            carry(&mut own["projects"][dir], set, FOLDER);
        }
    }
    if own == before { Ok(()) } else { wisply_core::save(&file, own.to_string()) }
}

/// Everything else the settings folder holds: Git, npm and others that Cursor starts look there as well.
fn cursor(main: &Path, dir: &Path) -> io::Result<()> {
    let names = fs::read_dir(main)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned());
    names.filter(|n| !n.eq_ignore_ascii_case("cursor")).try_for_each(|n| {
        // One the user cannot open is no reason to stop.
        let _ = share(main, dir, &n);
        Ok(())
    })
}

/// Has the folder ready for a start: with what the main login has set by now, but not its login.
pub fn ready(of: &str, dir: &Path) -> Result<(), Fail> {
    let home = env::home_dir().unwrap_or_default();
    let set = |name: &str| env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    let made = fs::create_dir_all(dir).and_then(|()| match of {
        "claude" => {
            let state = set("CLAUDE_CONFIG_DIR").unwrap_or(home).join(".claude.json");
            claude(&claude_home(), &state, dir)
        }
        "codex" => {
            let main = set("CODEX_HOME").unwrap_or_else(|| home.join(".codex"));
            ["config.toml", "AGENTS.md"].iter().try_for_each(|name| copy(&main, dir, name))
        }
        "cursor" => {
            let main = if cfg!(windows) { set("APPDATA") } else { set("XDG_CONFIG_HOME") };
            cursor(&main.unwrap_or_else(|| home.join(".config")), dir)
        }
        _ => Ok(()),
    });
    made.map_err(|e| Fail::new(format!("the folder of this account cannot be made ({e})")))
}

/// Takes the folder with the login away. The talks and settings it shares with the main login stay.
pub fn forget(dir: &Path) -> Result<(), Fail> {
    let gone = || -> io::Result<()> {
        if !dir.is_dir() {
            return Ok(());
        }
        let links = |all: fs::ReadDir| all.flatten().map(|e| e.path()).filter(|p| is_link(p)).collect::<Vec<_>>();
        links(fs::read_dir(dir)?).iter().try_for_each(|p| unlink(p))?;
        // As long as one is left, nothing below it may be touched.
        if !links(fs::read_dir(dir)?).is_empty() {
            return Err(io::Error::other("a link is still there"));
        }
        fs::remove_dir_all(dir)
    };
    gone().map_err(|e| Fail::new(format!("the folder of this account cannot be removed ({e})")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str) -> (PathBuf, PathBuf, PathBuf) {
        let root = env::temp_dir().join(format!("wisply-account-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (main, dir) = (root.join("main"), root.join("own"));
        fs::create_dir_all(main.join("skills")).unwrap();
        fs::create_dir_all(&dir).unwrap();
        (root, main, dir)
    }

    #[test]
    fn an_account_shares_the_talks_but_never_the_login() {
        let (root, main, dir) = place("share");
        let state = root.join("state.json");
        fs::write(main.join(".credentials.json"), "secret").unwrap();
        fs::write(main.join("CLAUDE.md"), "rules").unwrap();
        let settings = json!({"model": "opus", "apiKeyHelper": "x", "env": {"ANTHROPIC_API_KEY": "k", "A": "b"}});
        fs::write(main.join("settings.json"), settings.to_string()).unwrap();
        fs::write(&state, r#"{"theme": "dark", "userID": "me", "oauthAccount": {"a": 1}}"#).unwrap();
        fs::write(dir.join(".claude.json"), r#"{"userID": "other"}"#).unwrap();
        fs::create_dir(dir.join("projects")).unwrap();

        claude(&main, &state, &dir).unwrap();
        claude(&main, &state, &dir).unwrap();
        fs::write(dir.join("projects").join("talk.jsonl"), "hi").unwrap();
        assert_eq!(fs::read_to_string(main.join("projects").join("talk.jsonl")).unwrap(), "hi");
        assert!(!dir.join(".credentials.json").exists());
        assert_eq!(fs::read_to_string(dir.join("CLAUDE.md")).unwrap(), "rules");
        assert_eq!(read(&dir.join("settings.json")).unwrap(), json!({"model": "opus", "env": {"A": "b"}}));
        assert_eq!(read(&dir.join(".claude.json")).unwrap(), json!({"userID": "other", "theme": "dark"}));

        fs::write(dir.join(".credentials.json"), "own").unwrap();
        forget(&dir).unwrap();
        assert!(!dir.exists());
        assert_eq!(fs::read_to_string(main.join("projects").join("talk.jsonl")).unwrap(), "hi");
        assert!(main.join("skills").is_dir() && main.join(".credentials.json").exists());
        forget(&dir).unwrap();
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_folder_the_user_trusts_is_not_asked_about_again() {
        let (root, main, dir) = place("trust");
        let state = root.join("state.json");
        let from = json!({"projects": {
            "C:/shop": {"hasTrustDialogAccepted": true, "allowedTools": ["Bash(ls)"], "lastCost": 3},
            "C:/new": {"hasTrustDialogAccepted": false, "allowedTools": ["Bash(rm)"]}}});
        fs::write(&state, from.to_string()).unwrap();
        fs::write(dir.join(".claude.json"), r#"{"projects": {"C:/shop": {"lastCost": 1}}}"#).unwrap();
        claude(&main, &state, &dir).unwrap();
        let shop = json!({"hasTrustDialogAccepted": true, "allowedTools": ["Bash(ls)"], "lastCost": 1});
        assert_eq!(read(&dir.join(".claude.json")).unwrap(), json!({"projects": {"C:/shop": shop}}));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn what_a_program_wrote_itself_is_not_replaced() {
        let (root, main, dir) = place("own");
        fs::create_dir(dir.join("skills")).unwrap();
        fs::write(dir.join("skills").join("mine"), "x").unwrap();
        share(&main, &dir, "skills").unwrap();
        assert!(!is_link(&dir.join("skills")) && dir.join("skills").join("mine").exists());
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_program_with_one_login_has_no_accounts() {
        let dir = Path::new("x");
        assert_eq!(env("codex", dir).unwrap()[0], ("CODEX_HOME".into(), "x".into()));
        assert!(env("antigravity", dir).is_none() && env("kiro", dir).is_none());
    }
}
