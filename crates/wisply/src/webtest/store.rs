//! The kept tests of a project: one JSON file each, outside of the project folder.

use std::collections::BTreeMap;
use std::fs;
use std::net::{Ipv4Addr, Ipv6Addr};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use wisply_core::Fail;

use super::compare::Expect;
use crate::daemon::{step_argv, step_line};
use crate::webmark::place;

const NAME_CHARS: usize = 40;
const SHOWN: usize = 3;
/// So many tests are named at the start of a session.
const NAMED: usize = 6;
const PROJECT: &str = "project.txt";

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Test {
    pub name: String,
    pub steps: Vec<Value>,
    pub expect: Vec<Expect>,
    /// Requests that already failed when the test was made.
    pub known: Vec<String>,
    /// Another host than the own computer: only runs when someone asks for it, and never confirms anything.
    pub live: bool,
    /// Starts signed out: clears what the page keeps in cookies and storage.
    pub fresh: bool,
    /// The name of the environment variable with the password, never the password.
    pub env: Option<String>,
    pub secs: f64,
    /// What the last run said: "ok" or the step that broke.
    pub last: String,
}

pub fn named(name: Option<&String>) -> Result<String, Fail> {
    let name = name.map(|n| n.trim().to_lowercase()).unwrap_or_default();
    let fine = !name.is_empty()
        && name.chars().count() <= NAME_CHARS
        && !name.starts_with('_')
        && name.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_');
    if fine {
        return Ok(name);
    }
    Err(Fail::hint(
        "a test needs a short name of letters, numbers and -",
        "wisply test start login http://localhost:3000",
    ))
}

fn file(dir: &Path, name: &str) -> PathBuf {
    dir.join(format!("{name}.json"))
}

pub fn all(home: &Path, project: &Path) -> Vec<Test> {
    let Ok(entries) = fs::read_dir(place(home, project)) else { return Vec::new() };
    let json = entries.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "json"));
    let mut out: Vec<Test> = json.filter_map(|p| serde_json::from_slice(&fs::read(p).ok()?).ok()).collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// What a new session is told about the tests of its project; without it Claude says there are none.
pub fn start_line(home: &Path, cwd: &Path) -> Option<String> {
    let tests = all(home, &crate::webmark::tested(home, cwd)?);
    let broken = |t: &Test| if t.last.is_empty() || t.last == "ok" { "" } else { " (broken)" };
    let mut names: Vec<String> = tests.iter().take(NAMED).map(|t| format!("{}{}", t.name, broken(t))).collect();
    if tests.len() > NAMED {
        names.push(format!("{} more", tests.len() - NAMED));
    }
    (!names.is_empty()).then(|| {
        format!(
            "This project has web tests (`wisply test`): {}. Run them: wisply test run. The page changed on purpose: wisply test accept <name>.",
            names.join(", ")
        )
    })
}

pub fn load(home: &Path, project: &Path, name: &str) -> Result<Test, Fail> {
    let read = fs::read(file(&place(home, project), name)).ok();
    read.and_then(|t| serde_json::from_slice(&t).ok()).ok_or_else(|| {
        let names: Vec<String> = all(home, project).into_iter().map(|t| t.name).collect();
        let known = if names.is_empty() { "none yet".to_string() } else { names.join(", ") };
        Fail::hint(format!("no test '{name}' for {} (there: {known})", project.display()), "wisply test")
    })
}

pub fn save(home: &Path, project: &Path, test: &Test) -> Result<(), Fail> {
    let dir = place(home, project);
    let text = serde_json::to_string_pretty(test).map_err(|e| Fail::new(e.to_string()))?;
    fs::create_dir_all(&dir)
        .and_then(|()| wisply_core::save(dir.join(PROJECT), project.to_string_lossy().as_bytes()))
        .and_then(|()| wisply_core::save(file(&dir, &test.name), text))
        .map_err(|e| Fail::new(format!("cannot keep the test {} ({e})", test.name)))
}

/// Takes the test away, and with the last one the folder: from then on edits in the project cost nothing.
pub fn remove(home: &Path, project: &Path, name: &str) -> Result<(), Fail> {
    load(home, project, name)?;
    let dir = place(home, project);
    fs::remove_file(file(&dir, name)).map_err(|e| Fail::new(format!("cannot remove {name} ({e})")))?;
    if all(home, project).is_empty() {
        let _ = fs::remove_file(dir.join(PROJECT));
        let _ = fs::remove_dir(dir);
    }
    Ok(())
}

/// Scheme-less addresses are the own computer's, as `wisply open` reads them.
fn split(url: &str) -> Option<(&str, &str)> {
    let (scheme, rest) = url.split_once("://").unwrap_or(("http", url));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let at = rest[..end].rsplit('@').next()?;
    (scheme != "file").then_some((scheme, at))
}

/// Host and port of an address, None for a local file.
pub fn address(url: &str) -> Option<(String, u16)> {
    let (scheme, at) = split(url)?;
    let (host, port) = match at.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()) => (h, p.parse().ok()?),
        _ => (at, if scheme == "https" { 443 } else { 80 }),
    };
    Some((host.trim_matches(['[', ']']).to_lowercase(), port))
}

/// The own computer or the own network: pages someone builds, not pages of others.
pub fn local(host: &str) -> bool {
    let host = host.trim_matches(['[', ']']).trim_end_matches('.').to_lowercase();
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        return ip.is_loopback() || ip.is_private() || ip.is_unspecified();
    }
    if let Ok(ip) = host.parse::<Ipv6Addr>() {
        return ip.is_loopback() || ip.is_unspecified();
    }
    let ends = [".localhost", ".local", ".test"];
    host.is_empty() || host == "localhost" || ends.iter().any(|e| host.ends_with(e))
}

