//! What a request is about, looked up and given with it, so that the AI need not search first: what it names, or else
//! the places in the code that fit it.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use wisply_code::{Names, Place, one_function};
use wisply_memory::{now, oneline, scrub};

use super::super::Daemon;
use super::super::config;
use super::super::ctx::Ctx;
use super::code;
use super::named::{self, Asked};

const SWITCH: &str = "code_hint";
/// The request does not wait longer than this. A map that takes longer is open for the next one.
const BUDGET: Duration = Duration::from_millis(400);
const MOST: usize = 9;
/// A request that names a file is read from there; more places than these only cost.
const BESIDE: usize = 3;
const NAMES: usize = 100;
const ASKED_CHARS: usize = 1200;
const CODE_CHARS: usize = 110;
const SAID_CHARS: usize = 140;
const TOLD: &str = "c:";
const HEAD: &str = "Looked up by Wisply for this request, current. If it answers it, answer straight away without a \
                    tool. If it shows every place to change, change them all in one shell command.";
const PLACES: &str = "Places in the code that fit, from the Wisply code map (some may be off the point):";
const FUNCTIONS: &str = "Every function with its line in the files that fit best. If one name clearly fits, that is \
                         the answer; if none does, search.";
/// So much of the time is left for the last thing found to get here.
const MARGIN: Duration = Duration::from_millis(60);
const WAITING: usize = 8;

enum Found {
    Named(String),
    Places(Vec<Place>, PathBuf),
    Names(Vec<Names>, PathBuf),
}

/// A search that runs beside the other hints, so that all of them take no longer than the slowest.
pub(super) struct Search {
    found: Receiver<Found>,
    until: Instant,
}

/// The project of the folder, or the one whose code the session asked about last.
fn project(ctx: &Ctx, cwd: &str) -> Option<PathBuf> {
    wisply_memory::root_of(Path::new(cwd)).or_else(|| ctx.project.clone())
}

pub(super) fn begin(d: &Daemon, ctx: &Ctx, cwd: &str, prompt: &str) -> Option<Search> {
    if !config::on(&config::load(&d.home), SWITCH) {
        return None;
    }
    let until = Instant::now() + BUDGET;
    let root = project(ctx, cwd);
    let mapped = root.clone().filter(|root| {
        code::keep_fresh(&d.home, root);
        wisply_code::mapped(&d.home, root)
    });
    let start: String = prompt.chars().take(ASKED_CHARS).collect();
    let asked = Asked::of(&start, Path::new(cwd), root.as_deref());
    let mapped = mapped.filter(|_| !asked.worked_out);
    let most = if asked.names_file() { BESIDE } else { MOST };
    if mapped.is_none() && asked.nothing() {
        return None;
    }
    let text = super::hook::without_paths(&start);
    let (sent, found) = sync_channel(WAITING);
    let (home, cwd) = (d.home.clone(), PathBuf::from(cwd));
    let work = move || {
        let mut told = false;
        let within = |name: &str| mapped.as_ref().map(|root| code::uses(&home, root, name)).unwrap_or_default();
        named::look(&asked, &cwd, root.as_deref(), until - MARGIN, within, |text| {
            told = true;
            let _ = sent.send(Found::Named(text));
        });
        if let Some(root) = mapped.filter(|_| !told) {
            let names = one_function(&text).and_then(|said| code::names(&home, &root, said, NAMES).ok());
            let _ = sent.send(match names.filter(|names| !names.is_empty()) {
                Some(names) => Found::Names(names, root),
                None => Found::Places(code::places(&home, &root, &text, most).unwrap_or_default(), root),
            });
        }
    };
    thread::Builder::new().name("places".into()).spawn(work).ok()?;
    Some(Search { found, until })
}

fn line(place: &Place) -> String {
    let code = oneline(&scrub(&place.code), CODE_CHARS);
    let said = if place.said.is_empty() {
        String::new()
    } else {
        format!("  // {}", oneline(&scrub(&place.said), SAID_CHARS))
    };
    format!("{}:{} {code}{said}", place.path, place.line)
}

fn from(root: &Path, cwd: &str) -> String {
    if Path::new(cwd) == root { String::new() } else { format!("(paths from {})\n", root.display()) }
}

/// The files with their functions.
fn names(found: &[Names], root: &Path, cwd: &str) -> String {
    let all = |file: &Names| file.names.iter().map(|(name, line)| format!("{name} {line}")).collect::<Vec<_>>();
    let lines: Vec<String> = found.iter().map(|file| format!("{}: {}", file.path, all(file).join(", "))).collect();
    format!("{FUNCTIONS}\n{}{}", from(root, cwd), lines.join("\n"))
}

