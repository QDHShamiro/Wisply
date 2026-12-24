//! `wisply test`: click through a page once, and Wisply checks after every change whether it still works.
//! The steps come from a recording or from what the session just did. They are played twice, and what the page showed
//! both times is what it has to show from then on.

mod after;
mod compare;
mod run;
mod store;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use wisply_core::{Fail, Flag, parse};

use run::End;
use store::Test;
pub use store::start_line;

/// One test, twice, on a slow page.
const LIMIT: Duration = Duration::from_secs(300);
const PENDING: &str = "recording.json";

pub const USAGE: &str =
    "wisply test start <name> [url] [--live] [--fresh]   opens the page; click through it once, then:
wisply test stop [--env VAR]                         plays it twice and keeps what the page has to show
wisply test save <name> [--last n] [--env VAR]       the same from the wisply steps of this session
wisply test                                          the tests of this project
wisply test run [name ...]                           runs them now (exit code 1: broken)
wisply test accept <name>                            the page changed on purpose: what it shows now is right
wisply test show|rm <name>
After every change in the project Wisply runs its tests by itself when Claude is done (wisply config web_tests off).
Only pages on this computer or the own network; --live allows others, those run only when asked and confirm nothing.
--fresh starts each run signed out. A password is typed from the environment variable named with --env, never kept.";

struct Place<'a> {
    home: &'a Path,
    cwd: PathBuf,
    project: PathBuf,
    sid: String,
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    if args.first().is_some_and(|a| a == crate::webmark::AFTER) {
        if let Some(said) = args.get(1).and_then(|sid| after::run(home, sid)) {
            println!("{said}");
        }
        return ExitCode::SUCCESS;
    }
    match command(home, args) {
        Ok((text, good)) => {
            println!("{text}");
            ExitCode::from(u8::from(!good))
        }
        Err(fail) => {
            println!("{}", fail.text());
            ExitCode::from(1)
        }
    }
}

/// The folder whose tests these are: the project, also from a folder below it.
fn project(home: &Path, cwd: &Path) -> PathBuf {
    crate::webmark::tested(home, cwd).unwrap_or_else(|| wisply_db::root_of(cwd))
}

fn command(home: &Path, args: &[String]) -> Result<(String, bool), Fail> {
    let argv: Vec<String> = std::iter::once("test".to_string()).chain(args.iter().cloned()).collect();
    let call = parse(&argv);
    let cwd = env::current_dir().map_err(|e| Fail::new(format!("no folder to work in ({e})")))?;
    let sid = env::var("CLAUDE_CODE_SESSION_ID").unwrap_or_default();
    let at = Place { home, project: project(home, &cwd), cwd, sid };
    let rest = call.pos.get(1..).unwrap_or_default();
    let on = |k: &str| call.flags.contains_key(k);
    let val = |k: &str| match call.flags.get(k) {
        Some(Flag::Val(v)) if !v.is_empty() => Some(v.clone()),
        _ => None,
    };
    if on("help") {
        return Ok((USAGE.to_string(), true));
    }
    let blank = Test { live: on("live"), fresh: on("fresh"), env: val("env"), ..Test::default() };
    let good = |text: String| (text, true);
    match call.pos.first().map(|s| s.to_lowercase()).as_deref() {
        None | Some("list" | "ls") => Ok(good(list(&at))),
        Some("help") => Ok(good(USAGE.to_string())),
        Some("start") => start(&at, rest, blank).map(good),
        Some("stop") => stop(&at, blank).map(good),
        Some("cancel") => cancel(&at).map(good),
        Some("save") => save(&at, rest, blank, val("last")).map(good),
        Some("run") => play(&at, rest),
        Some("accept") => accept(&at, rest).map(good),
        Some("show") => {
            let test = store::load(home, &at.project, &store::named(rest.first())?)?;
            Ok(good(format!("{}{}", head(&test), store::shown(&test))))
        }
        Some("rm" | "delete") => {
            let name = store::named(rest.first())?;
            store::remove(home, &at.project, &name)?;
            Ok(good(format!("removed test {name}")))
        }
        Some(other) => Err(Fail::hint(format!("test does not know '{other}'"), "wisply test help")),
    }
}

fn ask(at: &Place, words: &[&str]) -> Result<String, Fail> {
    let argv: Vec<String> = words.iter().map(|w| (*w).to_string()).collect();
    match crate::client::ask_as(at.home, &argv, &at.sid, None, &at.cwd) {
        Ok((0, out)) => Ok(out),
        Ok((_, out)) | Err(out) => Err(Fail::new(out.strip_prefix("err: ").unwrap_or(&out).to_string())),
    }
}

