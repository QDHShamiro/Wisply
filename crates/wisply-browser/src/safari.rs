//! The user's own Safari instead of windows of this program. Safari tells nothing by itself, so its pages are looked at
//! while a command waits, and never in between.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use serde_json::{Map, Value, json};

use crate::host;
use crate::moved::{self, Place};
use crate::osa::{ASKING, Fault, Osa};
use crate::page::{Browser, Ev, Hist, SAFARI, TAB_GONE, lock};
use crate::picture::{Area, cut, png_width};

const PAGE: &str = include_str!("../js/safari-page.js");
const BLANK: &str = "about:blank";
const FAILED: &str = "chrome-error://safari/";

/// macOS asks the user on the first contact, and that takes as long as the user takes.
const FIRST_WAIT: Duration = Duration::from_secs(60);
const STEP_WAIT: Duration = Duration::from_secs(10);
const SCRIPT_WAIT: Duration = Duration::from_secs(14);
const LOADING_WAIT: Duration = Duration::from_secs(4);
/// Safari loads nothing more in a tab whose dialog Wisply closed, and in new tabs beside it, for up to a minute.
const SHUT: Duration = Duration::from_secs(90);
/// How long a page may take to show that its dialog is closed.
const ASKED_WAIT: Duration = Duration::from_secs(1);
const START_WAIT: Duration = Duration::from_secs(25);
const LOADING: Duration = Duration::from_secs(25);
/// How long a window that opens by itself can come from what Wisply just did in a page.
const ACTED: Duration = Duration::from_secs(2);
/// Without a command for so long, the `osascript` goes and gives its memory back.
const UNUSED: Duration = Duration::from_secs(60);
const FAST: Duration = Duration::from_millis(3);
const SLOW: Duration = Duration::from_millis(50);
/// How long the list of all tabs counts. The tab at work says itself whether it still is the right one.
const LISTED: Duration = Duration::from_secs(2);
/// Asking for the number of tabs and windows takes longer than the look into the page.
const COUNTED: Duration = Duration::from_millis(250);
const CALM: Duration = Duration::from_millis(120);
const RECORDED: Duration = Duration::from_millis(300);
const ROUNDS: usize = 8;

const NO_SCRIPT: &str = "Safari runs no script on this page -> try: wisply open <url>";
const RESTLESS: &str = "the page keeps changing -> try: wisply wait 2, then the same command";
const NO_JAR: &str =
    "Safari takes no cookies or logins from outside -> try: sign in once in Safari, it stays signed in";
const NO_START: &str = "Safari did not start -> try: open Safari once, then the same command";
const BEHIND: &str = "this tab is behind another one in your window, so there is no picture of it -> try: wisply snap \
     (it reads the page where it is)";
const NO_PICTURE: &str = "macOS does not let Wisply take pictures of Safari -> try: System Settings > Privacy & Security > \
     Screen & System Audio Recording, switch on Wisply there (wisply snap reads the page without it)";

/// What is known about a tab of Safari.
#[derive(Default)]
struct Page {
    place: Place,
    /// The tab its window shows.
    current: bool,
    /// When the document in it began, which no other document in this tab has in common.
    doc: f64,
    done: bool,
    left: f64,
    loading: Option<Instant>,
    /// The document that was there when `loading` began.
    from: f64,
    /// Width and height of the page, then of the whole window.
    size: [f64; 4],
}

impl Page {
    fn loads(&self) -> bool {
        self.loading.is_some_and(|at| at.elapsed() < LOADING)
    }

    /// The next document is not there yet, or not done.
    fn on_the_way(&self) -> bool {
        self.loads() && (!self.done || self.doc == self.from)
    }
}

/// How often a script was sent into a page already, and with what.
#[derive(Default)]
struct Way {
    driver: bool,
    lost: u32,
    listed: bool,
}