/// The places the session was not told yet.
fn places(found: Vec<Place>, root: &Path, ctx: &mut Ctx, cwd: &str) -> Option<String> {
    let fresh = |p: &Place| ctx.told.insert(format!("{TOLD}{}:{}", p.path, p.name), now()).is_none();
    let lines: Vec<String> = found.into_iter().filter(fresh).map(|p| line(&p)).collect();
    (!lines.is_empty()).then(|| format!("{PLACES}\n{}{}", from(root, cwd), lines.join("\n")))
}

impl Search {
    /// What it found in time and the session was not told yet.
    pub(super) fn end(self, ctx: &mut Ctx, cwd: &str) -> Option<String> {
        let mut parts = Vec::new();
        while let Ok(found) = self.found.recv_timeout(self.until.saturating_duration_since(Instant::now())) {
            parts.extend(match found {
                Found::Places(found, root) => places(found, &root, ctx, cwd),
                Found::Names(found, root) => Some(names(&found, &root, cwd)),
                Found::Named(text) => {
                    let key = format!("{TOLD}{:016x}", crate::hook::fnv(&[&text]));
                    ctx.told.insert(key, now()).is_none().then_some(text)
                }
            });
        }
        (!parts.is_empty()).then(|| format!("{HEAD}\n\n{}", parts.join("\n\n")))
    }
}

/// `wisply hook places`: only these places, for the comparison with and without Wisply.
pub(super) fn alone(d: &Daemon, ctx: &mut Ctx, data: &Value) -> String {
    let text = |key: &str| data.get(key).and_then(Value::as_str).unwrap_or_default();
    let cwd = if text("cwd").is_empty() { ctx.cwd.clone() } else { text("cwd").to_string() };
    begin(d, ctx, &cwd, text("prompt")).and_then(|search| search.end(ctx, &cwd)).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(name: &str, said: &str) -> Place {
        Place {
            path: "src/a.rs".into(),
            line: 4,
            name: name.into(),
            code: format!("fn {name}() {{"),
            said: said.into(),
        }
    }

    fn search(found: Vec<Found>) -> Search {
        let (sent, got) = sync_channel(WAITING);
        found.into_iter().for_each(|f| sent.send(f).unwrap());
        Search { found: got, until: Instant::now() + BUDGET }
    }

    #[test]
    fn a_place_is_told_once_with_its_line_and_comment() {
        let mut ctx = Ctx::scratch("places", "");
        let some = |all: Vec<Place>| search(vec![Found::Places(all, "/p".into())]);
        let told = some(vec![place("save", "Writes the note."), place("load", "")]).end(&mut ctx, "/p").unwrap();
        let lines: Vec<&str> = told.lines().rev().take(2).collect();
        assert_eq!(lines, ["src/a.rs:4 fn load() {", "src/a.rs:4 fn save() {  // Writes the note."]);
        let again = some(vec![place("save", "Writes the note.")]).end(&mut ctx, "/p");
        assert_eq!(again, None, "the session knows it already");
    }

    #[test]
    fn the_functions_of_a_file_stand_in_one_line() {
        let mut ctx = Ctx::scratch("names", "");
        let file = Names { path: "src/a.rs".into(), names: vec![("save".into(), 4), ("load".into(), 9)] };
        let told = |ctx: &mut Ctx, cwd: &str| search(vec![Found::Names(vec![file.clone()], "/p".into())]).end(ctx, cwd);
        assert_eq!(told(&mut ctx, "/p"), Some(format!("{HEAD}\n\n{FUNCTIONS}\nsrc/a.rs: save 4, load 9")));
        assert!(told(&mut ctx, "/p/src").is_some_and(|t| t.contains("(paths from /p)\nsrc/a.rs: ")));
    }

    #[test]
    fn what_a_request_names_is_told_again_only_when_it_changed() {
        let mut ctx = Ctx::scratch("named", "");
        let mut told = |text: &str| search(vec![Found::Named(text.into())]).end(&mut ctx, "/p");
        assert_eq!(told("a.log: 1 line").as_deref(), Some(format!("{HEAD}\n\na.log: 1 line").as_str()));
        assert_eq!(told("a.log: 1 line"), None);
        assert!(told("a.log: 2 lines").is_some());
    }

    #[test]
    fn a_search_that_takes_too_long_is_not_waited_for() {
        let (sent, found) = sync_channel(WAITING);
        sent.send(Found::Named("in time".into())).unwrap();
        let late = Search { found, until: Instant::now() + Duration::from_millis(20) };
        let start = Instant::now();
        assert!(late.end(&mut Ctx::scratch("late", ""), "/p").is_some_and(|told| told.ends_with("in time")));
        assert!(start.elapsed() < Duration::from_secs(5));
    }
}
