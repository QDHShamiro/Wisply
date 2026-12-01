mod act;
mod read;
mod tabs;

use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::input;
use crate::page::{Browser, CALL_MS, Ev, Hist, LOAD_MS, LOADING_WAIT_MS, Tab, Watch, lock};
use crate::url::{page_key, short, trunc, with_scheme};

use act::*;
use read::*;
use tabs::*;

type Out = Result<Value, String>;

const NO_TAB: &[&str] = &[
    "config",
    "abort",
    "reload-extension",
    "ping",
    "close-url",
    "tabs",
    "downloads",
    "cleanup",
    "keep",
    "show",
    "hide",
    "cookies-import",
    "logins",
];
const BY_TEXT: &[&str] = &["click", "type", "select", "check", "hover", "fill"];
const BY_REF: &[&str] = &["click", "type", "select", "check", "hover"];
const BRAVE_ONLY: &[&str] = &["console", "net", "webmcp", "media-audio", "frames", "record-start", "record-stop"];
const NO_TAB_YET: &str = "no tab yet -> try: wisply open <url>  (or wisply tabs + wisply tab <id>)";
const USE_BRAVE: &str = "-> try: wisply browser use brave";
const GROUP: &str = "Wisply";

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

fn on(v: &Value, k: &str) -> bool {
    match v.get(k) {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(Value::String(t)) => !t.is_empty(),
        Some(Value::Number(n)) => n.as_f64() != Some(0.0),
        Some(_) => true,
    }
}

fn num(v: &Value, k: &str) -> f64 {
    match v.get(k) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(t)) => t.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn show(v: Option<&Value>) -> String {
    match v {
        Some(Value::String(t)) => t.clone(),
        Some(Value::Number(n)) => n
            .as_f64()
            .map_or_else(|| n.to_string(), |f| if f.fract() == 0.0 { format!("{f:.0}") } else { f.to_string() }),
        Some(other) => other.to_string(),
        None => String::new(),
    }
}

fn units(text: &str) -> usize {
    text.encode_utf16().count()
}

fn list(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).map(|a| a.iter().map(|x| show(Some(x))).collect()).unwrap_or_default()
}

fn tab_id(text: &str) -> Option<u32> {
    text.trim().trim_start_matches('t').parse().ok()
}

fn tab_of(b: &Browser, requested: Option<&str>) -> Option<Arc<Tab>> {
    if let Some(id) = requested.filter(|r| r.starts_with('t')).and_then(tab_id) {
        return b.tab(id);
    }
    if let Some(t) = b.target() {
        return Some(t);
    }
    let last = b.tabs().pop();
    b.set_target(last.as_ref().map(|t| t.id));
    last
}

fn need_tab(b: &Browser, requested: Option<&str>) -> Result<Arc<Tab>, String> {
    tab_of(b, requested).ok_or_else(|| NO_TAB_YET.to_string())
}

fn page(b: &Browser, tab: &Tab, f: &str, args: Value) -> Out {
    b.call(tab, f, args, CALL_MS)
}

fn blocked_host(b: &Browser, url: &str) -> Option<String> {
    let h = crate::url::host(url);
    lock(&b.cfg).blocklist.iter().find(|d| h == **d || h.ends_with(&format!(".{d}"))).cloned()
}

fn guard(b: &Browser, tab: &Tab, what: &str) -> Result<(), String> {
    match blocked_host(b, &tab.url()) {
        Some(d) => {
            Err(format!("blocked: {d} is read-only for wisply ({what}) - edit ~/.wisply/blocklist.txt to change"))
        }
        None => Ok(()),
    }
}

fn whole_word(name: &str, word: &str) -> bool {
    if word.is_empty() {
        return false;
    }
    name.match_indices(word).any(|(at, _)| {
        let before = name[..at].chars().next_back();
        let after = name[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphabetic) && !after.is_some_and(char::is_alphabetic)
    })
}

fn risky(b: &Browser, name: &str) -> bool {
    let n = name.to_lowercase();
    !n.is_empty() && lock(&b.cfg).risk.iter().any(|w| whole_word(&n, &w.to_lowercase()))
}

fn stopped(b: &Browser) -> Result<(), String> {
    if b.aborted() { Err("stopped by hotkey".into()) } else { Ok(()) }
}

