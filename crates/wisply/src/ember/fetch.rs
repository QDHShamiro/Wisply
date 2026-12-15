//! Downloads for `wisply ember setup`: they go on where they stopped (HTTP Range), try again when the connection
//! breaks, pause while a game runs, and hash while the bytes come in, so a 20 GB model is read only once.

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use sha2::{Digest, Sha256};

use crate::daemon::game;

const CHUNK: usize = 1 << 20;
const MB: u64 = 1 << 20;
const TRIES: u32 = 30;
/// How often (in bytes) the download looks for a running game.
const GAME_CHECK: u64 = 256 * MB;
const GAME_WAIT: Duration = Duration::from_secs(30);
const STEP_PERCENT: u64 = 10;

pub struct Want<'a> {
    pub url: String,
    pub dest: PathBuf,
    pub size: u64,
    pub sha256: &'a str,
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

/// The file while it loads.
pub fn part_of(dest: &Path) -> PathBuf {
    with_suffix(dest, ".part")
}

/// Written once the hash matched, so the next setup does not read 20 GB again.
pub fn mark_of(dest: &Path) -> PathBuf {
    with_suffix(dest, ".sha256")
}

pub fn done(w: &Want) -> bool {
    fs::metadata(&w.dest).is_ok_and(|m| m.len() == w.size)
        && fs::read_to_string(mark_of(&w.dest)).is_ok_and(|t| t.trim() == w.sha256)
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .timeout_per_read(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .build()
        .into()
}

/// Says how far it is every 10 percent, with speed and time left.
struct Progress {
    name: String,
    size: u64,
    next: u64,
    since: Instant,
    from: u64,
}

impl Progress {
    fn new(name: &str, size: u64, have: u64) -> Progress {
        let done = (have * 100).checked_div(size).unwrap_or(0);
        Progress {
            name: name.into(),
            size,
            next: (done / STEP_PERCENT + 1) * STEP_PERCENT,
            since: Instant::now(),
            from: have,
        }
    }

    fn tick(&mut self, have: u64, say: &mut dyn FnMut(String)) {
        let pct = (have * 100).checked_div(self.size).unwrap_or(100);
        if pct < self.next || pct >= 100 {
            return;
        }
        let shown = pct / STEP_PERCENT * STEP_PERCENT;
        let secs = self.since.elapsed().as_secs_f64().max(0.1);
        let rate = have.saturating_sub(self.from) as f64 / secs;
        let left = if rate > 0.0 { ((self.size - have) as f64 / rate / 60.0).ceil() as u64 } else { 0 };
        say(format!(
            "{}: {shown}% ({} of {} MB, {:.0} MB/s, about {left} min left)",
            self.name,
            have / MB,
            self.size / MB,
            rate / MB as f64
        ));
        self.next = shown + STEP_PERCENT;
    }
}

fn wait_for_games(name: &str, pause: bool, say: &mut dyn FnMut(String)) {
    if !pause {
        return;
    }
    let mut told = false;
    loop {
        let playing = game::running();
        if playing.is_empty() {
            if told {
                say(format!("{name}: the game is closed, the download goes on"));
            }
            return;
        }
        if !told {
            say(format!("{name}: paused while {playing} runs, it goes on by itself afterwards"));
            told = true;
        }
        thread::sleep(GAME_WAIT);
    }
}

fn hash_prefix(part: &Path, digest: &mut Sha256) -> Result<u64, String> {
    let mut file = File::open(part).map_err(|e| format!("cannot read {} ({e})", part.display()))?;
    let (mut buf, mut read) = (vec![0u8; CHUNK], 0u64);
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("cannot read {} ({e})", part.display()))?;
        if n == 0 {
            return Ok(read);
        }
        digest.update(&buf[..n]);
        read += n as u64;
    }
}

struct Pull<'a> {
    w: &'a Want<'a>,
    part: PathBuf,
    have: u64,
    digest: Sha256,
    pause: bool,
}

