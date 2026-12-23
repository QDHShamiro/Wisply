use std::env;
use std::path::{Path, PathBuf};
#[cfg(not(windows))]
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::{Call, Fail};

use super::super::hosts::{Host, OWN, SAFARI};
use super::super::{Daemon, config};
use super::{secs, wake};

const BROWSER_START_WAIT: f64 = 20.0;
// A virus scanner can hold a program file it has never seen for well over
// ten seconds on its first start, which is every start after an update.
const OWN_START_WAIT: f64 = 45.0;
const SAFARI_START_WAIT: f64 = 15.0;
const RUNNING_WAIT: f64 = 6.0;
// The extension of an open browser looks for the daemon every 30 seconds.
const SILENT_AFTER: f64 = 35.0;
const SILENT_WAIT: f64 = 1.0;
const WINDOWLESS_LOOK: Duration = Duration::from_secs(30);
const WINDOWLESS_IDLE: f64 = 600.0;
const RECONNECT_GRACE: f64 = 2.5;
const OWN_RETRY: f64 = 300.0;

pub const LOAD_IT: &str =
    "wisply setup (loads the extension), then the same command again; a plain page also works with curl";

const WINDOWLESS: &str = "wisply headless install (a browser without a window, about 170 MB), then the same command \
     again; from a desktop that does have a screen: wisply stop, then the same command there; a plain page also works \
     with curl";

const WINDOWLESS_QUIT: &str = "for a missing .so file install its package with the package manager of this system, then \
     the same command again; the whole log is headless.log in the Wisply folder";

static OWN_FAILED: Mutex<Option<Instant>> = Mutex::new(None);
static OWN_STARTING: Mutex<()> = Mutex::new(());
static STARTING: Mutex<()> = Mutex::new(());

use crate::browsers;

fn browser_pref(d: &Daemon) -> String {
    let pref = config::text(&config::load(&d.home), "browser").to_lowercase();
    if pref.is_empty() { "auto".into() } else { pref }
}

pub fn pick(d: &Daemon) -> Option<Arc<Host>> {
    d.hosts.pick(&browser_pref(d), true).ok().flatten()
}

pub fn any_browser(d: &Daemon) -> bool {
    let end = d.started + secs(RECONNECT_GRACE);
    loop {
        if !d.hosts.alive().is_empty() || own_ready(d) || (no_screen() && crate::headless::lacks(&d.home).is_none()) {
            return true;
        }
        if Instant::now() >= end {
            return wake::asleep(&browser_pref(d)).is_some();
        }
        thread::sleep(Duration::from_millis(50));
    }
}

fn own_exe() -> Option<PathBuf> {
    let name = if cfg!(windows) { "wisply-browser.exe" } else { "wisply-browser" };
    let exe = env::current_exe().ok()?.parent()?.join(name);
    exe.exists().then_some(exe)
}

/// A Linux server or container has nowhere to open a window: only a browser without one runs there.
pub fn no_screen() -> bool {
    let set = |key: &&str| env::var_os(key).is_some_and(|v| !v.is_empty());
    cfg!(target_os = "linux") && !["DISPLAY", "WAYLAND_DISPLAY"].iter().any(set)
}

/// The status line without a connected browser. One that starts by itself leaves nothing to set up.
pub fn none_line(d: &Daemon) -> String {
    let (state, why, fix) = if no_screen() {
        match crate::headless::lacks(&d.home) {
            None => ("open", "no screen here: one without a window starts by itself when it is needed", None),
            lacks => ("connected", "no screen here, so no window can open", lacks),
        }
    } else if own_ready(d) {
        let safari = safari_here(&browser_pref(d));
        let why = if safari { "Safari" } else { "Wisply's own" };
        return format!("browser none open ({why} starts by itself when it is needed)");
    } else if let Some(name) = wake::asleep(&browser_pref(d)) {
        return format!("browser none connected ({name} is open, the next web command wakes its extension)");
    } else {
        ("connected", "extension not loaded or browser closed", Some("wisply setup"))
    };
    let fix = fix.map_or(String::new(), |command| format!(" -> {command}"));
    format!("browser none {state} ({why}){fix}")
}

fn own_ready(d: &Daemon) -> bool {
    let pref = browser_pref(d);
    let own = (pref == "auto" || pref == OWN) && !no_screen() && !own_failed();
    (own || safari_here(&pref)) && own_exe().is_some()
}

fn safari_here(pref: &str) -> bool {
    cfg!(target_os = "macos") && pref == SAFARI
}

fn no_mac() -> Fail {
    Fail::hint("Safari runs on a Mac only", "wisply browser use auto")
}