fn framed(r: &str) -> bool {
    r.split_once('.').is_some_and(|(f, e)| f.starts_with('f') && e.starts_with('e') && f[1..].parse::<u32>().is_ok())
}

fn resolve_ref(b: &Browser, tab: &Tab, a: &Value) -> Result<String, String> {
    let r = s(a, "ref");
    if framed(r) {
        return Err(format!("{r} is inside a frame, which the Wisply browser cannot reach yet {USE_BRAVE}"));
    }
    if !r.is_empty() {
        return Ok(r.to_string());
    }
    if on(a, "focused") {
        let f = page(b, tab, "act.focusedRef", json!([]))?;
        if on(&f, "frame") {
            return Err(format!(
                "the focused field is inside a frame, which the Wisply browser cannot reach yet {USE_BRAVE}"
            ));
        }
        if s(&f, "ref").is_empty() {
            return Err(
                "nothing on the page has the focus -> try: wisply click <field>, then wisply type focused \"text\""
                    .into(),
            );
        }
        return Ok(s(&f, "ref").to_string());
    }
    let text = s(a, "text");
    if text.is_empty() {
        return Err("need a ref (e12) or \"text\"".into());
    }
    let f = page(b, tab, "act.find", json!([text, {"role": a.get("role"), "first": a.get("first")}]))?;
    if on(&f, "none") {
        return Err(format!(
            "nothing matches \"{text}\" -> try: wisply snap -f \"{}\"",
            text.split(' ').next().unwrap_or("")
        ));
    }
    if f.get("ambiguous").is_some_and(Value::is_array) {
        return Err(format!("\"{text}\" matches several:\n{}\n-> use a ref", list(&f, "ambiguous").join("\n")));
    }
    Ok(s(&f, "ref").to_string())
}

fn rect(b: &Browser, tab: &Tab, r: &str, gone: &str) -> Result<Value, String> {
    let v = page(b, tab, "rect", json!([r]))?;
    if on(&v, "gone") { Err(format!("{r} {gone}")) } else { Ok(v) }
}

fn xy(r: &Value) -> (f64, f64) {
    (num(r, "x"), num(r, "y"))
}

struct After<'a> {
    before: String,
    extra: String,
    start_ms: u64,
    title: Option<String>,
    target: Value,
    watch: &'a Watch,
}

fn after(b: &Browser, tab: &Arc<Tab>, x: After) -> Out {
    let quiet = b.start(tab, "act.settle", &json!([100, 1500]));
    let st = x.watch.wait(x.start_ms, LOAD_MS, None);
    let navigated = st.started || st.dcl;
    if !navigated {
        let _ = b.finish(quiet, 8000);
        if let Some(old) = x.title.filter(|_| st.spa) {
            let t0 = Instant::now();
            while tab.title() == old && t0.elapsed() < Duration::from_secs(3) {
                thread::sleep(Duration::from_millis(50));
            }
        }
    }
    if b.tab(tab.id).is_none() {
        return Ok(json!(format!("ok{} (tab closed)", x.extra)));
    }
    if navigated || tab.url() != x.before {
        let r = b.call(tab, "fmt.navTail", json!([]), LOAD_MS).unwrap_or(Value::Null);
        let url = if s(&r, "url").is_empty() { tab.url() } else { s(&r, "url").to_string() };
        return Ok(json!(format!("ok{} -> {}{}", x.extra, short(&url, 80), s(&r, "tail"))));
    }
    let tail = b.call(tab, "fmt.sameTail", json!([x.target, st.spa]), LOAD_MS).unwrap_or(Value::Null);
    Ok(json!(format!("ok{}{}", x.extra, tail.as_str().unwrap_or(""))))
}

fn plain<'a>(tab: &Tab, watch: &'a Watch, extra: String) -> After<'a> {
    After { before: tab.url(), extra, start_ms: 100, title: None, target: Value::Null, watch }
}

fn first_load(tab: &Tab) {
    let t0 = Instant::now();
    while !tab.loaded_once() && t0.elapsed() < Duration::from_secs(3) {
        thread::sleep(Duration::from_millis(10));
    }
}

