//! Brings code maps up to date in threads of their own: a question waits a moment for its project, never for all the
//! files of a big one on a slow disk.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use wisply_code::{Index, Pace};

use super::super::game::{self, behind};

/// So long a question waits for its project.
const WAIT: Duration = Duration::from_secs(2);
/// And so long when the reading ends by then. An AI that gets an answer with gaps waits and asks again, and one more
/// request costs it more than these seconds.
const SOON: Duration = Duration::from_secs(30);
/// No question waits longer than this, whatever the reading says.
pub const LIMIT: Duration = Duration::from_secs(60);
/// Nobody waits for the maps of the background: this many threads read them.
const LATER_THREADS: usize = 2;
/// Up to so many files are read at the usual priority while a game runs, when somebody waits for them: that is over in
/// a moment, and behind the game it took over 20 seconds.
const FEW: usize = 200;
const FEW_THREADS: usize = 2;
/// So long the commits of a project are read at once; the rest comes after the next question.
const LEARN: Duration = Duration::from_secs(60);

/// A look at the files nobody waits for comes again only after so many times what the last one took.
const REST: u32 = 20;

static JOBS: LazyLock<Mutex<HashMap<PathBuf, Arc<Job>>>> = LazyLock::new(Mutex::default);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// How far the map of a project is.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct State {
    pub running: bool,
    /// Not one file of the project is in the map yet.
    empty: bool,
    /// Files still to read; none while git or the folders are looked through.
    left: usize,
    rest: Option<Duration>,
    no_parser: usize,
    problem: String,
}

impl State {
    /// There is nothing to answer from: this is the first reading of the project, and nothing of it is saved yet.
    pub fn nothing_yet(&self) -> bool {
        self.running && self.empty
    }

    /// What is said below an answer from a map that is not whole.
    pub fn note(&self) -> Option<String> {
        let files = |n: usize| if n == 1 { "1 file is".to_string() } else { format!("{n} files are") };
        match self.left {
            0 if self.nothing_yet() => {
                Some("(the first map of this project is not ready yet: ask again in some seconds, or grep)".into())
            }
            0 if self.running => {
                Some("(still looking for new and changed files: what is missing here may be in one)".into())
            }
            left if self.running => {
                let when = self.rest.map_or(String::new(), |r| format!(", done in about {} s", r.as_secs() + 1));
                Some(format!("({} still being read{when}: ask again then, or grep)", files(left)))
            }
            _ if !self.problem.is_empty() => Some(format!("(the map may be old, reading failed: {})", self.problem)),
            _ if self.no_parser > 0 => {
                Some(format!("({} not in the map: no parser could be downloaded for them yet)", files(self.no_parser)))
            }
            _ => None,
        }
    }
}

#[derive(Default)]
struct Job {
    at: Mutex<At>,
    /// When the last reading ended, and how long it took.
    last: Mutex<Option<(Instant, Duration)>>,
}

#[derive(Default)]
struct At {
    state: State,
    /// When the reading of the files began.
    since: Option<Instant>,
    /// When the last file was saved: only new files that git does not know yet can still be missing.
    whole: Option<Instant>,
}

impl Job {
    /// True for the one who has to do the work: nobody else does it right now.
    fn begin(&self) -> bool {
        let mut at = lock(&self.at);
        let free = !at.state.running;
        if free {
            *at = At { state: State { running: true, ..State::default() }, ..At::default() };
        }
        free
    }

    fn rests(&self) -> bool {
        lock(&self.last).is_some_and(|(end, took)| end.elapsed() < took * REST)
    }

    fn empty(&self, yes: bool) {
        lock(&self.at).state.empty = yes;
    }

    fn tell(&self, read: usize, left: usize) {
        let mut at = lock(&self.at);
        at.state.empty &= read == 0;
        if read == 0 {
            at.since = Some(Instant::now());
        }
        let took = at.since.filter(|_| read > 0 && left > 0).map(|since| since.elapsed());
        at.state.left = left;
        at.state.rest = took.map(|t| t.mul_f64(left as f64 / read as f64));
        at.whole = (left == 0).then(Instant::now);
    }

    fn end(&self, no_parser: usize, problem: String) {
        *lock(&self.at) = At { state: State { no_parser, problem, ..State::default() }, ..At::default() };
    }

    /// The state for a question asked at `start`; nothing while it is worth waiting on.
    fn ready(&self, start: Instant, wait: Duration, soon: Duration) -> Option<State> {
        let at = lock(&self.at);
        let waited = start.elapsed();
        let over = if !at.state.running {
            true
        } else if let Some(whole) = at.whole {
            // Git still looks for new files, which takes a slow disk minutes: they get the short wait of their own.
            start.max(whole).elapsed() >= wait
        } else {
            // A map without a single file answers nothing, so its first ones are waited for, and the parser for them.
            let worth_it = at.state.rest.map_or(at.state.empty, |rest| waited + rest <= soon);
            waited >= if worth_it { soon } else { wait }
        };
        over.then(|| at.state.clone())
    }

