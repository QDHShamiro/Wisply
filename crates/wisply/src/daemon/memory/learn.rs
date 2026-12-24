use std::sync::{LazyLock, Once};

use regex::Regex;
use wisply_core::{APP_ONLY, CHAT, SHARED, WEB_ONLY};
use wisply_memory::{Lesson, now, oneline};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::with_store;
use crate::prewarn::fix_text;

const WINDOW_S: f64 = 60.0;
const KIND_CHARS: usize = 80;
const FIX_MAX: usize = 200;
const NOT_LEARNED: &[&str] = &["tabs", "downloads", "console", "tools"];
const HELPERS: &[&str] = &["snap", "text", "windows", "tabs", "scroll"];
/// Flags whose value names what one task looked for; a lesson keeps the flag and drops the words.
const VALUE_FLAGS: &[(&str, &str)] = &[
    ("-f", WORDS),
    ("--find", WORDS),
    ("--filter", WORDS),
    ("--until", "<text>"),
    ("-s", "<selector>"),
    ("--scope", "<selector>"),
    ("--selector", "<selector>"),
];
const WORDS: &str = "<words>";
const SCRIPT: &str = "\"…\"";
const CODE_VERBS: &[&str] = &["js"];
const GENERAL: &str = "lessons_ways";
const PLAIN: &[&str] = &["down", "up", "top", "bottom", "left", "right", "screen", "reload"];
const ANSWERS: &[&str] = &["--yes", "--force"];

static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|'[^']*'"#).expect("quoted pattern"));
static DIGITS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\d+").expect("digit pattern"));
static TOKEN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"]*"|\S+"#).expect("token pattern"));
static WINDOW: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^app:\d+$").expect("window pattern"));
static TIDY: Once = Once::new();

pub struct Failed {
    sig: String,
    verb: String,
    fix: String,
    target: String,
    at: f64,
    helper: Option<String>,
}

pub struct Offered {
    sig: String,
    fix: String,
}

fn learnable(name: &str) -> bool {
    let action = SHARED.contains(&name) || WEB_ONLY.contains(&name) || APP_ONLY.contains(&name) || CHAT.contains(&name);
    action && !NOT_LEARNED.contains(&name)
}

fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    host.strip_prefix("www.").unwrap_or(host)
}

pub fn target(ctx: &Ctx) -> String {
    match ctx.target.as_ref() {
        Some((kind, _)) if kind == "web" => host(&ctx.url()).to_lowercase(),
        Some((kind, name)) if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) => format!("{kind}:#"),
        Some((kind, name)) => format!("{kind}:{}", name.to_lowercase()),
        None => String::new(),
    }
}

/// The way that worked without the words of one task: filter values become placeholders, a script becomes `"…"`.
pub fn general(fix: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut slot: Option<&str> = None;
    let mut code = false;
    for (i, m) in TOKEN.find_iter(fix).enumerate() {
        let tok = m.as_str();
        if let Some(placeholder) = slot.take() {
            out.push(placeholder.into());
            continue;
        }
        if i == 0 {
            code = CODE_VERBS.contains(&tok);
        }
        let (flag, joined) = tok.split_once('=').map_or((tok, false), |(f, _)| (f, true));
        if let Some((_, placeholder)) = VALUE_FLAGS.iter().find(|(f, _)| *f == flag) {
            if joined {
                out.push(format!("{flag}={placeholder}"));
            } else {
                out.push(tok.into());
                slot = Some(placeholder);
            }
            continue;
        }
        out.push(if code && i > 0 && !tok.starts_with('-') { SCRIPT.into() } else { tok.into() });
    }
    out.join(" ")
}

fn placeholder(word: &str) -> bool {
    word == SCRIPT || word == WORDS || VALUE_FLAGS.iter().any(|(_, p)| *p == word)
}

fn way(words: &[&str]) -> bool {
    words.iter().all(|w| match w.split_once('=') {
        Some((flag, value)) => flag.starts_with('-') && placeholder(value),
        None => placeholder(w) || PLAIN.contains(w) || (w.starts_with('-') && !ANSWERS.contains(w)),
    })
}

/// A lesson kept after tidying, with its general fix; `None` drops it (a window number never comes back).
pub fn kept(l: &Lesson) -> Option<String> {
    if WINDOW.is_match(&l.target) {
        return None;
    }
    let fix = general(&l.fix);
    worth(&l.cmd, &fix).then_some(fix)
}

