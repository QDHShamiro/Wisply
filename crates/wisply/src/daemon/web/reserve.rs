use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;
use std::thread;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};

use super::super::ctx::now;
use super::super::hosts::Host;
use super::login::site_of;
use super::{re, secs};

// How the block pages of Cloudflare (also in German), Akamai, HUMAN, Imperva, Amazon and DDoS-Guard start their title.
pub const GATE_TITLES: &str = "just a moment|nur einen moment|attention required|access denied|\
access to this page has been denied|verify you are human|are you a robot|robot check|checking your browser|\
pardon our interruption|ddos-guard";
const REMEMBER_S: f64 = 14.0 * 86400.0;
// A check that needs no click lets a real browser through within a few seconds.
const PASS_WAIT: f64 = 6.0;
const PASS_STEP: Duration = Duration::from_millis(500);
const ASK_WAIT: f64 = 2.0;
const SIGN_IN: &str = "accounts.google.com";
const ACCOUNT: &[&str] = &[
    "accounts.google.com",
    "myaccount.google.com",
    "mail.google.com",
    "gmail.com",
    "drive.google.com",
    "docs.google.com",
    "sheets.google.com",
    "slides.google.com",
    "forms.google.com",
    "calendar.google.com",
    "contacts.google.com",
    "photos.google.com",
    "keep.google.com",
    "meet.google.com",
    "chat.google.com",
    "classroom.google.com",
    "gemini.google.com",
    "notebooklm.google.com",
    "aistudio.google.com",
    "colab.research.google.com",
    "script.google.com",
    "console.cloud.google.com",
    "console.firebase.google.com",
    "analytics.google.com",
    "search.google.com",
    "ads.google.com",
    "adsense.google.com",
    "tagmanager.google.com",
    "lookerstudio.google.com",
    "admin.google.com",
    "one.google.com",
    "takeout.google.com",
    "passwords.google.com",
    "payments.google.com",
    "pay.google.com",
    "messages.google.com",
    "voice.google.com",
    "studio.youtube.com",
];

static GATE: LazyLock<Regex> = LazyLock::new(|| re(&format!(r"(?i)^\s*({GATE_TITLES})")));

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Gate {
    BotCheck,
    SignIn,
}

impl Gate {
    pub fn why(self) -> &'static str {
        match self {
            Gate::BotCheck => "the site showed a bot check in the Wisply browser",
            Gate::SignIn => "the page asks for a Google sign-in",
        }
    }
}

fn file(home: &Path) -> PathBuf {
    home.join("browser").join("reserve.json")
}

fn load(home: &Path) -> BTreeMap<String, f64> {
    fs::read_to_string(file(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn kept(at: f64, t: f64) -> bool {
    t - at < REMEMBER_S
}

pub fn remember(home: &Path, url: &str) {
    let site = site_of(url);
    if site.is_empty() {
        return;
    }
    let t = now();
    let mut sites = load(home);
    sites.retain(|_, at| kept(*at, t));
    sites.insert(site, t);
    let _ = fs::create_dir_all(home.join("browser"));
    let _ = wisply_core::save(file(home), json!(sites).to_string());
}

fn account(site: &str) -> bool {
    ACCOUNT.contains(&site)
}

pub fn wanted(home: &Path, url: &str) -> bool {
    let site = site_of(url);
    !site.is_empty() && (account(&site) || load(home).get(&site).is_some_and(|at| kept(*at, now())))
}

fn field<'a>(place: Option<&'a Value>, key: &str) -> &'a str {
    place.and_then(|w| w.get(key)).and_then(Value::as_str).unwrap_or("")
}

pub fn gate(place: Option<&Value>) -> Option<Gate> {
    if site_of(field(place, "url")) == SIGN_IN {
        return Some(Gate::SignIn);
    }
    GATE.is_match(field(place, "title")).then_some(Gate::BotCheck)
}

pub fn passes(own: &Host, tab: &str, group: &str) -> bool {
    let end = Instant::now() + secs(PASS_WAIT);
    while Instant::now() < end {
        thread::sleep(PASS_STEP);
        let Ok(reply) = own.call("where", json!({}), Some(tab), secs(ASK_WAIT), Some(group)) else { return false };
        let place = reply.get("where");
        if field(place, "url").is_empty() {
            return false;
        }
        if gate(place).is_none() {
            return true;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn google_account_pages_go_to_the_users_browser() {
        let home = std::env::temp_dir().join(format!("wisply-reserve-a-{}", std::process::id()));
        for url in ["https://mail.google.com/mail/u/0/", "https://accounts.google.com/signin", "https://gmail.com"] {
            assert!(wanted(&home, url), "{url}");
        }
        for url in ["https://www.google.com/search?q=x", "https://www.youtube.com/watch?v=x", "https://example.com"] {
            assert!(!wanted(&home, url), "{url}");
        }
    }

    #[test]
    fn a_blocked_site_is_remembered_for_a_while() {
        let home = std::env::temp_dir().join(format!("wisply-reserve-b-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        assert!(!wanted(&home, "https://shop.example/cart"));
        remember(&home, "https://www.shop.example/cart?x=1");
        assert!(wanted(&home, "https://shop.example/other") && !wanted(&home, "https://other.example"));
        let old = json!({"shop.example": now() - REMEMBER_S - 1.0}).to_string();
        fs::write(file(&home), old).unwrap();
        assert!(!wanted(&home, "https://shop.example/cart"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn bot_checks_and_sign_in_walls_are_told_apart() {
        let place = |url: &str, title: &str| json!({"url": url, "title": title, "tab": "t1"});
        assert_eq!(gate(Some(&place("https://shop.example", "Just a moment..."))), Some(Gate::BotCheck));
        assert_eq!(
            gate(Some(&place("https://shop.example", " Attention Required! | Cloudflare"))),
            Some(Gate::BotCheck)
        );
        for title in
            ["Nur einen Moment…", "Access to this page has been denied", "Pardon Our Interruption", "Robot Check"]
        {
            assert_eq!(gate(Some(&place("https://shop.example", title))), Some(Gate::BotCheck), "{title}");
        }
        assert_eq!(gate(Some(&place("https://accounts.google.com/v3/signin", "Sign in"))), Some(Gate::SignIn));
        assert_eq!(gate(Some(&place("https://shop.example", "A moment of calm"))), None);
        assert_eq!(gate(None), None);
    }
}
