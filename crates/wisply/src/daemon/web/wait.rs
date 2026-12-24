use std::sync::LazyLock;
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Map, Value, json};
use wisply_core::{Call, Fail, Flag};

use super::super::ctx::Ctx;
use super::super::{Daemon, Out, Pending};
use super::{CALL_TIMEOUT, LOAD_TIMEOUT, REF_RE, SNAP_LINES, call, call_on, head, obj, out, re, secs, text_of};

const WAIT_SLEEP_MAX_MS: u64 = 60_000;
const NEAR_LINES: usize = 5;
const NEAR_WORDS: usize = 4;
const WORD_MIN: usize = 3;
const LINE_CHARS: usize = 140;
const NEAR_WAIT: f64 = 8.0;

static TIME: LazyLock<Regex> = LazyLock::new(|| re(r"^\s*(\d+(?:\.\d+)?)\s*(ms|s|sec|seconds?|m|min|minutes?|h)?\s*$"));

pub fn spec(c: &Call) -> Result<Map<String, Value>, Fail> {
    if c.pos.is_empty() {
        return Err(Fail::new("needs \"text\", url:part, css:selector, a ref or milliseconds"));
    }
    let mut s = obj(json!({"gone": c.on("gone")}));
    let p = c.pos.join(" ");
    if let Some(url) = p.strip_prefix("url:") {
        s.insert("url".into(), json!(url));
    } else if let Some(css) = p.strip_prefix("css:") {
        s.insert("css".into(), json!(css));
    } else if REF_RE.is_match(&p) {
        s.insert("ref".into(), json!(p));
    } else if let Some(ms) = span_ms(&p).filter(|_| !c.on("gone")) {
        s.insert("ms".into(), json!(ms));
    } else {
        s.insert("text".into(), json!(p));
    }
    Ok(s)
}

/// Nobody waits for two milliseconds: a bare number this small counts seconds, as `sleep 2` does.
const SECONDS_BELOW: f64 = 100.0;

/// `1500`, `300ms`, `2s`, `2` or `1.5 min` in milliseconds.
fn span_ms(text: &str) -> Option<u64> {
    let low = text.to_lowercase();
    let m = TIME.captures(&low)?;
    let n: f64 = m[1].parse().ok()?;
    let unit = match m.get(2).map(|u| u.as_str()) {
        Some("s" | "sec" | "second" | "seconds") => 1000.0,
        Some("m" | "min" | "minute" | "minutes") => 60_000.0,
        Some("h") => 3_600_000.0,
        None if n < SECONDS_BELOW => 1000.0,
        _ => 1.0,
    };
    Some((n * unit) as u64)
}

pub fn parse_ms(value: Option<&Flag>, default: u64) -> Result<u64, Fail> {
    let Some(Flag::Val(raw)) = value else { return Ok(default) };
    if raw.is_empty() {
        return Ok(default);
    }
    span_ms(raw).ok_or_else(|| Fail::hint(format!("cannot read the time '{raw}'"), "use 90s, 10m or milliseconds"))
}

pub fn wait(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let mut s = spec(c)?;
    let reload = c.on("reload");
    if let Some(ms) = s.get("ms").and_then(Value::as_u64)
        && !reload
    {
        let ms = ms.min(WAIT_SLEEP_MAX_MS);
        let pause = Duration::from_millis(ms);
        return Ok(Out::Wait(Pending::new(pause, pause, move |_, _, last| Ok(last.then(|| format!("ok ({ms} ms)"))))));
    }
    if reload {
        return wait_reload(d, ctx, c, s);
    }
    let timeout = parse_ms(c.flags.get("timeout"), 10_000)?;
    s.insert("timeout".into(), json!(timeout));
    match out(d, ctx, "wait", s.clone(), timeout as f64 / 1000.0 + 10.0, SNAP_LINES) {
        Err(e) if e.msg.contains("timeout after") => Err(near(d, ctx, &s, e)),
        done => done.map(Out::Text),
    }
}

