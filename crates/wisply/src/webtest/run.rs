//! Clicks through the steps of a test in a tab of its own and looks at the page after each one.

use std::collections::BTreeMap;
use std::env;
use std::net::{TcpStream, ToSocketAddrs};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;

use super::compare::{Expect, Snap, expect, judge, numbers, read};
use super::store::{Test, address, first_url, local};
use crate::daemon::{step_argv, step_line, transient};

const SNAP: &str = include_str!("snap.js");
const TICK: Duration = Duration::from_millis(300);
/// How long a step may look for its button, and how long the page may take to show the result.
const ACT: Duration = Duration::from_secs(8);
const SHOW: Duration = Duration::from_secs(12);
const SETTLE: Duration = Duration::from_secs(10);
const REACH: Duration = Duration::from_millis(700);
const WHY_CHARS: usize = 200;
const CLEAR: &str = "for (const c of document.cookie.split(';')) { const n = c.split('=')[0].trim(); \
    if (n) document.cookie = n + '=; expires=Thu, 01 Jan 1970 00:00:00 GMT; path=/'; } \
    localStorage.clear(); sessionStorage.clear(); return 'cleared'";

static RUNS: AtomicUsize = AtomicUsize::new(0);

#[derive(Debug, PartialEq)]
pub enum End {
    /// Went through; the notes are worth a line, but nothing is broken.
    Ok(Vec<String>),
    /// The step (from 1) and what is wrong with it.
    Broken(usize, String),
    /// Nothing was found out about the page.
    Cannot(String),
}

pub struct Run<'a> {
    home: &'a Path,
    cwd: &'a Path,
    test: &'a Test,
    sid: String,
    secret: Option<String>,
    until: Instant,
}

/// Browsers send every name under .localhost to this computer, Windows and macOS do not know such a name.
fn reached_at(host: &str) -> &str {
    match host {
        "0.0.0.0" => "127.0.0.1",
        h if h.ends_with(".localhost") => "localhost",
        h => h,
    }
}

/// Whether the page of a test can be reached at all, before a browser tab opens.
pub fn ready(test: &Test) -> Result<(), String> {
    if let Some(name) = test.env.as_ref().filter(|n| env::var(n).is_err()) {
        return Err(format!("the environment variable {name} with its password is not set"));
    }
    let Some(url) = first_url(&test.steps) else { return Err("its first step opens no page".into()) };
    let Some((host, port)) = address(url) else { return Ok(()) };
    let mut at = (reached_at(&host), port).to_socket_addrs().map_err(|_| format!("{host} was not found"))?;
    if at.any(|a| TcpStream::connect_timeout(&a, REACH).is_ok()) {
        return Ok(());
    }
    Err(format!("{host}:{port} does not answer, the server is not running"))
}

fn first_line(said: &str) -> String {
    let said = said.strip_prefix("err: ").unwrap_or(said);
    let line = said.split(" -> try: ").next().unwrap_or(said).lines().next().unwrap_or("");
    line.chars().take(WHY_CHARS).collect()
}

impl<'a> Run<'a> {
    pub fn new(home: &'a Path, cwd: &'a Path, test: &'a Test, until: Instant) -> Self {
        let n = RUNS.fetch_add(1, Ordering::Relaxed);
        let secret = test.env.as_ref().and_then(|name| env::var(name).ok());
        Run { home, cwd, test, sid: format!("test-{}-{n}", std::process::id()), secret, until }
    }

    fn ask(&self, argv: &[String]) -> Result<String, String> {
        match crate::client::ask_as(self.home, argv, &self.sid, self.secret.as_deref(), self.cwd) {
            Ok((0, out)) => Ok(out),
            Ok((_, out)) | Err(out) => Err(out),
        }
    }

    fn late(&self) -> bool {
        Instant::now() >= self.until
    }

    /// The step as a command. On a page of others nothing is confirmed, whoever confirmed it while recording.
    fn argv(&self, step: &Value) -> Vec<String> {
        let mut argv = step_argv(step, &BTreeMap::new());
        argv.retain(|a| a != "--yes");
        argv.push("--again".into());
        // A server that says nothing about caching would otherwise have the page of before the change tested.
        if argv[0] == "open" {
            argv.push("--uncached".into());
        }
        if !self.test.live {
            argv.push("--yes".into());
        }
        argv
    }

