use std::env;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Condvar, LazyLock, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use regex::{Captures, Regex};
use wisply_core::Fail;

use super::super::doctor::ytdlp as copy;
use super::super::game;

const FFMPEG_SPOTS: &[&str] = &[r"C:\ffmpeg\bin\ffmpeg.exe", "/opt/homebrew/bin/ffmpeg", "/usr/local/bin/ffmpeg"];
const TICK: Duration = Duration::from_millis(50);
const FIRST_TICK: Duration = Duration::from_millis(2);
/// A helper that does not work at all for this long while a game runs was stopped from outside.
const HELD: Duration = Duration::from_secs(10);
const HELD_LIFE: Duration = Duration::from_secs(120);
/// The helpers of `run` that work for one answer only. Nobody reads it once the daemon has ended.
const TIED: &[&str] = &["ffmpeg", "yt-dlp"];
/// The helper that does its work by itself. yt-dlp waits for the network and for its own helper (deno) for seconds
/// and uses no processor time meanwhile, so standing still says nothing about it.
const ALONE: &str = "ffmpeg";
/// YouTube asks a network that loaded a lot for a login. That lasts a while, and each try takes seconds.
const WALL_LIFE: Duration = Duration::from_secs(600);
const TIED_END: Duration = Duration::from_secs(1);
const ERR_CHARS: usize = 160;
/// The page as yt-dlp read it, in the folder of a video. Its addresses hold for hours.
pub const PAGE: &str = "sub.info.json";
const PAGE_LIFE: Duration = Duration::from_secs(3 * 3600);
const FETCH_WAIT: Duration = Duration::from_secs(30);
const START_WAIT: Duration = Duration::from_secs(20);
pub const PIECES: &str = "-request_size";
/// 8 frames of a 10 s part: 256 KB 6 to 7 s, 1 MB 10 s, 4 MB over 14 s.
pub const PIECE_BYTES: &str = "262144";

static STARTS: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());
static BOUNDED: Mutex<Vec<(PathBuf, bool)>> = Mutex::new(Vec::new());

static TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^>]+>").expect("tag"));
static CUE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(\d+:\d\d:\d\d[.,]\d+|\d+:\d\d[.,]\d+)\s+-->").expect("cue"));
static NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\W*(?:(?:intro |outro |background |upbeat |sad |soft )?(?:music|musik|applause|applaus|laughter|lachen|silence|stille)|♪+)\W*$",
    )
    .expect("noise")
});
/// A time in an answer, or words in quotes: a clock on the screen is no time of the video.
static TIME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""[^"\n]*"|\b\d{1,2}(?::[0-5]\d){1,2}\b"#).expect("time"));
static AGENT: LazyLock<ureq::Agent> =
    LazyLock::new(|| ureq::Agent::config_builder().http_status_as_error(false).build().into());

/// One ffmpeg takes several cores, so only some work at once, however many videos are watched.
static SLOTS: LazyLock<Slots> = LazyLock::new(|| Slots::new(cores() / 3));
/// Each yt-dlp starts a Python of its own.
static LOADS: LazyLock<Slots> = LazyLock::new(|| Slots::new(cores() / 3));
/// The helpers that were stopped from outside, and when.
static STOPPED_HELPERS: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// When YouTube last asked for a login.
static WALL: Mutex<Option<Instant>> = Mutex::new(None);

static TIES: Ties = Ties { ending: AtomicBool::new(false), running: AtomicUsize::new(0) };

pub type Seg = (f64, String);

pub struct Ran {
    pub ok: bool,
    pub bytes: Vec<u8>,
    pub out: String,
    pub err: String,
}

impl Ran {
    pub fn why(&self) -> String {
        last_line(&self.err)
    }

    pub fn walled(&self) -> bool {
        !self.ok && self.err.contains("not a bot")
    }
}

pub fn last_line(text: &str) -> String {
    let line = text.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("unknown error");
    line.chars().take(ERR_CHARS).collect()
}

pub fn which(name: &str) -> Option<PathBuf> {
    let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
    let path = env::var_os("PATH")?;
    env::split_paths(&path).map(|dir| dir.join(&file)).find(|p| p.is_file())
}

pub fn ffmpeg(home: &Path) -> Option<PathBuf> {
    let own = home.join("bin").join(if cfg!(windows) { "ffmpeg.exe" } else { "ffmpeg" });
    which("ffmpeg")
        .or_else(|| own.is_file().then_some(own))
        .or_else(|| FFMPEG_SPOTS.iter().map(PathBuf::from).find(|p| p.is_file()))
}

pub fn need_ffmpeg(home: &Path) -> Result<PathBuf, Fail> {
    ffmpeg(home).ok_or_else(|| {
        Fail::hint(
            "ffmpeg is not installed",
            if cfg!(windows) { "winget install Gyan.FFmpeg" } else { "install ffmpeg" },
        )
    })
}

/// True when the program answers `--version`. A pip launcher whose Python was removed is still on PATH but
/// ends at once without a word; only programs that answered are remembered, so a repaired one counts next time.
pub fn starts(exe: &Path) -> bool {
    if STARTS.lock().is_ok_and(|seen| seen.iter().any(|p| p == exe)) {
        return true;
    }
    let ok = run(exe, &["--version".to_string()], START_WAIT).is_ok_and(|r| r.ok && !r.out.trim().is_empty());
    if ok && let Ok(mut seen) = STARTS.lock() {
        seen.push(exe.to_path_buf());
    }
    ok
}

/// True when this ffmpeg can ask a server for one piece after the other (`-request_size`, newer versions only). Without
/// it a stream is asked for as a whole, which YouTube slows down so far that no picture arrives.
pub fn bounded(ffmpeg: &Path) -> bool {
    let Ok(mut seen) = BOUNDED.lock() else { return false };
    if let Some((_, can)) = seen.iter().find(|(p, _)| p == ffmpeg) {
        return *can;
    }
    let args = ["-hide_banner", "-h", "protocol=https"].map(String::from);
    let Ok(ran) = run(ffmpeg, &args, START_WAIT) else { return false };
    let can = ran.out.contains(PIECES);
    seen.push((ffmpeg.to_path_buf(), can));
    can
}

/// A yt-dlp on PATH that does not start, so Wisply uses its own copy instead.
pub fn broken_ytdlp() -> Option<PathBuf> {
    which("yt-dlp").filter(|p| !starts(p))
}

pub fn ytdlp(home: &Path) -> Result<PathBuf, Fail> {
    if let Some(own) = copy::own(home) {
        return Ok(own);
    }
    let system = which("yt-dlp");
    if let Some(path) = system.as_ref().filter(|p| starts(p)) {
        return Ok(path.clone());
    }
    Err(match system {
        Some(bad) => Fail::hint(
            format!("yt-dlp at {} does not start (its Python is probably gone)", bad.display()),
            "wisply doctor --fix (gets Wisply its own copy)",
        ),
        None => Fail::hint(
            "yt-dlp is not installed",
            if cfg!(windows) { "winget install yt-dlp.yt-dlp" } else { "install yt-dlp" },
        ),
    })
}

/// Runs yt-dlp. It tries once more when a newer version could be had after a failure, or when its program was
/// exchanged at that very moment.
pub fn run_ytdlp(home: &Path, args: &[String], limit: Duration) -> Result<Ran, Fail> {
    let exe = ytdlp(home)?;
    let ran = run(&exe, args, limit);
    let again = match &ran {
        Ok(ran) => !ran.ok && copy::refreshed(home),
        Err(_) => !exe.is_file(),
    };
    if again { run(&ytdlp(home)?, args, limit) } else { ran }
}

/// The page of a video, when it was read within the last hours.
fn page_of(dir: &Path) -> Option<PathBuf> {
    let page = dir.join(PAGE);
    let age = page.metadata().ok()?.modified().ok()?.elapsed().ok()?;
    (age < PAGE_LIFE).then_some(page)
}

/// Runs yt-dlp on a video: on the page it has read already, and on the link when there is none or when the site
/// no longer takes what the page says.
pub fn run_on(home: &Path, dir: &Path, url: &str, args: &[String], limit: Duration) -> Result<Ran, Fail> {
    let with = |more: &[String]| [args, more].concat();
    if let Some(page) = page_of(dir) {
        let exe = ytdlp(home)?;
        match run(&exe, &with(&["--load-info-json".to_string(), page.display().to_string()]), limit) {
            Ok(ran) if ran.ok => return Ok(ran),
            Err(late) if exe.is_file() => return Err(late),
            _ => {
                let _ = std::fs::remove_file(&page);
            }
        }
    }
    run_ytdlp(home, &with(&[url.to_string()]), limit)
}

fn drain(mut pipe: impl Read + Send + 'static) -> thread::JoinHandle<Vec<u8>> {
    thread::spawn(move || {
        let mut raw = Vec::new();
        let _ = pipe.read_to_end(&mut raw);
        raw
    })
}

/// What the end of the daemon has to know about its helpers.
struct Ties {
    ending: AtomicBool,
    running: AtomicUsize,
}

/// One helper that ends with the daemon, counted from before its start until it is gone.
struct Tie<'a>(&'a Ties);

