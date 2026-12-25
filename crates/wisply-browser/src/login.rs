use std::fs;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::page::{Browser, CALL_MS, Ev, LOAD_MS, Tab, lock};
use crate::url::short;
use crate::vault::{self, Login};

type Out = Result<Value, String>;

const STEP_WAIT: Duration = Duration::from_millis(2500);
const NOT_HERE: &[&str] = &["google.com", "youtube.com"];

fn text<'a>(a: &'a Value, k: &str) -> &'a str {
    a.get(k).and_then(Value::as_str).unwrap_or("")
}

fn named(user: &str) -> String {
    if user.is_empty() { "the saved login".to_string() } else { user.to_string() }
}

pub fn foreign(site: &str) -> bool {
    NOT_HERE.iter().any(|g| site == *g || site.ends_with(&format!(".{g}")))
}

fn others(b: &Browser, login: &Login) -> String {
    let mut users = vault::users(&b.home, &login.site);
    users.retain(|u| *u != login.user);
    match users.first() {
        Some(first) => format!(" (also saved: {}, wisply login --as {first})", users.join(", ")),
        None => String::new(),
    }
}

pub fn list(b: &Browser) -> Out {
    let logins = vault::all(&b.home)?;
    let first = |i: usize, l: &Login| {
        let twin = |o: &Login| o.site == l.site;
        logins[..i].iter().any(twin) && !logins[i + 1..].iter().any(twin)
    };
    let row = |(i, l): (usize, &Login)| {
        format!("{} - {}{}", l.site, named(&l.user), if first(i, l) { " (used first)" } else { "" })
    };
    let mut rows: Vec<String> = logins.iter().enumerate().map(row).collect();
    rows.sort();
    if rows.is_empty() {
        return Ok(json!(
            "no saved logins yet -> try: wisply login <url> (sign in once in the window, Wisply keeps it)"
        ));
    }
    Ok(json!(format!("{} saved logins (passwords stay in the vault):\n{}", rows.len(), rows.join("\n"))))
}

pub fn forget(b: &Browser, a: &Value) -> Out {
    let site = vault::site_of(&crate::url::host(&crate::url::with_scheme(text(a, "site"))));
    let user = text(a, "user");
    let who = if user.is_empty() { site.clone() } else { format!("{user} on {site}") };
    match vault::forget(&b.home, &site, user)? {
        0 => Err(format!("no saved login for {who} -> try: wisply login list")),
        1 => Ok(json!(format!("ok (forgot the login for {who})"))),
        n => Ok(json!(format!("ok (forgot all {n} logins for {who})"))),
    }
}

pub fn import(b: &Browser, a: &Value) -> Out {
    let path = text(a, "file");
    let csv = fs::read_to_string(path).map_err(|e| format!("could not read {path}: {e}"))?;
    let count = vault::import(&b.home, &csv)?;
    Ok(json!(format!(
        "ok (kept {count} logins in the vault; delete the export file now, it holds the passwords in plain text: {path})"
    )))
}

pub fn learned(b: &Browser, tab: &Tab, user: &str, pass: &str) {
    let site = lock(&tab.site).clone();
    if !b.shown.load(SeqCst) || site.is_empty() || pass.is_empty() || foreign(&site) {
        return;
    }
    match vault::put(&b.home, &site, user, pass) {
        Ok(true) => b.note(format!("kept the login for {site} in the vault (wisply login signs in there from now on)")),
        Ok(false) => {}
        Err(why) => b.note(format!("could not keep the login for {site}: {why}")),
    }
}

pub fn hint(b: &Browser, tab: &Tab) -> Option<String> {
    let site = lock(&tab.site).clone();
    if site.is_empty() || b.call(tab, "dom.hasLogin", json!([]), 2000).ok()? != json!(true) {
        return None;
    }
    Some(match vault::find(&b.home, &site, "") {
        Ok(Some(l)) => format!("login form here: wisply login signs in as {}{}", named(&l.user), others(b, &l)),
        Ok(None) => "login form here: wisply login opens the window, sign in once and Wisply keeps it".to_string(),
        Err(why) => format!("login form here, but {why}"),
    })
}

fn by_hand(b: &Browser, tab: &Tab, site: &str) -> Out {
    b.send(Ev::Show(Some(tab.id), true));
    Ok(json!(format!(
        "no saved login for {site}: the Wisply browser window is open now, sign in there once and Wisply keeps the login (wisply browser hide when done)"
    )))
}

pub fn fill(b: &Browser, tab: &Arc<Tab>, a: &Value) -> Out {
    let site = lock(&tab.site).clone();
    if site.is_empty() {
        return Err("the page is still loading -> try: wisply wait, then wisply login".into());
    }
    if !tab.url().starts_with("https://") {
        return Err("logins are only filled on https pages".into());
    }
    if foreign(&site) {
        return Err(format!("{site} sign-ins stay in your own browser -> try: wisply browser use brave"));
    }
    let user = text(a, "as");
    let Some(login) = vault::find(&b.home, &site, user)? else {
        if user.is_empty() {
            return by_hand(b, tab, &site);
        }
        return Err(format!("no saved login for {user} on {site} -> try: wisply login list"));
    };
    let watch = tab.watch();
    let mut state = b.call(tab, "dom.login", json!([login.user, login.pass]), CALL_MS)?;
    if state == json!("user") {
        thread::sleep(STEP_WAIT);
        state = b.call(tab, "dom.login", json!(["", login.pass]), CALL_MS)?;
    }
    if state != json!("filled") {
        let here = short(&tab.url(), 60);
        return Err(format!("no login form found on {here} -> try: wisply snap -f \"sign in|log in|anmelden\""));
    }
    watch.wait(3000, LOAD_MS, None);
    if !user.is_empty() {
        vault::put(&b.home, &login.site, &login.user, &login.pass)?;
    }
    Ok(json!(format!(
        "ok (signed in as {} from the vault) -> {}{}",
        named(&login.user),
        short(&tab.url(), 80),
        others(b, &login)
    )))
}

// Signs in by itself when a login form is on the page and the vault already holds
// this site's password, so no command is needed. Quiet: returns None when there is
// nothing to fill, so an ordinary page is left untouched.
pub fn auto(b: &Browser, tab: &Arc<Tab>) -> Option<String> {
    let site = lock(&tab.site).clone();
    if site.is_empty() || foreign(&site) || !tab.url().starts_with("https://") {
        return None;
    }
    let login = vault::find(&b.home, &site, "").ok()??;
    if b.call(tab, "dom.hasLogin", json!([]), 2000).ok()? != json!(true) {
        return None;
    }
    let watch = tab.watch();
    let mut state = b.call(tab, "dom.login", json!([login.user, login.pass]), CALL_MS).ok()?;
    if state == json!("user") {
        thread::sleep(STEP_WAIT);
        state = b.call(tab, "dom.login", json!(["", login.pass]), CALL_MS).ok()?;
    }
    if state != json!("filled") {
        return None;
    }
    watch.wait(3000, LOAD_MS, None);
    Some(format!("signed in automatically as {} from the saved login{}", named(&login.user), others(b, &login)))
}
