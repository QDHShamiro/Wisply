//! A browser that runs can lose the extension for good. On a nearly full disk it drops stored data, and with it the
//! entry of the extension's worker, which it writes again only on its next start. A page of the extension still
//! opens, and from there the extension loads itself anew.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;
use wisply_core::Fail;

use super::super::hosts::{Host, OWN, SAFARI, lock};
use super::super::{Daemon, game};
use super::launch::{LOAD_IT, no_screen, running, usual, wait_host};
use super::secs;
use crate::browsers;

const ID: &str = "gndlnbibcgfnkhgfipjpnpaadkghhgeg";
const PAGE: &str = "wake.html";
const CONNECT_WAIT: f64 = 8.0;
const AGAIN: Duration = Duration::from_secs(300);
/// Only their first folder is their own: the browsers left out here share the one of Chrome or Chromium.
const OWN_FOLDER: &[&str] =
    &["brave", "chrome", "edge", "vivaldi", "yandex", "chromium", "brave-beta", "brave-nightly"];
const CURL: &str = "a plain page also works with curl";

static OPENED: Mutex<Option<(String, Instant)>> = Mutex::new(None);

/// What the browser's own files say about the extension.
#[derive(Debug, PartialEq, Eq)]
enum Seen {
    On { profile: String, page: bool },
    Off,
    No,
}

/// Brings the extension of a browser that runs back. When that fails, the error says what helps.
pub fn wake(d: &Daemon, name: &str, exe: &Path, find: &dyn Fn() -> Option<Arc<Host>>) -> Result<Arc<Host>, Fail> {
    let seen = look(name);
    if let Seen::On { profile, page: true } = &seen {
        if !game::running().is_empty() {
            return Err(Fail::hint(
                format!(
                    "the Wisply extension in {name} does not answer, and waking it could take the game out of the front"
                ),
                format!("the same command again when the game is closed; {CURL}"),
            ));
        }
        if open(d, name, exe, profile)
            && let Some(host) = wait_host(CONNECT_WAIT, find)
        {
            return Ok(host);
        }
    }
    Err(silent(name, &format!("{name} is open"), &seen))
}

/// Loading the extension again takes ten seconds in the browser's settings, waking it takes one.
#[cfg(windows)]
pub fn woken(d: &Daemon, name: &str, find: &dyn Fn() -> Option<Arc<Host>>) -> bool {
    super::browser_exe(name).is_some_and(|exe| running(&exe) && wake(d, name, &exe, find).is_ok())
}

/// The browser that the next web command would wake.
pub fn asleep(pref: &str) -> Option<&'static str> {
    let (name, exe) = usual(pref).filter(|_| ![OWN, SAFARI].contains(&pref) && !no_screen())?;
    let tried = since(&lock(&OPENED), name).is_some_and(|ago| ago < AGAIN);
    let there = !tried && running(&exe) && matches!(look(name), Seen::On { page: true, .. });
    (there && game::running().is_empty()).then_some(name)
}

pub fn missing(name: &str, state: &str) -> Fail {
    silent(name, state, &look(name))
}

fn silent(name: &str, state: &str, seen: &Seen) -> Fail {
    match seen {
        Seen::On { .. } => Fail::hint(
            format!("{state} but its Wisply extension does not answer"),
            format!(
                "wisply setup (repairs the connection), then the same command again; if that does not help, ask the \
                 user to close {name} and open it again; {CURL}"
            ),
        ),
        Seen::Off => Fail::hint(
            format!("{state} but its Wisply extension is switched off"),
            format!(
                "ask the user to switch it on at {} (developer mode has to be on, too); {CURL}",
                browsers::page(name)
            ),
        ),
        Seen::No => Fail::hint(format!("{state} but the Wisply extension is not connected"), LOAD_IT),
    }
}

fn since(last: &Option<(String, Instant)>, name: &str) -> Option<Duration> {
    last.as_ref().filter(|(who, _)| who == name).map(|(_, at)| at.elapsed())
}

/// A window of its own that closes itself: for a new tab a minimized browser would come up and take the front.
fn open(d: &Daemon, name: &str, exe: &Path, profile: &str) -> bool {
    let mut last = lock(&OPENED);
    if let Some(ago) = since(&last, name).filter(|ago| *ago < AGAIN) {
        return ago < secs(CONNECT_WAIT);
    }
    *last = Some((name.to_string(), Instant::now()));
    drop(last);
    let folder = format!("--profile-directory={profile}");
    // On Windows the arguments are joined as they are, and most profile folders have a space in their name.
    let folder = if cfg!(windows) { format!("\"{folder}\"") } else { folder };
    let page = format!("--app=chrome-extension://{ID}/{PAGE}");
    crate::spawn::detached(exe, &[&folder, &page], exe.parent().unwrap_or(&d.home), &d.home.join("daemon.log"))
}

fn look(name: &str) -> Seen {
    folder(name).map_or(Seen::No, |dir| look_in(&dir))
}

fn look_in(browser: &Path) -> Seen {
    let mut seen = Seen::No;
    for profile in profiles(&read(&browser.join("Local State"))) {
        let dir = browser.join(&profile);
        let Some(ours) = ["Secure Preferences", "Preferences"]
            .iter()
            .find_map(|file| read(&dir.join(file)).pointer_mut(&format!("/extensions/settings/{ID}")).map(Value::take))
        else {
            continue;
        };
        if switched_on(&ours) {
            let page = ours["path"].as_str().is_some_and(|files| Path::new(files).join(PAGE).is_file());
            return Seen::On { profile, page };
        }
        seen = Seen::Off;
    }
    seen
}