    #[cfg(test)]
    fn wait(&self, wait: Duration, soon: Duration) -> State {
        let start = Instant::now();
        loop {
            if let Some(state) = self.ready(start, wait, soon) {
                return state;
            }
            thread::sleep(Duration::from_millis(1));
        }
    }
}

/// Ends the job even when its thread dies on the way.
struct Ending<'a>(&'a Job);

impl Ending<'_> {
    /// The job is over, and from now on it belongs to the next one who begins it.
    fn done(self, no_parser: usize, problem: String) {
        self.0.end(no_parser, problem);
        std::mem::forget(self);
    }
}

impl Drop for Ending<'_> {
    fn drop(&mut self) {
        if lock(&self.0.at).state.running {
            self.0.end(0, "the reading stopped".into());
        }
    }
}

/// Whether the reading makes room for a game. Nobody waits for the maps of the background, so those always do.
fn yields(playing: bool, asked: bool, left: usize) -> bool {
    playing && (!asked || left > FEW)
}

fn read(home: &Path, root: &Path, job: &Job, usual: Pace, asked: bool) {
    let (ending, begun) = (Ending(job), Instant::now());
    job.empty(!wisply_code::mapped(home, root));
    let playing = !if asked { game::playing() } else { game::running() }.is_empty();
    if yields(playing, asked, 0) {
        behind();
    }
    let pace = || {
        if yields(playing, asked, lock(&job.at).state.left) {
            behind();
            Pace { threads: 1, begin: behind }
        } else if playing {
            Pace { threads: FEW_THREADS, ..usual }
        } else {
            usual
        }
    };
    let done = Index::open(home, root).and_then(|mut index| {
        job.empty(index.is_empty()?);
        index.refresh_at(pace, |read, left| job.tell(read, left))?;
        Ok(index)
    });
    match done {
        Ok(mut index) => {
            *lock(&job.last) = Some((Instant::now(), begun.elapsed()));
            ending.done(index.left, String::new());
            // Nobody waits for the commits, and the next reading of the files goes first.
            let start = Instant::now();
            if !playing {
                let _ = index.learn(|| start.elapsed() < LEARN && !lock(&job.at).state.running);
            }
        }
        Err(e) => ending.done(0, e.to_string()),
    }
}

fn job(root: &Path) -> Arc<Job> {
    Arc::clone(lock(&JOBS).entry(root.to_path_buf()).or_default())
}

/// Whether a big project was looked through just now: one with very many files would keep a core busy all the time.
pub fn rests(root: &Path) -> bool {
    job(root).rests()
}

/// A question about a project. It waits beside the queue, so that those about other projects go on.
pub struct Asked {
    job: Arc<Job>,
    start: Instant,
}

impl Asked {
    /// The state of the map to answer from; nothing while it is worth waiting on.
    pub fn ready(&self) -> Option<State> {
        self.job.ready(self.start, WAIT, SOON)
    }
}

/// Asks for the map of a project. With `look` its files are looked through first.
pub fn ask(home: &Path, root: &Path, look: bool) -> Asked {
    let job = job(root);
    if look && job.begin() {
        let (home, root, mine) = (home.to_path_buf(), root.to_path_buf(), Arc::clone(&job));
        let work = move || read(&home, &root, &mine, Pace::default(), true);
        if let Err(e) = thread::Builder::new().name("map".into()).spawn(work) {
            job.end(0, e.to_string());
        }
    }
    Asked { job, start: Instant::now() }
}