struct Safari {
    b: Arc<Browser>,
    osa: Option<Osa>,
    pages: BTreeMap<u32, Page>,
    /// The window Wisply opens its tabs in.
    window: Option<i64>,
    /// How many tabs each window has, and how many windows there are.
    tabs: HashMap<i64, u64>,
    windows: u64,
    /// The caller's own scripts that owe an answer, and those a page did not let run.
    scripts: HashMap<String, String>,
    refused: Vec<(u32, String, String)>,
    /// Safari let Wisply in once.
    met: bool,
    acted: Option<Instant>,
    looked: Instant,
    recorded: Instant,
    listed: Option<Instant>,
    /// The tab whose dialog was closed last, the window it was in, and when.
    shut: Option<(u32, i64, Instant)>,
    counted: Instant,
    trace: bool,
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or("").to_string()
}

/// Safari shows a page of its own when a site cannot be reached. The commands know such a page by another name.
fn tidy(url: &str) -> String {
    if url.is_empty() {
        BLANK.into()
    } else if url.starts_with("safari-resource:") {
        FAILED.into()
    } else {
        url.into()
    }
}

/// A page that forbids `eval` refuses the caller's script before any of it ran.
fn refuses(error: &str) -> bool {
    [crate::strict::REFUSED, "EvalError", "unsafe-eval", "TrustedScript"].iter().any(|sign| error.contains(sign))
}

fn version() -> String {
    let read = Command::new("/usr/bin/defaults")
        .args(["read", "/Applications/Safari.app/Contents/Info", "CFBundleShortVersionString"])
        .stderr(Stdio::null())
        .output();
    read.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
}

pub fn serve(home: PathBuf, dir: &Path) -> io::Result<()> {
    let guard = fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("safari.lock"))?;
    if guard.try_lock().is_err() {
        return Ok(());
    }
    let (tx, rx) = mpsc::channel();
    let salt = wisply_proto::random_token().map_err(|e| io::Error::other(e.to_string()))?;
    let mut browser = Browser::new(home, Arc::new(move |ev| tx.send(ev).is_ok()), salt);
    browser.brand = SAFARI;
    browser.version = version();
    browser.lean.store(false, SeqCst);
    let browser = Arc::new(browser);
    host::start(Arc::clone(&browser));
    let now = Instant::now();
    let safari = Safari {
        b: browser,
        osa: None,
        pages: BTreeMap::new(),
        window: None,
        tabs: HashMap::new(),
        windows: 0,
        scripts: HashMap::new(),
        refused: Vec::new(),
        met: false,
        acted: None,
        looked: now,
        recorded: now,
        listed: None,
        shut: None,
        counted: now,
        trace: dir.join("trace").exists(),
    };
    safari.run_on(&rx);
    Ok(())
}

impl Safari {
    fn run_on(mut self, rx: &Receiver<Ev>) {
        let mut pace = FAST;
        loop {
            let waiting = self.b.busy.load(SeqCst) > 0 || lock(&self.b.rec).on;
            let next = if waiting {
                rx.recv_timeout(pace)
            } else {
                self.osa = self.osa.take().filter(|osa| !osa.heavy());
                rx.recv_timeout(UNUSED).or_else(|_| {
                    self.osa = None;
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                })
            };
            match next {
                Ok(Ev::Quit) | Err(RecvTimeoutError::Disconnected) => return self.quit(),
                Ok(ev) => {
                    self.handle(ev);
                    pace = FAST;
                }
                Err(RecvTimeoutError::Timeout) => {
                    self.tick();
                    pace = (pace * 2).min(SLOW);
                }
            }
        }
    }

