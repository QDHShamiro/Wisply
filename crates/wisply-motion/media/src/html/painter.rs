//! Draws moving pages on the graphics card, many times as fast as one
//! screenshot per frame. A window of the browser holds the page in an iframe
//! inside a canvas. For every frame it takes a snapshot of the page (HTML in
//! Canvas), draws it with WebGPU and writes the pixels into a small ring
//! file, which is read here.
//!
//! The browser keeps its profile in Wisply Motion's own folder, because a new
//! one needs seconds to set up its storage. Every running painter locks a
//! profile of its own.

use std::collections::VecDeque;
use std::fs::{File, OpenOptions};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::Child;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use serde_json::json;

use super::check::Checker;
use super::{HtmlFrame, Loaded, MAX_PASSED, Tab, find_browser, launch, open_socket, url_of};

const SCRIPT: &str = include_str!("painter.js");

/// The window itself is never looked at, so it shows a single pixel.
const STYLE: &str = "html{overflow:hidden;width:1px;height:1px;clip-path:inset(0 calc(100% - 1px) calc(100% - 1px) 0)}\
    html,body{margin:0;background:transparent}canvas{position:absolute;left:0;top:0}\
    canvas,iframe{display:block;border:0;background:transparent}";

/// Pictures a playing page is drawn ahead, each in its own slot of the ring.
const SLOTS: usize = 5;

/// Pages that stay open at the same time.
const WINDOWS: usize = 4;

/// Browser profiles, so also painters that run at the same time.
const PROFILES: usize = 8;

/// Where a browser writes the port it listens on.
const PORT_FILE: &str = "DevToolsActivePort";

/// Longest wait for the browser to start and for one answer.
const LIMIT: Duration = Duration::from_secs(60);

/// Of a page that plays, one frame of so many is checked.
const CHECKED: u64 = 4;

/// Frames a page passes through for one answer.
const PASSED: usize = 60;

const FLAGS: [&str; 12] = [
    // One frame after the other, not one per refresh of a screen.
    "--disable-frame-rate-limit",
    "--disable-gpu-vsync",
    "--disable-threaded-animation",
    "--disable-renderer-backgrounding",
    "--disable-background-timer-throttling",
    "--disable-backgrounding-occluded-windows",
    "--disable-features=CalculateNativeWinOcclusion",
    // Pages draw their own canvases like in a tab, pixel for pixel.
    "--disable-accelerated-2d-canvas",
    "--disable-skia-graphite",
    "--disable-component-update",
    "--disable-component-extensions-with-background-pages",
    // Until browsers have HTML in Canvas switched on by themselves.
    "--enable-blink-features=CanvasDrawElement",
];

/// This browser or PC cannot paint pages; it will not learn it either.
#[derive(Debug)]
pub(super) struct Unsupported(String);

impl std::fmt::Display for Unsupported {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "the browser cannot paint pages: {}", self.0)
    }
}

impl std::error::Error for Unsupported {}

/// A page that comes out wrong in a snapshot, and why.
#[derive(Debug)]
pub(super) struct Unpaintable(String);

impl std::fmt::Display for Unpaintable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "only a tab can show it: {}", self.0)
    }
}

impl std::error::Error for Unpaintable {}

/// A page at one size.
#[derive(Clone, PartialEq, Eq, Hash)]
pub(super) struct Sheet {
    pub page: PathBuf,
    /// Changes when the page file is saved again.
    pub stamp: u64,
    pub canvas: (u32, u32),
    /// Bits of the zoom.
    pub zoom: u64,
}

/// A frame of a page: it plays from frame `from`, this is frame `idx`, and
/// `idx + step` comes next when it goes on like this.
#[derive(Clone, Copy)]
pub(super) struct Moment {
    pub from: u64,
    pub idx: u64,
    pub step: Option<u64>,
    pub fps: f64,
}

/// The browser that paints, with a window for every open page.
pub(super) struct Painter {
    port: u16,
    control: Tab,
    host: String,
    windows: Vec<Window>,
    checker: Checker,
    /// Where the browser listens for DevTools.
    address: String,
    /// Where the windows note what their pages load.
    loaded: Loaded,
    uses: u64,
    /// Picture memory to use again.
    spare: Vec<u8>,
    /// None only while it is closed.
    process: Option<Process>,
    /// Folder of the profile.
    dir: PathBuf,
}

/// The browser process with the profile it locks. Ends with this.
struct Process {
    child: Child,
    profile: Profile,
}

impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = std::fs::remove_file(self.profile.dir.join(PORT_FILE));
    }
}