/// Safari takes no extension: the program of Wisply's own browser steers it from outside.
fn safari(d: &Daemon) -> Result<Arc<Host>, Fail> {
    if !safari_here(SAFARI) {
        return Err(no_mac());
    }
    let find = || d.hosts.branded(SAFARI);
    if let Some(host) = find() {
        return Ok(host);
    }
    let _one_start = STARTING.lock();
    if let Some(host) = find() {
        return Ok(host);
    }
    let exe =
        own_exe().ok_or_else(|| Fail::hint("the part of Wisply that steers Safari is missing", "wisply setup"))?;
    crate::spawn::detached(&exe, &["--safari"], exe.parent().unwrap_or(d.home.as_path()), &d.home.join("daemon.log"));
    wait_host(SAFARI_START_WAIT, find)
        .ok_or_else(|| Fail::hint("the part of Wisply that steers Safari did not start", "wisply doctor"))
}

fn own_failed() -> bool {
    OWN_FAILED.lock().is_ok_and(|at| at.is_some_and(|t| t.elapsed() < secs(OWN_RETRY)))
}

fn own_host(d: &Daemon, args: &[&str]) -> Option<Arc<Host>> {
    if let Some(host) = d.hosts.own() {
        return Some(host);
    }
    let _one_start = OWN_STARTING.lock();
    if let Some(host) = d.hosts.own() {
        return Some(host);
    }
    let exe = own_exe().filter(|_| !no_screen() && !own_failed())?;
    crate::spawn::detached(&exe, args, exe.parent().unwrap_or(d.home.as_path()), &d.home.join("daemon.log"));
    let host = wait_host(OWN_START_WAIT, || d.hosts.own());
    if let Ok(mut failed) = OWN_FAILED.lock() {
        *failed = host.is_none().then(Instant::now);
    }
    host
}

pub fn own(d: &Daemon) -> Option<Arc<Host>> {
    own_host(d, &[])
}

pub fn command(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let word = c.pos.first().map(|w| w.to_lowercase()).unwrap_or_default();
    match word.as_str() {
        "" | "status" => {
            let on: Vec<String> = d.hosts.alive().iter().map(|h| h.brand.clone()).collect();
            let running = if on.is_empty() { "none".to_string() } else { on.join(", ") };
            Ok(format!(
                "browser = {} (running: {running})
wisply browser show | hide | use <name>|auto | list | add <name> <exe> [extensions-page]",
                browser_pref(d)
            ))
        }
        "show" => {
            let host = own_host(d, &["--show"])
                .ok_or_else(|| Fail::hint("the Wisply browser did not start", "wisply doctor"))?;
            host.post("show", serde_json::json!({}));
            Ok("ok (Wisply browser is visible; wisply browser hide puts it away)".into())
        }
        "hide" => {
            if let Some(host) = d.hosts.own() {
                host.post("hide", serde_json::json!({}));
            }
            Ok("ok (hidden)".into())
        }
        "list" => {
            let mut lines: Vec<String> = browsers::order()
                .iter()
                .map(|n| {
                    format!("{n}: {}", browser_exe(n).map_or("not found".to_string(), |p| p.display().to_string()))
                })
                .collect();
            if safari_here(SAFARI) {
                lines.push("safari: needs no extension (wisply browser use safari)".into());
            }
            Ok(lines.join("\n"))
        }
        "add" => {
            let (Some(name), Some(exe)) = (c.pos.get(1), c.pos.get(2)) else {
                return Err(Fail::hint(
                    "browser add needs a name and the program",
                    "wisply browser add mybrowser C:\\Apps\\My\\mybrowser.exe mybrowser://extensions",
                ));
            };
            let file = browsers::add_user(name, exe, c.pos.get(3).map(String::as_str))
                .map_err(|e| Fail::hint(e, "see docs/browsers.md"))?;
            Ok(format!(
                "ok (saved in {}; run wisply setup, then wisply stop so the next call picks it up)",
                file.display()
            ))
        }
        "use" => {
            let name = c.pos.get(1).map(|n| n.to_lowercase()).unwrap_or_default();
            if name == SAFARI && !safari_here(&name) {
                return Err(no_mac());
            }
            if !["auto", OWN, SAFARI].contains(&name.as_str()) && !browsers::order().contains(&name.as_str()) {
                return Err(Fail::hint(
                    "browser use needs a name",
                    format!("one of: auto, {OWN}, {}", browsers::order().join(", ")),
                ));
            }
            config::command(&d.home, &["browser".to_string(), name.clone()])?;
            let once = if name == SAFARI { format!("\n{}", browsers::SAFARI_ONCE) } else { String::new() };
            Ok(format!("ok (browser = {name}){once}"))
        }
        "login" => Err(Fail::hint("login is its own command", "wisply login (or wisply login list)")),
        other => Err(Fail::hint(
            format!("unknown browser word '{other}'"),
            "wisply browser show | hide | use <name> | list | add <name> <program>",
        )),
    }
}