    fn handle(&mut self, ev: Ev) {
        match ev {
            Ev::Eval { tab, js } => self.eval(tab, &js),
            Ev::Js { tab, id, code } => {
                let js = format!("window.__w({},\"dom.js\",[{}],0)", json!(id), json!(code));
                self.scripts.insert(id, code);
                self.eval(tab, &js);
            }
            Ev::Look { tab, start, reply } => {
                let _ = reply.try_send(self.look(tab, start));
            }
            Ev::Load { tab, url } => self.load(tab, &url),
            Ev::Hist { tab, kind } => {
                let js = match kind {
                    Hist::Back => "history.back()",
                    Hist::Forward => "history.forward()",
                    Hist::Reload => "location.reload()",
                    // Safari's own reload keeps the scripts, so each file is fetched anew first.
                    Hist::Fresh => {
                        "Promise.all([location.href, ...performance.getEntriesByType('resource').map((e) => e.name)]\
                         .map((u) => fetch(u, { cache: 'reload' }).catch(() => 0))).then(() => location.reload())"
                    }
                };
                self.eval(tab, js);
                self.loads(tab);
            }
            Ev::NewTab { id, reply } => {
                let _ = reply.try_send(self.new_tab(id));
            }
            Ev::Close { tab } => self.close(tab),
            Ev::Size { tab, w, h } => {
                let _ = self.resize(tab, w, h);
            }
            Ev::Picture { tab, id, area } => {
                let taken = self.picture(tab, area).map(Value::String);
                self.b.fulfil(&id, taken);
            }
            Ev::Dialog { tab, id, .. } => {
                let closed = self.at(tab, "hush", json!({})).map(|_| Value::Null);
                self.shuts(tab);
                self.b.clear_dialog(tab);
                self.b.fulfil(&id, closed);
            }
            Ev::Show(tab, front) => {
                let Some(tab) = tab.or_else(|| self.b.target().map(|t| t.id)) else { return };
                let _ = self.at(tab, "front", json!({}));
                if front {
                    let _ = self.at(tab, "show", json!({}));
                }
            }
            Ev::Cdp { id, .. } => self.b.fulfil(&id, Err("Safari has no debugger for Wisply".into())),
            Ev::Script { id, .. } | Ev::Frame { id, .. } => {
                self.b.fulfil(&id, Err("Safari lets Wisply into the page itself only".into()));
            }
            Ev::Native { id, .. } => self.b.fulfil(&id, Err(NO_JAR.into())),
            Ev::Warm | Ev::Mute { .. } | Ev::Park { .. } | Ev::Sleep { .. } | Ev::Hide | Ev::Quit => {}
        }
    }

    /// One step in Safari. An `osascript` that hangs or ended is replaced by the next step.
    fn ask(&mut self, step: Value, wait: Duration) -> Result<Value, Fault> {
        let mut osa = match self.osa.take() {
            Some(osa) => osa,
            None => {
                let mut osa = Osa::start().map_err(|_| Fault::Ended)?;
                osa.ask(json!({"c": "keep", "name": "page", "s": PAGE}), STEP_WAIT)?;
                osa.ask(json!({"c": "keep", "name": "driver", "s": crate::safari_driver()}), STEP_WAIT)?;
                osa
            }
        };
        let at = Instant::now();
        let asked: String = if self.trace { step.to_string().chars().take(260).collect() } else { String::new() };
        let told = osa.ask(step, wait);
        if self.trace {
            let said = match &told {
                Ok(v) => v.to_string().chars().take(420).collect(),
                Err(fault) => format!("ERROR {}", fault.words()),
            };
            eprintln!("safari {} ms {asked} => {said}", at.elapsed().as_millis());
        }
        if !matches!(&told, Err(Fault::Stuck | Fault::Ended)) {
            self.osa = Some(osa);
        }
        told
    }

    /// A step that belongs to one tab. When the tab is not where it was, it is looked for once.
    fn at(&mut self, id: u32, step: &str, more: Value) -> Result<Value, String> {
        for again in [false, true] {
            let Some(page) = self.pages.get(&id) else { return Err(TAB_GONE.into()) };
            let mut ask = more.clone();
            ask["c"] = json!(step);
            ask["w"] = json!(page.place.window);
            ask["i"] = json!(page.place.at);
            match self.ask(ask, STEP_WAIT) {
                Err(fault) if fault.moved() && !again => self.sync(None)?,
                told => return told.map_err(|fault| fault.words()),
            }
        }
        Err(TAB_GONE.into())
    }