pub fn kind(out: &str) -> String {
    let first = out.lines().next().unwrap_or("");
    let first = first.strip_prefix("err: ").unwrap_or(first);
    let first = first.split(" -> try:").next().unwrap_or(first);
    let plain = QUOTED.replace_all(first, "…");
    let plain = DIGITS.replace_all(&plain, "#").to_lowercase();
    plain.trim().chars().take(KIND_CHARS).collect()
}

pub fn worth(verb: &str, fix: &str) -> bool {
    let mut words = fix.split_whitespace();
    let first = words.next().unwrap_or("");
    let step = first == verb || HELPERS.contains(&first);
    let rest: Vec<&str> = words.collect();
    let only_blanks = first == verb && !rest.is_empty() && rest.iter().all(|w| placeholder(w));
    step && !only_blanks && fix.chars().count() <= FIX_MAX && way(&rest)
}

fn learned(f: Failed, name: &str, here: &str, fix: String, t: f64) -> Option<String> {
    let words_only = general(&f.fix) == general(&fix);
    if t - f.at > WINDOW_S || f.target != here || f.verb != name || words_only {
        return None;
    }
    let fix = general(&f.helper.unwrap_or(fix));
    worth(name, &fix).then_some(fix)
}

fn told(l: &Lesson) -> String {
    let times = if l.ups > 1 { format!(", {}x", l.ups) } else { String::new() };
    format!("\n! learned: after this error `wisply {}` worked here before{times}", oneline(&l.fix, 160))
}