impl Painter {
    /// Starts the browser and its first window.
    pub fn start(home: &Path, loaded: Loaded) -> Result<Painter> {
        let exe = find_browser().ok_or_else(|| anyhow!("no browser"))?;
        let profile = Profile::claim(home)?;
        profile.end_leftover();
        let html = format!(
            "<!doctype html><meta charset=\"utf-8\"><style>{STYLE}</style><body></body><script>{SCRIPT}</script>"
        );
        let host = std::path::absolute(profile.dir.join("painter.html"))?;
        std::fs::write(&host, html)?;
        let host = url_of(&host);
        let (child, port) = launch(&exe, &profile.dir, &FLAGS, &host, LIMIT)?;
        let process = Process { child, profile };
        let address = match process.profile.address() {
            Some((p, address)) if p == port => address,
            _ => bail!("the browser gave no address"),
        };
        let mut painter = Painter {
            port,
            control: open_socket(port, &address, LIMIT)?,
            checker: Checker::start(port, address.clone()),
            address,
            host,
            windows: Vec::new(),
            loaded,
            uses: 0,
            spare: Vec::new(),
            dir: process.profile.dir.clone(),
            process: Some(process),
        };
        let until = Instant::now() + LIMIT;
        let first = loop {
            match super::first_page(port, LIMIT)? {
                Some(url) => break url,
                None if Instant::now() > until => bail!("the browser opened no window"),
                None => std::thread::sleep(Duration::from_millis(5)),
            }
        };
        painter.add_window(&first)?;
        Ok(painter)
    }

    /// Draws a frame, and starts on the next ones when the page plays.
    pub fn frame(&mut self, sheet: &Sheet, at: Moment) -> Result<HtmlFrame> {
        if let Some((_, why)) = self.checker.wrong().iter().find(|(s, _)| s == sheet) {
            return Err(Unpaintable(why.clone()).into());
        }
        self.uses += 1;
        let n = self.window(sheet)?;
        let window = &mut self.windows[n];
        window.used = self.uses;
        let frame = window.frame(at, std::mem::take(&mut self.spare))?;
        if window.drawn % CHECKED == 1 {
            self.checker.see(sheet, at, &frame);
        }
        Ok(frame)
    }

    /// The comparison of its frames with those of a tab.
    pub fn checker(&mut self) -> &mut Checker {
        &mut self.checker
    }

    /// Closes all pages; the next frame of each loads it anew.
    pub fn leave_pages(&mut self) -> Result<()> {
        self.checker = Checker::start(self.port, self.address.clone());
        self.windows.iter_mut().try_for_each(Window::leave)
    }

    /// Takes back the memory of a frame that is no longer needed.
    pub fn give_back(&mut self, frame: Vec<u8>) {
        self.spare = frame;
    }

    /// The window that shows `sheet`; opens it when there is none.
    fn window(&mut self, sheet: &Sheet) -> Result<usize> {
        let shows = |w: &Window| w.open.as_ref().is_some_and(|o| o.sheet == *sheet);
        if let Some(n) = self.windows.iter().position(shows) {
            return Ok(n);
        }
        // One that is empty, or that nobody asked for in a while.
        let busy = |w: &Window| w.open.is_some() && self.uses - w.used <= 2 * WINDOWS as u64;
        let oldest = (0..self.windows.len()).min_by_key(|&n| {
            let w = &self.windows[n];
            (w.open.is_some(), w.used)
        });
        let n = match oldest {
            Some(n) if !busy(&self.windows[n]) || self.windows.len() >= WINDOWS => n,
            _ => {
                let target =
                    self.control.call("Target.createTarget", json!({ "url": self.host, "newWindow": true }))?;
                let id = target["targetId"].as_str().ok_or_else(|| anyhow!("the browser opened no window"))?;
                let url = format!("ws://127.0.0.1:{}/devtools/page/{id}", self.port);
                self.add_window(&url)?;
                self.windows.len() - 1
            }
        };
        self.windows[n].show(sheet)?;
        Ok(n)
    }

    fn add_window(&mut self, socket: &str) -> Result<()> {
        let n = self.windows.len();
        let tab = open_socket(self.port, socket, LIMIT)?;
        let mut window = Window::new(tab, &self.dir, &format!("ring-{n}"))?;
        window.tab.note_loaded(&self.loaded)?;
        self.windows.push(window);
        Ok(())
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        let _ = self.control.send("Browser.close", json!({}));
        let rings: Vec<PathBuf> = self.windows.drain(..).map(|w| w.ring).collect();
        let Some(mut process) = self.process.take() else {
            return;
        };
        // It closes by itself, also when Wisply Motion ends first; no need to
        // wait a second for that.
        std::thread::spawn(move || {
            let until = Instant::now() + Duration::from_secs(5);
            while Instant::now() < until && matches!(process.child.try_wait(), Ok(None)) {
                std::thread::sleep(Duration::from_millis(20));
            }
            // The profile stays, the pictures do not.
            for ring in rings {
                let _ = OpenOptions::new().write(true).truncate(true).open(ring);
            }
        });
    }
}