/// The JSON in an answer, past the notes Wisply may put around it.
fn json_in(out: &str, key: &str) -> Option<Value> {
    let from = out.find(&format!("{{\"{key}\":"))?;
    serde_json::Deserializer::from_str(&out[from..]).into_iter::<Value>().next()?.ok()
}

fn pending(home: &Path) -> PathBuf {
    crate::webmark::folder(home).join(PENDING)
}

fn start(at: &Place, rest: &[String], mut test: Test) -> Result<String, Fail> {
    test.name = store::named(rest.first())?;
    if let Some(url) = rest.get(1) {
        if let Some((host, _)) = store::address(url).filter(|(h, _)| !test.live && !store::local(h)) {
            return Err(store::far_away(&host, &format!("wisply test start {} {url}", test.name)));
        }
        ask(at, &["open", url, "--uncached"])?;
    }
    ask(at, &["record", "start", &test.name, "--web"])?;
    let note = json!({"project": at.project.to_string_lossy(), "test": test}).to_string();
    let file = pending(at.home);
    fs::create_dir_all(crate::webmark::folder(at.home))
        .and_then(|()| fs::write(&file, note))
        .map_err(|e| Fail::new(format!("cannot write {} ({e})", file.display())))?;
    Ok(format!(
        "recording the test {}: click through the page now, end where you see that it worked, then: wisply test stop",
        test.name
    ))
}

fn stop(at: &Place, asked: Test) -> Result<String, Fail> {
    let file = pending(at.home);
    let none = || Fail::hint("no test is being recorded", "wisply test start <name> http://localhost:3000");
    let note: Value = serde_json::from_slice(&fs::read(&file).map_err(|_| none())?).map_err(|_| none())?;
    let mut test: Test = serde_json::from_value(note["test"].clone()).map_err(|_| none())?;
    let project = PathBuf::from(note["project"].as_str().unwrap_or_default());
    // Steps from a try that failed are still there; else the recording has them.
    let recorded = if test.steps.is_empty() { Some(ask(at, &["record", "stop", "--json"])) } else { None };
    let _ = fs::remove_file(&file);
    if let Some(out) = recorded {
        let got = json_in(&out?, "steps").ok_or_else(|| Fail::new("the recording gave no steps"))?;
        test.steps = got["steps"].as_array().cloned().unwrap_or_default();
    }
    test.env = asked.env.or(test.env);
    test.fresh |= asked.fresh;
    test.live |= asked.live;
    let at = Place { home: at.home, cwd: at.cwd.clone(), project, sid: at.sid.clone() };
    keep(&at, test)
}

fn cancel(at: &Place) -> Result<String, Fail> {
    let _ = fs::remove_file(pending(at.home));
    ask(at, &["record", "cancel"])
}

fn save(at: &Place, rest: &[String], mut test: Test, last: Option<String>) -> Result<String, Fail> {
    test.name = store::named(rest.first())?;
    let mut words = vec!["routine", "steps"];
    if let Some(n) = &last {
        words.push("--last");
        words.push(n);
    }
    let got = json_in(&ask(at, &words)?, "steps").ok_or_else(|| Fail::new("this session has no steps to keep"))?;
    test.steps = got["steps"].as_array().cloned().unwrap_or_default();
    keep(at, test)
}

fn keep(at: &Place, mut test: Test) -> Result<String, Fail> {
    for step in &mut test.steps {
        if let Some(o) = step.as_object_mut() {
            o.retain(|k, _| matches!(k.as_str(), "cmd" | "args" | "flags"));
        }
    }
    store::check_steps(&test.steps, test.live)?;
    if store::uses_secret(&test.steps) && test.env.is_none() {
        kept_for_later(at, &test);
        return Err(Fail::hint(
            "a step types a password, and Wisply never keeps one",
            "set it as an environment variable, then: wisply test stop --env NAME",
        ));
    }
    let known = store::load(at.home, &at.project, &test.name).is_ok();
    if let Err(why) = run::learn(at.home, &at.cwd, &mut test, Instant::now() + LIMIT) {
        kept_for_later(at, &test);
        return Err(Fail::hint(format!("not kept, {why}"), "wisply test stop [--fresh] tries the same steps again"));
    }
    store::save(at.home, &at.project, &test)?;
    let mut out = format!(
        "{} test {} ({} steps, {} s), what the page has to show:\n{}",
        if known { "replaced" } else { "kept" },
        test.name,
        test.steps.len(),
        test.secs,
        store::shown(&test)
    );
    if test.expect.last().is_none_or(|e| e.want.is_empty()) {
        out += "\n! the last step shows no new text, so only an error or another address is noticed there";
    }
    out += if test.live {
        "\nruns with: wisply test run (not by itself, it is not on this computer)"
    } else {
        "\nruns by itself after every change in this project, or with: wisply test run"
    };
    Ok(out)
}