    fn act(&self, step: &Value) -> Result<(), String> {
        let (mut argv, until) = (self.argv(step), Instant::now() + ACT);
        loop {
            let said = match self.ask(&argv) {
                Ok(_) => return Ok(()),
                Err(said) => said,
            };
            if said.contains("matches several") && !argv.iter().any(|a| a == "--first") {
                argv.push("--first".into());
            } else if !transient(&said) || Instant::now() >= until || self.late() {
                return Err(first_line(&said));
            } else {
                thread::sleep(TICK);
            }
        }
    }

    fn look(&self, want: &[&str]) -> Result<Snap, String> {
        let list = serde_json::to_string(want).unwrap_or_else(|_| "[]".into());
        let said = self.ask(&["js".to_string(), SNAP.replace("__WANT__", &list), "--again".into()])?;
        read(&said).ok_or_else(|| format!("the page gave no answer: {}", first_line(&said)))
    }

    /// Waits until the page stands still.
    fn settle(&self) -> Result<Snap, String> {
        let until = Instant::now() + SETTLE;
        let mut last: Option<Snap> = None;
        loop {
            thread::sleep(TICK);
            let over = Instant::now() >= until || self.late();
            match self.look(&[]) {
                Ok(now) if over || (!now.waits() && last.as_ref().is_some_and(|l| l.same(&now))) => return Ok(now),
                Ok(now) => last = Some(now),
                Err(why) if over => return Err(why),
                Err(_) => last = None,
            }
        }
    }

    /// Waits until the page showed everything the step has to show, each line at least once.
    fn wait_for(&self, step: &Expect, before: &[String]) -> Result<Snap, String> {
        let want: Vec<&str> = step.want.iter().map(|w| w.text.as_str()).collect();
        let mut open: Vec<usize> = (0..want.len()).collect();
        let until = Instant::now() + SHOW;
        loop {
            let over = Instant::now() >= until || self.late();
            match self.look(&want) {
                Ok(now) => {
                    open.retain(|i| now.missing.contains(i));
                    let miss = judge(&now, step, &open, before, &self.test.known);
                    if miss.none() {
                        return Ok(now);
                    }
                    if over {
                        return Err(miss.text());
                    }
                }
                Err(why) if over => return Err(first_line(&why)),
                Err(_) => {}
            }
            thread::sleep(TICK);
        }
    }

    fn far(&self, now: &Snap) -> bool {
        !self.test.live && !local(&now.host)
    }

    fn start_fresh(&self) -> Result<(), String> {
        self.act(&self.test.steps[0])?;
        self.settle()?;
        self.ask(&["js".to_string(), CLEAR.to_string(), "--again".into()]).map(|_| ()).map_err(|e| first_line(&e))
    }

    fn through(&self, mut each: impl FnMut(usize, &Snap) -> Result<(), String>, check: bool) -> End {
        if self.test.fresh
            && let Err(why) = self.start_fresh()
        {
            return End::Cannot(why);
        }
        let mut before: Vec<String> = Vec::new();
        for (i, step) in self.test.steps.iter().enumerate() {
            if self.late() {
                return End::Cannot(format!("no time left at step {}/{}", i + 1, self.test.steps.len()));
            }
            let got = self.act(step).and_then(|()| match self.test.expect.get(i).filter(|_| check) {
                Some(e) => self.wait_for(e, &before),
                None => self.settle(),
            });
            match got {
                Ok(now) if self.far(&now) => {
                    return End::Cannot(format!(
                        "step {} leads to {}, which is not a page on this computer (--live allows it)",
                        i + 1,
                        now.host
                    ));
                }
                Ok(now) => {
                    if let Err(why) = each(i, &now) {
                        return End::Broken(i + 1, why);
                    }
                    before = now.lines;
                }
                // Out of time says nothing about the page.
                Err(_) if self.late() => return End::Cannot(format!("no time left at step {}", i + 1)),
                Err(why) if why.contains("needs the browser") || why.contains("no browser") => return End::Cannot(why),
                Err(why) => return End::Broken(i + 1, why),
            }
        }
        End::Ok(Vec::new())
    }

    fn close(&self) {
        let _ = self.ask(&["done".to_string()]);
    }

    /// One run without comparing: what the page shows after each step.
    pub fn watch(&self) -> (End, Vec<Snap>) {
        let mut seen = Vec::new();
        let end = self.through(
            |_, now| {
                seen.push(now.clone());
                Ok(())
            },
            false,
        );
        self.close();
        (end, seen)
    }