/// A browser window with the ring file it writes to.
struct Window {
    tab: Tab,
    ring: PathBuf,
    file: File,
    open: Option<Open>,
    /// Frames of the open page it has drawn.
    drawn: u64,
    /// When it was last asked for a frame.
    used: u64,
}

/// The page a window shows.
struct Open {
    sheet: Sheet,
    width: u32,
    height: u32,
    /// Bytes from one row of the picture to the next.
    row: u32,
    /// The page ends inside of the last column, and of the last row.
    ends_inside: (Option<f64>, Option<f64>),
    /// The call that opens the page, until its answer is here.
    opening: Option<u64>,
    /// Calls that take the page through frames nobody asked for.
    passing: Vec<u64>,
    moves: bool,
    /// Frame the page was last moved to.
    seeked: Option<u64>,
    /// Frames on their way, oldest first.
    ahead: VecDeque<Shot>,
    free: Vec<usize>,
}

struct Shot {
    idx: u64,
    slot: usize,
    call: u64,
}

impl Window {
    fn new(mut tab: Tab, profile: &Path, name: &str) -> Result<Window> {
        tab.set_up()?;
        let until = Instant::now() + LIMIT;
        while tab.eval("typeof fw")? != "object" {
            if Instant::now() > until {
                bail!("the painter page did not load");
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        let token = token(name);
        let missing = tab.eval(&format!("fw.start({}, {})", json!(name), json!(token)))?;
        match missing.as_str() {
            Some("") => {}
            Some(why) => return Err(Unsupported(why.to_string()).into()),
            None => bail!("the painter page did not start"),
        }
        let ring = find_ring(&profile.join("Default/File System"), token.as_bytes())
            .ok_or_else(|| anyhow!("the browser made no ring file"))?;
        stay_in_memory(&ring, &profile.join("in-memory")).context("cannot mark the ring file")?;
        Ok(Window { tab, file: File::open(&ring)?, ring, open: None, drawn: 0, used: 0 })
    }

    /// Leaves the open page. Waits for its pictures, which would be written
    /// over new ones.
    fn leave(&mut self) -> Result<()> {
        if let Some(mut old) = self.open.take() {
            while !old.ahead.is_empty() {
                old.next(&mut self.tab)?;
            }
        }
        Ok(())
    }

    /// Starts to load a page in place of the last one.
    fn show(&mut self, sheet: &Sheet) -> Result<()> {
        self.leave()?;
        self.drawn = 0;
        self.tab.foreign = None;
        let zoom = f64::from_bits(sheet.zoom);
        let (width, height) = picture_size(sheet.canvas, zoom);
        // The graphics card copies rows of a multiple of 256 bytes.
        let row = (width * 4).div_ceil(256) * 256;
        self.tab.call(
            "Emulation.setDeviceMetricsOverride",
            json!({ "width": sheet.canvas.0, "height": sheet.canvas.1, "deviceScaleFactor": zoom, "mobile": false }),
        )?;
        let page = std::path::absolute(&sheet.page)?;
        let job = json!({
            "url": url_of(&page), "width": sheet.canvas.0, "height": sheet.canvas.1,
            "zoom": zoom, "w": width, "h": height, "row": row, "count": SLOTS,
        });
        let opening = self.tab.ask(&format!("fw.open({job})"))?;
        let inside = |css: u32, px: u32| Some(css as f64 * zoom + 1.0 - px as f64).filter(|seen| *seen < 0.999);
        self.open = Some(Open {
            sheet: sheet.clone(),
            width,
            height,
            row,
            ends_inside: (inside(sheet.canvas.0, width), inside(sheet.canvas.1, height)),
            opening: Some(opening),
            passing: Vec::new(),
            moves: false,
            seeked: None,
            ahead: VecDeque::new(),
            free: (0..SLOTS).collect(),
        });
        Ok(())
    }

    fn frame(&mut self, at: Moment, mut rgba: Vec<u8>) -> Result<HtmlFrame> {
        let (tab, file) = (&mut self.tab, &mut self.file);
        let open = self.open.as_mut().ok_or_else(|| anyhow!("no page open"))?;
        // Frames nobody wants after a jump.
        while open.ahead.front().is_some_and(|s| s.idx != at.idx) {
            open.next(tab)?;
        }
        if open.ahead.is_empty() {
            open.ask(tab, at, at.idx)?;
        }
        if let Some(call) = open.opening.take() {
            open.moves = tab.result(call)? == true;
        }
        for call in open.passing.drain(..) {
            tab.result(call)?;
        }
        let slot = open.next(tab)?;
        if let Some(url) = &tab.foreign {
            // Browsers leave them out, so that no page can read what another
            // site shows.
            return Err(Unpaintable(format!("it has {url} in it")).into());
        }
        let bytes = open.row as usize * open.height as usize;
        rgba.resize(bytes, 0);
        file.seek(SeekFrom::Start((slot * bytes) as u64))?;
        file.read_exact(&mut rgba)?;
        open.fill_ends(&mut rgba);
        if let Some(step) = at.step.filter(|_| open.moves) {
            let mut last = open.ahead.back().map_or(at.idx, |s| s.idx);
            while !open.free.is_empty() {
                last += step;
                open.ask(tab, at, last)?;
            }
        }
        self.drawn += 1;
        Ok(HtmlFrame { width: open.width, height: open.height, row: open.row, rgba, still: !open.moves })
    }
}

impl Open {
    /// Makes a column or row the page covers only in part as solid as the
    /// rest. In a tab it is not see-through either.
    fn fill_ends(&self, rgba: &mut [u8]) {
        let [w, h, row] = [self.width, self.height, self.row].map(|v| v as usize);
        let fill = |part: &mut [u8], seen: f64| {
            // The browser covers it up to twelve levels less.
            let whole = 255.0 / (seen * 255.0 - 12.0).floor().max(1.0);
            for v in part {
                *v = (*v as f64 * whole).round() as u8;
            }
        };
        if let Some(seen) = self.ends_inside.0 {
            for line in rgba.chunks_exact_mut(row) {
                fill(&mut line[(w - 1) * 4..w * 4], seen);
            }
        }
        if let Some(seen) = self.ends_inside.1 {
            fill(&mut rgba[(h - 1) * row..h * row], seen);
        }
    }

    /// Asks for frame `idx` in a free slot.
    fn ask(&mut self, tab: &mut Tab, at: Moment, idx: u64) -> Result<()> {
        let slot = self.free.pop().ok_or_else(|| anyhow!("no free slot in the ring"))?;
        // A page opened late passes through the frames it missed.
        let first = match self.seeked {
            None => at.from,
            Some(last) if last < idx => at.from.max(last + 1),
            Some(_) => idx,
        };
        let first = first.max(idx.saturating_sub(MAX_PASSED));
        let time = |i: u64| i as f64 / at.fps;
        // A step above one leaves frames out on purpose.
        let passed: Vec<f64> =
            if at.step.is_none_or(|s| s == 1) { (first..idx).map(time).collect() } else { Vec::new() };
        for times in passed.chunks(PASSED) {
            self.passing.push(tab.ask(&format!("fw.pass({})", json!(times)))?);
        }
        let call = tab.ask(&format!("fw.draw({}, {slot})", time(idx)))?;
        self.seeked = Some(idx);
        self.ahead.push_back(Shot { idx, slot, call });
        Ok(())
    }

    /// Waits for the oldest frame on its way; its slot is free afterwards.
    fn next(&mut self, tab: &mut Tab) -> Result<usize> {
        let shot = self.ahead.pop_front().ok_or_else(|| anyhow!("no frame on its way"))?;
        tab.result(shot.call)?;
        self.free.push(shot.slot);
        Ok(shot.slot)
    }
}

/// Pixels a browser gives a page of `canvas` CSS pixels at this zoom.
fn picture_size(canvas: (u32, u32), zoom: f64) -> (u32, u32) {
    let px = |v: u32| (v as f64 * zoom).round().max(1.0) as u32;
    (px(canvas.0), px(canvas.1))
}

/// Content that no other file has.
fn token(name: &str) -> String {
    let mut h = DefaultHasher::new();
    let now = std::time::SystemTime::now();
    (name, std::process::id(), now).hash(&mut h);
    format!("wisply motion {:016x}", h.finish())
}

/// The file under `dir` that holds exactly `token`.
fn find_ring(dir: &Path, token: &[u8]) -> Option<PathBuf> {
    for entry in std::fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            if let Some(found) = find_ring(&path, token) {
                return Some(found);
            }
        } else if meta.len() == token.len() as u64 && std::fs::read(&path).is_ok_and(|b| b == token) {
            return Some(path);
        }
    }
    None
}

