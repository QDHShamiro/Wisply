mod act;
mod frame;
mod media;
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
#[cfg(not(windows))]
pub use frame::follow as follow_into_frame;
pub use media::rec_step;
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
    "record-stop",
    "record-status",
];
const BY_TEXT: &[&str] = &["click", "type", "select", "check", "hover", "fill"];
const BY_REF: &[&str] = &["click", "type", "select", "check", "hover"];
const READS: &[&str] = &[
    "where",
    "console",
    "net",
    "snap",
    "text",
    "table",
    "wait",
    "expect",
    "search-field",
    "fetch",
    "shot",
    "frames",
    "pdf",
    "cookies",
    "reload",
];
const ANSWER: &str = "wisply dialog accept|dismiss";
const NO_TAB_YET: &str = "no tab yet -> try: wisply open <url>  (or wisply tabs + wisply tab <id>)";
const USE_BRAVE: &str = "-> try: wisply browser use brave";
const GROUP: &str = "Wisply";
const HINT_MS: u64 = 2000;
const BLANK: &str = "about:blank";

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
    let last = b.last_own();
    b.set_target(last.as_ref().map(|t| t.id));
    last
}

fn need_tab(b: &Browser, requested: Option<&str>) -> Result<Arc<Tab>, String> {
    tab_of(b, requested).ok_or_else(|| {
        let shut = requested.and_then(tab_id).and_then(|id| Some((id, b.shut_url(id)?)));
        shut.map_or_else(
            || NO_TAB_YET.to_string(),
            |(id, url)| {
                format!(
                    "no tab yet: t{id} was closed by the browser_tabs limit -> try: wisply open {}",
                    short(&url, 200)
                )
            },
        )
    })
}

/// A call into the page. A ref like `f2.e7` names an element inside a frame,
/// so the call goes into that frame and its answer is put in page terms.
fn page_ms(b: &Browser, tab: &Tab, f: &str, mut args: Value, ms: u64) -> Out {
    let inner = args.get(0).and_then(Value::as_str).and_then(frame::split).map(|(fid, r)| (fid, r.to_string()));
    match inner {
        Some((fid, r)) => {
            args[0] = json!(r);
            frame::page(b, tab, fid, f, args, ms)
        }
        None => b.call(tab, f, args, ms),
    }
}

fn page(b: &Browser, tab: &Tab, f: &str, args: Value) -> Out {
    page_ms(b, tab, f, args, CALL_MS)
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
    find_ref(b, tab, a).map(|(found, _)| found)
}

/// The control the caller means, and the option when the words name one entry of a closed list.
fn find_ref(b: &Browser, tab: &Tab, a: &Value) -> Result<(String, Option<String>), String> {
    let r = s(a, "ref");
    if !r.is_empty() {
        return Ok((r.to_string(), None));
    }
    if on(a, "focused") {
        let f = page(b, tab, "act.focusedRef", json!([]))?;
        if on(&f, "frame") {
            return Err(
                "the focused field is inside a frame -> try: wisply snap --frame <host>, then type by its ref".into()
            );
        }
        if s(&f, "ref").is_empty() {
            return Err(
                "nothing on the page has the focus -> try: wisply click <field>, then wisply type focused \"text\""
                    .into(),
            );
        }
        return Ok((s(&f, "ref").to_string(), None));
    }
    let Some(text) = a.get("text").and_then(Value::as_str) else {
        return Err("need a ref (e12) or \"text\"".into());
    };
    if text.trim().is_empty() {
        return Err(empty_text(&hint(b, tab, "act.first", json!([]))));
    }
    let f = page(b, tab, "act.find", json!([text, {"role": a.get("role"), "first": a.get("first")}]))?;
    if on(&f, "none") {
        return Err(miss_text(text, &f));
    }
    if f.get("ambiguous").is_some_and(Value::is_array) {
        return Err(format!("\"{text}\" matches several:\n{}\n-> use a ref", list(&f, "ambiguous").join("\n")));
    }
    let option = f.get("option").and_then(Value::as_str).map(str::to_string);
    Ok((s(&f, "ref").to_string(), option))
}

/// What the page adds to an error. It only helps, so a page that does not answer adds nothing.
fn hint(b: &Browser, tab: &Tab, f: &str, args: Value) -> String {
    page_ms(b, tab, f, args, HINT_MS).ok().and_then(|v| v.as_str().map(String::from)).unwrap_or_default()
}