impl Pull<'_> {
    fn restart(&mut self) -> Result<(), String> {
        self.have = 0;
        self.digest = Sha256::new();
        File::create(&self.part).map(|_| ()).map_err(|e| format!("cannot write {} ({e})", self.part.display()))
    }

    /// One connection: reads until the end, a break, or a game that starts (then it returns early and the caller
    /// waits for the game to end).
    fn once(
        &mut self,
        agent: &ureq::Agent,
        progress: &mut Progress,
        say: &mut dyn FnMut(String),
    ) -> Result<(), String> {
        let mut req = agent.get(&self.w.url);
        if self.have > 0 {
            req = req.header("Range", format!("bytes={}-", self.have));
        }
        let mut resp = req.call().map_err(|e| format!("no connection ({e})"))?;
        match resp.status().as_u16() {
            206 => {}
            200 if self.have > 0 => self.restart()?,
            200 => {}
            416 => {
                self.restart()?;
                return Err("the server did not take the resume point, starting over".into());
            }
            code => return Err(format!("the server answered {code}")),
        }
        let mut out = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.part)
            .map_err(|e| format!("cannot write {} ({e})", self.part.display()))?;
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        let (mut buf, mut since_check) = (vec![0u8; CHUNK], 0u64);
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("the connection broke off ({e})"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("cannot write {} ({e})", self.part.display()))?;
            self.digest.update(&buf[..n]);
            self.have += n as u64;
            since_check += n as u64;
            progress.tick(self.have, say);
            if since_check >= GAME_CHECK {
                since_check = 0;
                if self.pause && !game::running().is_empty() {
                    return Ok(());
                }
            }
        }
        out.flush().map_err(|e| e.to_string())?;
        if self.have < self.w.size {
            return Err("the connection ended early".into());
        }
        Ok(())
    }
}

/// Loads `w` to its place; `pause` holds it while a game runs.
pub fn get(w: &Want, pause: bool, say: &mut dyn FnMut(String)) -> Result<(), String> {
    if done(w) {
        return Ok(());
    }
    let name = w.dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some(dir) = w.dest.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {} ({e})", dir.display()))?;
    }
    let part = part_of(&w.dest);
    let mut pull = Pull { w, part, have: 0, digest: Sha256::new(), pause };
    if fs::metadata(&pull.part).is_ok_and(|m| m.len() > 0 && m.len() <= w.size) {
        pull.have = hash_prefix(&pull.part, &mut pull.digest)?;
        say(format!("{name}: going on at {} of {} MB", pull.have / MB, w.size / MB));
    } else {
        pull.restart()?;
    }
    let (agent, mut tries) = (agent(), 0u32);
    let mut progress = Progress::new(&name, w.size, pull.have);
    while pull.have < w.size {
        wait_for_games(&name, pause, say);
        let before = pull.have;
        if let Err(e) = pull.once(&agent, &mut progress, say) {
            // A try that got further does not count against the limit.
            tries = if pull.have > before { 1 } else { tries + 1 };
            if tries >= TRIES {
                return Err(format!("{name}: {e} ({TRIES} tries); run the setup again, it goes on from here"));
            }
            let wait = u64::from(tries.min(6)) * 10;
            say(format!("{name}: {e}, trying again in {wait} s"));
            thread::sleep(Duration::from_secs(wait));
        }
    }
    let got = hex(&pull.digest.finalize());
    if got != w.sha256 {
        let _ = fs::remove_file(&pull.part);
        return Err(format!(
            "{name}: sha256 is wrong (got {}, want {}), the file was deleted",
            &got[..12],
            &w.sha256[..12]
        ));
    }
    fs::rename(&pull.part, &w.dest).map_err(|e| format!("cannot move {} ({e})", w.dest.display()))?;
    fs::write(mark_of(&w.dest), w.sha256).map_err(|e| format!("cannot write {} ({e})", mark_of(&w.dest).display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn progress_speaks_every_ten_percent_once() {
        let mut said = Vec::new();
        let mut progress = Progress::new("m.gguf", 1000, 0);
        for have in [50, 100, 120, 350, 1000] {
            progress.tick(have, &mut |line| said.push(line));
        }
        let steps: Vec<&str> = said.iter().filter_map(|l| l.split(": ").nth(1)?.split('%').next()).collect();
        assert_eq!(steps, ["10", "30"], "{said:?}");
    }

    #[test]
    fn a_resumed_download_starts_counting_where_it_was() {
        let progress = Progress::new("m.gguf", 1000, 420);
        assert_eq!(progress.next, 50);
    }

    #[test]
    fn a_finished_file_needs_its_size_and_its_hash_mark() {
        let dir = std::env::temp_dir().join(format!("ember-fetch-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let dest = dir.join("m.gguf");
        fs::write(&dest, b"abc").unwrap();
        let w = Want { url: String::new(), dest: dest.clone(), size: 3, sha256: "aa" };
        assert!(!done(&w), "no mark yet");
        fs::write(mark_of(&dest), "aa").unwrap();
        assert!(done(&w));
        let other = Want { size: 4, ..w };
        assert!(!done(&other), "a different size is not done");
        let _ = fs::remove_dir_all(&dir);
    }
}