/// Marks `file` as temporary, so Windows keeps it in memory. Without the
/// mark every frame waits for the disk when the render has a low priority.
/// `sample` is a file name that is free to use.
#[cfg(windows)]
fn stay_in_memory(file: &Path, sample: &Path) -> io::Result<()> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_ATTRIBUTE_TEMPORARY: u32 = 0x100;
    let mark = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .attributes(FILE_ATTRIBUTE_TEMPORARY)
        .open(sample)?
        .metadata()?
        .permissions();
    let marked = std::fs::set_permissions(file, mark);
    std::fs::remove_file(sample)?;
    marked
}

#[cfg(not(windows))]
fn stay_in_memory(_: &Path, _: &Path) -> io::Result<()> {
    Ok(())
}

/// A browser profile that is kept, locked while a painter uses it.
struct Profile {
    dir: PathBuf,
    _lock: File,
}

impl Profile {
    fn claim(home: &Path) -> Result<Profile> {
        for n in 0..PROFILES {
            let dir = home.join(format!("painter-{n}"));
            std::fs::create_dir_all(&dir)?;
            let lock = OpenOptions::new().write(true).create(true).truncate(false).open(dir.with_extension("lock"))?;
            if lock.try_lock().is_ok() {
                return Ok(Profile { dir, _lock: lock });
            }
        }
        bail!("{PROFILES} painters are running already")
    }