/// Same texts as in extension/actions.js.
fn covered_text(r: &str, by: &str, over: &str) -> String {
    let head = format!("{r} is covered by {by} -> try: wisply dismiss, press Escape, ");
    if over.is_empty() {
        return head + "or click --force";
    }
    format!("{head}click --force, or a control on top:\n{over}")
}

fn list_text(r: &str, options: &str) -> String {
    format!("ok, nothing clicked: {r} is a list ({options}) -> wisply select {r} \"<option>\"")
}

fn empty_text(first: &str) -> String {
    let head = "the argument is empty, probably an unset variable -> try: a ref (e12) or \"text\"";
    if first.is_empty() { head.into() } else { format!("{head}, in view now:\n{first}") }
}

/// "nothing matches" with the closest controls (same text as the extension), so the next call can use a ref.
fn miss_text(text: &str, found: &Value) -> String {
    let word = text
        .split(' ')
        .find(|w| w.chars().count() >= 3 && w.chars().any(char::is_alphabetic))
        .or_else(|| text.split(' ').next())
        .unwrap_or(text);
    let near: Vec<&str> = found
        .get("near")
        .and_then(Value::as_array)
        .map(|all| all.iter().filter_map(|n| n.get("line").and_then(Value::as_str)).collect())
        .unwrap_or_default();
    if near.is_empty() {
        return format!("nothing matches \"{text}\" -> try: wisply snap -f \"{word}\"");
    }
    format!(
        "nothing matches \"{text}\", closest: {} -> try: the ref of the right one, or wisply snap -f \"{word}\"",
        near.join(" | ")
    )
}

fn rect(b: &Browser, tab: &Tab, r: &str, gone: &str) -> Result<Value, String> {
    let v = page(b, tab, "rect", json!([r]))?;
    if on(&v, "gone") { Err(format!("{r} {gone}")) } else { Ok(v) }
}

fn xy(r: &Value) -> (f64, f64) {
    (num(r, "x"), num(r, "y"))
}

/// How long an action waits while the page says it is still at work ("Saving ..."). Same in extension/actions.js.
const BUSY_MS: u64 = 5000;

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
    let t0 = Instant::now();
    while b.opening.load(SeqCst) > 0 && t0.elapsed() < Duration::from_secs(8) {
        thread::sleep(Duration::from_millis(20));
    }
    if let Some(d) = tab.dialog_line() {
        return Ok(json!(format!("ok{}, then {d} -> {ANSWER}", x.extra)));
    }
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
    let busy = b.call(tab, "act.calm", json!([BUSY_MS]), BUSY_MS + 3000).unwrap_or(Value::Null);
    let extra = format!("{}{}", x.extra, s(&busy, "note"));
    if navigated || tab.url() != x.before {
        let r = b.call(tab, "fmt.navTail", json!([]), LOAD_MS).unwrap_or(Value::Null);
        let url = if s(&r, "url").is_empty() { tab.url() } else { s(&r, "url").to_string() };
        return Ok(json!(format!("ok{extra} -> {}{}", short(&url, 80), s(&r, "tail"))));
    }
    let tail = b.call(tab, "fmt.sameTail", json!([x.target, st.spa]), LOAD_MS).unwrap_or(Value::Null);
    Ok(json!(format!("ok{extra}{}", tail.as_str().unwrap_or(""))))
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
    let mut made = None;
    let res = open_in(b, a, requested, &mut made);
    if let (Err(_), Some(id)) = (&res, made) {
        // The daemon hears only the error, so nobody would close this tab later.
        b.close_tab(id);
    }
    res
}