fn words(text: &str) -> String {
    let mut seen: Vec<String> = Vec::new();
    for w in text.split(|c: char| !c.is_alphanumeric()).filter(|w| w.chars().count() >= WORD_MIN) {
        let w = w.to_lowercase();
        if !seen.contains(&w) && seen.len() < NEAR_WORDS {
            seen.push(w);
        }
    }
    if seen.is_empty() { text.trim().to_lowercase() } else { seen.join("|") }
}

fn closest(snap: &str) -> String {
    let mut lines = snap.lines().filter(|l| !l.trim().is_empty());
    let Some(top) = lines.next() else { return String::new() };
    let rest: Vec<String> = lines.take(NEAR_LINES).map(|l| head(l, LINE_CHARS)).collect();
    if rest.is_empty() {
        return format!("now on {top}");
    }
    format!("now on {top}\nclosest on the page:\n{}", rest.join("\n"))
}

fn place_line(msg: &Map<String, Value>) -> Option<String> {
    let place = msg.get("where")?;
    let field = |k: &str| place.get(k).and_then(Value::as_str).unwrap_or("");
    let url = field("url");
    (!url.is_empty()).then(|| format!("now on [{}] {} - {}", field("tab"), head(field("title"), 70), head(url, 100)))
}

fn near(d: &Daemon, ctx: &mut Ctx, s: &Map<String, Value>, mut e: Fail) -> Fail {
    let text = s.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty());
    let page = match text {
        Some(text) => call(d, ctx, "snap", obj(json!({"filter": words(text), "force": true})), NEAR_WAIT)
            .ok()
            .map(|m| closest(text_of(&m, "out"))),
        None => call(d, ctx, "where", Map::new(), NEAR_WAIT).ok().and_then(|m| place_line(&m)),
    };
    if let Some(page) = page.filter(|p| !p.is_empty()) {
        e.msg = format!("{}\n{page}", e.msg);
    }
    e
}

fn found(d: &Daemon, ctx: &mut Ctx, s: &Map<String, Value>, tab: Option<String>) -> Result<bool, Fail> {
    match call_on(d, ctx, "expect", s.clone(), CALL_TIMEOUT, tab) {
        Ok(_) => Ok(true),
        Err(e) if e.msg.starts_with("fail:") => Ok(false),
        Err(e) => Err(e),
    }
}