    /// Port and address the browser of this profile listens on, for the
    /// browser as a whole and not for one of its pages.
    fn address(&self) -> Option<(u16, String)> {
        let text = std::fs::read_to_string(self.dir.join(PORT_FILE)).ok()?;
        let (port, path) = text.split_once('\n')?;
        let port = port.trim().parse().ok()?;
        Some((port, format!("ws://127.0.0.1:{port}{}", path.trim())))
    }

    /// Closes a browser that outlived its Wisply Motion (killed, crashed). A new
    /// one would only wake it up and end.
    fn end_leftover(&self) {
        let port = self.dir.join(PORT_FILE);
        // A browser that has closed took its lock with it.
        let lock = self.dir.join("lockfile");
        let runs = || !cfg!(windows) || lock.exists();
        if port.exists() && runs() {
            if let Some((port, address)) = self.address()
                && let Ok(mut tab) = open_socket(port, &address, Duration::from_secs(10))
            {
                let _ = tab.call("Browser.close", json!({}));
            }
            // Edge takes about 6 s to end, longer on a busy PC.
            let until = Instant::now() + LIMIT;
            while cfg!(windows) && runs() && Instant::now() < until {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        let _ = std::fs::remove_file(port);
    }
}

#[cfg(test)]
mod tests {
    //! Real pages in a real browser. They skip themselves where the browser
    //! or the PC cannot paint pages.

    use std::io::Write;
    use std::net::TcpListener;
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use super::super::check::Look;
    use super::super::{HtmlRenderer, PageWay, Paint, PainterLost, Ways, path_of};
    use super::*;

    const FPS: f64 = 30.0;

    /// Pages in a folder of their own, and a renderer for them.
    struct Desk {
        r: HtmlRenderer,
        dir: tempfile::TempDir,
        size: (u32, u32),
        zoom: f64,
        /// Only one painter at a time, so that they are quick enough.
        _one: Option<MutexGuard<'static, ()>>,
    }

    impl Desk {
        fn new(paint: Paint) -> Desk {
            Desk {
                r: HtmlRenderer { paint, ..Default::default() },
                dir: tempfile::tempdir().unwrap(),
                size: (320, 90),
                zoom: 1.0,
                _one: None,
            }
        }

        fn tabs() -> Desk {
            Desk::new(Paint::Off)
        }

        /// None where there is no painter.
        fn painter() -> Option<Desk> {
            static ONE: Mutex<()> = Mutex::new(());
            let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
            let mut desk = Desk::new(Paint::Ready);
            desk._one = Some(one);
            match desk.r.painter() {
                Ok(Some(_)) => Some(desk),
                Ok(None) => {
                    eprintln!("skipped: no painter on this PC");
                    None
                }
                Err(e) => panic!("the painter does not start: {e:#}"),
            }
        }

        fn page(&self, name: &str, body: &str) -> PathBuf {
            let page = self.dir.path().join(name);
            let html = format!("<!doctype html><style>body{{margin:0}}</style><body>{body}</body>");
            std::fs::write(&page, html).unwrap();
            page
        }

        /// Frame `idx` of a page that has played from frame `began`.
        fn late(&mut self, page: &Path, idx: u64, began: Option<u64>) -> Result<HtmlFrame> {
            let secs = |i: u64| i as f64 / FPS;
            let (dir, began) = (self.dir.path(), began.map(secs));
            self.r.frame(dir, page, self.size, self.zoom, FPS, secs(idx), began)
        }

        fn frame(&mut self, page: &Path, idx: u64) -> HtmlFrame {
            self.late(page, idx, None).unwrap()
        }
    }

    /// Pixels of the first row that are not see-through.
    fn bar(f: &HtmlFrame) -> usize {
        let row = &f.rgba[..f.width as usize * 4];
        row.chunks(4).filter(|px| px[3] > 127).count()
    }

    fn pixel(f: &HtmlFrame, x: u32, y: u32) -> [u8; 4] {
        let at = (y * f.row + x * 4) as usize;
        f.rgba[at..at + 4].try_into().unwrap()
    }

    fn first_pixel(f: &HtmlFrame) -> [u8; 4] {
        pixel(f, 0, 0)
    }

    /// A bar that is 4 pixels longer with every frame.
    const TIME: &str = "<div id='r' style='height:20px;background:#00f'></div>\
        <script>fwSeek = (t) => { r.style.width = Math.round(t * 30) * 4 + 'px' }</script>";

    /// A bar that is 8 pixels longer for every frame the page has seen.
    const SEEN: &str = "<div id='r' style='width:0;height:20px;background:#00f'></div>\
        <script>const seen = new Set(); fwSeek = (t) => {\
        seen.add(Math.round(t * 30)); r.style.width = seen.size * 8 + 'px' }</script>";

    /// A bit of everything a page can have.
    const CARD: &str = "<style>
        @keyframes move { to { transform: translateX(150px) rotate(20deg) } }
        @keyframes fade { from { opacity: 0 } }
        .a { position:absolute; left:10px; top:20px; width:60px; height:40px; border-radius:12px;
             background:linear-gradient(90deg,#f80,#08f); box-shadow:0 4px 12px #0008;
             animation:move 1s linear both }
        .b { position:absolute; left:120px; top:8px; font:700 24px sans-serif; color:#fff;
             background:#223; padding:6px 10px; animation:fade .5s both }
        .c { position:absolute; right:0; bottom:0; width:90px; height:30px; background:#0a08;
             filter:blur(2px) }
        canvas { position:absolute; left:230px; top:20px }
        </style><div class=a></div><div class=b>Tempo 123</div><div class=c></div>
        <canvas id=k width=60 height=50></canvas>
        <script>const g = k.getContext('2d'); g.fillStyle = '#e24'; g.fillRect(5, 5, 40, 30);
        const boxes = [...Array(5)].map(() => Math.random() * 40);
        fwSeek = (t) => { g.fillStyle = '#fd0'; g.fillRect(boxes[Math.floor(t * 5) % 5], 38, 8, 8) }
        </script>";

    #[test]
    fn a_painted_page_looks_like_one_in_a_tab() {
        let Some(mut painter) = Desk::painter() else {
            return;
        };
        let mut tabs = Desk::tabs();
        let pages = [painter.page("card.html", CARD), tabs.page("card.html", CARD)];
        for zoom in [1.0, 1.5] {
            (painter.zoom, tabs.zoom) = (zoom, zoom);
            let mut last: Option<Look> = None;
            for i in 0..20 {
                let (a, b) = (painter.frame(&pages[0], i), tabs.frame(&pages[1], i));
                assert_eq!((a.width, a.height), (b.width, b.height));
                let (a, b) = (Look::of(&a), Look::of(&b));
                assert!(!a.differs(&b), "frame {i} at zoom {zoom}");
                if i % 5 == 0 {
                    let moved = last.replace(a).is_none_or(|l| l.differs(&b));
                    assert!(moved, "frame {i} at zoom {zoom} has not moved");
                }
            }
        }
        assert_eq!(painter.r.slow(), None);
    }

    /// The picture is as big as in a tab and has the same scale, also where
    /// the zoom leaves parts of a pixel.
    #[test]
    fn a_painted_page_has_the_size_of_a_tab() {
        let Some(mut painter) = Desk::painter() else {
            return;
        };
        let mut tabs = Desk::tabs();
        // Lines far from the corner, where a wrong scale shows most.
        let body = "<style>p { position: absolute; margin: 0; background: #fff }</style>\
            <div style='height:100vh;background:#08f'></div>\
            <p style='left:0;right:0;bottom:3px;height:4px'></p>\
            <p style='top:0;bottom:0;right:3px;width:4px'></p>";
        let pages = [painter.page("p.html", body), tabs.page("p.html", body)];
        let mut off = Vec::new();
        for (w, h, zoom) in [
            (321, 91, 1.0),
            (100, 50, 1.11),
            (640, 360, 0.333),
            (33, 17, 2.5),
            (301, 201, 1.5),
            (1000, 500, 1.1112),
            (1080, 1920, 1.115625),
        ] {
            for desk in [&mut painter, &mut tabs] {
                (desk.size, desk.zoom) = ((w, h), zoom);
            }
            let (a, b) = (painter.frame(&pages[0], 0), tabs.frame(&pages[1], 0));
            let size = |f: &HtmlFrame| (f.width, f.height);
            assert_eq!(size(&a), size(&b), "{w}x{h} at {zoom}");
            let row = |f: &HtmlFrame| (0..f.width).rev().take(12).map(|x| pixel(f, x, 5)[0]).collect::<Vec<_>>();
            assert!(!Look::of(&a).differs(&Look::of(&b)), "{w}x{h} at {zoom}: {:?}, not {:?}", row(&a), row(&b));
            let (mut most, mut spot) = (0, (0, 0));
            for y in 0..a.height {
                for x in 0..a.width {
                    let (p, q) = (pixel(&a, x, y), pixel(&b, x, y));
                    assert_eq!(p[3], 255, "{w}x{h} at {zoom}: see-through at {x} {y}");
                    // At the very end a tab mixes in the background.
                    if x + 1 < a.width && y + 1 < a.height {
                        let far = (0..3).map(|c| p[c].abs_diff(q[c])).max().unwrap();
                        if far > most {
                            (most, spot) = (far, (x, y));
                        }
                    }
                }
            }
            let column =
                |f: &HtmlFrame| (0..f.height).rev().take(12).map(|y| pixel(f, spot.0, y)[0]).collect::<Vec<_>>();
            if most >= 12 {
                off.push(format!(
                    "{w}x{h} at {zoom}: off by {most} at {spot:?}: {:?}, not {:?}",
                    column(&a),
                    column(&b)
                ));
            }
        }
        assert!(off.is_empty(), "{}", off.join("\n"));
        assert_eq!(painter.r.slow(), None);
    }

    #[test]
    fn every_frame_shows_its_own_time() {
        let Some(mut desk) = Desk::painter() else {
            return;
        };
        let page = desk.page("time.html", TIME);
        // Plays, leaves some out, plays fast, goes back.
        for i in [0, 1, 2, 3, 4, 5, 40, 41, 42, 43, 7, 9, 11, 13, 15, 16, 3, 3, 4] {
            assert_eq!(bar(&desk.frame(&page, i)), i as usize * 4, "frame {i}");
        }
        assert_eq!(desk.r.slow(), None);
    }

    #[test]
    fn a_page_passes_through_the_frames_before() {
        for desk in [Desk::painter(), Some(Desk::tabs())] {
            let Some(mut desk) = desk else { continue };
            let page = desk.page("seen.html", SEEN);
            for i in 0..12 {
                assert_eq!(bar(&desk.frame(&page, i)), (i as usize + 1) * 8, "{i}");
            }
            // A render that goes on at frame 20 of a page.
            let page = desk.page("late.html", SEEN);
            let late = desk.late(&page, 20, Some(0)).unwrap();
            assert_eq!(bar(&late), 21 * 8);
            assert_eq!(bar(&desk.frame(&page, 21)), 22 * 8);
        }
    }

    /// More pages at the same time than there are windows.
    #[test]
    fn many_pages_play_at_the_same_time() {
        let Some(mut desk) = Desk::painter() else {
            return;
        };
        let colors = ["#ff0000", "#00ff00", "#0000ff", "#ffff00", "#ff00ff", "#00ffff"];
        let pages: Vec<PathBuf> =
            colors.iter().enumerate().map(|(n, c)| desk.page(&format!("{n}.html"), &TIME.replace("#00f", c))).collect();
        for i in 1..12 {
            for (page, color) in pages.iter().zip(colors) {
                let f = desk.frame(page, i);
                assert_eq!(bar(&f), i as usize * 4, "{color} at frame {i}");
                let [r, g, b, _] = first_pixel(&f);
                assert_eq!(format!("#{r:02x}{g:02x}{b:02x}"), color, "frame {i}");
            }
        }
        assert_eq!(desk.r.slow(), None);
    }

    #[test]
    fn a_browser_that_ends_is_started_again() {
        let Some(mut desk) = Desk::painter() else {
            return;
        };
        let page = desk.page("seen.html", SEEN);
        desk.r.begin(Ways::new());
        for i in 0..20 {
            if i == 8 {
                let Paint::On(painter) = &mut desk.r.paint else {
                    panic!("no painter");
                };
                painter.process.as_mut().unwrap().child.kill().unwrap();
            }
            assert_eq!(bar(&desk.frame(&page, i)), (i as usize + 1) * 8, "{i}");
        }
        assert_eq!(desk.r.ways().unwrap()[&page], PageWay::Painter);
        assert_eq!(desk.r.slow(), None);
    }

    /// A page that knows it is in a frame: the check has to notice.
    #[test]
    fn a_page_that_comes_out_wrong_is_drawn_in_tabs() {
        let Some(mut desk) = Desk::painter() else {
            return;
        };
        let page = desk.page(
            "framed.html",
            "<div id='r' style='width:200px;height:80px'></div><script>\
             fwSeek = () => { r.style.background = window === top ? '#0f0' : '#f00' }</script>",
        );
        desk.r.begin(Ways::new());
        assert_eq!(first_pixel(&desk.frame(&page, 0)), [255, 0, 0, 255]);
        let until = Instant::now() + LIMIT;
        let lost = loop {
            match desk.r.checked() {
                Err(e) => break e,
                Ok(false) if Instant::now() < until => {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(_) => panic!("nobody noticed"),
            }
        };
        assert!(lost.to_string().contains("framed.html"), "{lost}");
        let lost = lost.downcast::<PainterLost>().unwrap();
        assert_eq!(lost.page.as_ref(), Some(&page));
        // The video starts again.
        desk.r.begin([(page.clone(), PageWay::Tabs)].into());
        assert_eq!(first_pixel(&desk.frame(&page, 0)), [0, 255, 0, 255]);
        // The next one knows it from the start.
        desk.r.begin(Ways::new());
        assert_eq!(first_pixel(&desk.frame(&page, 1)), [0, 255, 0, 255]);
        assert_eq!(desk.r.ways().unwrap()[&page], PageWay::Tabs);
        assert!(desk.r.slow().unwrap().contains("comes out wrong"));
    }

    /// Browsers leave pictures of other sites out of a snapshot.
    #[test]
    fn a_page_with_a_picture_from_the_internet_is_drawn_in_tabs() {
        let Some(mut desk) = Desk::painter() else {
            return;
        };
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let site = format!("http://{}", server.local_addr().unwrap());
        std::thread::spawn(move || {
            // Browsers open connections ahead that stay silent for long.
            for mut stream in server.incoming().flatten() {
                std::thread::spawn(move || {
                    let mut head = [0; 4096];
                    let _ = stream.read(&mut head);
                    let svg = "<svg xmlns='http://www.w3.org/2000/svg' width='99' height='30'>\
                        <rect width='99' height='30' fill='#f00'/></svg>";
                    let _ = write!(
                        stream,
                        "HTTP/1.1 200 OK\r\nContent-Type: image/svg+xml\r\nContent-Length: {}\r\n\
                         Connection: close\r\n\r\n{svg}",
                        svg.len()
                    );
                });
            }
        });
        let body = format!("<img src='{site}/red.svg' style='display:block'>");
        let page = desk.page("photo.html", &body);
        let f = desk.frame(&page, 0);
        assert_eq!((bar(&f), first_pixel(&f)), (99, [255, 0, 0, 255]));
        let slow = desk.r.slow().unwrap();
        assert!(slow.contains(&format!("{site}/red.svg")), "{slow}");
        // Other pages are still painted.
        let page = desk.page("time.html", TIME);
        desk.r.begin(Ways::new());
        assert_eq!(bar(&desk.frame(&page, 5)), 20);
        assert_eq!(desk.r.ways().unwrap()[&page], PageWay::Painter);
    }

    #[test]
    fn the_files_of_a_page_are_known() {
        for desk in [Desk::painter(), Some(Desk::tabs())] {
            let Some(mut desk) = desk else { continue };
            let style = desk.dir.path().join("my style.css");
            std::fs::write(&style, "div{height:20px;background:#00f}").unwrap();
            let page = desk.page("page.html", "<link rel=stylesheet href='my style.css'><div>");
            assert_eq!(bar(&desk.frame(&page, 0)), 320);
            let loaded = desk.r.take_loaded();
            let real = |p: &Path| std::fs::canonicalize(p).ok();
            let files: Vec<_> = loaded.iter().filter_map(|u| real(&path_of(u)?)).collect();
            for file in [&style, &page] {
                assert!(files.contains(&real(file).unwrap()), "{loaded:?}");
            }
        }
    }

    #[test]
    fn painters_at_the_same_time_have_their_own_profiles() {
        let home = tempfile::tempdir().unwrap();
        let first = Profile::claim(home.path()).unwrap();
        let second = Profile::claim(home.path()).unwrap();
        assert_ne!(first.dir, second.dir);
        let dir = first.dir.clone();
        drop(first);
        assert_eq!(Profile::claim(home.path()).unwrap().dir, dir);
    }

    /// A Wisply Motion that was killed leaves its browser open.
    #[test]
    fn a_browser_that_was_left_open_is_closed() {
        let Some(exe) = find_browser() else {
            eprintln!("skipped: no browser");
            return;
        };
        let home = tempfile::tempdir().unwrap();
        let profile = Profile::claim(home.path()).unwrap();
        let (mut left, _) = launch(&exe, &profile.dir, &[], "about:blank", LIMIT).unwrap();
        let before = (profile.address(), profile.dir.join("lockfile").exists());
        profile.end_leftover();
        let until = Instant::now() + LIMIT * 2;
        while left.try_wait().unwrap().is_none() {
            if Instant::now() > until {
                let _ = left.kill();
                panic!("it is still open, {before:?}");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(!profile.dir.join(PORT_FILE).exists());
        // Nothing to close: no waiting either.
        let start = Instant::now();
        profile.end_leftover();
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