/// Brings the maps of these projects up to date, one after the other, without anyone waiting for it.
pub fn later(home: &Path, roots: Vec<PathBuf>) {
    let home = home.to_path_buf();
    let work = move || {
        for root in roots {
            let job = job(&root);
            if job.begin() {
                read(&home, &root, &job, Pace { threads: LATER_THREADS, ..Pace::default() }, false);
            }
        }
    };
    let _ = thread::Builder::new().name("maps".into()).spawn(work);
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_look_at_the_files_rests_by_what_the_last_one_took() {
        let job = Job::default();
        assert!(!job.rests(), "never read");
        let ended = |took| *lock(&job.last) = Some((Instant::now(), took));
        ended(Duration::from_secs(5));
        assert!(job.rests());
        ended(Duration::ZERO);
        assert!(!job.rests());
    }

    #[test]
    fn a_question_waits_for_a_reading_that_ends_soon_and_not_for_a_long_one() {
        let job = Arc::new(Job::default());
        assert!(job.begin());
        assert!(!job.begin(), "one reading at a time");
        job.tell(0, 1_000_010);
        thread::sleep(50 * MS);
        job.tell(10, 1_000_000);
        let start = Instant::now();
        let state = job.wait(60 * MS, 20_000 * MS);
        assert!(state.running && start.elapsed() < 5_000 * MS, "{state:?}");
        assert!(state.note().unwrap().starts_with("(1000000 files are still being read, done in about "), "{state:?}");

        job.tell(100_000, 1);
        let other = Arc::clone(&job);
        let end = thread::spawn(move || {
            thread::sleep(300 * MS);
            other.end(0, String::new());
        });
        let state = job.wait(60 * MS, 20_000 * MS);
        end.join().unwrap();
        assert_eq!((state.running, state.note()), (false, None), "it was nearly done, so the question waited");
        assert_eq!(job.wait(60 * MS, 60 * MS), state, "nothing runs, nothing to wait for");
        assert!(job.begin(), "the next reading may start");
    }

    #[test]
    fn the_first_map_of_a_project_is_waited_for_because_an_empty_one_answers_nothing() {
        let job = Arc::new(Job::default());
        job.begin();
        assert!(!job.wait(MS, 20_000 * MS).nothing_yet(), "a map that has files answers with gaps");
        job.empty(true);
        assert!(job.wait(MS, 50 * MS).note().unwrap().starts_with("(the first map of this project is not ready yet"));
        let other = Arc::clone(&job);
        let reading = thread::spawn(move || {
            // The parser is still on its way.
            other.tell(0, 1);
            thread::sleep(300 * MS);
            other.tell(0, 1);
            other.tell(1, 0);
            other.end(0, String::new());
        });
        let state = job.wait(MS, 20_000 * MS);
        reading.join().unwrap();
        assert_eq!(state, State::default());

        job.begin();
        job.empty(true);
        job.tell(0, 900_010);
        thread::sleep(20 * MS);
        job.tell(10, 900_000);
        let start = Instant::now();
        let state = job.wait(MS, 20_000 * MS);
        assert!(!state.nothing_yet() && start.elapsed() < 5_000 * MS, "the first files are in it: {state:?}");
    }

    #[test]
    fn after_the_last_file_a_question_waits_a_moment_and_not_for_the_search_for_new_ones() {
        let job = Arc::new(Job::default());
        job.begin();
        job.tell(0, 5);
        let asked = Instant::now();
        thread::sleep(100 * MS);
        job.tell(5, 0);
        assert_eq!(job.ready(asked, 60 * MS, 20_000 * MS), None, "the wait begins with the last file");
        let other = Arc::clone(&job);
        let end = thread::spawn(move || {
            thread::sleep(300 * MS);
            other.end(0, String::new());
        });
        assert_eq!(job.wait(10_000 * MS, 20_000 * MS), State::default(), "it ended within the short wait");
        end.join().unwrap();

        job.begin();
        job.tell(0, 5);
        job.tell(5, 0);
        let start = Instant::now();
        let state = job.wait(50 * MS, 20_000 * MS);
        assert!(state.running && start.elapsed() < 5_000 * MS, "{state:?}");
        assert!(state.note().unwrap().contains("still looking for new and changed files"), "{state:?}");
    }

    #[test]
    fn a_small_project_somebody_asks_about_does_not_wait_behind_a_game() {
        assert!(!yields(true, true, FEW));
        assert!(yields(true, true, FEW + 1), "a big one makes room");
        assert!(yields(true, false, 1), "nobody waits for the background");
        assert!(!yields(false, true, 100_000) && !yields(false, false, 100_000), "no game, no brake");
    }

    #[test]
    fn a_map_with_gaps_says_so() {
        let start = State { running: true, ..State::default() };
        assert!(start.note().unwrap().contains("still looking for new and changed files"));
        let first = State { running: true, left: 2, ..State::default() };
        assert_eq!(first.note().unwrap(), "(2 files are still being read: ask again then, or grep)");
        let one = State { no_parser: 1, ..State::default() };
        assert_eq!(one.note().unwrap(), "(1 file is not in the map: no parser could be downloaded for them yet)");
        let failed = State { problem: "disk full".into(), ..State::default() };
        assert!(failed.note().unwrap().contains("reading failed: disk full"));
        assert_eq!(State::default().note(), None);
    }

    #[test]
    fn a_project_is_read_in_the_background_and_a_dead_thread_ends_its_job() {
        let base = std::env::temp_dir().join(format!("wisply-maps-{}", std::process::id()));
        let root = base.join("proj");
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("notes.md"), "# Saving the balance\n").unwrap();
        let asked = ask(&base.join("home"), &root, true);
        assert_eq!(asked.job.wait(20_000 * MS, 20_000 * MS), State::default());
        assert_eq!(asked.ready(), Some(State::default()), "the reading is over, so nothing is waited for");
        let index = Index::open(&base.join("home"), &root).unwrap();
        let names: i64 = index.db.query_row("select count(*) from symbols", [], |r| r.get(0)).unwrap();
        drop(index);
        let _ = std::fs::remove_dir_all(&base);
        assert_eq!(names, 1);

        let dead = Job::default();
        dead.begin();
        drop(Ending(&dead));
        assert!(dead.wait(MS, MS).note().unwrap().contains("the reading stopped"));
    }

    #[test]
    fn a_reading_that_is_done_leaves_the_next_one_alone() {
        let job = Job::default();
        assert!(job.begin());
        Ending(&job).done(0, String::new());
        assert!(job.begin());
        assert!(job.wait(MS, MS).running);
        let ending = Ending(&job);
        ending.done(2, "disk full".into());
        let state = job.wait(MS, MS);
        assert_eq!((state.running, state.no_parser, state.problem.as_str()), (false, 2, "disk full"));
    }
}