fn switched_on(ours: &Value) -> bool {
    let off = match &ours["disable_reasons"] {
        Value::Array(reasons) => !reasons.is_empty(),
        Value::Number(bits) => bits.as_u64() != Some(0),
        _ => false,
    };
    !off && ours["state"] != 0
}

/// The profiles that are in use, the last used one first. A browser with a single profile may not name it.
fn profiles(state: &Value) -> Vec<String> {
    let used = &state["profile"];
    let active = used["last_active_profiles"].as_array().into_iter().flatten();
    let mut names: Vec<String> = Vec::new();
    for name in std::iter::once(&used["last_used"]).chain(active).filter_map(Value::as_str) {
        if !name.is_empty() && !names.iter().any(|n| n == name) {
            names.push(name.to_string());
        }
    }
    if names.is_empty() { vec!["Default".into()] } else { names }
}

fn read(file: &Path) -> Value {
    fs::read(file).ok().and_then(|raw| serde_json::from_slice(&raw).ok()).unwrap_or_default()
}

#[cfg(windows)]
fn folder(name: &str) -> Option<PathBuf> {
    let key = browsers::get(name).filter(|_| OWN_FOLDER.contains(&name))?.hosts.first()?;
    let local = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    Some(local.join(key.strip_prefix(r"Software\")?).join("User Data"))
}

#[cfg(not(windows))]
fn folder(name: &str) -> Option<PathBuf> {
    let mut dirs = crate::setup::place::browser_dirs().into_iter().filter(|_| OWN_FOLDER.contains(&name));
    dirs.find(|(browser, ..)| *browser == name).map(|(_, dir, ..)| dir)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn browser(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-wake-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn profile(dir: &Path, name: &str, file: &str, ours: Value) {
        fs::create_dir_all(dir.join(name)).unwrap();
        let all = json!({"extensions": {"settings": {"another": {"disable_reasons": [1]}, ID: ours}}});
        fs::write(dir.join(name).join(file), all.to_string()).unwrap();
    }

    #[test]
    fn the_profile_in_use_that_has_the_extension_is_found() {
        let dir = browser("found");
        assert_eq!(look_in(&dir), Seen::No);
        let used = json!({"profile": {"last_used": "Profile 2", "last_active_profiles": ["Profile 2", "Profile 1"]}});
        fs::write(dir.join("Local State"), used.to_string()).unwrap();
        for unused in ["Default", "Profile 7"] {
            profile(&dir, unused, "Secure Preferences", json!({"path": dir}));
        }
        assert_eq!(look_in(&dir), Seen::No, "nobody uses these two");
        profile(&dir, "Profile 1", "Preferences", json!({"path": dir, "location": 4}));
        assert_eq!(look_in(&dir), Seen::On { profile: "Profile 1".into(), page: false });
        fs::write(dir.join(PAGE), "").unwrap();
        assert_eq!(look_in(&dir), Seen::On { profile: "Profile 1".into(), page: true });
        profile(&dir, "Profile 2", "Secure Preferences", json!({"path": dir, "disable_reasons": []}));
        assert_eq!(look_in(&dir), Seen::On { profile: "Profile 2".into(), page: true });
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn an_extension_that_is_switched_off_is_not_woken() {
        let dir = browser("off");
        for off in [json!({"disable_reasons": [1]}), json!({"disable_reasons": 8192}), json!({"state": 0})] {
            profile(&dir, "Default", "Secure Preferences", off.clone());
            assert_eq!(look_in(&dir), Seen::Off, "{off}");
        }
        for on in [json!({"disable_reasons": 0, "state": 1}), json!({"location": 4})] {
            profile(&dir, "Default", "Secure Preferences", on.clone());
            assert_eq!(look_in(&dir), Seen::On { profile: "Default".into(), page: false }, "{on}");
        }
        let _ = fs::remove_dir_all(dir);
    }

    #[test]
    fn the_error_says_what_helps_in_each_case() {
        let said = |seen: &Seen| {
            let fail = silent("brave", "brave is open", seen);
            format!("{} -> {}", fail.msg, fail.hint.unwrap_or_default())
        };
        let on = said(&Seen::On { profile: "Default".into(), page: true });
        assert!(on.contains("does not answer") && on.contains("close brave and open it again"), "{on}");
        let off = said(&Seen::Off);
        assert!(off.contains("switched off") && off.contains("brave://extensions/"), "{off}");
        assert!(said(&Seen::No).contains("loads the extension"), "{}", said(&Seen::No));
    }

    #[test]
    fn every_browser_here_has_a_folder_that_is_only_its_own() {
        let dirs: Vec<PathBuf> = OWN_FOLDER.iter().filter_map(|name| folder(name)).collect();
        assert_eq!(dirs.len(), OWN_FOLDER.len());
        for (i, dir) in dirs.iter().enumerate() {
            assert!(!dirs[..i].contains(dir), "{}", dir.display());
        }
        assert!(["opera", "arc", "firefox", "nothing-known"].iter().all(|name| folder(name).is_none()));
    }

    #[test]
    fn the_extension_brings_its_wake_page_and_may_keep_its_data() {
        let files = Path::new("../../extension");
        let manifest = read(&files.join("manifest.json"));
        assert_eq!(crate::setup::place::extension_id(&manifest).as_deref(), Some(ID));
        assert!(manifest["permissions"].as_array().unwrap().contains(&json!("unlimitedStorage")));
        assert!(fs::read_to_string(files.join(PAGE)).unwrap().contains("src=\"wake.js\""));
        assert!(fs::read_to_string(files.join("wake.js")).unwrap().contains("chrome.runtime.reload()"));
    }
}