    /// Whether Safari runs. It is started only for a page that shall open, and stays behind what the user has in front.
    fn up(&mut self, start: bool) -> Result<bool, String> {
        let runs = |me: &mut Self| match me.ask(json!({"c": "up"}), STEP_WAIT) {
            Ok(up) => Ok(up == json!(true)),
            Err(fault) => Err(fault.words()),
        };
        if runs(self)? {
            return Ok(true);
        }
        if !start {
            return Ok(false);
        }
        let _ = Command::new("/usr/bin/open").args(["-g", "-a", "Safari"]).status();
        let end = Instant::now() + START_WAIT;
        while Instant::now() < end {
            thread::sleep(Duration::from_millis(150));
            if runs(self)? {
                // It is there before it can open a window.
                thread::sleep(Duration::from_millis(700));
                return Ok(true);
            }
        }
        Err(NO_START.into())
    }

    fn look(&mut self, tab: Option<u32>, start: bool) -> Result<(), String> {
        if !self.up(start)? {
            for id in std::mem::take(&mut self.pages).into_keys() {
                self.b.lost(id);
            }
            self.window = None;
            return Ok(());
        }
        let mut at = tab.filter(|id| self.pages.contains_key(id));
        if at.is_none() || self.listed.is_none_or(|when| when.elapsed() > LISTED) {
            self.sync(None)?;
            at = tab.filter(|id| self.pages.contains_key(id));
        }
        let Some(id) = at else { return Ok(()) };
        self.show_in_window(id);
        let seen = self.run(id, "");
        // A page that cannot be read is no reason not to open another one in its tab, and `dialog` answers what it asks.
        if start || self.asks(id) { Ok(()) } else { seen }
    }

    /// Safari lets a page behind others sleep. In Wisply's own window the tab at work is the one in front.
    fn show_in_window(&mut self, id: u32) {
        let Some(window) = self.window else { return };
        if self.pages.get(&id).is_some_and(|p| p.place.window == window && !p.current)
            && self.at(id, "front", json!({})).is_ok()
        {
            for (other, page) in self.pages.iter_mut().filter(|(_, p)| p.place.window == window) {
                page.current = *other == id;
            }
        }
    }

    /// Takes in which tabs are open now. A new one belongs to `from` when that tab just did something, else to the user.
    fn sync(&mut self, from: Option<u32>) -> Result<(), String> {
        let told = self.ask(json!({"c": "list"}), FIRST_WAIT).map_err(|fault| match fault {
            Fault::Stuck if !self.met => ASKING.into(),
            other => other.words(),
        })?;
        self.met = true;
        self.listed = Some(Instant::now());
        let own = self.window;
        self.tabs.clear();
        self.windows = told["windows"].as_u64().unwrap_or(0);
        let (mut now, mut front) = (Vec::new(), true);
        for w in told["list"].as_array().into_iter().flatten() {
            let window = w["id"].as_i64().unwrap_or(0);
            let tabs = w["tabs"].as_array().map(Vec::as_slice).unwrap_or_default();
            self.tabs.insert(window, tabs.len() as u64);
            for (at, tab) in tabs.iter().enumerate() {
                let current = w["at"].as_u64() == Some(at as u64);
                let place = Place { window, at, url: tidy(tab[0].as_str().unwrap_or("")) };
                now.push((place, text(&tab[1]), current, current && front && Some(window) != own));
            }
            front &= Some(window) == own;
        }
        self.window = own.filter(|w| self.tabs.contains_key(w));
        let known: Vec<(u32, Place)> = self.pages.iter().map(|(id, p)| (*id, p.place.clone())).collect();
        let places: Vec<Place> = now.iter().map(|(place, ..)| place.clone()).collect();
        let found = moved::find(&known, &places);
        for (id, _) in known.iter().filter(|(id, _)| !found.iter().any(|(k, _)| k == id)) {
            self.pages.remove(id);
            self.b.lost(*id);
        }
        for (at, (place, title, current, front)) in now.into_iter().enumerate() {
            let id = match found.iter().find(|(_, hit)| *hit == at) {
                Some((id, _)) => *id,
                None => self.adopt(from, &place),
            };
            let page = self.pages.entry(id).or_default();
            if let Some(tab) = self.b.tab(id) {
                tab.front.store(front, SeqCst);
                if page.doc == 0.0 || page.place.url != place.url {
                    *lock(&tab.url) = place.url.clone();
                    *lock(&tab.title) = title;
                }
            }
            page.place = place;
            page.current = current;
        }
        Ok(())
    }