fn wait_reload(d: &Daemon, ctx: &mut Ctx, c: &Call, s: Map<String, Value>) -> Result<Out, Fail> {
    if s.contains_key("ms") {
        return Err(Fail::hint(
            "--reload waits for \"text\", url:, css: or a ref",
            "wisply wait \"All checks have passed\" --reload 15s",
        ));
    }
    let every = (parse_ms(c.flags.get("reload"), 15_000)? as f64 / 1000.0).max(3.0);
    let total = parse_ms(c.flags.get("timeout"), 600_000)? as f64 / 1000.0;
    let place = call(d, ctx, "where", Map::new(), CALL_TIMEOUT)?;
    let tab = place.get("where").and_then(|w| w.get("tab")).and_then(Value::as_str).filter(|t| !t.is_empty());
    let tab = tab.map(String::from);
    let t0 = Instant::now();
    if found(d, ctx, &s, tab.clone())? {
        return Ok(Out::Text("ok (already there)".into()));
    }
    let (mut reloads, mut next) = (0u32, t0 + secs(every));
    Ok(Out::Wait(Pending::new(secs(total), Duration::from_secs(1), move |d, ctx, last| {
        if found(d, ctx, &s, tab.clone())? {
            let word = if reloads == 1 { "reload" } else { "reloads" };
            return Ok(Some(format!("ok after {reloads} {word} ({} s)", t0.elapsed().as_secs())));
        }
        if last {
            return Err(Fail::hint(
                format!("not there after {} s ({reloads} reloads)", total as u64),
                format!("wisply wait ... --reload {}s --timeout {}m", every as u64, ((total / 30.0) as u64).max(1)),
            ));
        }
        if Instant::now() >= next {
            call_on(d, ctx, "reload", Map::new(), LOAD_TIMEOUT + 10.0, tab.clone())?;
            reloads += 1;
            next = Instant::now() + secs(every);
        }
        Ok(None)
    })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use wisply_core::parse;

    fn call_of(words: &[&str]) -> Call {
        parse(&words.iter().map(|w| (*w).to_string()).collect::<Vec<_>>())
    }

    #[test]
    fn wait_specs_and_times_read_like_2x() {
        assert_eq!(spec(&call_of(&["wait", "url:/done"])).unwrap()["url"], "/done");
        assert_eq!(spec(&call_of(&["wait", "css:.ok"])).unwrap()["css"], ".ok");
        assert_eq!(spec(&call_of(&["wait", "e12"])).unwrap()["ref"], "e12");
        for (word, ms) in [("1500", 1500), ("300ms", 300), ("2s", 2000), ("1.5s", 1500), ("1 min", 60_000)] {
            assert_eq!(spec(&call_of(&["wait", word])).unwrap()["ms"], ms, "{word}");
        }
        for (word, ms) in [("2", 2000), ("0", 0), ("99", 99_000), ("100", 100), ("50ms", 50)] {
            assert_eq!(spec(&call_of(&["wait", word])).unwrap()["ms"], ms, "{word}");
        }
        assert_eq!(spec(&call_of(&["wait", "3s", "--gone"])).unwrap()["text"], "3s");
        assert_eq!(spec(&call_of(&["wait", "3 items"])).unwrap()["text"], "3 items");
        let s = spec(&call_of(&["wait", "All", "checks", "--gone"])).unwrap();
        assert_eq!((s["text"].as_str(), s["gone"].as_bool()), (Some("All checks"), Some(true)));
        assert!(spec(&call_of(&["wait"])).is_err());
        let val = |v: &str| Flag::Val(v.into());
        assert_eq!(parse_ms(None, 10_000).unwrap(), 10_000);
        assert_eq!(parse_ms(Some(&Flag::On), 7).unwrap(), 7);
        assert_eq!(parse_ms(Some(&val("90s")), 0).unwrap(), 90_000);
        assert_eq!(parse_ms(Some(&val(" 1.5 M ")), 0).unwrap(), 90_000);
        assert_eq!(parse_ms(Some(&val("250")), 0).unwrap(), 250);
        assert_eq!(parse_ms(Some(&val("2h")), 0).unwrap(), 7_200_000);
        let bad = parse_ms(Some(&val("soon")), 0).unwrap_err().text();
        assert_eq!(bad, "err: cannot read the time 'soon' -> try: use 90s, 10m or milliseconds");
    }

    #[test]
    fn wait_timeouts_name_the_page_and_the_closest_lines() {
        assert_eq!(words("Save all changes, save!"), "save|all|changes");
        assert_eq!(words("Weiter zur Kasse bitte jetzt"), "weiter|zur|kasse|bitte");
        assert_eq!(words(" OK "), "ok");
        let snap = "[t5] Settings - github.com/x\ne12 button \"Save draft\"\n\ne13 link \"Changes\"";
        assert_eq!(
            closest(snap),
            "now on [t5] Settings - github.com/x\nclosest on the page:\ne12 button \"Save draft\"\ne13 link \"Changes\""
        );
        assert_eq!(closest("[t5] Empty - a.b"), "now on [t5] Empty - a.b");
        let msg = obj(json!({"where": {"url": "https://a.b/login", "title": "Login", "tab": "t7"}}));
        assert_eq!(place_line(&msg).unwrap(), "now on [t7] Login - https://a.b/login");
        assert!(place_line(&Map::new()).is_none());
    }
}
