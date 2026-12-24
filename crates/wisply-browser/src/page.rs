use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{self, Receiver, SyncSender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use wisply_proto::Link;

pub const LOAD_MS: u64 = 20_000;
pub const LOADING_WAIT_MS: u64 = 8_000;
pub const CALL_MS: u64 = 15_000;
const WARM_AFTER: Duration = Duration::from_millis(250);
/// The first time macOS asks the user whether Wisply may use Safari, and Safari may have to start.
#[cfg(target_os = "macos")]
const LOOK_WAIT: Duration = Duration::from_secs(100);
const REST_AT: &[u64] = &[10, 25, 40, 70];
const IN_USE: Duration = Duration::from_secs(30);
const LEFT_ALONE: Duration = Duration::from_secs(600);
const SLEEP_AT: Duration = Duration::from_secs(180);
const SHUT_KEPT: usize = 40;
const EARLY: &[&str] = &[
    "snap",
    "diff",
    "act.text",
    "act.visibleText",
    "act.table",
    "act.peek",
    "act.settle",
    "fmt.opened",
    "fmt.moved",
    "fmt.snap",
    "fmt.text",
    "fmt.navTail",
    "fmt.here",
];
pub const NAVIGATED: &str = "__nav";
#[cfg(not(windows))]
pub const NO_FRAME: &str = "__noframe";
const MISSING: &str = "__missing";
pub const GONE: &str = "page navigated during the command -> try: wisply snap";
pub const TAB_GONE: &str = "tab is gone -> try: wisply tabs";
pub const SAFARI: &str = "safari";

pub enum Hist {
    Back,
    Forward,
    Reload,
    /// A reload that takes nothing from the cache.
    Fresh,
}

/// The side that owns the pages: the event loop of the own windows, or the user's Safari.
pub type Sink = Arc<dyn Fn(Ev) -> bool + Send + Sync>;

pub enum Ev {
    Eval {
        tab: u32,
        js: String,
    },
    /// The caller's own code. Safari takes it as a script, so a page that forbids `eval` runs it too.
    #[cfg(target_os = "macos")]
    Js {
        tab: u32,
        id: String,
        code: String,
    },
    /// Reads anew which tabs are open in Safari and what is in `tab`: the user may have changed both.
    #[cfg(target_os = "macos")]
    Look {
        tab: Option<u32>,
        start: bool,
        reply: SyncSender<Result<(), String>>,
    },
    Load {
        tab: u32,
        url: String,
    },
    Hist {
        tab: u32,
        kind: Hist,
    },
    Cdp {
        tab: u32,
        id: String,
        session: Option<String>,
        method: String,
        params: String,
    },
    Dialog {
        tab: u32,
        id: String,
        accept: bool,
        text: Option<String>,
    },
    Mute {
        tab: u32,
        on: bool,
    },
    NewTab {
        id: u32,
        reply: SyncSender<Result<(), String>>,
    },
    Warm,
    Close {
        tab: u32,
    },
    Sleep {
        tab: u32,
    },
    Park {
        tab: u32,
        on: bool,
    },
    #[cfg(not(windows))]
    Size {
        tab: u32,
        w: f64,
        h: f64,
    },
    /// Code that runs from outside the page, past its policy.
    #[cfg(not(windows))]
    Script {
        tab: u32,
        id: String,
        body: String,
    },
    #[cfg(not(windows))]
    Picture {
        tab: u32,
        id: String,
        area: Option<crate::picture::Area>,
    },
    /// Work for a frame that is waiting for some (`webframes`).
    #[cfg(not(windows))]
    Frame {
        tab: u32,
        id: String,
        frame: String,
        cmd: String,
    },
    #[cfg(not(windows))]
    Native {
        tab: u32,
        id: String,
        job: crate::tools::Job,
    },
    #[cfg(windows)]
    Cookies(Vec<Value>),
    Show(Option<u32>, bool),
    Hide,
    Quit,
}

pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// A frame that lives in a process of its own, reached through its own
/// debugger session.
#[derive(Clone)]
pub struct Session {
    pub id: String,
    pub target: String,
    pub parent: Option<String>,
}

#[derive(Default)]
pub struct Rec {
    pub on: bool,
    pub tabs: Vec<u32>,
    pub steps: Vec<Value>,
    pub hid: bool,
}

#[derive(Default)]
pub struct Tab {
    pub id: u32,
    pub url: Mutex<String>,
    pub title: Mutex<String>,
    pub group: Mutex<Option<String>>,
    pub seen: Mutex<Option<String>>,
    pub full: AtomicBool,
    pub site: Mutex<String>,
    pub asleep: AtomicBool,
    pub acted: AtomicBool,
    slept: Mutex<Option<String>>,
    turn: Mutex<()>,
    /// Made ahead of time and not handed out yet: no command sees it.
    pub spare: AtomicBool,
    /// Opened by the user in their own Safari: listed, and only used when a command names it.
    pub theirs: AtomicBool,
    /// The tab the user has in front, where the browser is theirs.
    pub front: AtomicBool,
    pub dialog: Mutex<Option<(String, String)>>,
    pub attached: AtomicBool,
    pub sessions: Mutex<Vec<Session>>,
    /// What the page drags, told by the debugger while drags are caught.
    pub drag: Mutex<Option<Value>>,
    pub frames: Mutex<Vec<String>>,
    /// The frames of the page that have reported in (WebKit).
    #[cfg(not(windows))]
    pub children: Mutex<Vec<String>>,
    rests: AtomicU32,
    used: Mutex<Option<Instant>>,
    starts: AtomicU64,
    commits: AtomicU64,
    dcls: AtomicU64,
    dones: AtomicU64,
    spas: AtomicU64,
}

impl Tab {
    pub fn name(&self) -> String {
        format!("t{}", self.id)
    }

    pub fn url(&self) -> String {
        lock(&self.url).clone()
    }

    pub fn title(&self) -> String {
        lock(&self.title).clone()
    }

    pub fn dialog_line(&self) -> Option<String> {
        let open = lock(&self.dialog);
        let (kind, said) = open.as_ref()?;
        Some(format!("dialog open: {kind} \"{}\"", said.chars().take(80).collect::<String>()))
    }

    fn forget(&self) {
        self.asleep.store(false, SeqCst);
        self.attached.store(false, SeqCst);
        self.rests.store(0, SeqCst);
        lock(&self.sessions).clear();
        lock(&self.frames).clear();
        lock(&self.drag).take();
        #[cfg(not(windows))]
        lock(&self.children).clear();
    }

    pub fn loaded_once(&self) -> bool {
        self.dcls.load(SeqCst) > 0 || self.dones.load(SeqCst) > 0
    }

    pub fn watch(self: &Arc<Tab>) -> Watch {
        Watch {
            tab: Arc::clone(self),
            starts: self.starts.load(SeqCst),
            commits: self.commits.load(SeqCst),
            dcls: self.dcls.load(SeqCst),
            dones: self.dones.load(SeqCst),
            spas: self.spas.load(SeqCst),
        }
    }
}

pub struct Watch {
    tab: Arc<Tab>,
    starts: u64,
    commits: u64,
    dcls: u64,
    dones: u64,
    spas: u64,
}

#[derive(Clone, Copy, Default)]
pub struct Nav {
    pub started: bool,
    pub dcl: bool,
    pub spa: bool,
}

impl Watch {
    fn committed(&self) -> bool {
        self.tab.commits.load(SeqCst) > self.commits
    }

    fn held(&self) -> bool {
        lock(&self.tab.dialog).is_some()
    }

    fn now(&self, since_start: Option<Duration>) -> Nav {
        let started = self.tab.starts.load(SeqCst) > self.starts || self.committed();
        let late_done = since_start.is_some_and(|d| d > Duration::from_millis(300))
            && !self.committed()
            && self.tab.dones.load(SeqCst) > self.dones;
        Nav {
            started,
            dcl: self.tab.dcls.load(SeqCst) > self.dcls || late_done,
            spa: self.tab.spas.load(SeqCst) > self.spas,
        }
    }

    pub fn wait(&self, start_ms: u64, load_ms: u64, committed_ms: Option<u64>) -> Nav {
        let t0 = Instant::now();
        let mut st = self.now(None);
        while !st.started && !st.dcl && !st.spa && !self.held() && t0.elapsed() < Duration::from_millis(start_ms) {
            thread::sleep(Duration::from_millis(10));
            st = self.now(None);
        }
        if st.started && !st.dcl {
            let t1 = Instant::now();
            loop {
                st = self.now(Some(t1.elapsed()));
                let same_page = st.spa && !self.committed() && t1.elapsed() > Duration::from_millis(150);
                let enough =
                    committed_ms.is_some_and(|ms| self.committed() && t0.elapsed() >= Duration::from_millis(ms));
                if st.dcl || same_page || enough || self.held() || t1.elapsed() >= Duration::from_millis(load_ms) {
                    break;
                }
                thread::sleep(Duration::from_millis(15));
            }
        }
        st
    }
}

#[derive(Default)]
pub struct Cfg {
    pub blocklist: Vec<String>,
    pub risk: Vec<String>,
    pub tabs: usize,
}

struct Seat {
    id: u32,
    group: Option<String>,
    idle: Option<Duration>,
    held: bool,
}

fn over(seats: &[Seat], max: usize) -> Vec<u32> {
    if max == 0 {
        return Vec::new();
    }
    let newest = |s: &Seat| seats.iter().filter(|o| o.group == s.group).filter_map(|o| o.idle).min();
    let mut free: Vec<(Duration, u32)> = seats
        .iter()
        .filter(|s| !s.held && s.group.is_some())
        .filter_map(|s| {
            let after = if s.idle == newest(s) { LEFT_ALONE } else { IN_USE };
            s.idle.filter(|idle| *idle >= after).map(|idle| (idle, s.id))
        })
        .collect();
    free.sort_unstable_by_key(|seat| Reverse(*seat));
    free.into_iter().map(|(_, id)| id).take(seats.len().saturating_sub(max)).collect()
}

type Answer = Result<Value, String>;

pub struct Waiter {
    rx: Receiver<Answer>,
    id: String,
    tab: Option<Arc<Tab>>,
}

pub struct Browser {
    pub home: PathBuf,
    sink: Sink,
    pending: Mutex<HashMap<String, (u32, SyncSender<Answer>)>>,
    tabs: Mutex<BTreeMap<u32, Arc<Tab>>>,
    target: Mutex<Option<u32>>,
    next_tab: AtomicU32,
    seq: AtomicU64,
    salt: String,
    link: Mutex<Option<Arc<Link>>>,
    out: Mutex<()>,
    park: Mutex<()>,
    pub cfg: Mutex<Cfg>,
    pub abort: Mutex<Option<Instant>>,
    pub shown: AtomicBool,
    pub lean: AtomicBool,
    pub busy: AtomicU32,
    pub last: Mutex<Instant>,
    pub downloads: Mutex<Vec<String>>,
    pub rec: Mutex<Rec>,
    shut: Mutex<VecDeque<(u32, String)>>,
    pub opening: AtomicU32,
    pub fetching: AtomicI32,
    pub use_cdp: bool,
    pub brand: &'static str,
    pub version: String,
}

impl Browser {
    pub fn new(home: PathBuf, sink: Sink, salt: String) -> Browser {
        Browser {
            home,
            sink,
            pending: Mutex::default(),
            tabs: Mutex::default(),
            target: Mutex::default(),
            next_tab: AtomicU32::new(1),
            seq: AtomicU64::new(1),
            salt,
            link: Mutex::default(),
            out: Mutex::default(),
            park: Mutex::default(),
            cfg: Mutex::default(),
            abort: Mutex::default(),
            shown: AtomicBool::new(false),
            lean: AtomicBool::new(true),
            busy: AtomicU32::new(0),
            last: Mutex::new(Instant::now()),
            downloads: Mutex::default(),
            rec: Mutex::default(),
            shut: Mutex::default(),
            opening: AtomicU32::new(0),
            fetching: AtomicI32::new(0),
            use_cdp: cfg!(windows) && std::env::var_os("WISPLY_BROWSER_DOM").is_none(),
            brand: "wisply",
            version: String::new(),
        }
    }

    /// The pages are in the user's own Safari, not in windows of this program.
    pub fn is_safari(&self) -> bool {
        self.brand == SAFARI
    }

    pub fn send(&self, ev: Ev) -> bool {
        if let Ev::Eval { tab, .. } | Ev::Load { tab, .. } | Ev::Hist { tab, .. } | Ev::Cdp { tab, .. } = &ev {
            self.wake(*tab);
        }
        (self.sink)(ev)
    }

    fn wake(&self, id: u32) {
        let Some(tab) = self.tab(id) else { return };
        let _one = lock(&self.park);
        *lock(&tab.used) = Some(Instant::now());
        tab.rests.store(0, SeqCst);
        if tab.asleep.swap(false, SeqCst) {
            (self.sink)(Ev::Park { tab: id, on: false });
        }
    }

    pub fn rest(&self) -> bool {
        self.rest_at(Instant::now())
    }

    fn rest_at(&self, now: Instant) -> bool {
        let tabs = self.tabs();
        if self.shown.load(SeqCst) {
            tabs.iter().for_each(|t| t.acted.store(true, SeqCst));
            return false;
        }
        if self.is_safari() {
            return false;
        }
        let mut rested = false;
        let held = self.held();
        let used = |t: &Tab| *lock(&t.used);
        for tab in &tabs {
            let group = lock(&tab.group).clone();
            let newest = tabs.iter().filter(|t| *lock(&t.group) == group).filter_map(|t| used(t)).max();
            let _one = lock(&self.park);
            if lock(&tab.slept).is_some() {
                continue;
            }
            let Some(at) = used(tab) else { continue };
            let (idle, last) = (now.saturating_duration_since(at), Some(at) == newest);
            if idle >= if last { LEFT_ALONE } else { SLEEP_AT } && !held.contains(&tab.id) && self.sleepy(tab) {
                *lock(&tab.slept) = Some(tab.url());
                tab.forget();
                (self.sink)(Ev::Sleep { tab: tab.id });
                rested = true;
                continue;
            }
            let due = REST_AT.get(tab.rests.load(SeqCst) as usize).copied().filter(|_| !last);
            if due.is_some_and(|after| idle >= Duration::from_secs(after)) {
                tab.rests.fetch_add(1, SeqCst);
                tab.asleep.store(true, SeqCst);
                (self.sink)(Ev::Park { tab: tab.id, on: true });
                rested = true;
            }
        }
        rested
    }

    fn sleepy(&self, tab: &Tab) -> bool {
        let url = tab.url();
        !tab.acted.load(SeqCst)
            && !tab.theirs.load(SeqCst)
            && lock(&tab.group).is_some()
            && self.fetching.load(SeqCst) <= 0
            && (url.starts_with("https://") || url.starts_with("http://"))
    }

    fn held(&self) -> Vec<u32> {
        let mut held = lock(&self.rec).tabs.clone();
        held.extend(lock(&self.pending).values().map(|(tab, _)| *tab));
        held.extend(self.tabs().iter().filter(|t| lock(&t.dialog).is_some()).map(|t| t.id));
        held
    }

    pub fn rouse(&self, tab: &Arc<Tab>, load: bool) -> Result<(), String> {
        let _turn = lock(&tab.turn);
        let url = {
            let _one = lock(&self.park);
            *lock(&tab.used) = Some(Instant::now());
            lock(&tab.slept).clone()
        };
        let Some(url) = url else { return Ok(()) };
        let fresh = tab.watch();
        self.make(tab.id)?;
        *lock(&tab.slept) = None;
        fresh.wait(3000, 3000, None);
        self.focus(tab);
        if !load {
            return Ok(());
        }
        let back = tab.watch();
        self.send(Ev::Load { tab: tab.id, url: url.clone() });
        let st = back.wait(3000, LOAD_MS, Some(LOADING_WAIT_MS));
        if st.started || st.dcl {
            return Ok(());
        }
        *lock(&tab.url) = url.clone();
        Err(format!("{} was asleep and its page did not load again -> try: wisply open {url}", tab.name()))
    }

    pub fn focus(&self, tab: &Tab) {
        if self.use_cdp {
            let _ = self.cdp(tab, "Emulation.setFocusEmulationEnabled", json!({"enabled": true}));
        }
    }

    pub fn fit(&self) -> bool {
        let max = lock(&self.cfg).tabs;
        if max == 0 || self.shown.load(SeqCst) {
            return false;
        }
        let held = self.held();
        let seats: Vec<Seat> = self
            .tabs()
            .iter()
            .filter(|t| !t.theirs.load(SeqCst))
            .map(|t| Seat {
                id: t.id,
                group: lock(&t.group).clone(),
                idle: lock(&t.used).map(|at| at.elapsed()),
                held: self.is_target(t.id) || held.contains(&t.id),
            })
            .collect();
        let over = over(&seats, max);
        for id in &over {
            if let Some(url) = self.tab(*id).map(|t| t.url()) {
                let mut shut = lock(&self.shut);
                shut.push_back((*id, url));
                if shut.len() > SHUT_KEPT {
                    shut.pop_front();
                }
            }
            self.close_tab(*id);
        }
        !over.is_empty()
    }

    pub fn shut_url(&self, id: u32) -> Option<String> {
        lock(&self.shut).iter().find(|(tab, _)| *tab == id).map(|(_, url)| url.clone())
    }

    pub fn set_link(&self, link: Arc<Link>) {
        *lock(&self.link) = Some(link);
    }

    pub fn post(&self, msg: &Value) -> bool {
        let Some(link) = lock(&self.link).clone() else { return false };
        let _one = lock(&self.out);
        link.send(msg.to_string().as_bytes()).is_ok()
    }

    pub fn note(&self, text: String) {
        self.post(&json!({"event": "note", "text": text}));
    }

    pub fn aborted(&self) -> bool {
        lock(&self.abort).is_some_and(|t| t.elapsed() < Duration::from_millis(800))
    }

    pub fn tab(&self, id: u32) -> Option<Arc<Tab>> {
        lock(&self.tabs).get(&id).cloned()
    }

    pub fn tabs(&self) -> Vec<Arc<Tab>> {
        lock(&self.tabs).values().filter(|t| !t.spare.load(SeqCst)).cloned().collect()
    }

    fn take_spare(&self) -> Option<Arc<Tab>> {
        let ready = lock(&self.tabs).values().find(|t| t.spare.load(SeqCst)).cloned();
        ready.filter(|t| t.spare.swap(false, SeqCst))
    }

    /// The record of the next tab, made before anyone asks for it. `None` when
    /// one is already waiting.
    pub fn spare_tab(&self) -> Option<u32> {
        let mut tabs = lock(&self.tabs);
        if tabs.values().any(|t| t.spare.load(SeqCst)) {
            return None;
        }
        let id = self.next_tab.fetch_add(1, SeqCst);
        tabs.insert(id, Arc::new(Tab { id, spare: AtomicBool::new(true), ..Tab::default() }));
        Some(id)
    }

    pub fn drop_tab(&self, id: u32) {
        lock(&self.tabs).remove(&id);
    }

    /// Asks for the next spare a moment later, so it does not compete with the
    /// page that is loading right now.
    fn warm(&self) {
        if self.is_safari() {
            return;
        }
        let sink = Arc::clone(&self.sink);
        thread::spawn(move || {
            thread::sleep(WARM_AFTER);
            sink(Ev::Warm);
        });
    }

    /// The tab a command without one works in. Never one the user opened.
    pub fn last_own(&self) -> Option<Arc<Tab>> {
        self.tabs().into_iter().rfind(|t| !t.theirs.load(SeqCst))
    }

    pub fn target(&self) -> Option<Arc<Tab>> {
        let id = (*lock(&self.target))?;
        self.tab(id)
    }

    pub fn set_target(&self, id: Option<u32>) {
        *lock(&self.target) = id;
    }

    pub fn is_target(&self, id: u32) -> bool {
        *lock(&self.target) == Some(id)
    }

    pub fn new_tab(&self, group: Option<String>) -> Result<Arc<Tab>, String> {
        if let Some(tab) = self.take_spare() {
            *lock(&tab.group) = group;
            if self.shown.load(SeqCst) {
                self.send(Ev::Show(Some(tab.id), false));
            }
            self.warm();
            return Ok(tab);
        }
        let id = self.next_tab.fetch_add(1, SeqCst);
        let tab = Arc::new(Tab { id, group: Mutex::new(group), ..Tab::default() });
        lock(&self.tabs).insert(id, Arc::clone(&tab));
        if let Err(e) = self.make(id) {
            lock(&self.tabs).remove(&id);
            return Err(e);
        }
        self.warm();
        Ok(tab)
    }

    fn make(&self, id: u32) -> Result<(), String> {
        let (tx, rx) = mpsc::sync_channel(1);
        let made = if self.send(Ev::NewTab { id, reply: tx }) {
            rx.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|_| Err("the browser window did not open".into()))
        } else {
            Err("the browser is closing".into())
        };
        made.map_err(|e| format!("could not open a tab: {e}"))
    }

    pub fn close_tab(&self, id: u32) {
        lock(&self.tabs).remove(&id);
        self.fail_tab(id, TAB_GONE);
        self.send(Ev::Close { tab: id });
        let mut target = lock(&self.target);
        if *target == Some(id) {
            *target = self.last_own().map(|t| t.id);
        }
    }

    fn wait_id(&self, tab: u32) -> (String, Receiver<Answer>) {
        let id = format!("{}-{}", self.salt, self.seq.fetch_add(1, SeqCst));
        let (tx, rx) = mpsc::sync_channel(1);
        lock(&self.pending).insert(id.clone(), (tab, tx));
        (id, rx)
    }

    /// Safari tells nothing by itself: before a command it is asked what changed. Only `start` opens it.
    #[cfg(target_os = "macos")]
    pub fn look(&self, tab: Option<u32>, start: bool) -> Result<(), String> {
        let (reply, rx) = mpsc::sync_channel(1);
        if !self.send(Ev::Look { tab, start, reply }) {
            return Err("the browser is closing".into());
        }
        rx.recv_timeout(LOOK_WAIT)
            .unwrap_or_else(|_| Err("Safari did not answer -> try: the same command again".into()))
    }

    /// The tabs that owe an answer.
    #[cfg(target_os = "macos")]
    pub fn asked(&self) -> Vec<u32> {
        let mut tabs: Vec<u32> = lock(&self.pending).values().map(|(tab, _)| *tab).collect();
        tabs.sort_unstable();
        tabs.dedup();
        tabs
    }

    /// A tab that is open already, for one Safari shows.
    #[cfg(target_os = "macos")]
    pub fn adopt(&self, group: Option<String>, theirs: bool) -> Arc<Tab> {
        let id = self.next_tab.fetch_add(1, SeqCst);
        let tab = Arc::new(Tab { id, group: Mutex::new(group), theirs: AtomicBool::new(theirs), ..Tab::default() });
        lock(&self.tabs).insert(id, Arc::clone(&tab));
        tab
    }

    /// Safari shows this tab no more.
    #[cfg(target_os = "macos")]
    pub fn lost(&self, id: u32) {
        lock(&self.tabs).remove(&id);
        self.fail_tab(id, TAB_GONE);
        let mut target = lock(&self.target);
        if *target == Some(id) {
            *target = self.last_own().map(|t| t.id);
        }
    }

    /// Another document is in the tab: what was asked of the old one gets no answer, `running` was asked of the new one.
    #[cfg(target_os = "macos")]
    pub fn on_commit(&self, tab: u32, running: &str) {
        let Some(t) = self.tab(tab) else { return };
        let mut pending = lock(&self.pending);
        let old: Vec<String> = pending
            .iter()
            .filter(|(id, (at, _))| *at == tab && !running.contains(*id))
            .map(|(id, _)| id.clone())
            .collect();
        for (_, tx) in old.iter().filter_map(|id| pending.remove(id)) {
            let _ = tx.try_send(Err(NAVIGATED.into()));
        }
        t.commits.fetch_add(1, SeqCst);
    }

    pub fn fulfil(&self, id: &str, answer: Answer) {
        if let Some((_, tx)) = lock(&self.pending).remove(id) {
            let _ = tx.try_send(answer);
        }
    }

    pub fn fail_tab(&self, tab: u32, why: &str) {
        let mut pending = lock(&self.pending);
        let ids: Vec<String> = pending.iter().filter(|(_, (t, _))| *t == tab).map(|(id, _)| id.clone()).collect();
        for id in ids {
            if let Some((_, tx)) = pending.remove(&id) {
                let _ = tx.try_send(Err(why.to_string()));
            }
        }
    }

    pub fn start(&self, tab: &Tab, f: &str, args: &Value) -> Waiter {
        let (id, rx) = self.wait_id(tab.id);
        #[cfg(target_os = "macos")]
        if let Some(code) = args.get(0).and_then(Value::as_str).filter(|_| f == "dom.js" && self.is_safari()) {
            if !self.send(Ev::Js { tab: tab.id, id: id.clone(), code: code.into() }) {
                self.fulfil(&id, Err("the browser is closing".into()));
            }
            return Waiter { rx, id, tab: self.tab(tab.id) };
        }
        let wait = if EARLY.contains(&f) { LOADING_WAIT_MS } else { 0 };
        let miss =
            "function(i){try{window.ipc.postMessage(JSON.stringify({w:i,ok:false,error:'__missing'}))}catch(e){}}";
        let js = format!("(window.__w||{miss})({},{},{args},{wait})", json!(id), json!(f));
        if !self.send(Ev::Eval { tab: tab.id, js }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        Waiter { rx, id, tab: self.tab(tab.id) }
    }

    /// Waits for the answer, but not behind an open dialog: the page stands
    /// still until `wisply dialog` answers it, so the caller hears that at once.
    pub fn finish(&self, w: Waiter, ms: u64) -> Answer {
        let end = Instant::now() + Duration::from_millis(ms);
        loop {
            let left = end.saturating_duration_since(Instant::now());
            if let Ok(r) = w.rx.recv_timeout(left.min(Duration::from_millis(100))) {
                return r;
            }
            let held = w.tab.as_ref().and_then(|t| t.dialog_line());
            if held.is_none() && !left.is_zero() {
                continue;
            }
            lock(&self.pending).remove(&w.id);
            return Err(match held {
                Some(d) => format!("{d} -> try: wisply dialog accept|dismiss"),
                None => format!("page did not answer within {}s", ms.div_ceil(1000)),
            });
        }
    }

    pub fn call(&self, tab: &Tab, f: &str, args: Value, ms: u64) -> Answer {
        let early = EARLY.contains(&f);
        let end = Instant::now() + Duration::from_millis(ms);
        let mut injected = false;
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as u64;
            match self.finish(self.start(tab, f, &args), left.max(200)) {
                Err(e) if e == MISSING && !injected => {
                    injected = true;
                    self.send(Ev::Eval { tab: tab.id, js: crate::bundle(tab.id) });
                }
                Err(e) if e == MISSING => return Err("cannot script this page -> try: wisply open <url>".into()),
                Err(e) if e == NAVIGATED && early && Instant::now() < end => thread::sleep(Duration::from_millis(20)),
                Err(e) if e == NAVIGATED => return Err(GONE.into()),
                Err(e) if ["fmt.", "dom.", "safari."].iter().any(|own| f.starts_with(own)) => return Err(e),
                Err(e) if e.starts_with("page did not answer") || e.starts_with("tab is gone") => return Err(e),
                Err(e) if e.starts_with("dialog open") => return Err(e),
                Err(e) => return Err(format!("page script error: {e} -> try: wisply text or wisply shot")),
                Ok(v) => return Ok(v),
            }
        }
    }

    /// Runs one reading of `code` past the page's policy.
    #[cfg(not(windows))]
    pub fn outside(&self, tab: &Tab, code: &str, reading: &str, ms: u64) -> Answer {
        let (id, rx) = self.wait_id(tab.id);
        let body = crate::strict::script(&id, code, reading);
        if !self.send(Ev::Script { tab: tab.id, id: id.clone(), body }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        self.finish(Waiter { rx, id, tab: self.tab(tab.id) }, ms)
    }

    pub fn eval(&self, tab: &Tab, js: String) {
        self.send(Ev::Eval { tab: tab.id, js });
    }

    pub fn cdp(&self, tab: &Tab, method: &str, params: Value) -> Answer {
        self.cdp_in(tab, None, method, params)
    }

    pub fn cdp_in(&self, tab: &Tab, session: Option<&str>, method: &str, params: Value) -> Answer {
        if !self.use_cdp {
            return Err(format!("{method} needs the Windows engine"));
        }
        let (id, rx) = self.wait_id(tab.id);
        let ev = Ev::Cdp {
            tab: tab.id,
            id: id.clone(),
            session: session.map(str::to_string),
            method: method.into(),
            params: params.to_string(),
        };
        if !self.send(ev) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        self.finish(Waiter { rx, id, tab: self.tab(tab.id) }, 30_000)
    }

    /// Asks one frame to run a page function; `finish` waits for what it says.
    #[cfg(not(windows))]
    pub fn ask_frame(&self, tab: &Tab, frame: &str, f: &str, args: &Value) -> Waiter {
        let (id, rx) = self.wait_id(tab.id);
        let cmd = json!({"w": id, "f": f, "a": args}).to_string();
        self.wake(tab.id);
        if !self.send(Ev::Frame { tab: tab.id, id: id.clone(), frame: frame.to_string(), cmd }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        Waiter { rx, id, tab: self.tab(tab.id) }
    }

    /// What of the page is in view, or one part of it, as base64. The engine draws it, no debugger is needed.
    #[cfg(not(windows))]
    pub fn picture(&self, tab: &Tab, area: Option<crate::picture::Area>) -> Answer {
        let (id, rx) = self.wait_id(tab.id);
        if !self.send(Ev::Picture { tab: tab.id, id: id.clone(), area }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        self.finish(Waiter { rx, id, tab: self.tab(tab.id) }, 10_000)
    }

    #[cfg(windows)]
    pub fn picture(&self, _: &Tab, _: Option<crate::picture::Area>) -> Answer {
        Err("the debugger takes the pictures on Windows".into())
    }

    /// The engine's own PDF and cookie calls, for a tab or, with `None`, for the jar all tabs share.
    #[cfg(not(windows))]
    pub fn native(&self, tab: Option<&Tab>, job: crate::tools::Job, ms: u64) -> Answer {
        let at = tab.map_or(0, |t| t.id);
        let (id, rx) = self.wait_id(at);
        if !self.send(Ev::Native { tab: at, id: id.clone(), job }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        self.finish(Waiter { rx, id, tab: tab.and_then(|t| self.tab(t.id)) }, ms)
    }

    /// Gives the page another width and height, seen or not.
    pub fn resize(&self, tab: &Tab, w: f64, h: f64) {
        #[cfg(not(windows))]
        self.send(Ev::Size { tab: tab.id, w, h });
        #[cfg(windows)]
        let _ = (tab, w, h);
    }

    pub fn answer_dialog(&self, tab: &Tab, accept: bool, text: Option<String>) -> Answer {
        let (id, rx) = self.wait_id(tab.id);
        if !self.send(Ev::Dialog { tab: tab.id, id: id.clone(), accept, text }) {
            self.fulfil(&id, Err("the browser is closing".into()));
        }
        self.finish(Waiter { rx, id, tab: None }, 5000)
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_dialog(&self, tab: u32, kind: &str, said: String) {
        let Some(t) = self.tab(tab) else { return };
        *lock(&t.dialog) = Some((kind.to_string(), said));
        if let Some(line) = t.dialog_line() {
            let rest = line.trim_start_matches("dialog open: ");
            self.note(format!("dialog on {}: {rest} -> wisply dialog accept|dismiss", t.name()));
        }
    }

    pub fn clear_dialog(&self, tab: u32) {
        if let Some(t) = self.tab(tab) {
            *lock(&t.dialog) = None;
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_drag(&self, tab: u32, params: &str) {
        let Some(t) = self.tab(tab) else { return };
        let Ok(mut p) = serde_json::from_str::<Value>(params) else { return };
        *lock(&t.drag) = p.get_mut("data").map(Value::take);
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn on_target(self: &Arc<Self>, tab: u32, params: &str, parent: String, attached: bool) {
        let Some(t) = self.tab(tab) else { return };
        let Ok(p) = serde_json::from_str::<Value>(params) else { return };
        let text = |at: &str| p.pointer(at).and_then(Value::as_str).unwrap_or("").to_string();
        let id = text("/sessionId");
        lock(&t.sessions).retain(|s| s.id != id);
        if !attached || id.is_empty() || text("/targetInfo/type") != "iframe" {
            return;
        }
        let session = Session {
            id: id.clone(),
            target: text("/targetInfo/targetId"),
            parent: Some(parent).filter(|s| !s.is_empty()),
        };
        lock(&t.sessions).push(session);
        let b = Arc::clone(self);
        thread::spawn(move || {
            let auto = json!({"autoAttach": true, "waitForDebuggerOnStart": false, "flatten": true});
            let _ = b.cdp_in(&t, Some(&id), "Target.setAutoAttach", auto);
        });
    }

    pub fn on_ipc(&self, tab: u32, body: &str) {
        if let Ok(Value::Object(msg)) = serde_json::from_str::<Value>(body) {
            self.on_msg(tab, msg);
        }
    }

    pub fn on_msg(&self, tab: u32, mut msg: Map<String, Value>) {
        if let Some(Value::String(id)) = msg.get("w").cloned() {
            let answer = if msg.get("ok") == Some(&Value::Bool(true)) {
                Ok(msg.remove("result").unwrap_or(Value::Null))
            } else {
                Err(msg.get("error").and_then(Value::as_str).unwrap_or("page error").to_string())
            };
            self.fulfil(&id, answer);
            return;
        }
        let Some(t) = self.tab(tab) else { return };
        let text = |k: &str| msg.get(k).and_then(Value::as_str).map(str::to_string);
        if let Some(url) = text("url") {
            *lock(&t.url) = url;
        }
        match msg.get("ev").and_then(Value::as_str) {
            Some("commit") => {
                #[cfg(not(windows))]
                {
                    lock(&t.children).clear();
                    crate::webframes::forget(Some(tab));
                }
                self.fail_tab(tab, NAVIGATED);
                t.commits.fetch_add(1, SeqCst);
            }
            Some("dcl") => {
                if let Some(title) = text("title") {
                    *lock(&t.title) = title;
                }
                t.dcls.fetch_add(1, SeqCst);
                if lock(&self.rec).tabs.contains(&tab) {
                    self.eval(&t, crate::rec_script());
                }
            }
            Some("rec") => crate::cmds::rec_step(self, tab, msg.get("step")),
            // Safari has a keychain of its own: what the user types there is not kept a second time.
            Some("login") if self.is_safari() => {}
            Some("login") => {
                let field = |k: &str| msg.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                crate::login::learned(self, &t, &field("user"), &field("pass"));
            }
            Some("spa") => {
                t.spas.fetch_add(1, SeqCst);
            }
            Some("dialog") => {
                let kind = text("kind").unwrap_or_default();
                let said: String = text("message").unwrap_or_default().chars().take(80).collect();
                let is = |k: &str| msg.get(k).and_then(Value::as_bool).unwrap_or(false);
                let how = match kind.as_str() {
                    "alert" => "closed",
                    _ if is("yes") => "answered with ok",
                    _ => "answered with cancel",
                };
                let next = if is("again") { " -> to do it again and say yes: wisply dialog accept" } else { "" };
                self.note(format!("dialog on {}: {kind} \"{said}\" ({how} by the Wisply browser){next}", t.name()));
            }
            _ => {}
        }
    }

    pub fn on_load(&self, tab: u32, started: bool, url: String) {
        let Some(t) = self.tab(tab) else { return };
        if started {
            t.starts.fetch_add(1, SeqCst);
            if crate::vault::site_of(&crate::url::host(&url)) != *lock(&t.site) {
                lock(&t.site).clear();
            }
        } else {
            *lock(&t.site) = crate::vault::site_of(&crate::url::host(&url));
            *lock(&t.url) = url;
            t.dones.fetch_add(1, SeqCst);
        }
    }

    pub fn on_title(&self, tab: u32, title: String) {
        if let Some(t) = self.tab(tab) {
            *lock(&t.title) = title;
        }
    }

    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn blocks(&self, tab: u32, request: &str, kind: crate::block::Kind) -> bool {
        let Some(t) = self.tab(tab) else { return false };
        let lean = self.lean.load(SeqCst) && !self.shown.load(SeqCst) && !t.full.load(SeqCst);
        crate::block::blocked(request, &t.url(), kind, lean)
    }

    pub fn touch(&self) {
        *lock(&self.last) = Instant::now();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seat(id: u32, group: &str, idle: u64) -> Seat {
        let group = (!group.is_empty()).then(|| group.to_string());
        Seat { id, group, idle: Some(Duration::from_secs(idle)), held: false }
    }

    fn browser() -> (Arc<Browser>, Arc<Mutex<Vec<String>>>) {
        let said = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&said);
        let b = Arc::new_cyclic(|me: &std::sync::Weak<Browser>| {
            let me = me.clone();
            let loaded = move |tab: u32, url: &str| {
                if let Some(b) = me.upgrade() {
                    b.on_load(tab, true, url.into());
                    b.on_msg(tab, Map::from_iter([("ev".into(), json!("dcl")), ("url".into(), json!(url))]));
                }
            };
            let sink = move |ev: Ev| {
                let line = match ev {
                    Ev::NewTab { id, reply } => {
                        let _ = reply.try_send(Ok(()));
                        loaded(id, "about:blank");
                        format!("new t{id}")
                    }
                    Ev::Load { tab, url } => {
                        loaded(tab, &url);
                        format!("load t{tab} {url}")
                    }
                    Ev::Sleep { tab } => format!("sleep t{tab}"),
                    _ => return true,
                };
                lock(&log).push(line);
                true
            };
            let mut b = Browser::new(PathBuf::new(), Arc::new(sink), "s".into());
            b.use_cdp = false;
            b
        });
        (b, said)
    }

    fn read(b: &Browser, url: &str, at: Instant) -> Arc<Tab> {
        let tab = b.new_tab(Some("a".into())).unwrap();
        b.send(Ev::Load { tab: tab.id, url: url.into() });
        *lock(&tab.used) = Some(at);
        tab
    }

    #[test]
    fn a_tab_that_was_only_read_sleeps_and_loads_again_on_use() {
        let (b, said) = browser();
        let now = Instant::now();
        let old = read(&b, "https://a.example/x", now);
        let new = read(&b, "https://b.example/", now + Duration::from_secs(1));
        lock(&said).clear();
        b.rest_at(now + SLEEP_AT - Duration::from_secs(1));
        assert_eq!(*lock(&said), Vec::<String>::new());
        b.rest_at(now + SLEEP_AT + Duration::from_secs(5));
        b.rest_at(now + SLEEP_AT + Duration::from_secs(9));
        assert_eq!(*lock(&said), ["sleep t1"]);
        assert_eq!(old.url(), "https://a.example/x");
        b.rouse(&old, true).unwrap();
        b.rouse(&old, true).unwrap();
        assert_eq!(*lock(&said), ["sleep t1", "new t1", "load t1 https://a.example/x"]);
        lock(&said).clear();
        *lock(&old.used) = Some(now);
        b.rest_at(now + LEFT_ALONE + Duration::from_secs(5));
        assert_eq!(*lock(&said), ["sleep t1", "sleep t2"]);
        b.rouse(&new, false).unwrap();
        assert_eq!(*lock(&said), ["sleep t1", "sleep t2", "new t2"]);
    }

    #[test]
    fn a_tab_with_work_in_it_never_sleeps() {
        let (b, said) = browser();
        let now = Instant::now();
        let tabs: Vec<Arc<Tab>> = (0..5).map(|n| read(&b, &format!("https://{n}.example/"), now)).collect();
        read(&b, "about:blank", now);
        tabs[0].acted.store(true, SeqCst);
        *lock(&tabs[1].dialog) = Some(("confirm".into(), "Leave?".into()));
        lock(&b.rec).tabs.push(tabs[2].id);
        *lock(&tabs[3].group) = None;
        let (_, _answer) = b.wait_id(tabs[4].id);
        lock(&said).clear();
        let late = now + LEFT_ALONE * 2;
        b.rest_at(late);
        assert_eq!(*lock(&said), Vec::<String>::new());
        lock(&b.pending).clear();
        b.fetching.store(1, SeqCst);
        b.rest_at(late);
        assert_eq!(*lock(&said), Vec::<String>::new());
        b.fetching.store(0, SeqCst);
        b.shown.store(true, SeqCst);
        b.rest_at(late);
        b.shown.store(false, SeqCst);
        b.rest_at(late);
        assert_eq!(*lock(&said), Vec::<String>::new());
        tabs[4].acted.store(false, SeqCst);
        b.rest_at(late);
        assert_eq!(*lock(&said), ["sleep t5"]);
    }

    #[test]
    fn no_limit_closes_nothing() {
        let seats: Vec<Seat> = (1..30).map(|id| seat(id, "a", 5000 + u64::from(id))).collect();
        assert_eq!(over(&seats, 0), Vec::<u32>::new());
        assert_eq!(over(&seats, 29), Vec::<u32>::new());
    }

    #[test]
    fn the_longest_unused_tabs_over_the_limit_go_first() {
        let seats = [seat(1, "a", 90), seat(2, "a", 300), seat(3, "a", 40), seat(4, "a", 1), seat(5, "a", 200)];
        assert_eq!(over(&seats, 3), [2, 5]);
        assert_eq!(over(&seats, 1), [2, 5, 1, 3]);
    }

    #[test]
    fn a_tab_in_use_stays_even_over_the_limit() {
        let mut seats = [seat(1, "a", 29), seat(2, "a", 100), seat(3, "a", 100), seat(4, "a", 0)];
        seats[1].held = true;
        seats[2].idle = None;
        assert_eq!(over(&seats, 1), Vec::<u32>::new());
    }

    #[test]
    fn the_newest_tab_of_each_session_stays_until_it_is_left_alone() {
        let seats = [seat(1, "a", 500), seat(2, "b", 400), seat(3, "b", 450), seat(4, "c", 5)];
        assert_eq!(over(&seats, 1), [3]);
        let seats = [seat(1, "a", 700), seat(2, "b", 400), seat(3, "b", 450), seat(4, "c", 5)];
        assert_eq!(over(&seats, 1), [1, 3]);
    }

    #[test]
    fn a_kept_tab_counts_but_is_never_closed() {
        let seats = [seat(1, "", 9000), seat(2, "", 9000), seat(3, "a", 60), seat(4, "a", 1)];
        assert_eq!(over(&seats, 2), [3]);
    }
}