/// The steps stay for another `wisply test stop`, nobody has to click through the page again.
fn kept_for_later(at: &Place, test: &Test) {
    let note = json!({"project": at.project.to_string_lossy(), "test": test}).to_string();
    let _ = fs::create_dir_all(crate::webmark::folder(at.home));
    let _ = fs::write(pending(at.home), note);
}

fn head(test: &Test) -> String {
    let mut marks = Vec::new();
    if test.live {
        marks.push("live, only when asked".to_string());
    }
    if test.fresh {
        marks.push("starts signed out".to_string());
    }
    if let Some(env) = &test.env {
        marks.push(format!("password from {env}"));
    }
    let marks = if marks.is_empty() { String::new() } else { format!(" ({})", marks.join(", ")) };
    format!("{}{marks}\n", test.name)
}

fn list(at: &Place) -> String {
    let tests = store::all(at.home, &at.project);
    if tests.is_empty() {
        return format!("no web tests for {} yet\n{USAGE}", at.project.display());
    }
    let mut out = vec![format!("web tests of {}", at.project.display())];
    out.extend(tests.iter().map(|t| {
        let last = if t.last.is_empty() { "not run since" } else { &t.last };
        let live = if t.live { ", live" } else { "" };
        format!("{} | {} steps, {} s{live} | {last}", t.name, t.steps.len(), t.secs)
    }));
    out.join("\n")
}

/// Runs one test, keeps how it went, and says it in a few lines.
fn tell(at: &Place, mut test: Test, until: Instant) -> (End, String) {
    let started = Instant::now();
    let end = run::run(at.home, &at.cwd, &test, until);
    let (last, text) = match &end {
        End::Ok(notes) => {
            let mut text = format!("ok {} ({:.1} s)", test.name, started.elapsed().as_secs_f64());
            for n in notes.iter().take(4) {
                text += &format!("\n  note: {n}");
            }
            ("ok".to_string(), text)
        }
        End::Broken(step, why) => {
            let line = test.steps.get(step - 1).map(|s| crate::daemon::step_line(s, None)).unwrap_or_default();
            let place = format!("step {step}/{} ({line})", test.steps.len());
            (format!("broken at {place}"), format!("BROKEN {} at {place}\n  {}", test.name, why.replace('\n', "\n  ")))
        }
        End::Cannot(why) => (test.last.clone(), format!("not run {}: {why}", test.name)),
    };
    if last != test.last {
        test.last = last;
        let _ = store::save(at.home, &at.project, &test);
    }
    (end, text)
}

fn play(at: &Place, names: &[String]) -> Result<(String, bool), Fail> {
    let tests = if names.is_empty() {
        store::all(at.home, &at.project)
    } else {
        let load = |n: &String| store::load(at.home, &at.project, &store::named(Some(n))?);
        names.iter().map(load).collect::<Result<Vec<_>, Fail>>()?
    };
    if tests.is_empty() {
        return Err(Fail::hint(format!("no web tests for {}", at.project.display()), "wisply test start <name> <url>"));
    }
    let mut good = true;
    let mut out = Vec::new();
    for test in tests {
        let (end, text) = tell(at, test, Instant::now() + LIMIT);
        good &= matches!(end, End::Ok(_));
        out.push(text);
    }
    if out.iter().any(|t| t.starts_with("BROKEN")) {
        out.push("changed on purpose? wisply test accept <name>".into());
    }
    Ok((out.join("\n"), good))
}

fn accept(at: &Place, rest: &[String]) -> Result<String, Fail> {
    let mut test = store::load(at.home, &at.project, &store::named(rest.first())?)?;
    run::learn(at.home, &at.cwd, &mut test, Instant::now() + LIMIT)
        .map_err(|why| Fail::hint(format!("not changed, {why}"), format!("wisply test show {}", test.name)))?;
    test.last = "ok".into();
    store::save(at.home, &at.project, &test)?;
    Ok(format!("{} now has to show:\n{}", test.name, store::shown(&test)))
}