fn open(b: &Browser, a: &Value, requested: Option<&str>) -> Out {
    let t0 = Instant::now();
    let mut steps = Vec::new();
    let mut lap = |name: &str, since: &mut Instant| {
        steps.push(format!("{name} {}", since.elapsed().as_millis()));
        *since = Instant::now();
    };
    let mut at = t0;
    let existing = if on(a, "new") { None } else { tab_of(b, requested) };
    let created = existing.is_none();
    let tab = match existing {
        Some(t) => t,
        None => {
            let group = Some(if s(a, "group").is_empty() { GROUP.to_string() } else { s(a, "group").to_string() });
            let t = b.new_tab(group)?;
            first_load(&t);
            if b.use_cdp {
                let _ = b.cdp(&t, "Emulation.setFocusEmulationEnabled", json!({"enabled": true}));
            }
            t
        }
    };
    b.set_target(Some(tab.id));
    lap("tab", &mut at);
    let url = with_scheme(s(a, "url"));
    let watch = tab.watch();
    if !b.send(Ev::Load { tab: tab.id, url: url.clone() }) {
        return Err("the browser is closing".into());
    }
    let st = watch.wait(3000, LOAD_MS, Some(LOADING_WAIT_MS));
    lap("load", &mut at);
    let now = tab.url();
    if now.starts_with("chrome-error:") || (!st.started && !st.dcl && !st.spa) {
        return Err(format!("load failed: the page did not load ({})", short(&url, 60)));
    }
    let mut res = b.call(&tab, "fmt.opened", json!([a]), LOAD_MS + LOADING_WAIT_MS)?;
    lap("snap", &mut at);
    if let Some(hint) = crate::login::hint(b, &tab)
        && let Some(out) = res.get("out").and_then(Value::as_str)
    {
        res["out"] = json!(format!("{out}\n{hint}"));
    }
    res["created"] = json!(created);
    res["steps"] = json!(steps.join(", "));
    Ok(res)
}

fn history(b: &Browser, tab: &Arc<Tab>, kind: Hist) -> Out {
    let watch = tab.watch();
    b.send(Ev::Hist { tab: tab.id, kind });
    watch.wait(1500, LOAD_MS, None);
    b.call(tab, "fmt.moved", json!([]), LOAD_MS)
}

fn no_tab(b: &Browser, cmd: &str, a: &Value) -> Out {
    match cmd {
        "config" => config(b, a),
        "abort" => {
            *lock(&b.abort) = Some(Instant::now());
            Ok(json!({}))
        }
        "reload-extension" => Ok(json!("the Wisply browser has no extension to reload")),
        "ping" => Ok(json!("pong")),
        "close-url" => close_url(b, a),
        "tabs" => tabs(b, a),
        "downloads" => downloads(b),
        "cleanup" => cleanup(b, a),
        "keep" => keep(b, a),
        "cookies-import" => {
            let rows = a.get("cookies").and_then(Value::as_array).cloned().unwrap_or_default();
            let count = rows.len();
            if b.tabs().is_empty() {
                b.new_tab(Some(GROUP.to_string()))?;
            }
            b.send(Ev::Cookies(rows));
            Ok(json!(format!("ok ({count} cookies)")))
        }
        "logins" => match s(a, "do") {
            "forget" => crate::login::forget(b, a),
            "import" => crate::login::import(b, a),
            _ => crate::login::list(b),
        },
        "show" => {
            b.send(Ev::Show(tab_id(s(a, "id"))));
            Ok(json!("the Wisply browser window is on screen (wisply browser hide puts it away)"))
        }
        _ => {
            b.send(Ev::Hide);
            Ok(json!("the Wisply browser window is hidden"))
        }
    }
}