impl Ties {
    fn tie(&self) -> Tie<'_> {
        self.running.fetch_add(1, Ordering::SeqCst);
        Tie(self)
    }

    /// Ends the helpers and waits until they are gone, at most `limit`.
    fn end(&self, limit: Duration) {
        self.ending.store(true, Ordering::SeqCst);
        let start = Instant::now();
        while self.running.load(Ordering::SeqCst) > 0 && start.elapsed() < limit {
            thread::sleep(Duration::from_millis(5));
        }
    }
}

impl Tie<'_> {
    fn ending(&self) -> bool {
        self.0.ending.load(Ordering::SeqCst)
    }
}

impl Drop for Tie<'_> {
    fn drop(&mut self) {
        self.0.running.fetch_sub(1, Ordering::SeqCst);
    }
}

/// The last thing the daemon does: without it an ffmpeg works on for nobody, with hundreds of MB.
pub fn end_helpers() {
    TIES.end(TIED_END);
}

fn cores() -> usize {
    thread::available_parallelism().map_or(4, usize::from)
}

struct Slots {
    left: Mutex<usize>,
    freed: Condvar,
}

struct Slot<'a>(&'a Slots);

impl Slots {
    fn new(most: usize) -> Slots {
        Slots { left: Mutex::new(most.clamp(2, 6)), freed: Condvar::new() }
    }

    fn take(&self) -> Option<Slot<'_>> {
        let mut left = self.left.lock().ok()?;
        while *left == 0 {
            left = self.freed.wait(left).ok()?;
        }
        *left -= 1;
        Some(Slot(self))
    }
}

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        if let Ok(mut left) = self.0.left.lock() {
            *left += 1;
        }
        self.0.freed.notify_one();
    }
}

/// Whether a helper still works, told from the processor time it has used.
struct Pulse {
    used: Option<u64>,
    since: Instant,
}

impl Pulse {
    fn still(&mut self, used: Option<u64>, now: Instant) -> bool {
        if used.is_none() || used != self.used {
            (self.used, self.since) = (used, now);
            return false;
        }
        now.saturating_duration_since(self.since) >= HELD
    }
}

#[cfg(windows)]
fn used_time(child: &Child) -> Option<u64> {
    use std::ffi::c_void;
    use std::os::windows::io::AsRawHandle;
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetProcessTimes(
            process: *mut c_void,
            made: *mut u64,
            ended: *mut u64,
            kernel: *mut u64,
            user: *mut u64,
        ) -> i32;
    }
    let (mut made, mut ended, mut kernel, mut user) = (0, 0, 0, 0);
    let ok = unsafe { GetProcessTimes(child.as_raw_handle(), &mut made, &mut ended, &mut kernel, &mut user) };
    (ok != 0).then_some(kernel + user)
}

#[cfg(not(windows))]
fn used_time(_: &Child) -> Option<u64> {
    None
}