    /// A tab Wisply did not open. A page at work opened it, or the user did, who keeps what is theirs.
    fn adopt(&mut self, from: Option<u32>, place: &Place) -> u32 {
        let lone = self.tabs.get(&place.window) == Some(&1) && self.acted.is_some_and(|at| at.elapsed() < ACTED);
        let page = place.url == BLANK || place.url.starts_with("http");
        let from = from.filter(|_| Some(place.window) == self.window || (lone && page));
        let Some(src) = from.and_then(|id| self.b.tab(id)) else { return self.b.adopt(None, true).id };
        let group = lock(&src.group).clone();
        let tab = self.b.adopt(group, false);
        *lock(&tab.url) = place.url.clone();
        self.pages.insert(tab.id, Page { loading: Some(Instant::now()), ..Page::default() });
        crate::cmds::popped(&self.b, &src, &tab);
        tab.id
    }

    fn new_tab(&mut self, id: u32) -> Result<(), String> {
        self.up(true)?;
        let beside = self.window.filter(|w| self.shut.is_none_or(|(_, shut, at)| shut != *w || at.elapsed() > SHUT));
        let beside = beside.and_then(|w| self.ask(json!({"c": "tab", "w": w}), STEP_WAIT).ok());
        let made = match beside {
            Some(made) => made,
            None => self.new_window(BLANK)?,
        };
        let (window, at) = (made["w"].as_i64().unwrap_or(0), made["i"].as_u64().unwrap_or(0) as usize);
        self.window = Some(window);
        self.tabs.insert(window, at as u64 + 1);
        let place = Place { window, at, url: BLANK.into() };
        self.pages.insert(id, Page { current: at == 0, place, ..Page::default() });
        self.show_in_window(id);
        if let Err(why) = self.run(id, "") {
            self.close(id);
            return Err(why);
        }
        if self.pages.get(&id).is_some_and(|p| !p.done) {
            self.b.on_load(id, false, BLANK.into());
        }
        Ok(())
    }

    fn new_window(&mut self, url: &str) -> Result<Value, String> {
        self.windows += 1;
        let step = json!({"c": "window", "w": crate::SIZE.0, "h": crate::SIZE.1, "u": url});
        self.ask(step, STEP_WAIT).map_err(|fault| fault.words())
    }

    /// Notes that a dialog of this tab was closed from outside.
    fn shuts(&mut self, id: u32) {
        if let Some(page) = self.pages.get(&id) {
            self.shut = Some((id, page.place.window, Instant::now()));
        }
    }

    /// The tab goes on in a new window, where Safari loads at once.
    fn afresh(&mut self, id: u32, url: &str) -> Result<Value, String> {
        self.shuts(id);
        self.close(id);
        let made = self.new_window(url).inspect_err(|_| self.b.lost(id))?;
        let window = made["w"].as_i64().unwrap_or(0);
        self.window = Some(window);
        self.tabs.insert(window, 1);
        self.shut = self.shut.map(|(_, old, at)| (0, old, at));
        let place = Place { window, at: 0, url: tidy(url) };
        self.pages.insert(id, Page { current: true, place, ..Page::default() });
        Ok(made)
    }

    fn close(&mut self, id: u32) {
        let _ = self.at(id, "close", json!({}));
        let Some(gone) = self.pages.remove(&id).map(|p| p.place) else { return };
        for page in self.pages.values_mut().filter(|p| p.place.window == gone.window && p.place.at > gone.at) {
            page.place.at -= 1;
        }
        let left = self.tabs.remove(&gone.window).map_or(0, |n| n.saturating_sub(1));
        if left > 0 {
            self.tabs.insert(gone.window, left);
        } else {
            self.windows = self.windows.saturating_sub(1);
            self.window = self.window.filter(|w| *w != gone.window);
        }
    }

    /// Wisply takes its tabs with it. One that was kept stays.
    fn quit(mut self) {
        let ours: Vec<u32> = self.b.tabs().iter().filter(|t| lock(&t.group).is_some()).map(|t| t.id).collect();
        if !ours.is_empty() && self.up(false) == Ok(true) && self.sync(None).is_ok() {
            for id in ours.into_iter().rev() {
                self.close(id);
            }
        }
    }