pub fn first_url(steps: &[Value]) -> Option<&str> {
    steps.first().filter(|s| s["cmd"] == "open")?["args"][0].as_str().filter(|u| !u.is_empty())
}

pub fn uses_secret(steps: &[Value]) -> bool {
    steps.iter().any(|s| step_argv(s, &BTreeMap::new()).iter().any(|a| a.contains("@secret")))
}

/// Whether Wisply can replay these steps on a page.
pub fn check_steps(steps: &[Value], live: bool) -> Result<(), Fail> {
    if let Some(s) = steps
        .iter()
        .find(|s| matches!(s["cmd"].as_str(), Some("focus" | "launch" | "run")) || s["flags"]["on"] == "app")
    {
        return Err(Fail::hint(
            format!("\"{}\" is a step in an app; a test only clicks through a web page", step_line(s, None)),
            "wisply routine save <name> keeps steps in apps",
        ));
    }
    let Some(url) = first_url(steps) else {
        return Err(Fail::hint(
            "the first step has to open the page",
            "wisply test start <name> http://localhost:3000",
        ));
    };
    let mut hosts = steps.iter().filter(|s| s["cmd"] == "open").filter_map(|s| address(s["args"][0].as_str()?));
    if let Some((host, _)) = hosts.find(|(h, _)| !live && !local(h)) {
        return Err(far_away(&host, url));
    }
    Ok(())
}

pub fn far_away(host: &str, url: &str) -> Fail {
    Fail::hint(
        format!("{host} is not a page on this computer, and a test clicks through it again and again"),
        format!("test the local version, or add --live (then it only runs with wisply test run): {url} --live"),
    )
}

/// The steps with what each has to show.
pub fn shown(test: &Test) -> String {
    let mut out = Vec::new();
    for (i, s) in test.steps.iter().enumerate() {
        let mut line = format!("{} {}", i + 1, step_line(s, None));
        if let Some(e) = test.expect.get(i).filter(|e| !e.want.is_empty()) {
            let texts: Vec<String> = e.want.iter().take(SHOWN).map(|w| format!("\"{}\"", w.text)).collect();
            line += &format!(" -> {}", texts.join(", "));
            if e.want.len() > SHOWN {
                line += &format!(" +{}", e.want.len() - SHOWN);
            }
        }
        out.push(line);
    }
    out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_own_pages_count_as_local() {
        for own in [
            "localhost",
            "127.0.0.1",
            "app.localhost",
            "192.168.1.20",
            "10.0.0.4",
            "[::1]",
            "nas.local",
            "shop.test",
            "",
        ] {
            assert!(local(own), "{own}");
        }
        for far in ["example.com", "8.8.8.8", "localhost.evil.com", "172.32.0.1", "mylocalhost", "test"] {
            assert!(!local(far), "{far}");
        }
        assert_eq!(address("localhost:3000/login?x=1"), Some(("localhost".into(), 3000)));
        assert_eq!(address("https://user:pw@shop.test/a"), Some(("shop.test".into(), 443)));
        assert_eq!(address("http://[::1]:8080/"), Some(("::1".into(), 8080)));
        assert_eq!(address("file:///C:/page.html"), None);
    }

    #[test]
    fn steps_have_to_open_an_own_page_and_stay_out_of_apps() {
        let open = |url: &str| json!({"cmd": "open", "args": [url], "flags": {}});
        let click = json!({"cmd": "click", "args": ["Save"], "flags": {"on": "web"}});
        assert!(check_steps(&[open("http://localhost:3000"), click.clone()], false).is_ok());
        assert!(check_steps(&[open("https://example.com")], true).is_ok());
        let far = check_steps(&[open("http://localhost:3000"), open("https://example.com")], false).unwrap_err();
        assert!(far.msg.starts_with("example.com is not a page on this computer"), "{}", far.msg);
        assert!(check_steps(std::slice::from_ref(&click), false).unwrap_err().msg.contains("open the page"));
        let app = json!({"cmd": "click", "args": ["Save"], "flags": {"on": "app"}});
        assert!(check_steps(&[open("localhost:1"), app], false).unwrap_err().msg.contains("a step in an app"));
        assert!(uses_secret(&[json!({"cmd": "fill", "args": ["Password=@secret"], "flags": {}})]));
        assert!(!uses_secret(&[click]));
    }

    #[test]
    fn a_kept_test_comes_back_and_the_last_one_takes_the_folder_along() {
        let home = std::env::temp_dir().join(format!("wisply-webtest-store-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let project = home.join("shop");
        let test = Test { name: "login".into(), env: Some("SHOP_PW".into()), secs: 1.5, ..Test::default() };
        save(&home, &project, &test).unwrap();
        assert_eq!(load(&home, &project, "login").unwrap(), test);
        assert!(load(&home, &project, "cart").unwrap_err().msg.contains("(there: login)"));
        let told = start_line(&home, &project.join("src")).unwrap();
        assert!(told.contains("(`wisply test`): login. Run them"), "{told}");
        save(&home, &project, &Test { last: "broken at step 2/5".into(), ..test }).unwrap();
        assert!(start_line(&home, &project).unwrap().contains("login (broken)."));
        assert_eq!(start_line(&home, &home), None);
        remove(&home, &project, "login").unwrap();
        assert_eq!(start_line(&home, &project), None);
        assert!(!place(&home, &project).exists() && all(&home, &project).is_empty());
        assert_eq!(named(Some(&"Sign-In".to_string())).unwrap(), "sign-in");
        for bad in ["", "_after", "a/b", "../x", "a b"] {
            assert!(named(Some(&bad.to_string())).is_err(), "{bad}");
        }
        let _ = fs::remove_dir_all(&home);
    }
}
