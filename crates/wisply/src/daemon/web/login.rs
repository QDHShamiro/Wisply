use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::super::Daemon;
use super::super::ctx::{Ctx, now};
use super::super::hosts::{Host, OWN};
use super::sites::host_of;
use super::{SNAP_LINES, launch, obj, out, secs};

const COPY_WAIT: f64 = 6.0;
// A full copy of every cookie takes longer than one site's.
const BULK_WAIT: f64 = 20.0;
const LOGIN_WAIT: f64 = 45.0;
const STAY: &[&str] = &["google.com", "youtube.com"];
// A sign-in in the user's browser after the first copy reaches the Wisply browser within this time.
const FRESH_S: f64 = 12.0 * 3600.0;
// The key under which the once-per-session full copy of every cookie is remembered.
const ALL: &str = "*";

pub(super) fn site_of(url: &str) -> String {
    host_of(url).trim_start_matches("www.").to_lowercase()
}

fn stays(site: &str) -> bool {
    STAY.iter().any(|g| site == *g || site.ends_with(&format!(".{g}")))
}

fn copied_file(home: &Path) -> PathBuf {
    home.join("browser").join("copied.json")
}

fn copied(home: &Path) -> BTreeMap<String, f64> {
    match fs::read_to_string(copied_file(home)).ok().and_then(|t| serde_json::from_str(&t).ok()) {
        Some(Value::Object(sites)) => sites.into_iter().filter_map(|(site, at)| Some((site, at.as_f64()?))).collect(),
        // Older versions kept a plain list without times: those copies count as old.
        Some(Value::Array(sites)) => sites.iter().filter_map(|site| Some((site.as_str()?.to_string(), 0.0))).collect(),
        _ => BTreeMap::new(),
    }
}

fn fresh(home: &Path, site: &str, t: f64) -> bool {
    copied(home).get(site).is_some_and(|at| t - at < FRESH_S)
}

fn mark(home: &Path, site: &str, t: f64) {
    let mut done = copied(home);
    done.insert(site.to_string(), t);
    let _ = fs::create_dir_all(home.join("browser"));
    let _ = wisply_core::save(copied_file(home), json!(done).to_string());
}

// Logins come only from the user's own browser, never from Wisply's empty headless one.
fn yours(d: &Daemon) -> Option<Arc<Host>> {
    d.hosts.yours()
}

const NO_BROWSER: &str = "no browser of yours with the Wisply extension is open to copy from";

fn hand_over(own: &Host, from: &Host, url: &str) -> Option<usize> {
    let got = from.call("cookies-export", json!({"url": url}), None, secs(COPY_WAIT), None).ok()?;
    let cookies = got.get("cookies")?.as_array()?.clone();
    let count = cookies.len();
    if count > 0 {
        own.call("cookies-import", json!({"cookies": cookies}), None, secs(COPY_WAIT), None).ok()?;
    }
    Some(count)
}

// Copy every cookie the user's browser holds, so the Wisply browser is signed in
// everywhere at once instead of only on the page opened right now. An empty copy is not
// remembered, so the next open tries again instead of waiting half a day.
fn sync(d: &Daemon, own: &Host) -> Option<(usize, String)> {
    let from = yours(d)?;
    let got = from.call("cookies-export", json!({}), None, secs(BULK_WAIT), None).ok()?;
    let cookies = got.get("cookies")?.as_array()?.clone();
    let count = cookies.len();
    if count > 0 {
        own.call("cookies-import", json!({"cookies": cookies}), None, secs(BULK_WAIT), None).ok()?;
        mark(&d.home, ALL, now());
    }
    Some((count, from.brand.clone()))
}

pub fn bring(d: &Daemon, own: &Host, url: &str, again: bool) -> Option<usize> {
    let site = site_of(url);
    if site.is_empty() || stays(&site) {
        return None;
    }
    // The first open after the browser started pulls every login at once, so the user is
    // signed in everywhere rather than only on this one page.
    if !again
        && !fresh(&d.home, ALL, now())
        && let Some((count, _)) = sync(d, own)
        && count > 0
    {
        return Some(count);
    }
    if !again && fresh(&d.home, &site, now()) {
        return None;
    }
    let from = yours(d)?;
    let count = hand_over(own, &from, url)?;
    if count > 0 {
        mark(&d.home, &site, now());
    }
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
    let Some(from) = yours(d) else { return Err(Fail::hint(NO_BROWSER, "open Brave, then run it again")) };
    match bring(d, &own, url, true) {
        Some(0) => Err(Fail::hint(
            format!("{} holds no cookies for {site}", from.brand),
            format!("sign in to {site} in {}, then run it again", from.brand),
        )),
        Some(count) => {
            Ok(format!("ok (copied {count} cookies for {site} from {} into the Wisply browser)", from.brand))
        }
        None => Err(Fail::hint("the other browser did not hand over cookies", "wisply ext-reload, then run it again")),
    }
}

fn sync_all(d: &Daemon) -> Result<String, Fail> {
    let own = launch::own(d).ok_or_else(|| Fail::hint("the Wisply browser did not start", "wisply doctor"))?;
    if yours(d).is_none() {
        return Err(Fail::hint(NO_BROWSER, "open Brave, then run it again"));
    }
    match sync(d, &own) {
        Some((0, from)) => {
            Err(Fail::hint(format!("{from} handed over no cookies"), "wisply ext-reload, then run it again"))
        }
        Some((count, from)) => Ok(format!("ok (copied {count} cookies from {from} into the Wisply browser)")),
        None => {
            Err(Fail::hint("the other browser did not hand over its cookies", "wisply ext-reload, then run it again"))
        }
    }
}