    fn loads(&mut self, id: u32) {
        if let Some(page) = self.pages.get_mut(&id) {
            page.loading = Some(Instant::now());
            page.from = page.doc;
        }
    }

    fn load(&mut self, id: u32, url: &str) {
        self.b.on_load(id, true, url.to_string());
        self.acted = Some(Instant::now());
        let shut = self.asks(id) || self.shut.is_some_and(|(tab, _, at)| tab == id && at.elapsed() < SHUT);
        let ours = self.b.tab(id).is_some_and(|t| !t.theirs.load(SeqCst));
        let led = if shut && ours { self.afresh(id, url) } else { self.at(id, "load", json!({"u": url})) };
        match led {
            Ok(_) => {
                self.b.clear_dialog(id);
                self.loads(id);
            }
            Err(why) => {
                self.b.note(format!("t{id}: {why}"));
                self.b.on_load(id, false, FAILED.into());
            }
        }
    }

    fn tick(&mut self) {
        let mut tabs = self.b.asked();
        tabs.extend(self.pages.iter().filter(|(_, p)| p.loads()).map(|(id, _)| *id));
        if tabs.is_empty() && self.looked.elapsed() > CALM {
            tabs.extend(self.b.target().map(|t| t.id));
        }
        if self.recorded.elapsed() > RECORDED {
            self.recorded = Instant::now();
            tabs.extend(lock(&self.b.rec).tabs.iter());
        }
        tabs.retain(|id| self.pages.contains_key(id) && !self.asks(*id));
        tabs.sort_unstable();
        tabs.dedup();
        for id in tabs {
            self.eval(id, "");
        }
    }

    fn eval(&mut self, id: u32, js: &str) {
        self.looked = Instant::now();
        if !js.is_empty() {
            self.acted = Some(self.looked);
        }
        if let Err(why) = self.run(id, js) {
            self.b.fail_tab(id, &why);
        }
        for (id, call, code) in std::mem::take(&mut self.refused) {
            self.as_script(id, &call, &code);
        }
    }

    /// The page forbids `eval`. A script that comes from Safari itself still runs there, once it is known where its last
    /// statement begins.
    fn as_script(&mut self, id: u32, call: &str, code: &str) {
        let body = match self.ask(json!({"c": "body", "s": code}), STEP_WAIT) {
            Ok(body) => text(&body),
            Err(Fault::Said(said, _)) => return self.b.fulfil(call, Err(format!("js: {said}"))),
            Err(fault) => return self.b.fulfil(call, Err(fault.words())),
        };
        let (call, code) = (json!(call), json!(code));
        let js = format!("window.__w({call},\"dom.told\",[(async()=>{{{body}\n}})(),{code}],0)");
        if let Err(why) = self.run(id, &js) {
            self.b.fail_tab(id, &why);
        }
    }

    /// Runs `js` in a tab and takes in what the page has to say. Without `js` it only looks.
    fn run(&mut self, id: u32, js: &str) -> Result<(), String> {
        let mut way = Way::default();
        for _ in 0..ROUNDS {
            if self.step(id, js, &mut way)? {
                return Ok(());
            }
        }
        Err(RESTLESS.into())
    }