/// What helps when Wisply's own browser stays closed: another one only when it is really connected, else the AI
/// tries one browser after the other and ends at the same manual step.
fn no_own(other: Option<&str>) -> Fail {
    match other {
        Some(name) => {
            Fail::hint("the Wisply browser did not start", format!("wisply browser use auto (goes on in {name})"))
        }
        None => Fail::hint("the Wisply browser did not start and no other browser has the Wisply extension", LOAD_IT),
    }
}

pub fn ensure_host(d: &Daemon) -> Result<Arc<Host>, Fail> {
    let pref = browser_pref(d);
    if (pref == "auto" || pref == OWN)
        && let Some(host) = own_host(d, &[])
    {
        return Ok(host);
    }
    if pref == SAFARI {
        return safari(d);
    }
    if pref == OWN {
        return Err(no_own(d.hosts.other().map(|h| h.brand.clone()).as_deref()));
    }
    if let Some(host) = d.hosts.pick(&pref, false)? {
        return Ok(host);
    }
    start(d, &pref, &|| d.hosts.pick(&pref, true).ok().flatten().filter(|h| pref == "auto" || h.brand != OWN))
}

pub fn stay(d: &Daemon, brand: &str) -> Option<Arc<Host>> {
    if brand.is_empty() || browser_pref(d) != "auto" {
        return None;
    }
    d.hosts.branded(brand)
}

pub fn reserve(d: &Daemon) -> Result<Arc<Host>, &'static str> {
    if browser_pref(d) != "auto" {
        return Err("");
    }
    if let Some(host) = d.hosts.other() {
        return Ok(host);
    }
    // A browser window that opens now would take the game out of the front.
    if !super::super::game::running().is_empty() {
        return Err("it is closed and a game is running, so Wisply did not start it");
    }
    start(d, "auto", &|| d.hosts.other()).map_err(|_| "none with the Wisply extension could be started")
}

fn windowless(d: &Daemon, find: &dyn Fn() -> Option<Arc<Host>>) -> Result<Arc<Host>, Fail> {
    let fail = |why: &str, next: &str| {
        Fail::hint(format!("no browser window can open here (no screen), and {why}"), next.to_string())
    };
    let pid = crate::headless::launch(&d.home).map_err(|e| match e.split_once(" -> try: ") {
        Some((_, "wisply headless install")) => fail("no browser without a window is installed", WINDOWLESS),
        Some((why, next)) => fail(why, next),
        None => fail(&e, WINDOWLESS),
    })?;
    let end = Instant::now() + secs(BROWSER_START_WAIT);
    while Instant::now() < end {
        if let Some(host) = wait_host(1.0, find) {
            return Ok(host);
        }
        if !crate::headless::alive(pid) {
            let said = crate::headless::last_words(&d.home);
            return Err(Fail::hint(format!("the browser without a window quit right away: {said}"), WINDOWLESS_QUIT));
        }
    }
    crate::headless::rest(&d.home);
    Err(Fail::hint("the browser without a window did not connect", "see headless.log in the Wisply folder"))
}

/// Ends a browser without a window that a command started and nobody used for a while: it holds some 200 MB.
pub fn rest_windowless(d: &Arc<Daemon>) {
    if !no_screen() {
        return;
    }
    let d = Arc::clone(d);
    let watch = move || {
        loop {
            thread::sleep(WINDOWLESS_LOOK);
            let hosts = d.hosts.alive();
            let mut own = hosts.iter().filter(|h| h.headless).peekable();
            if own.peek().is_some() && own.all(|h| h.unused() > WINDOWLESS_IDLE) {
                crate::headless::rest(&d.home);
            }
        }
    };
    let _ = thread::Builder::new().name("windowless".into()).spawn(watch);
}

