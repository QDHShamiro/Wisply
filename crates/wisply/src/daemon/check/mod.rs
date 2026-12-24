#[cfg(windows)]
mod app;
mod bench;
mod browsers;
mod demo;
mod serve;
pub(in crate::daemon) mod stack;
mod web;
mod web2;

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::hosts::SAFARI;
use super::routines::{align, build, step_line};
use super::system::run_one;
use super::words::{best_only, terms, tiers};
use super::{Daemon, Out, config};

pub use bench::bench;
pub use demo::demo;

const TAIL: usize = 180;
const BLOCKED: &str = "_blocked";
/// A run takes about a minute. Where every step ends at its own time limit it took far over ten.
const LIMIT: Duration = Duration::from_secs(240);
/// Every look into a page of Safari goes through macOS and takes many times as long.
const SAFARI_LIMIT: Duration = Duration::from_secs(600);
/// Every row the moment it is there: the last one shows where a run hangs.
pub const LOG: &str = "selftest.log";
/// The whole answers of the failed rows. A row itself has room for the start of one.
const FAILS: &str = "out/selftest-fails.txt";

pub struct Run<'a> {
    pub d: &'a Daemon,
    pub ctx: &'a mut Ctx,
    rows: Vec<String>,
    passed: usize,
    total: usize,
    began: Instant,
    left_out: usize,
    pub safari: bool,
}

pub fn once(d: &Daemon, ctx: &mut Ctx, argv: &[String]) -> (String, bool) {
    if argv.first().is_some_and(|a| a == BLOCKED) {
        return blocked(d, ctx);
    }
    let (mut out, err) = match run_one(d, ctx, argv) {
        Ok((Out::Text(t) | Out::Stop(t), _)) => (t, false),
        Ok((Out::Wait(p), _)) => match p.settle(d, ctx) {
            Ok(t) => (t, false),
            Err(f) => (f.text(), true),
        },
        Err(f) => (f.text(), true),
    };
    super::lane::add_notes(d, ctx, &mut out);
    (out, err)
}

pub fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| (*w).to_string()).collect()
}

fn one_line(text: &str, max: usize) -> String {
    text.replace('\n', " / ").chars().take(max).collect()
}

impl<'a> Run<'a> {
    pub fn new(d: &'a Daemon, ctx: &'a mut Ctx) -> Run<'a> {
        let _ = fs::remove_file(d.home.join(LOG));
        let _ = fs::remove_file(d.home.join(FAILS));
        Run { d, ctx, rows: Vec::new(), passed: 0, total: 0, began: Instant::now(), left_out: 0, safari: false }
    }

    fn append(&self, file: &str, text: &str) {
        let path = self.d.home.join(file);
        if let Some(dir) = path.parent() {
            let _ = fs::create_dir_all(dir);
        }
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
            let _ = writeln!(file, "{text}");
        }
    }

    pub fn row(&mut self, line: String) {
        self.append(LOG, &line);
        self.rows.push(line);
    }

    fn limit(&self) -> Duration {
        if self.safari { SAFARI_LIMIT } else { LIMIT }
    }

    fn late(&mut self) -> bool {
        let late = self.began.elapsed() > self.limit();
        self.left_out += usize::from(late);
        late
    }

    fn record(&mut self, name: &str, good: bool, ms: u128, out: &str) {
        self.total += 1;
        self.passed += usize::from(good);
        let tail = if good { String::new() } else { format!(" | {}", one_line(out, TAIL)) };
        if !good {
            self.append(FAILS, &format!("## {name}\n{out}\n"));
        }
        let mark = if good { "PASS" } else { "FAIL" };
        self.row(format!("{mark} {name:<26} {ms:>5} ms {:>5} ch{tail}", out.chars().count()));
    }

    pub fn step(&mut self, name: &str, words: &[&str], check: impl Fn(&str, bool) -> bool) -> String {
        self.secret_step(name, words, None, check)
    }

    pub fn secret_step(
        &mut self,
        name: &str,
        words: &[&str],
        secret: Option<&str>,
        check: impl Fn(&str, bool) -> bool,
    ) -> String {
        if self.late() {
            return String::new();
        }
        let t = Instant::now();
        self.ctx.secret = secret.map(String::from);
        let (out, err) = once(self.d, self.ctx, &argv(words));
        self.ctx.secret = None;
        let good = check(&out, err);
        self.record(name, good, t.elapsed().as_millis(), &out);
        out
    }

    pub fn check(&mut self, name: &str, f: impl FnOnce(&Daemon, &mut Ctx) -> (bool, String)) {
        if self.late() {
            return;
        }
        let t = Instant::now();
        let (good, out) = f(self.d, self.ctx);
        self.record(name, good, t.elapsed().as_millis(), &out);
    }

    /// What this browser cannot do counts neither way, as long as its answer says so and names another way.
    pub fn cannot(&mut self, name: &str, words: &[&str], says: &str) {
        if self.late() {
            return;
        }
        let t = Instant::now();
        let (out, err) = once(self.d, self.ctx, &argv(words));
        if err && out.contains(says) && out.contains("-> try:") {
            self.row(format!("NOT  {name:<26} | {}", one_line(&out, TAIL)));
        } else {
            self.record(name, false, t.elapsed().as_millis(), &out);
        }
    }

    pub fn diag(&mut self, words: &[&str]) {
        let (out, _) = once(self.d, self.ctx, &argv(words));
        self.row(format!("DIAG {:<26} | {}", words[0], one_line(&out, 300)));
    }

    pub fn skip(&mut self, what: &str) {
        self.row(format!("SKIP {what}"));
    }

    fn finish(mut self) -> String {
        if self.left_out > 0 {
            let why = format!("{} s are over, {} checks were left out", self.limit().as_secs(), self.left_out);
            self.record("time limit", false, self.began.elapsed().as_millis(), &why);
        }
        self.rows.push(format!("{}/{} passed", self.passed, self.total));
        self.rows.join("\n")
    }
}