    pub fn check(&self) -> End {
        let mut notes = Vec::new();
        let end = self.through(
            |i, now| {
                if let Some(e) = self.test.expect.get(i) {
                    notes.extend(numbers(now, e));
                }
                Ok(())
            },
            true,
        );
        self.close();
        if matches!(end, End::Ok(_)) { End::Ok(notes) } else { end }
    }
}

/// Plays the steps twice and keeps what both runs showed. What only one of them had is no promise of the page.
pub fn learn(home: &Path, cwd: &Path, test: &mut Test, until: Instant) -> Result<(), String> {
    ready(test)?;
    let mut seen = Vec::new();
    let total = test.steps.len();
    for round in 0..2 {
        let started = Instant::now();
        let (end, snaps) = Run::new(home, cwd, test, until).watch();
        let line = |i: usize| test.steps.get(i - 1).map(|s| step_line(s, None)).unwrap_or_default();
        match end {
            End::Ok(_) => {}
            End::Cannot(why) => return Err(why),
            End::Broken(i, why) if round == 1 && !test.fresh => {
                return Err(format!(
                    "the first run went through, the second stopped at step {i}/{total} ({}): {why}\nthe page remembers the run before: add --fresh (each run starts signed out), or end the steps with what undoes them",
                    line(i)
                ));
            }
            End::Broken(i, why) => return Err(format!("step {i}/{total} ({}) does not work again: {why}", line(i))),
        }
        test.secs = (started.elapsed().as_secs_f64() * 10.0).round() / 10.0;
        seen.push(snaps);
    }
    test.expect = expect(&seen[0], &seen[1]);
    let mut known: Vec<String> = seen.iter().flatten().flat_map(|s| s.failed.clone()).collect();
    known.sort();
    known.dedup();
    test.known = known;
    Ok(())
}

/// Broken only counts when it happens twice in a row.
pub fn run(home: &Path, cwd: &Path, test: &Test, until: Instant) -> End {
    if let Err(why) = ready(test) {
        return End::Cannot(why);
    }
    let first = Run::new(home, cwd, test, until).check();
    let (step, why) = match first {
        End::Broken(step, why) => (step, why),
        other => return other,
    };
    if let Err(gone) = ready(test) {
        return End::Cannot(gone);
    }
    match Run::new(home, cwd, test, until).check() {
        End::Ok(mut notes) => {
            notes.push(format!("step {step} only worked on the second try"));
            End::Ok(notes)
        }
        End::Cannot(_) => End::Broken(step, why),
        again => again,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn test(url: &str, live: bool) -> Test {
        let steps = vec![
            json!({"cmd": "open", "args": [url], "flags": {}}),
            json!({"cmd": "click", "args": ["Pay"], "flags": {"on": "web", "yes": true}}),
        ];
        Test { name: "t".into(), steps, live, ..Test::default() }
    }

    #[test]
    fn nothing_is_confirmed_on_a_page_of_others() {
        let (home, until) = (Path::new("."), Instant::now());
        let own = test("http://localhost:1", false);
        let argv = Run::new(home, home, &own, until).argv(&own.steps[1]);
        assert!(argv.iter().filter(|a| *a == "--yes").count() == 1 && argv[0] == "click", "{argv:?}");
        assert!(!argv.iter().any(|a| a == "--uncached"), "{argv:?}");
        let first = Run::new(home, home, &own, until).argv(&own.steps[0]);
        assert!(first[0] == "open" && first.iter().any(|a| a == "--uncached"), "{first:?}");
        let far = test("https://example.com", true);
        let argv = Run::new(home, home, &far, until).argv(&far.steps[1]);
        assert!(!argv.iter().any(|a| a == "--yes"), "{argv:?}");
    }

    #[test]
    fn a_missing_server_or_password_is_told_before_a_tab_opens() {
        let free = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = free.local_addr().unwrap().port();
        let mut t = test(&format!("http://127.0.0.1:{port}/a"), false);
        assert_eq!(ready(&t), Ok(()));
        assert_eq!(ready(&test(&format!("http://shop.localhost:{port}/a"), false)), Ok(()));
        drop(free);
        assert_eq!(ready(&t), Err(format!("127.0.0.1:{port} does not answer, the server is not running")));
        t.env = Some("WISPLY_NO_SUCH_PASSWORD".into());
        assert!(ready(&t).unwrap_err().contains("WISPLY_NO_SUCH_PASSWORD"));
        assert_eq!(ready(&test("file:///C:/a.html", false)), Ok(()));
        assert_eq!(first_line("err: nothing matches \"x\" -> try: wisply snap\nmore"), "nothing matches \"x\"");
    }
}