fn open_in(b: &Browser, a: &Value, requested: Option<&str>, made: &mut Option<u32>) -> Out {
    let t0 = Instant::now();
    let mut steps = Vec::new();
    let mut lap = |name: &str, since: &mut Instant| {
        steps.push(format!("{name} {}", since.elapsed().as_millis()));
        *since = Instant::now();
    };
    let mut at = t0;
    let existing = if on(a, "new") { None } else { tab_of(b, requested) };
    let created = existing.is_none();
    let mut slow = false;
    let tab = match existing {
        Some(t) => {
            b.rouse(&t, false)?;
            t
        }
        None => {
            let group = Some(if s(a, "group").is_empty() { GROUP.to_string() } else { s(a, "group").to_string() });
            let t = b.new_tab(group)?;
            *made = Some(t.id);
            first_load(&t);
            slow = !t.loaded_once();
            b.focus(&t);
            t
        }
    };
    b.set_target(Some(tab.id));
    let uncached = on(a, "uncached");
    tab.acted.store(uncached, SeqCst);
    if uncached && b.use_cdp {
        // Scripts and styles only obey the second call while the first one is in force.
        let _ = b.cdp(&tab, "Network.enable", json!({"maxTotalBufferSize": 0, "maxResourceBufferSize": 0}));
        let _ = b.cdp(&tab, "Network.setCacheDisabled", json!({"cacheDisabled": true}));
    }
    lap("tab", &mut at);
    let url = with_scheme(s(a, "url"));
    let watch = tab.watch();
    let went = Instant::now();
    if !b.send(Ev::Load { tab: tab.id, url: url.clone() }) {
        return Err("the browser is closing".into());
    }
    let mut st = watch.wait(3000, LOAD_MS, Some(LOADING_WAIT_MS));
    if slow {
        // What came may be only the empty page that the new tab began with.
        let page = tab.watch();
        if tab.url() == BLANK && url != BLANK && tab.dialog_line().is_none() {
            let real = page.wait(LOAD_MS, LOAD_MS, Some(LOADING_WAIT_MS));
            if real.started || real.dcl {
                st = real;
            }
        }
    }
    if uncached && !b.use_cdp && tab.dialog_line().is_none() {
        let again = tab.watch();
        b.send(Ev::Hist { tab: tab.id, kind: Hist::Fresh });
        again.wait(3000, LOAD_MS, Some(LOADING_WAIT_MS));
    }
    lap("load", &mut at);
    let now = tab.url();
    let held = |d: String| json!({"out": format!("[{}] {}\n{d} -> {ANSWER}", tab.name(), short(&url, 80)), "created": created});
    if let Some(d) = tab.dialog_line() {
        return Ok(held(d));
    }
    if now.starts_with("chrome-error:") || (!st.started && !st.dcl && !st.spa) {
        return Err(format!("load failed: the page did not load ({})", short(&url, 60)));
    }
    // How long the page took to be readable: a slow one gets less time to become calm.
    let mut ask = a.clone();
    ask["waited"] = json!(went.elapsed().as_millis() as u64);
    let mut res = match b.call(&tab, "fmt.opened", json!([ask]), LOAD_MS + LOADING_WAIT_MS) {
        Err(e) if e.starts_with("dialog open") => return Ok(held(tab.dialog_line().unwrap_or(e))),
        other => other?,
    };
    lap("snap", &mut at);
    if let Some(out) = res.get("out").and_then(Value::as_str).filter(|_| !on(a, "nologin")).map(str::to_string) {
        // Sign in by itself when the vault already knows this site; otherwise just point it out.
        let signed = || crate::login::auto(b, &tab).inspect(|_| tab.acted.store(true, SeqCst));
        let known = || signed().or_else(|| crate::login::hint(b, &tab));
        if let Some(extra) = (!b.is_safari()).then(known).flatten() {
            res["out"] = json!(format!("{out}\n{extra}"));
        }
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

#[cfg(windows)]
fn put_cookies(b: &Browser, rows: Vec<Value>) -> Result<usize, String> {
    let count = rows.len();
    b.send(Ev::Cookies(rows));
    Ok(count)
}

#[cfg(not(windows))]
fn put_cookies(b: &Browser, rows: Vec<Value>) -> Result<usize, String> {
    let took = b.native(None, crate::tools::Job::Import(rows), 60_000)?;
    Ok(took.as_u64().unwrap_or(0) as usize)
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
            // Cookies go in through a page. The spare one does; a tab of its own stayed open, empty, afterwards.
            b.send(Ev::Warm);
            let count = put_cookies(b, rows)?;
            Ok(json!(format!("ok ({count} cookies)")))
        }
        "logins" => match s(a, "do") {
            "forget" => crate::login::forget(b, a),
            "import" => crate::login::import(b, a),
            _ => crate::login::list(b),
        },
        "record-stop" => media::rec_stop(b),
        "record-status" => media::rec_status(b),
        "show" => {
            if let Some(tab) = tab_id(s(a, "id")).and_then(|id| b.tab(id)).or_else(|| b.target()) {
                b.rouse(&tab, true)?;
            }
            b.send(Ev::Show(tab_id(s(a, "id")), true));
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
    let tab = &need_tab(b, requested)?;
    if !READS.contains(&cmd) {
        tab.acted.store(true, SeqCst);
    }
    if !s(a, "frame").is_empty() {
        return match cmd {
            "snap" => frame::snap(b, tab, a),
            _ => Err(format!(
                "--frame goes with snap here -> try: wisply snap --frame {}, then {cmd} by the f1.e2 ref it shows",
                s(a, "frame")
            )),
        };
    }
    match cmd {
        "where" => Ok(json!("")),
        "console" => b.call(tab, "fmt.console", json!([]), CALL_MS),
        "net" => b.call(tab, "fmt.net", json!([a]), CALL_MS),
        "webmcp" => b.call(tab, "fmt.webmcp", json!([a]), 30_000),
        "media-audio" => media::media_audio(b, tab, a),
        "frames" => media::frames(b, tab, a),
        "record-start" => media::rec_start(b, tab),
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
        "dialog" => dialog(b, tab, a),
        "login" => crate::login::fill(b, tab, a),
        "viewport" => viewport(b, tab, a),
        "pdf" => pdf(b, tab, a),
        "cookies" => cookies(b, tab, a),
        "dismiss" => dismiss(b, tab),
        _ => Err(format!("unknown browser command {cmd}")),
    }
}

fn dialog(b: &Browser, tab: &Tab, a: &Value) -> Out {
    let accept = on(a, "accept");
    let text = a.get("text").and_then(Value::as_str);
    let Some((kind, said)) = lock(&tab.dialog).clone() else {
        return if accept && !cfg!(windows) { say_yes(b, tab, text) } else { Ok(json!("no dialog open")) };
    };
    b.answer_dialog(tab, accept, text.map(str::to_string))?;
    let _ = b.call(tab, "act.settle", json!([60, 600]), 3000);
    let how = match accept {
        true if b.is_safari() => "closed, Safari lets Wisply say only no here:",
        true => "accepted",
        false => "dismissed",
    };
    Ok(json!(format!("ok ({how} {kind} \"{}\")", trunc(&said, 60))))
}

/// Outside Windows a page hears "cancel" the moment it asks. What made it ask is done again, now with a yes.
fn say_yes(b: &Browser, tab: &Tab, text: Option<&str>) -> Out {
    let r = b.call(tab, "dom.accept", json!([text]), CALL_MS)?;
    if on(&r, "none") {
        return Ok(json!("no dialog open"));
    }
    let _ = b.call(tab, "act.settle", json!([60, 600]), 3000);
    Ok(json!(format!("ok (accepted {} \"{}\")", s(&r, "kind"), trunc(s(&r, "message"), 60))))
}

/// A page asked for a new window: it becomes a tab next to the one that asked.
pub fn popup(b: &Browser, from: u32, url: String) {
    let Some(src) = b.tab(from) else { return };
    let group = lock(&src.group).clone();
    let Ok(tab) = b.new_tab(group) else {
        b.send(Ev::Load { tab: from, url });
        return;
    };
    first_load(&tab);
    b.focus(&tab);
    b.send(Ev::Load { tab: tab.id, url });
    popped(b, &src, &tab);
}

/// The work goes on in the tab that a page opened.
pub fn popped(b: &Browser, src: &Tab, tab: &Tab) {
    b.set_target(Some(tab.id));
    {
        let mut rec = lock(&b.rec);
        if rec.on && rec.tabs.contains(&src.id) {
            rec.tabs.push(tab.id);
        }
    }
    let (new, old) = (tab.name(), src.name());
    b.note(format!("new tab {new} opened from {old} (now the target; wisply tab {old} to go back)"));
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

/// Safari tells nothing by itself. What the user did there since the last command is asked for first.
#[cfg(target_os = "macos")]
fn look(b: &Browser, cmd: &str, requested: Option<&str>) -> Result<(), String> {
    const OWN_BOOKS: &[&str] =
        &["config", "abort", "reload-extension", "ping", "downloads", "cookies-import", "logins"];
    if !b.is_safari() || OWN_BOOKS.contains(&cmd) || cmd.starts_with("record-st") {
        return Ok(());
    }
    let named = requested.filter(|r| r.starts_with('t')).and_then(tab_id);
    let inside = !NO_TAB.contains(&cmd) && !["tab", "close"].contains(&cmd);
    let tab = named.or_else(|| b.target().map(|t| t.id)).filter(|_| inside);
    b.look(tab, cmd == "open")
}

pub fn run(b: &Arc<Browser>, cmd: &str, a: &Value, requested: Option<&str>) -> Out {
    #[cfg(target_os = "macos")]
    look(b, cmd, requested)?;
    if NO_TAB.contains(&cmd) {
        return no_tab(b, cmd, a);
    }
    if let Some(tab) = tab_of(b, requested).filter(|_| !["open", "tab", "close"].contains(&cmd)) {
        b.rouse(&tab, true)?;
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
        assert_eq!(wrap("return 2"), "return 2");
        assert_eq!(wrap("(() => { return 5; })()"), "(() => { return 5; })()");
        assert_eq!(as_body("return 2"), "(async()=>{return 2\n})()");
        assert!(loose("SyntaxError: Illegal return statement"));
        assert!(!loose("SyntaxError: Unexpected end of input"));
        assert_eq!(wrap("const a = 1; a"), "{const a = 1; a\n}");
    }

    #[test]
    fn frame_refs_are_recognised() {
        assert!(framed("f1.e3"));
        assert!(!framed("e3"));
        assert!(!framed("foo.bar"));
    }

    #[test]
    fn a_missed_text_names_the_closest_controls() {
        let near =
            json!({"none": true, "near": [{"line": "e41 button \"Senden\""}, {"line": "e7 button \"Abbrechen\""}]});
        assert_eq!(
            miss_text("1 ausgewähltes Element senden", &near),
            "nothing matches \"1 ausgewähltes Element senden\", closest: e41 button \"Senden\" | e7 button \"Abbrechen\" \
             -> try: the ref of the right one, or wisply snap -f \"ausgewähltes\""
        );
        assert_eq!(
            miss_text("Log in", &json!({"none": true})),
            "nothing matches \"Log in\" -> try: wisply snap -f \"Log\""
        );
        assert_eq!(
            miss_text("Titel des Videos", &json!({"none": true})),
            "nothing matches \"Titel des Videos\" -> try: wisply snap -f \"Titel\""
        );
    }

    #[test]
    fn a_covered_or_empty_target_lists_controls_below_a_first_line_that_stays_the_same() {
        assert_eq!(
            covered_text("e7", "div#welcome", ""),
            "e7 is covered by div#welcome -> try: wisply dismiss, press Escape, or click --force"
        );
        assert_eq!(
            covered_text("e7", "div#welcome", "e9 button \"Close\"\ne8 link \"More\""),
            "e7 is covered by div#welcome -> try: wisply dismiss, press Escape, click --force, or a control on top:\n\
             e9 button \"Close\"\ne8 link \"More\""
        );
        let head = "the argument is empty, probably an unset variable -> try: a ref (e12) or \"text\"";
        assert_eq!(empty_text(""), head);
        assert_eq!(empty_text("e1 button \"Find\""), format!("{head}, in view now:\ne1 button \"Find\""));
    }

    #[test]
    fn a_script_error_keeps_its_line_and_gets_the_lost_selectors_below() {
        let said = "TypeError: Cannot read properties of null (reading 'click')";
        assert_eq!(js_text(said, ""), format!("js: {said}"));
        assert_eq!(js_text(said, "finds nothing now: #a"), format!("js: {said}\nfinds nothing now: #a"));
    }

    #[test]
    fn the_extension_says_the_same_as_this_browser() {
        let actions = include_str!("../../../extension/actions.js");
        let own =
            [covered_text("e7", "div", ""), covered_text("e7", "div", "x"), empty_text("x"), list_text("e7", "A | B")]
                .join(" ");
        for piece in [
            " is covered by ",
            " -> try: wisply dismiss, press Escape, ",
            "or click --force",
            "click --force, or a control on top:",
            "the argument is empty, probably an unset variable -> try: a ref (e12) or \"text\"",
            ", in view now:",
            "ok, nothing clicked: ",
            " is a list (",
            ") -> wisply select ",
        ] {
            assert!(own.contains(piece) && actions.contains(piece), "{piece}");
        }
    }
}