fn route(b: &Browser, cmd: &str, a: &Value, requested: Option<&str>) -> Out {
    if cmd == "open" {
        return open(b, a, requested);
    }
    if cmd == "tab" {
        return pick_tab(b, a);
    }
    if cmd == "close" {
        return close(b, a, requested);
    }
    if BRAVE_ONLY.contains(&cmd) {
        return Err(format!("{cmd} is not in the Wisply browser yet {USE_BRAVE}"));
    }
    let tab = &need_tab(b, requested)?;
    if !s(a, "frame").is_empty() {
        return Err(format!("--frame is not in the Wisply browser yet {USE_BRAVE}"));
    }
    match cmd {
        "where" => Ok(json!("")),
        "record-status" => Ok(json!("not recording")),
        "back" => history(b, tab, Hist::Back),
        "forward" => history(b, tab, Hist::Forward),
        "reload" => history(b, tab, Hist::Reload),
        "snap" => b.call(tab, "fmt.snap", json!([a]), CALL_MS),
        "text" => text(b, tab, a),
        "table" => table(b, tab, a),
        "click" => click(b, tab, a),
        "type" => type_text(b, tab, a),
        "fill" => fill(b, tab, a),
        "press" => press(b, tab, a),
        "select" => select(b, tab, a),
        "check" => check(b, tab, a),
        "hover" => hover(b, tab, a),
        "drag" => drag(b, tab, a),
        "scroll" => scroll(b, tab, a),
        "wait" => wait(b, tab, a),
        "expect" => expect(b, tab, a),
        "search-field" => page(b, tab, "act.searchField", json!([])),
        "js" => js(b, tab, a),
        "fetch" => fetch(b, tab, a),
        "shot" => shot(b, tab, a),
        "upload" => upload(b, tab, a),
        "dialog" => Ok(json!("no dialog open")),
        "login" => crate::login::fill(b, tab),
        "viewport" => viewport(b, tab, a),
        "dismiss" => dismiss(b, tab),
        _ => Err(format!("unknown browser command {cmd}")),
    }
}

fn stale(b: &Browser, cmd: &str, a: &Value, requested: Option<&str>) -> Result<(), String> {
    if !BY_TEXT.contains(&cmd) || (cmd != "fill" && s(a, "text").is_empty()) {
        return Ok(());
    }
    let Some(tab) = tab_of(b, requested) else { return Ok(()) };
    let now = page_key(&tab.url());
    let mut seen = lock(&tab.seen);
    if seen.as_ref().is_none_or(|was| *was == now) {
        return Ok(());
    }
    *seen = Some(now);
    Err(format!(
        "the page changed since the last command (now {}), nothing done -> try: wisply snap, then repeat",
        short(&tab.url(), 70)
    ))
}

fn describe(b: &Browser, cmd: &str, a: &Value, requested: Option<&str>) -> Option<Value> {
    let r = s(a, "ref");
    if !BY_REF.contains(&cmd) || r.is_empty() || framed(r) {
        return None;
    }
    let tab = tab_of(b, requested)?;
    let info = page(b, &tab, "act.info", json!([r])).ok()?;
    if on(&info, "gone") || !info.is_object() {
        return None;
    }
    Some(json!({"name": info.get("name"), "role": info.get("role"), "hint": info.get("hint")}))
}

pub fn run(b: &Arc<Browser>, cmd: &str, a: &Value, requested: Option<&str>) -> Out {
    if NO_TAB.contains(&cmd) {
        return no_tab(b, cmd, a);
    }
    stale(b, cmd, a, requested)?;
    let target = describe(b, cmd, a, requested);
    let res = route(b, cmd, a, requested);
    let used = if cmd == "open" { b.target() } else { tab_of(b, requested) };
    let place = used.map(|t| {
        *lock(&t.seen) = Some(page_key(&t.url()));
        json!({"url": t.url(), "title": t.title(), "tab": t.name()})
    });
    let mut out = match res? {
        Value::Object(o) => Value::Object(o),
        Value::String(text) => json!({"out": text}),
        other => json!({"out": other.to_string()}),
    };
    if let Some(t) = target {
        out["target"] = t;
    }
    if let Some(p) = place {
        out["where"] = p;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn risky_words_match_whole_words_only() {
        assert!(whole_word("delete account", "delete"));
        assert!(whole_word("jetzt löschen!", "löschen"));
        assert!(!whole_word("undeleted items", "delete"));
        assert!(!whole_word("payment", "pay"));
    }

    #[test]
    fn code_is_wrapped_like_the_extension_does() {
        assert_eq!(wrap("1+1"), "1+1");
        assert_eq!(wrap("return 2"), "(async()=>{return 2\n})()");
        assert_eq!(wrap("const a = 1; a"), "{const a = 1; a\n}");
    }

    #[test]
    fn frame_refs_are_recognised() {
        assert!(framed("f1.e3"));
        assert!(!framed("e3"));
        assert!(!framed("foo.bar"));
    }
}