fn blocked(d: &Daemon, ctx: &mut Ctx) -> (String, bool) {
    if let Err(f) = super::web::ensure_host(d) {
        return (f.text(), true);
    }
    let mut payload = config::payload(&d.home);
    if let Some(list) = payload["blocklist"].as_array_mut() {
        list.push(json!("127.0.0.1"));
    }
    // Every browser takes the list and confirms it before the click: the click may run in another connected browser
    // than the one ensure_host names, and a list sent without waiting can arrive after the click.
    for host in d.hosts.alive() {
        let _ = host.call("config", payload.clone(), None, Duration::from_secs(5), None);
    }
    let got = once(d, ctx, &argv(&["click", "Sign in"]));
    d.hosts.push_config(&d.home);
    got
}

fn tiers_check() -> (bool, String) {
    let words = terms("sos|mit");
    let names = ["SOS", "Sosa La M", "SOS wiedergeben", "commits", "MIT license"];
    let rows: Vec<(Vec<u8>, &str)> =
        names.iter().map(|n| (tiers(&words, &[n]), *n)).filter(|(t, _)| t.iter().any(|x| *x > 0)).collect();
    let kept = best_only(&rows);
    (kept == ["SOS", "SOS wiedergeben", "MIT license"], kept.join(", "))
}

fn learn_check() -> (bool, String) {
    let st = |c: &str, a: &str| json!({"cmd": c, "args": [a], "flags": {}, "where": null});
    let a = [st("launch", "spotify:search:SOS"), st("click", "SOS wiedergeben")];
    let b = [st("launch", "spotify:search:Numb"), st("click", "Numb wiedergeben")];
    let Some(blk) = align(&a, &b) else { return (false, "no alignment".into()) };
    let body = build(&a, &b, &Value::Null, &blk);
    let lines: Vec<String> = body["steps"].as_array().into_iter().flatten().map(|s| step_line(s, None)).collect();
    let good = body["params"] == json!({"search": "Numb"})
        && lines == ["launch spotify:search:{search}", "click \"{search} wiedergeben\""];
    (good, lines.join(" | "))
}

pub fn selftest(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let only = c.pos.first().map_or("all", String::as_str);
    if !["all", "web", "app", "chat"].contains(&only) {
        return Err(Fail::hint(format!("no selftest part '{only}'"), "wisply selftest [web|app|chat]"));
    }
    let mut r = Run::new(d, ctx);
    r.check("filter tiers", |_, _| tiers_check());
    r.check("routine learning", |_, _| learn_check());
    if matches!(only, "all" | "web") {
        if !super::web::any_browser(d) {
            let how = if super::web::no_screen() {
                "no screen here: wisply headless install"
            } else {
                "no browser connected: wisply setup"
            };
            r.skip(&format!("browser tests ({how})"));
        } else {
            match super::web::ensure_host(d) {
                // Without this each of the steps below would wait for a browser again.
                Err(f) => r.check("a browser starts", |_, _| (false, f.text())),
                Ok(host) => {
                    r.row(format!("IN   {}", host.brand));
                    r.safari = host.brand == SAFARI;
                    let srv = serve::Server::start(serve::Site::Fixture)
                        .map_err(|e| Fail::new(format!("test server: {e}")))?;
                    let decoy = web::browser(&mut r, &srv);
                    web2::browser(&mut r, &srv, &decoy);
                }
            }
        }
    }
    #[cfg(windows)]
    {
        if matches!(only, "all" | "app") {
            app::desktop(&mut r);
        }
        if matches!(only, "all" | "app" | "chat") {
            app::chat(&mut r);
        }
    }
    #[cfg(not(windows))]
    if only != "web" {
        r.skip("app and chat tests (Windows only; macOS and Linux apps are tested in CI through AX and AT-SPI)");
    }
    Ok(r.finish())
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_quick_checks_pass_on_their_own() {
        assert!(super::tiers_check().0, "{}", super::tiers_check().1);
        assert!(super::learn_check().0, "{}", super::learn_check().1);
    }
}