// Brave, Chrome and Edge save their password export as "<Browser> Passwords.csv"
// ("Passwörter" in German), so the newest such file in Downloads is the one just made.
fn export_in(dir: &Path) -> Option<PathBuf> {
    let named = |e: &fs::DirEntry| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        name.ends_with(".csv") && name.contains("passw")
    };
    let files = fs::read_dir(dir).ok()?.filter_map(Result::ok).filter(named);
    files.filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path()))).max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

fn import(d: &Daemon, ctx: &Ctx, file: &str) -> Result<String, Fail> {
    let path = if file.is_empty() {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
        home.map(|h| PathBuf::from(h).join("Downloads")).as_deref().and_then(export_in).ok_or_else(|| {
            Fail::hint(
                "no password export in Downloads",
                "in Brave open brave://password-manager/settings, click Export passwords, then run wisply login import again",
            )
        })?
    } else {
        super::url::local_file(ctx, file)
    };
    vault(d, json!({"do": "import", "file": path.to_string_lossy()}))
}

// The saved sign-ins live in the Wisply browser; other browsers fill with their own password manager.
fn fills_here(brand: &str) -> bool {
    brand.is_empty() || brand == OWN
}

fn not_here(brand: &str) -> Fail {
    Fail::hint(
        format!("this tab is in {brand}, and only the Wisply browser fills saved sign-ins"),
        "let the password manager of that browser fill it, or wisply fill \"Email=...\" (wisply browser use wisply for the vault)",
    )
}

pub fn command(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let first = c.pos.first().map(String::as_str).unwrap_or("");
    let second = c.pos.get(1).map(String::as_str).unwrap_or("");
    let account = obj(json!({"as": c.val("as").unwrap_or("")}));
    match first {
        "list" => vault(d, json!({"do": "list"})),
        "sync" => sync_all(d),
        "forget" if !second.is_empty() => {
            let user = c.val("as").or(c.pos.get(2).map(String::as_str)).unwrap_or("");
            vault(d, json!({"do": "forget", "site": second, "user": user}))
        }
        "import" => import(d, ctx, second),
        "copy" if !second.is_empty() => copy(d, &super::normalize_url(second)),
        "forget" | "copy" => Err(Fail::hint(format!("login {first} needs a value"), "wisply help login")),
        "" if ctx.tabs.is_empty() => vault(d, json!({"do": "list"})),
        "" if !fills_here(&ctx.brand) => Err(not_here(&ctx.brand)),
        "" => out(d, ctx, "login", account, LOGIN_WAIT, SNAP_LINES),
        url => {
            let page = obj(json!({"url": super::normalize_url(url), "nologin": true}));
            out(d, ctx, "open", page, LOGIN_WAIT, SNAP_LINES)?;
            if !fills_here(&ctx.brand) {
                return Err(not_here(&ctx.brand));
            }
            out(d, ctx, "login", account, LOGIN_WAIT, SNAP_LINES)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_wisply_browser_fills_from_the_vault() {
        assert!(fills_here("") && fills_here(OWN));
        assert!(!fills_here("brave"));
        assert!(not_here("brave").text().contains("this tab is in brave"));
    }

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
        mark(&home, "shop.example", 5.0);
        mark(&home, "a.example", 6.0);
        assert_eq!(copied(&home).into_keys().collect::<Vec<_>>(), ["a.example", "shop.example"]);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_newest_password_export_in_downloads_is_found() {
        let dir = std::env::temp_dir().join(format!("wisply-login-export-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert!(export_in(&dir).is_none());
        let put = |name: &str, age: u64| {
            let path = dir.join(name);
            fs::write(&path, "name,url,username,password\n").unwrap();
            let at = std::time::SystemTime::now() - std::time::Duration::from_secs(age);
            fs::File::options().write(true).open(&path).unwrap().set_modified(at).unwrap();
        };
        put("notes.csv", 0);
        put("Brave Passwords.csv", 600);
        assert_eq!(export_in(&dir), Some(dir.join("Brave Passwords.csv")));
        put("Chrome-Passwörter.csv", 60);
        put("passwords.txt", 0);
        assert_eq!(export_in(&dir), Some(dir.join("Chrome-Passwörter.csv")));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_copy_is_fetched_again_once_it_is_old() {
        let home = std::env::temp_dir().join(format!("wisply-login-fresh-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(!fresh(&home, "shop.example", 100.0));
        mark(&home, "shop.example", 100.0);
        assert!(fresh(&home, "shop.example", 100.0 + FRESH_S - 1.0));
        assert!(!fresh(&home, "shop.example", 100.0 + FRESH_S + 1.0));
        assert!(!fresh(&home, "other.example", 100.0));
        fs::write(copied_file(&home), r#"["old.example"]"#).unwrap();
        assert!(copied(&home).contains_key("old.example") && !fresh(&home, "old.example", now()));
        let _ = fs::remove_dir_all(&home);
    }
}