fn start(d: &Daemon, pref: &str, find: &dyn Fn() -> Option<Arc<Host>>) -> Result<Arc<Host>, Fail> {
    if no_screen() {
        return windowless(d, find);
    }
    let Some((name, exe)) = usual(pref) else {
        return Err(Fail::hint("no browser with the Wisply extension is connected", LOAD_IT));
    };
    if !running(&exe) {
        let _one_start = STARTING.lock();
        if let Some(host) = find() {
            return Ok(host);
        }
        if !running(&exe) {
            start_browser(d, &exe);
            let host = wait_host(BROWSER_START_WAIT, find);
            return host.ok_or_else(|| wake::missing(name, &format!("started {name}")));
        }
    }
    let wait = if d.hosts.without(d.started) > secs(SILENT_AFTER) { SILENT_WAIT } else { RUNNING_WAIT };
    wait_host(wait, find).map_or_else(|| wake::wake(d, name, &exe, find), Ok)
}

/// The browser a command takes when none is connected: the chosen one, else the first that is installed.
pub fn usual(pref: &str) -> Option<(&'static str, PathBuf)> {
    let order = browsers::order();
    let chosen = order.iter().find(|name| **name == pref);
    chosen.map_or(order, std::slice::from_ref).iter().find_map(|name| Some((*name, browser_exe(name)?)))
}

pub fn wait_host(wait: f64, find: impl Fn() -> Option<Arc<Host>>) -> Option<Arc<Host>> {
    let end = Instant::now() + secs(wait);
    loop {
        if let Some(host) = find() {
            return Some(host);
        }
        if Instant::now() >= end {
            return None;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

fn exes(name: &str) -> &'static [&'static str] {
    browsers::get(name).map_or(&[][..], |b| b.exes)
}

#[cfg(windows)]
pub fn browser_exe(name: &str) -> Option<PathBuf> {
    let base = |key: &str, default: &str| env::var(key).unwrap_or_else(|_| default.to_string());
    let bases = [
        base("PROGRAMFILES", r"C:\Program Files"),
        base("PROGRAMFILES(X86)", r"C:\Program Files (x86)"),
        base("LOCALAPPDATA", ""),
    ];
    exes(name)
        .iter()
        .flat_map(|rel| bases.iter().filter(|b| !b.is_empty()).map(move |b| Path::new(b).join(rel)))
        .find(|p| p.exists())
        .or_else(|| crate::setup::browser_path(name).filter(|p| p.exists()))
}

#[cfg(target_os = "macos")]
pub fn browser_exe(name: &str) -> Option<PathBuf> {
    exes(name).iter().map(PathBuf::from).find(|p| p.exists())
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn browser_exe(name: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH")?;
    exes(name).iter().find_map(|exe| env::split_paths(&path).map(|dir| dir.join(exe)).find(|p| p.is_file()))
}

pub fn installed_browsers() -> Vec<&'static str> {
    browsers::order().iter().copied().filter(|n| browser_exe(n).is_some()).collect()
}

#[cfg(not(windows))]
fn base_name(path: &Path) -> String {
    path.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default()
}

#[cfg(windows)]
pub fn running(exe: &Path) -> bool {
    let file = browsers::process_file(&exe.to_string_lossy());
    // Edge keeps processes ready while it is closed: only a window shows that it is open.
    exe.parent().is_some_and(|dir| crate::proctree::runs_under(dir, &file)) && super::super::desk::has_window(&file)
}

#[cfg(not(windows))]
pub fn running(exe: &Path) -> bool {
    let want = base_name(exe);
    let Ok(out) = Command::new("ps").args(["-axo", "command="]).stdin(Stdio::null()).stderr(Stdio::null()).output()
    else {
        return false;
    };
    String::from_utf8_lossy(&out.stdout).lines().any(|line| {
        let first = line.trim().split(" --").next().unwrap_or("");
        base_name(Path::new(first)) == want
    })
}

fn start_browser(d: &Daemon, exe: &Path) {
    let log = d.home.join("daemon.log");
    let dir = exe.parent().unwrap_or(d.home.as_path());
    if cfg!(target_os = "macos") {
        let text = exe.to_string_lossy();
        let app = text.split_once(".app/").map_or(text.to_string(), |(base, _)| format!("{base}.app"));
        crate::spawn::detached(Path::new("/usr/bin/open"), &["-a", &app], &d.home, &log);
    } else {
        crate::spawn::detached(exe, &[], dir, &log);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_closed_own_browser_names_another_one_only_when_it_is_connected() {
        let said = |other| {
            let fail = no_own(other);
            format!("{} -> {}", fail.msg, fail.hint.unwrap_or_default())
        };
        assert!(said(Some("edge")).contains("wisply browser use auto (goes on in edge)"), "{}", said(Some("edge")));
        let alone = said(None);
        assert!(alone.contains("no other browser has the Wisply extension"), "{alone}");
        assert!(alone.contains("wisply setup") && !alone.contains("use auto"), "{alone}");
    }
}
