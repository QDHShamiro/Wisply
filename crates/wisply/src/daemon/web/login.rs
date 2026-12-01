use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::super::hosts::{Host, OWN};
use super::sites::host_of;
use super::{SNAP_LINES, launch, obj, out, secs};

const COPY_WAIT: f64 = 6.0;
const LOGIN_WAIT: f64 = 45.0;
const STAY: &[&str] = &["google.com", "youtube.com"];

fn site_of(url: &str) -> String {
    host_of(url).trim_start_matches("www.").to_lowercase()
}

fn stays(site: &str) -> bool {
    STAY.iter().any(|g| site == *g || site.ends_with(&format!(".{g}")))
}

fn copied_file(home: &Path) -> PathBuf {
    home.join("browser").join("copied.json")
}

fn copied(home: &Path) -> BTreeSet<String> {
    fs::read_to_string(copied_file(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn mark(home: &Path, site: &str) {
    let mut done = copied(home);
    done.insert(site.to_string());
    let _ = fs::create_dir_all(home.join("browser"));
    let _ = wisply_core::save(copied_file(home), json!(done).to_string());
}

fn other(d: &Daemon) -> Option<Arc<Host>> {
    d.hosts.alive().into_iter().find(|h| h.brand != OWN)
}

fn hand_over(own: &Host, from: &Host, url: &str) -> Option<usize> {
    let got = from.call("cookies-export", json!({"url": url}), None, secs(COPY_WAIT), None).ok()?;
    let cookies = got.get("cookies")?.as_array()?.clone();
    let count = cookies.len();
    if count > 0 {
        own.call("cookies-import", json!({"cookies": cookies}), None, secs(COPY_WAIT), None).ok()?;
    }
    Some(count)
}

pub fn bring(d: &Daemon, own: &Host, url: &str, again: bool) -> Option<usize> {
    let site = site_of(url);
    if site.is_empty() || stays(&site) || (!again && copied(&d.home).contains(&site)) {
        return None;
    }
    let from = other(d)?;
    let count = hand_over(own, &from, url)?;
    mark(&d.home, &site);
    Some(count)
}

fn vault(d: &Daemon, args: Value) -> Result<String, Fail> {
    let host = launch::own(d).ok_or_else(|| Fail::hint("the Wisply browser did not start", "wisply doctor"))?;
    let reply = host.call("logins", args, None, secs(COPY_WAIT), None);
    let Ok(Value::Object(msg)) = reply else { return Err(Fail::new("the Wisply browser did not answer")) };
    let text = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    if msg.get("ok") == Some(&Value::Bool(true)) { Ok(text("out")) } else { Err(Fail::new(text("error"))) }
}

fn copy(d: &Daemon, url: &str) -> Result<String, Fail> {
    let own = launch::own(d).ok_or_else(|| Fail::hint("the Wisply browser did not start", "wisply doctor"))?;
    let site = site_of(url);
    if stays(&site) {
        return Err(Fail::hint(format!("{site} sign-ins stay in your own browser"), "wisply browser use brave"));
    }
    if other(d).is_none() {
        return Err(Fail::hint(
            "no other browser with the Wisply extension is open to copy from",
            "open Brave, then run it again",
        ));
    }
    match bring(d, &own, url, true) {
        Some(count) => Ok(format!("ok (copied {count} cookies for {site} into the Wisply browser)")),
        None => Err(Fail::hint("the other browser did not hand over cookies", "wisply ext-reload, then run it again")),
    }
}

pub fn command(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let first = c.pos.first().map(String::as_str).unwrap_or("");
    let second = c.pos.get(1).map(String::as_str).unwrap_or("");
    match first {
        "list" => vault(d, json!({"do": "list"})),
        "forget" if !second.is_empty() => vault(d, json!({"do": "forget", "site": second})),
        "import" if !second.is_empty() => vault(d, json!({"do": "import", "file": second})),
        "copy" if !second.is_empty() => copy(d, &super::normalize_url(second)),
        "forget" | "import" | "copy" => Err(Fail::hint(format!("login {first} needs a value"), "wisply help login")),
        "" if ctx.tabs.is_empty() => vault(d, json!({"do": "list"})),
        "" => out(d, ctx, "login", Map::new(), LOGIN_WAIT, SNAP_LINES),
        url => {
            let page = obj(json!({"url": super::normalize_url(url)}));
            out(d, ctx, "open", page, LOGIN_WAIT, SNAP_LINES)?;
            out(d, ctx, "login", Map::new(), LOGIN_WAIT, SNAP_LINES)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sites_drop_www_and_google_stays() {
        assert_eq!(site_of("https://www.Shop.example/login?x=1"), "shop.example");
        assert!(stays("accounts.google.com") && stays("youtube.com"));
        assert!(!stays("notgoogle.com") && !stays("shop.example"));
    }

    #[test]
    fn copied_sites_are_kept() {
        let home = std::env::temp_dir().join(format!("wisply-login-{}", std::process::id()));
        assert!(copied(&home).is_empty());
        mark(&home, "shop.example");
        mark(&home, "a.example");
        assert_eq!(copied(&home).into_iter().collect::<Vec<_>>(), ["a.example", "shop.example"]);
        let _ = fs::remove_dir_all(&home);
    }
}