pub fn after(d: &Daemon, ctx: &mut Ctx, name: &str, argv: &[String], code: i32, out: &mut String) -> Option<String> {
    let helper = HELPERS.contains(&name);
    if !learnable(name) && !(helper && code == 0) {
        return None;
    }
    TIDY.call_once(|| {
        let _ = with_store(d, |s| s.tidy_lessons(GENERAL, kept));
    });
    let (t, here, fix) = (now(), target(ctx), fix_text(argv));
    let offered = ctx.offered.take();
    if code != 0 {
        if let Some(o) = offered.filter(|o| o.fix == fix) {
            let _ = with_store(d, |s| s.vote(&o.sig, false, &ctx.sid));
        }
        let sig = format!("{name}|{here}|{}", kind(out));
        let mut shown = None;
        if let Ok(Some(l)) = with_store(d, |s| s.lesson(&sig))
            && l.fix != fix
        {
            out.push_str(&told(&l));
            shown = Some(l.fix.clone());
            ctx.offered = Some(Offered { sig: sig.clone(), fix: l.fix });
        }
        ctx.failed = Some(Failed { sig, verb: name.to_string(), fix, target: here, at: t, helper: None });
        return shown;
    }
    if let Some(o) = offered.as_ref().filter(|o| o.fix == fix) {
        let _ = with_store(d, |s| s.vote(&o.sig, true, &ctx.sid));
        ctx.failed = None;
        return None;
    }
    if helper && let Some(f) = ctx.failed.as_mut().filter(|f| f.verb != name) {
        if t - f.at <= WINDOW_S && f.target == here {
            f.helper = Some(fix);
        }
        ctx.offered = offered;
        return None;
    }
    let f = ctx.failed.take()?;
    let (sig, target) = (f.sig.clone(), f.target.clone());
    let fix = learned(f, name, &here, fix, t)?;
    let (cmd, rest) = sig.split_once('|').unwrap_or((&sig, ""));
    let kind = rest.split_once('|').map_or("", |(_, k)| k);
    let _ = with_store(d, |s| s.learn(&sig, cmd, &target, kind, &fix, &ctx.sid));
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed(verb: &str, fix: &str, helper: Option<&str>) -> Failed {
        let sig = format!("{verb}|github.com|element e# not found");
        let (fix, helper) = (fix.to_string(), helper.map(String::from));
        Failed { sig, verb: verb.into(), fix, target: "github.com".into(), at: 100.0, helper }
    }

    #[test]
    fn errors_get_stable_signatures() {
        assert_eq!(
            kind("err: element e12 not found (\"Log in\") -> try: wisply snap\n! STOP: again"),
            "element e# not found (…)"
        );
        assert_eq!(kind("err: browser did not answer 'click' within 20s"), "browser did not answer … within #s");
        assert_eq!(host("https://www.Example.com:8080/a?b"), "Example.com:8080");
        assert_eq!(fix_text(&["click".into(), "Log in".into(), "".into()]), "click \"Log in\" \"\"");
        assert!(learnable("click") && learnable("open") && !learnable("status") && !learnable("recall"));
        assert!(!learnable("tabs"));
    }

    #[test]
    fn only_real_fixes_are_learned() {
        let hit = |f: Failed, name: &str, fix: &str, t: f64| learned(f, name, "github.com", fix.into(), t);
        assert!(hit(failed("click", "click \"Log in\"", None), "click", "click \"Sign in\"", 120.0).is_none());
        assert_eq!(hit(failed("snap", "snap", None), "snap", "snap --full", 120.0).as_deref(), Some("snap --full"));
        assert_eq!(
            hit(failed("click", "click e12", Some("snap -f Login")), "click", "click e40", 120.0).as_deref(),
            Some("snap -f <words>")
        );
        assert!(hit(failed("click", "click e12", None), "click", "click e40", 120.0).is_none());
        assert!(hit(failed("click", "click x", None), "open", "open https://a.b", 120.0).is_none());
        assert!(hit(failed("click", "click x", None), "click", "click y", 200.0).is_none());
        assert!(hit(failed("click", "click x", None), "click", "click x", 120.0).is_none());
        assert!(
            hit(failed("type", "type x a", None), "type", &format!("type y \"{}\"", "a".repeat(FIX_MAX)), 120.0)
                .is_none()
        );
        assert!(worth("click", "snap") && worth("press", "windows") && worth("shot", "shot screen"));
        for one_task in [
            "type \"Name\" Bob --enter",
            "type \"Add record\"",
            "type --yes",
            "type --force",
            "type --in=Name",
            "text app:notes",
        ] {
            assert!(!worth("type", one_task), "{one_task}");
        }
        assert!(!worth("open", "open https://a.b/c") && worth("scroll", "scroll down --until <text>"));
        assert!(!worth("click", "open x") && !worth("click", "scroll e9") && !worth("press", "press w3 Enter"));
    }

    #[test]
    fn lessons_keep_the_way_and_drop_the_words() {
        assert_eq!(general("snap --all -f partner|🤝|advert|werbung"), "snap --all -f <words>");
        assert_eq!(general("windows -f Terminal"), "windows -f <words>");
        assert_eq!(general("text -f \"Payments go to\""), "text -f <words>");
        assert_eq!(general("scroll --until Delete"), "scroll --until <text>");
        assert_eq!(general("snap -s ul[aria-label=\"Direktnachrichten\"] --all"), "snap -s <selector> --all");
        assert_eq!(general("click \"Pay now\" --yes -f Thanks|paid"), "click \"Pay now\" --yes -f <words>");
        assert_eq!(general("snap --find=Login"), "snap --find=<words>");
        assert_eq!(general("js \"return document.title\""), "js \"…\"");
        let lesson = |cmd: &str, target: &str, fix: &str| Lesson {
            sig: String::new(),
            cmd: cmd.into(),
            target: target.into(),
            kind: String::new(),
            fix: fix.into(),
            ups: 1,
            downs: 0,
        };
        assert_eq!(
            kept(&lesson("click", "discord.com", "snap --all -f partner|advert")).as_deref(),
            Some("snap --all -f <words>")
        );
        assert!(kept(&lesson("js", "discord.com", "js \"return 1\"")).is_none(), "a script alone teaches nothing");
        assert!(kept(&lesson("click", "discord.com", "click \"Delete it\" --yes -f Gone")).is_none(), "an answer");
        assert!(kept(&lesson("press", "app:17828522", "windows -f Terminal")).is_none(), "that window is gone");
        assert_eq!(kept(&lesson("press", "app:discord", "windows")).as_deref(), Some("windows"));
        let retry = |old: &str, new: &str| learned(failed("snap", old, None), "snap", "github.com", new.into(), 120.0);
        assert!(retry("snap -f Christian", "snap -f Chris").is_none(), "other words alone are no lesson");
        assert_eq!(retry("snap -f Christian", "snap --all -f Chris").as_deref(), Some("snap --all -f <words>"));
    }
}