    /// One try of `run`. The page scripts go in first where they are missing, but into a tab of the user only when a
    /// command needs them there.
    fn step(&mut self, id: u32, js: &str, way: &mut Way) -> Result<bool, String> {
        let Some(page) = self.pages.get(&id) else { return Err(TAB_GONE.into()) };
        let (window, old) = (page.place.window, page.doc);
        let (going, known, asks) = (page.on_the_way(), page.done, self.asks(id));
        let wait = match (asks, going) {
            (true, _) => ASKED_WAIT,
            (_, true) => LOADING_WAIT,
            _ => SCRIPT_WAIT,
        };
        // An answer that got lost may mean that the script ran and led to another page: then it must not run again.
        let unsure = way.lost % 2 == 1;
        let send = if unsure { "" } else { js };
        let busy = self.b.busy.load(SeqCst) > 0;
        let count = busy && self.counted.elapsed() > COUNTED;
        if count {
            self.counted = Instant::now();
        }
        let ask = json!({"c": "js", "w": window, "i": page.place.at, "t": format!("t{id}"), "s": send,
                         "driver": way.driver, "count": count, "busy": busy});
        let told = match self.ask(ask, wait) {
            Ok(told) => told,
            Err(Fault::Stuck) => return Err(self.held(id)),
            Err(fault) if fault.moved() => return self.sync(None).map(|()| false),
            Err(fault) => return Err(fault.words()),
        };
        let Some(mut heard) = told["said"].as_str().and_then(|s| serde_json::from_str::<Value>(s).ok()) else {
            way.lost += 1;
            thread::sleep(Duration::from_millis(40));
            return if way.lost > 4 { Err(NO_SCRIPT.into()) } else { Ok(false) };
        };
        if asks {
            self.b.clear_dialog(id);
        }
        let state = heard["state"].take();
        let name = state["tab"].as_str().unwrap_or("");
        if !name.is_empty() && name != format!("t{id}") {
            return self.sync(None).map(|()| false);
        }
        // A new window begins empty. That is not the page it is led to.
        let empty = |p: &Page| p.doc == 0.0 && p.loads() && p.place.url != BLANK;
        if js.is_empty() && state["url"] == json!(BLANK) && self.pages.get(&id).is_some_and(empty) {
            return Ok(true);
        }
        // Another page without a name where Wisply led nobody: the user may have moved the tabs.
        if name.is_empty() && known && !going && number(&state["doc"]) != old && !way.listed {
            way.listed = true;
            self.sync(None)?;
            return Ok(false);
        }
        // A tab the page opened is known before the command that did it has its answer.
        let counted = self.count(id, window, &told);
        self.saw(id, &heard["said"], &state, send, way.driver);
        counted?;
        if unsure {
            way.lost += 1;
            return Ok(self.pages.get(&id).is_none_or(|p| p.doc != old));
        }
        let theirs = self.b.tab(id).is_some_and(|t| t.theirs.load(SeqCst));
        if state["driver"] == json!(true) || (theirs && js.is_empty()) {
            return Ok(true);
        }
        if way.driver {
            return Err(NO_SCRIPT.into());
        }
        way.driver = true;
        Ok(false)
    }

    /// Another number of tabs or windows than before: the page may have opened one.
    fn count(&mut self, id: u32, window: i64, told: &Value) -> Result<(), String> {
        let (Some(tabs), Some(windows)) = (told["tabs"].as_u64(), told["windows"].as_u64()) else { return Ok(()) };
        if self.tabs.get(&window) == Some(&tabs) && self.windows == windows {
            return Ok(());
        }
        self.b.opening.fetch_add(1, SeqCst);
        let done = self.sync(Some(id));
        self.b.opening.fetch_sub(1, SeqCst);
        done
    }

    /// `state` is the page as it is now, `said` what it had to say since the last look.
    fn saw(&mut self, id: u32, said: &Value, state: &Value, js: &str, driver: bool) {
        let url = tidy(state["url"].as_str().unwrap_or(""));
        let Some(page) = self.pages.get_mut(&id) else { return };
        let fresh = page.doc != number(&state["doc"]);
        if fresh {
            *page = Page {
                place: page.place.clone(),
                current: page.current,
                loading: page.loading,
                from: page.from,
                ..Page::default()
            };
            page.doc = number(&state["doc"]);
            self.b.on_commit(id, js);
        }
        for (to, from) in page.size.iter_mut().zip(state["size"].as_array().into_iter().flatten()) {
            *to = number(from);
        }
        if number(&state["left"]) > page.left {
            page.left = number(&state["left"]);
            page.loading = Some(Instant::now());
            page.from = page.doc;
            self.b.on_load(id, true, url.clone());
        }
        if let Some(tab) = self.b.tab(id) {
            *lock(&tab.url) = url.clone();
            *lock(&tab.title) = text(&state["title"]);
        }
        for msg in said.as_array().into_iter().flatten().filter_map(Value::as_object) {
            self.heard(id, msg.clone());
        }
        // A page that comes back as it was left has its scripts, and nothing in it says again that it is there.
        if fresh && !driver && state["driver"] == json!(true) {
            self.b.on_ipc(id, &json!({"ev": "dcl", "url": url, "title": state["title"]}).to_string());
        }
        let Some(page) = self.pages.get_mut(&id) else { return };
        if state["ready"] == json!("complete") && !page.done {
            page.done = true;
            page.loading = page.loading.filter(|_| !fresh);
            self.b.on_load(id, false, url);
        }
    }

