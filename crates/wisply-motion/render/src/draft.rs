//! What an export keeps next to the project until its video is done. A
//! render that was cancelled, or that broke off with the whole PC, goes on
//! from there, and a video with nothing new in it is not rendered again.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Display;
use std::fs::{File, OpenOptions, TryLockError};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io::{self, ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use anyhow::{Context, Result, anyhow, bail};
use motion_media::html::{PageWay, Ways, path_of, stamp};
use motion_media::parts::{self, Part};
use serde::{Deserialize, Serialize};

use crate::{ExportReport, Renderer};

const PLAN: &str = "plan.json";

/// Drafts that nobody came back to are deleted after two weeks.
const KEEP: Duration = Duration::from_secs(14 * 24 * 60 * 60);

/// Longest wait for the encoders of a render that was killed. They still end
/// their files, and Windows keeps those locked until then.
const ENDING: Duration = Duration::from_secs(30);

/// What a draft knows about its video, kept as a file.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(default)]
struct Plan {
    /// Stands for everything that goes into the video, except for what the
    /// pages load themselves.
    inputs: String,
    /// How the pages are drawn.
    ways: Ways,
    /// Files the pages have loaded, with their stamps.
    loaded: BTreeMap<PathBuf, u64>,
    /// A page has loaded something from the internet.
    online: bool,
    /// Frames of every part that is done.
    parts: Vec<u64>,
    warnings: BTreeSet<String>,
    finished: Option<Finished>,
}

#[derive(Debug, Serialize, Deserialize)]
struct Finished {
    /// Stamp of the video file.
    video: u64,
    report: ExportReport,
}

/// The unfinished video for one output file. Only one export at a time can
/// have it.
pub struct Draft {
    dir: PathBuf,
    plan: Plan,
    _lock: File,
}

impl Draft {
    /// Opens the draft for the video `out` of a project in `base`. It is
    /// empty with `fresh`, when `inputs` or a file of a page has changed, and
    /// when one of its files or the finished video is not there any more.
    pub fn open(base: &Path, out: &Path, inputs: String, fps: f64, fresh: bool) -> Result<Draft> {
        let mut name = DefaultHasher::new();
        std::path::absolute(out)?.hash(&mut name);
        let name = format!("{:016x}", name.finish());
        let (dir, lock) = claim(base, &name).with_context(|| format!("cannot start to render {}", out.display()))?;
        let plan: Plan =
            std::fs::read(dir.join(PLAN)).ok().and_then(|json| serde_json::from_slice(&json).ok()).unwrap_or_default();
        let same = plan.inputs == inputs && plan.loaded.iter().all(|(f, s)| stamp(f) == *s);
        let mut draft = Draft { dir, plan, _lock: lock };
        let there = draft.parts().iter().all(|p| p.file.is_file());
        let over = draft.plan.finished.is_some();
        if !same || !there || fresh || over && draft.unchanged(out).is_none() {
            draft.plan.inputs = inputs;
            draft.start_over(Ways::new())?;
        } else if !over {
            draft.rescue(fps)?;
        }
        Ok(draft)
    }

    /// The report of the finished video `out`, when rendering it again could
    /// not change it.
    pub fn unchanged(&self, out: &Path) -> Option<ExportReport> {
        let done = self.plan.finished.as_ref()?;
        // Frames that tabs draw come from a cache, which does not tell what
        // a page has loaded.
        let sure = !self.plan.online
            && self.plan.warnings.is_empty()
            && self.plan.ways.values().all(|w| *w == PageWay::Painter);
        (sure && out.is_file() && stamp(out) == done.video).then(|| done.report.clone())
    }

    /// Frames that are done.
    pub fn frames(&self) -> u64 {
        self.plan.parts.iter().sum()
    }

    pub fn ways(&self) -> &Ways {
        &self.plan.ways
    }

    pub fn parts(&self) -> Vec<Part> {
        let part = |(n, &frames)| Part { file: self.part(n), frames };
        self.plan.parts.iter().enumerate().map(part).collect()
    }

    /// Where the next part goes.
    pub fn next_part(&self) -> PathBuf {
        self.part(self.plan.parts.len())
    }

    /// A file that is only needed until the video is done.
    pub fn file(&self, name: &str) -> PathBuf {
        self.dir.join(name)
    }

    /// The next part is done and holds `frames`.
    pub fn add_part(&mut self, frames: u64) -> Result<()> {
        if frames > 0 {
            // When the PC goes down now, the plan must not count on pictures
            // that never reached the disk.
            let part = OpenOptions::new().write(true).open(self.next_part())?;
            part.sync_all()?;
            self.plan.parts.push(frames);
        }
        self.save()
    }

    /// Notes what the renderer has found out with its last frame. Has to
    /// come before that frame is encoded: the next run relies on it.
    /// Warnings are kept too, so a video that goes on still tells all of them.
    pub fn note(&mut self, renderer: &mut Renderer) -> Result<()> {
        let mut new = false;
        for url in renderer.pages().take_loaded() {
            if let Some(file) = path_of(&url) {
                let now = stamp(&file);
                new |= self.plan.loaded.insert(file, now) != Some(now);
            } else if url.starts_with("http") && !self.plan.online {
                self.plan.online = true;
                new = true;
            }
        }
        let slow = renderer.pages().slow().map(slowly);
        for warning in renderer.warnings.iter().cloned().chain(slow) {
            new |= self.plan.warnings.insert(warning);
        }
        if let Some(ways) = renderer.pages().ways().filter(|w| **w != self.plan.ways) {
            self.plan.ways = ways.clone();
            new = true;
        }
        if new { self.save() } else { Ok(()) }
    }

    pub fn warnings(&self) -> &BTreeSet<String> {
        &self.plan.warnings
    }

    pub fn warn(&mut self, warning: String) -> Result<()> {
        self.plan.warnings.insert(warning);
        self.save()
    }

    /// Begins again with the first frame.
    pub fn start_over(&mut self, ways: Ways) -> Result<()> {
        self.clear(ENDING)?;
        self.plan = Plan { inputs: std::mem::take(&mut self.plan.inputs), ways, ..Default::default() };
        self.save()
    }

    /// The video `out` is done; of the draft only that note stays. A file
    /// that cannot be deleted now is deleted with the next render.
    pub fn finish(&mut self, out: &Path, report: &ExportReport) {
        self.plan.parts.clear();
        self.plan.finished = Some(Finished { video: stamp(out), report: report.clone() });
        let _ = self.save().and_then(|()| self.clear(Duration::ZERO));
    }

    fn part(&self, n: usize) -> PathBuf {
        self.dir.join(format!("{n}.{}", parts::EXT))
    }

    /// Takes in what is whole of a part that broke off.
    fn rescue(&mut self, fps: f64) -> Result<()> {
        let (part, broken) = (self.next_part(), self.file("broken"));
        match insist(ENDING, || std::fs::rename(&part, &broken)) {
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            moved => moved.context("the encoder of the last render still runs")?,
        }
        if let Ok(Some(part)) = parts::rescue(&broken, fps, &part) {
            self.add_part(part.frames)?;
        }
        let _ = std::fs::remove_file(broken);
        Ok(())
    }

    /// Deletes all files but the plan.
    fn clear(&self, patience: Duration) -> Result<()> {
        for file in std::fs::read_dir(&self.dir)?.flatten().map(|e| e.path()) {
            if file.file_name().is_some_and(|n| n != PLAN) {
                insist(patience, || std::fs::remove_file(&file))
                    .with_context(|| format!("cannot delete {}", file.display()))?;
            }
        }
        Ok(())
    }

    fn save(&self) -> Result<()> {
        // A plan that broke off while it was written must not count.
        let new = self.dir.join("plan.new");
        let mut file = File::create(&new)?;
        file.write_all(&serde_json::to_vec_pretty(&self.plan)?)?;
        file.sync_all()?;
        drop(file);
        Ok(std::fs::rename(new, self.dir.join(PLAN))?)
    }
}

/// The warning for pages that are drawn without the graphics card.
pub fn slowly(why: impl Display) -> String {
    format!("drew a page the slow way, without the graphics card: {why}")
}

/// Tries `task` again until it works, for as long as `patience` lasts. Does
/// not wait for a file that is not there.
fn insist(patience: Duration, mut task: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let until = Instant::now() + patience;
    loop {
        match task() {
            Err(e) if e.kind() != ErrorKind::NotFound && Instant::now() < until => {
                std::thread::sleep(Duration::from_millis(100));
            }
            done => return done,
        }
    }
}

/// Makes and locks the folder `name`, next to the project or, when nothing
/// can be written there, with the temporary files.
fn claim(base: &Path, name: &str) -> Result<(PathBuf, File)> {
    let mut failed = anyhow!("no folder to work in");
    for home in [base.join(".wisply-motion"), std::env::temp_dir().join("wisply-motion")] {
        let home = home.join("export");
        let dir = home.join(name);
        let made = std::fs::create_dir_all(&dir).and_then(|()| lock_of(&dir));
        match made {
            Ok(lock) => match lock.try_lock() {
                Ok(()) => {
                    sweep(&home, &dir);
                    return Ok((dir, lock));
                }
                Err(TryLockError::WouldBlock) => bail!("it is being rendered already"),
                Err(TryLockError::Error(e)) => failed = e.into(),
            },
            Err(e) => failed = e.into(),
        }
    }
    Err(failed)
}

fn lock_of(dir: &Path) -> std::io::Result<File> {
    OpenOptions::new().write(true).create(true).truncate(false).open(dir.with_extension("lock"))
}

/// Deletes old drafts in `home`, except for `mine` and those in use.
fn sweep(home: &Path, mine: &Path) {
    let Ok(entries) = std::fs::read_dir(home) else {
        return;
    };
    for dir in entries.flatten().map(|e| e.path()) {
        let used = std::fs::metadata(dir.join(PLAN)).and_then(|m| m.modified());
        let age = used.map(|t| SystemTime::now().duration_since(t).unwrap_or_default());
        if dir == mine || !age.is_ok_and(|a| a > KEEP) {
            continue;
        }
        if let Ok(lock) = lock_of(&dir)
            && lock.try_lock().is_ok()
        {
            let _ = std::fs::remove_dir_all(&dir);
            drop(lock);
            let _ = std::fs::remove_file(dir.with_extension("lock"));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn try_open(base: &Path, out: &str, inputs: &str, fresh: bool) -> Result<Draft> {
        Draft::open(base, &base.join(out), inputs.into(), 30.0, fresh)
    }

    fn open(base: &Path, inputs: &str) -> Draft {
        try_open(base, "out.mp4", inputs, false).unwrap()
    }

    fn add(draft: &mut Draft, frames: u64) {
        std::fs::write(draft.next_part(), "pictures").unwrap();
        draft.add_part(frames).unwrap();
    }

    #[test]
    fn a_draft_is_kept_until_something_changes() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let style = base.join("style.css");
        std::fs::write(&style, "a{}").unwrap();
        // Half a video of the project "a", with a page that loads a file.
        let half = |base: &Path| {
            let mut d = open(base, "a");
            d.start_over(Ways::new()).unwrap();
            add(&mut d, 10);
            add(&mut d, 5);
            d.plan.loaded.insert(style.clone(), stamp(&style));
            d.save().unwrap();
        };
        half(base);
        assert_eq!(open(base, "a").frames(), 15);
        assert_eq!(open(base, "b").frames(), 0, "the project has changed");
        half(base);
        let fresh = try_open(base, "out.mp4", "a", true).unwrap();
        assert_eq!(fresh.frames(), 0, "asked for");
        assert!(!fresh.part(0).exists(), "old files are deleted");
        drop(fresh);
        half(base);
        std::fs::write(&style, "a{color:red}").unwrap();
        assert_eq!(open(base, "a").frames(), 0, "a file of the page");
        half(base);
        std::fs::remove_file(open(base, "a").part(1)).unwrap();
        assert_eq!(open(base, "a").frames(), 0, "a part is gone");
    }

    #[test]
    fn a_video_is_rendered_only_once_at_a_time() {
        let tmp = tempfile::tempdir().unwrap();
        let first = open(tmp.path(), "a");
        let e = try_open(tmp.path(), "out.mp4", "a", false).err().expect("it is locked");
        assert!(format!("{e:#}").contains("rendered already"), "{e:#}");
        assert!(try_open(tmp.path(), "other.mp4", "a", false).is_ok());
        drop(first);
        open(tmp.path(), "a");
    }

    #[test]
    fn drafts_nobody_came_back_to_are_deleted() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = |out: &str, days: u64| {
            let mut d = try_open(tmp.path(), out, "a", false).unwrap();
            add(&mut d, 10);
            let age = Duration::from_secs(days * 24 * 60 * 60);
            let plan = OpenOptions::new().write(true).open(d.dir.join(PLAN));
            plan.unwrap().set_modified(SystemTime::now() - age).unwrap();
            d.dir.clone()
        };
        let (old, new) = (dir("old.mp4", 20), dir("new.mp4", 1));
        open(tmp.path(), "a");
        assert!(!old.exists() && !old.with_extension("lock").exists());
        assert!(new.exists());
    }
}