/// Below the programs in front, so that a game or a page stays smooth.
fn lower(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL: u32 = 0x0000_4000;
        cmd.creation_flags(NO_WINDOW | BELOW_NORMAL);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// True while YouTube wants a login from this network.
pub fn walled() -> bool {
    WALL.lock().is_ok_and(|wall| wall.is_some_and(|at| at.elapsed() < WALL_LIFE))
}

fn walled_since(asked: Instant) -> bool {
    WALL.lock().is_ok_and(|wall| wall.is_some_and(|at| at >= asked))
}

fn note_wall(ran: &Ran) {
    if let Ok(mut wall) = WALL.lock() {
        if ran.walled() {
            *wall = Some(Instant::now());
        } else if ran.ok {
            *wall = None;
        }
    }
}

pub fn wall_fail() -> Fail {
    Fail::hint(
        "YouTube wants a login from this network for now, so the video cannot be loaded",
        "wisply watch <link> \"question\" without --frames, --at and --local (Gemini opens the link by itself, needs its key), or wisply listen <link> (captions in the browser)",
    )
}

fn held_fail(name: &str) -> Fail {
    Fail::new(format!("{name} got no computing time for {} s while a game runs", HELD.as_secs()))
}

/// True when this helper was stopped a moment ago and the game still runs: asking again would only wait.
fn held_lately(name: &str) -> bool {
    let lately =
        STOPPED_HELPERS.lock().is_ok_and(|seen| seen.iter().any(|(n, at)| n == name && at.elapsed() < HELD_LIFE));
    lately && !game::running().is_empty()
}

fn note_held(name: &str) {
    if let Ok(mut seen) = STOPPED_HELPERS.lock() {
        seen.retain(|(n, _)| n != name);
        seen.push((name.to_string(), Instant::now()));
    }
}

#[derive(Debug, PartialEq)]
enum End {
    Done(bool),
    Late,
    Held,
}

/// `alone`: standing still means that it was stopped from outside.
fn wait(child: &mut Child, limit: Duration, tie: Option<Tie<'_>>, alone: bool) -> End {
    let start = Instant::now();
    let mut pulse = Pulse { used: None, since: start };
    let end = loop {
        match child.try_wait() {
            Ok(Some(status)) => return End::Done(status.success()),
            Ok(None) if start.elapsed() < limit && !tie.as_ref().is_some_and(Tie::ending) => {}
            _ => break End::Late,
        }
        if alone && tie.is_some() && pulse.still(used_time(child), Instant::now()) {
            if !game::running().is_empty() {
                break End::Held;
            }
            pulse.since = Instant::now();
        }
        thread::sleep((start.elapsed() / 10).clamp(FIRST_TICK, TICK));
    };
    let _ = child.kill();
    let _ = child.wait();
    end
}

/// Runs a program for one answer: ffmpeg and yt-dlp end with the daemon. One that writes a file the user keeps, as
/// a recording, goes through `run_cmd` and finishes it.
pub fn run(exe: &Path, args: &[String], limit: Duration) -> Result<Ran, Fail> {
    let mut cmd = Command::new(exe);
    cmd.args(args);
    let name = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let tied = TIED.iter().any(|t| name.starts_with(t));
    if tied && held_lately(&name) {
        return Err(held_fail(&name));
    }
    let on_youtube = name.starts_with("yt-dlp") && args.iter().any(|a| super::watch::youtube(a).is_some());
    let asked = Instant::now();
    let _slot = tied.then(|| if name.starts_with("ffmpeg") { SLOTS.take() } else { LOADS.take() });
    if on_youtube && walled_since(asked) {
        return Err(wall_fail());
    }
    let tie = tied.then(|| TIES.tie());
    let ran = run_tied(cmd, limit, tie)?;
    if on_youtube {
        note_wall(&ran);
    }
    Ok(ran)
}

pub fn run_cmd(cmd: Command, limit: Duration) -> Result<Ran, Fail> {
    run_tied(cmd, limit, None)
}

fn run_tied(mut cmd: Command, limit: Duration, tie: Option<Tie<'_>>) -> Result<Ran, Fail> {
    if tie.as_ref().is_some_and(Tie::ending) {
        return Err(Fail::new("the wisply daemon is stopping"));
    }
    let exe = Path::new(cmd.get_program());
    let name = exe.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if tie.is_some() {
        lower(&mut cmd);
    } else {
        crate::hidden::hide(&mut cmd);
    }
    let mut child = cmd.spawn().map_err(|e| Fail::new(format!("could not start {name}: {e}")))?;
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    let done = wait(&mut child, limit, tie, name.starts_with(ALONE));
    let bytes = |h: Option<thread::JoinHandle<Vec<u8>>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
    let (bytes, err) = (bytes(out), String::from_utf8_lossy(&bytes(err)).into_owned());
    let out = String::from_utf8_lossy(&bytes).into_owned();
    match done {
        End::Done(ok) => Ok(Ran { ok, bytes, out, err }),
        End::Late => Err(Fail::new(format!("{name} took longer than {} s", limit.as_secs()))),
        End::Held => {
            note_held(&name);
            Err(held_fail(&name))
        }
    }
}

pub fn run_merged(mut cmd: Command, limit: Duration) -> Result<Ran, Fail> {
    let name = Path::new(cmd.get_program()).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let failed = |e: std::io::Error| Fail::new(format!("could not start {name}: {e}"));
    let (reader, writer) = std::io::pipe().map_err(failed)?;
    cmd.stdin(Stdio::null()).stdout(writer.try_clone().map_err(failed)?).stderr(writer);
    crate::hidden::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(failed)?;
    drop(cmd);
    let text = drain(reader);
    let done = wait(&mut child, limit, None, false);
    let bytes = text.join().unwrap_or_default();
    let out = String::from_utf8_lossy(&bytes).into_owned();
    match done {
        End::Done(ok) => Ok(Ran { ok, bytes, out, err: String::new() }),
        _ => Err(Fail::new(format!("{name} took longer than {} s", limit.as_secs()))),
    }
}

pub fn fetch(url: &str) -> Result<Vec<u8>, Fail> {
    let mut resp = AGENT
        .get(url)
        .config()
        .timeout_global(Some(FETCH_WAIT))
        .build()
        .header("User-Agent", "Mozilla/5.0 wisply")
        .call()
        .map_err(|e| Fail::new(format!("download failed: {e}")))?;
    if resp.status().as_u16() != 200 {
        return Err(Fail::new(format!("download failed: HTTP {}", resp.status().as_u16())));
    }
    resp.body_mut().with_config().limit(u64::MAX).read_to_vec().map_err(|e| Fail::new(format!("download failed: {e}")))
}

pub fn clock(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A time to the tenth, for pictures that lie close together.
pub fn fine_clock(s: f64) -> String {
    let tenths = (s.max(0.0) * 10.0).round() as u64;
    format!("{}.{}", clock((tenths / 10) as f64), tenths % 10)
}

/// The start of an ffmpeg call that reads a file, or a stream with its `heads`, from `lo` on. A stream is asked for
/// bit by bit.
pub fn input(ffmpeg: &Path, src: &str, heads: Option<&str>, lo: f64, span: Option<f64>) -> Vec<String> {
    let mut args: Vec<String> = ["-loglevel", "error", "-nostdin", "-ss"].map(String::from).to_vec();
    args.push(format!("{lo:.3}"));
    args.extend(span.into_iter().flat_map(|s| ["-t".to_string(), format!("{s:.3}")]));
    if let Some(heads) = heads {
        if !heads.is_empty() {
            args.extend(["-headers".into(), heads.to_string()]);
        }
        if bounded(ffmpeg) {
            args.extend([PIECES.into(), PIECE_BYTES.into()]);
        }
    }
    args.extend(["-i".into(), src.to_string()]);
    args
}

/// The times in an answer, in seconds.
pub fn times_in(text: &str) -> Vec<f64> {
    TIME.find_iter(text).filter(|m| !m.as_str().starts_with('"')).map(|m| stamp(m.as_str())).collect()
}

/// The answer with all its times moved by `by` seconds.
pub fn moved(text: &str, by: f64) -> String {
    let one = |m: &Captures<'_>| if m[0].starts_with('"') { m[0].to_string() } else { clock(stamp(&m[0]) + by) };
    TIME.replace_all(text, one).into_owned()
}

pub fn seconds(text: Option<&str>) -> Result<Option<f64>, ()> {
    let Some(text) = text.filter(|t| !t.is_empty()) else { return Ok(None) };
    text.split(':')
        .try_fold(0.0, |total, part| part.trim().parse::<f64>().map(|v| total * 60.0 + v))
        .map(Some)
        .map_err(|_| ())
}

fn stamp(t: &str) -> f64 {
    let parts: Vec<f64> = t.replace(',', ".").split(':').filter_map(|p| p.parse().ok()).collect();
    parts.iter().fold(0.0, |total, v| total * 60.0 + v)
}

pub fn noise(text: &str) -> bool {
    NOISE.is_match(text)
}

pub fn vtt_segments(text: &str) -> Vec<Seg> {
    let mut segs: Vec<Seg> = Vec::new();
    let text = text.replace('\r', "");
    for block in text.split("\n\n") {
        let rows: Vec<&str> = block.lines().collect();
        let Some(at) = rows.iter().position(|r| r.contains("-->")) else { continue };
        let Some(m) = CUE.captures(rows[at]) else { continue };
        let start = stamp(&m[1]);
        for line in &rows[at + 1..] {
            let line = TAG.replace_all(line, "").split_whitespace().collect::<Vec<_>>().join(" ");
            if !line.is_empty() && segs.last().is_none_or(|(_, last)| *last != line) {
                segs.push((start, line));
            }
        }
    }
    segs
}

pub fn lines_of(segs: &[Seg], offset: f64, lo: Option<f64>, hi: Option<f64>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut last = String::new();
    for (start, text) in segs {
        let t = start + offset;
        if lo.is_some_and(|lo| t < lo - 1.0) || hi.is_some_and(|hi| t > hi) {
            continue;
        }
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() || noise(&text) || text == last {
            continue;
        }
        out.push(format!("{} {text}", clock(t)));
        last = text;
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_yt_dlp_that_doctor_installed_wins() {
        let home = std::env::temp_dir().join(format!("wisply-ownytdlp-{}", std::process::id()));
        let bin = home.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let own = bin.join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" });
        std::fs::write(&own, b"x").unwrap();
        assert_eq!(super::ytdlp(&home).ok(), Some(own));
        let _ = std::fs::remove_dir_all(&home);
    }

    use super::*;

    #[test]
    fn a_helper_without_any_work_is_noticed() {
        let start = Instant::now();
        let mut pulse = Pulse { used: None, since: start };
        assert!(!pulse.still(Some(5), start));
        assert!(!pulse.still(Some(5), start + HELD / 2));
        assert!(!pulse.still(Some(6), start + HELD), "it has worked meanwhile");
        assert!(!pulse.still(Some(6), start + HELD * 3 / 2));
        assert!(pulse.still(Some(6), start + HELD * 2));
        assert!(!pulse.still(None, start + HELD * 9), "a system that does not tell stops nothing");
    }

    #[test]
    fn only_some_ffmpeg_work_at_once() {
        let slots = Slots::new(1);
        let (now, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        thread::scope(|s| {
            for _ in 0..8 {
                s.spawn(|| {
                    let _slot = slots.take();
                    most.fetch_max(now.fetch_add(1, Ordering::SeqCst) + 1, Ordering::SeqCst);
                    thread::sleep(Duration::from_millis(5));
                    now.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        assert!(most.into_inner() <= 2);
        assert_eq!(*slots.left.lock().unwrap(), 2);
    }

    #[test]
    fn a_stored_page_counts_for_hours_only() {
        let dir = std::env::temp_dir().join(format!("wisply-page-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(page_of(&dir), None);
        let page = dir.join(PAGE);
        std::fs::write(&page, b"{}").unwrap();
        assert_eq!(page_of(&dir).as_ref(), Some(&page));
        let file = std::fs::File::options().write(true).open(&page).unwrap();
        file.set_modified(std::time::SystemTime::now() - PAGE_LIFE).unwrap();
        assert_eq!(page_of(&dir), None);
        drop(file);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn the_link_is_read_again_when_its_stored_page_no_longer_works() {
        use std::os::unix::fs::PermissionsExt;
        let home = std::env::temp_dir().join(format!("wisply-run-on-{}", std::process::id()));
        std::fs::create_dir_all(home.join("bin")).unwrap();
        let tool = home.join("bin").join("yt-dlp");
        let script = "#!/bin/sh\ncase \"$*\" in *--load-info-json*) exit 1 ;; esac\necho \"$*\"\n";
        std::fs::write(&tool, script).unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        std::fs::write(home.join(PAGE), b"{}").unwrap();
        let ran = run_on(&home, &home, "https://example.com/v", &["-g".to_string()], START_WAIT).unwrap();
        assert!(ran.ok && ran.out.trim() == "-g https://example.com/v", "{}", ran.out);
        assert!(!home.join(PAGE).exists());
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_login_wall_is_remembered_until_a_video_loads() {
        let ran = |ok: bool, err: &str| Ran { ok, bytes: Vec::new(), out: String::new(), err: err.into() };
        let asked = Instant::now();
        note_wall(&ran(false, "ERROR: [youtube] x: Private video"));
        assert!(!walled(), "another error is no wall");
        note_wall(&ran(false, "ERROR: [youtube] x: Sign in to confirm you\u{2019}re not a bot. Use --cookies"));
        assert!(walled() && walled_since(asked));
        assert!(!walled_since(Instant::now() + Duration::from_secs(1)), "a later call may try again");
        note_wall(&ran(true, ""));
        assert!(!walled());
    }

    #[test]
    fn captions_read_like_2x() {
        let vtt = "WEBVTT\n\n00:00:01.000 --> 00:00:03.000\n<c>Hello</c> there\n\n00:01.500 --> 00:04.000\nHello there\n\n1:02:03.000 --> 1:02:05.000\n[Music]\nbye\n";
        let segs = vtt_segments(vtt);
        assert_eq!(segs, vec![(1.0, "Hello there".into()), (3723.0, "[Music]".into()), (3723.0, "bye".into())]);
        assert_eq!(lines_of(&segs, 0.0, None, None), vec!["0:01 Hello there", "1:02:03 bye"]);
        assert_eq!(lines_of(&segs, 0.0, Some(100.0), None), vec!["1:02:03 bye"]);
        assert_eq!(seconds(Some("1:30")), Ok(Some(90.0)));
        assert!(seconds(Some("x")).is_err());
        assert_eq!(clock(3723.0), "1:02:03");
        assert_eq!(
            (fine_clock(458.24), fine_clock(59.97), fine_clock(-1.0)),
            ("7:38.2".into(), "1:00.0".into(), "0:00.0".into())
        );
        let said = "[0:01]-[0:10] the timer shows \"0:30\" in 16:9, 1:00:05 end";
        assert_eq!(times_in(said), vec![1.0, 10.0, 3605.0]);
        assert_eq!(moved(said, 60.0), "[1:01]-[1:10] the timer shows \"0:30\" in 16:9, 1:01:05 end");
        assert!(noise("♪♪") && noise("[Applause]") && !noise("music is great"));
        assert_eq!(last_line("a\nlast one\n\n"), "last one");
    }

    #[test]
    fn a_helper_ends_with_the_daemon_and_a_recording_does_not() {
        let sleeper = || {
            let mut cmd = Command::new(if cfg!(windows) { "ping" } else { "sleep" });
            cmd.args(if cfg!(windows) { ["-n", "4", "127.0.0.1"].as_slice() } else { ["3"].as_slice() });
            cmd
        };
        let ties = Ties { ending: AtomicBool::new(false), running: AtomicUsize::new(0) };
        thread::scope(|s| {
            let tie = ties.tie();
            let helper = s.spawn(|| run_tied(sleeper(), START_WAIT, Some(tie)).is_err());
            let kept = s.spawn(|| run_cmd(sleeper(), START_WAIT).is_ok_and(|r| r.ok));
            thread::sleep(Duration::from_millis(300));
            let start = Instant::now();
            ties.end(START_WAIT);
            assert!(start.elapsed() < Duration::from_secs(2), "{:?}", start.elapsed());
            assert_eq!(ties.running.load(Ordering::SeqCst), 0);
            assert!(helper.join().unwrap() && kept.join().unwrap());
        });
        assert!(run_tied(sleeper(), START_WAIT, Some(ties.tie())).is_err_and(|f| f.msg.contains("stopping")));
    }

    #[test]
    fn a_merged_run_has_both_streams_in_the_order_they_came() {
        let mut cmd = Command::new(if cfg!(windows) { "cmd" } else { "sh" });
        cmd.args(if cfg!(windows) {
            ["/C", "echo one& echo two 1>&2& echo three"]
        } else {
            ["-c", "echo one; echo two 1>&2; echo three"]
        });
        let ran = run_merged(cmd, Duration::from_secs(20)).expect("ran");
        let words: Vec<&str> = ran.out.split_whitespace().collect();
        assert!(ran.ok && ran.err.is_empty());
        assert_eq!(words, ["one", "two", "three"]);
    }
}