    fn heard(&mut self, id: u32, msg: Map<String, Value>) {
        let ev = msg.get("ev").and_then(Value::as_str);
        // A new document is known by its own start already.
        if ev == Some("commit") {
            return;
        }
        if ev == Some("spa")
            && let Some(page) = self.pages.get_mut(&id)
        {
            page.loading = None;
        }
        if let Some(call) = msg.get("w").and_then(Value::as_str)
            && let Some(code) = self.scripts.remove(call)
            && msg.get("error").and_then(Value::as_str).is_some_and(refuses)
        {
            return self.refused.push((id, call.to_string(), code));
        }
        self.b.on_msg(id, msg);
    }

    /// Whether the page shows a dialog that waits for `wisply dialog`.
    fn asks(&self, id: u32) -> bool {
        self.b.tab(id).is_some_and(|t| t.dialog_line().is_some())
    }

    /// The page gave no answer in time. While it loads only a dialog of its own holds it that long.
    fn held(&mut self, id: u32) -> String {
        if self.asks(id) || self.pages.get(&id).is_some_and(Page::on_the_way) {
            if !self.asks(id) {
                self.b.on_dialog(id, "dialog", "the page asks something while it loads".into());
            }
            return self.b.tab(id).and_then(|t| t.dialog_line()).unwrap_or_default();
        }
        Fault::Stuck.words()
    }

    fn resize(&mut self, id: u32, w: f64, h: f64) -> Result<(), String> {
        self.run(id, "")?;
        let Some([inner_w, inner_h, ..]) = self.pages.get(&id).map(|p| p.size) else { return Err(TAB_GONE.into()) };
        let now = self.at(id, "bounds", json!({}))?;
        let (wide, high) = (number(&now["width"]) + w - inner_w, number(&now["height"]) + h - inner_h);
        let to = json!({"x": now["x"], "y": now["y"], "width": wide, "height": high});
        self.at(id, "bounds", json!({"to": to})).map(|_| ())
    }

    fn picture(&mut self, id: u32, area: Option<Area>) -> Result<String, String> {
        self.show_in_window(id);
        self.run(id, "")?;
        let Some(page) = self.pages.get(&id) else { return Err(TAB_GONE.into()) };
        if !page.current {
            return Err(BEHIND.into());
        }
        let dir = self.b.home.join("browser");
        let (whole, part) = (dir.join("safari.png"), dir.join("safari.jpg"));
        let mut shoot = Command::new("/usr/sbin/screencapture");
        shoot.args(["-x", "-o", &format!("-l{}", page.place.window)]).arg(&whole);
        let quiet = |cmd: &mut Command| cmd.stdout(Stdio::null()).stderr(Stdio::null()).status();
        let _ = quiet(&mut shoot);
        let wide = fs::read(&whole).ok().as_deref().and_then(png_width).ok_or(NO_PICTURE)?;
        let [x, y, w, h] = cut(page.size, wide, area).map(|v| v.to_string());
        let mut trim = Command::new("/usr/bin/sips");
        trim.args(["-c", &h, &w, "--cropOffset", &y, &x, "-s", "format", "jpeg", "-s", "formatOptions", "80"]);
        let _ = quiet(trim.arg(&whole).arg("--out").arg(&part));
        let jpeg = fs::read(&part);
        let _ = fs::remove_file(&whole);
        let _ = fs::remove_file(&part);
        jpeg.map(|jpeg| BASE64.encode(jpeg)).map_err(|e| format!("no picture of the page: {e}"))
    }
}
