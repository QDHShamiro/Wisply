use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};
use wisply_code::{Index, Names, Place, Uses};
use wisply_core::{Call, Fail};

use super::super::ctx::Ctx;
use super::super::{Daemon, Out, Pending, game, web};
use super::maps::{self, State};

const RECHECK: Duration = Duration::from_secs(3);
const USED_EVERY: Duration = Duration::from_secs(60);
/// A map nobody asked for this long leaves the memory: the words of a big one take tens of megabytes.
const KEEP_OPEN: Duration = Duration::from_secs(600);
/// So many maps stay open at once; the one nobody asked for longest makes room.
const MOST_OPEN: usize = 3;
const ACTIVE_DAYS: f64 = 7.0;
const IMPACT_LINES: usize = 60;
const CODE_CHARS: usize = 6000;
/// So many files an answer names, unless it is asked for more with `--max`.
const FILES: usize = 8;
const MOST_FILES: usize = 60;
const ROOTS: &str = "roots.json";
const BG_EVERY: Duration = Duration::from_secs(600);
const BG_RECENT_S: f64 = 3600.0;
const OTHERS: usize = 3;
/// How often a question that waits for its map looks at it.
const FIRST_LOOK: Duration = Duration::from_millis(5);
const LOOK: Duration = Duration::from_millis(40);

const TIDY_EVERY: Duration = Duration::from_secs(3600);
const TOLD_BYTES: u64 = 10_000_000;

type Open = HashMap<PathBuf, (Instant, Index)>;

static OPEN: LazyLock<Mutex<Open>> = LazyLock::new(Mutex::default);
static LAST_BG: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_TIDY: Mutex<Option<Instant>> = Mutex::new(None);

struct Seen {
    used: bool,
    checked: bool,
}

/// Whoever asks next to somebody else waits for the same look at the files and needs none of its own.
fn throttle(root: &Path) -> Seen {
    static STAMPS: LazyLock<Mutex<HashMap<PathBuf, (Instant, Instant)>>> = LazyLock::new(Mutex::default);
    let mut stamps = STAMPS.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    let Some((checked, written)) = stamps.get_mut(root) else {
        stamps.insert(root.to_path_buf(), (now, now));
        return Seen { used: false, checked: false };
    };
    let seen = Seen { used: written.elapsed() < USED_EVERY, checked: checked.elapsed() < RECHECK };
    if !seen.checked {
        *checked = now;
    }
    if !seen.used {
        *written = now;
    }
    seen
}

fn needs_files(c: &Call) -> bool {
    matches!(c.pos.first().map(|p| p.to_lowercase()).as_deref(), Some("body" | "impact")) || c.pos.is_empty()
}

/// Whether the map as it is leaves the question open: the name can stand in a file that was changed a moment ago.
fn missed(home: &Path, root: &Path, c: &Call) -> bool {
    let name = match c.pos.as_slice() {
        [name] if !name.trim().contains(' ') => name.trim(),
        [sub, name] if sub.eq_ignore_ascii_case("callers") => name,
        _ => return false,
    };
    wisply_code::mapped(home, root)
        && with_index(home, root, |index| index.knows(name).map_err(|e| e.to_string())).is_ok_and(|known| !known)
}

fn roots_file(home: &Path) -> PathBuf {
    home.join("code").join(ROOTS)
}

fn active(home: &Path) -> Map<String, Value> {
    let now = wisply_memory::now();
    let all: Map<String, Value> =
        fs::read_to_string(roots_file(home)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    let lately = |at: &Value| at.as_f64().is_some_and(|t| now - t < ACTIVE_DAYS * 86400.0);
    all.into_iter().filter(|(root, at)| lately(at) && !wisply_memory::too_wide(Path::new(root))).collect()
}

/// The projects whose map was used lately and that are still there, the last one first.
pub fn recent(home: &Path) -> Vec<PathBuf> {
    let at = |v: &Value| v.as_f64().unwrap_or(0.0);
    let mut all: Vec<(String, f64)> = active(home).iter().map(|(root, v)| (root.replace('\\', "/"), at(v))).collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1));
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in all.into_iter().map(|(root, _)| PathBuf::from(root)).filter(|root| root.is_dir()) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

fn used(home: &Path, root: &Path) {
    let mut all = active(home);
    all.insert(root.to_string_lossy().into_owned(), json!(wisply_memory::now()));
    let _ = fs::create_dir_all(home.join("code"));
    let _ = wisply_core::save(roots_file(home), Value::Object(all).to_string());
}

fn with_index<T>(home: &Path, root: &Path, f: impl FnOnce(&mut Index) -> Result<T, String>) -> Result<T, Fail> {
    of_open(&mut OPEN.lock().unwrap_or_else(PoisonError::into_inner), home, root, f)
}

fn of_open<T>(
    open: &mut Open,
    home: &Path,
    root: &Path,
    f: impl FnOnce(&mut Index) -> Result<T, String>,
) -> Result<T, Fail> {
    if !open.contains_key(root) {
        let index = Index::open(home, root).map_err(|e| Fail::new(format!("cannot open the code map ({e})")))?;
        while open.len() >= MOST_OPEN {
            let Some(oldest) = open.iter().min_by_key(|(_, (asked, _))| *asked).map(|(p, _)| p.clone()) else { break };
            open.remove(&oldest);
        }
        open.insert(root.to_path_buf(), (Instant::now(), index));
    }
    let Some((asked, index)) = open.get_mut(root) else { return Err(Fail::new("the code map is not open")) };
    *asked = Instant::now();
    f(index).map_err(|e| Fail::new(format!("code map: {e}")))
}

/// The places a text is about, from the map as it is.
pub(super) fn places(home: &Path, root: &Path, text: &str, most: usize) -> Result<Vec<Place>, Fail> {
    with_index(home, root, |index| index.places(text, most).map_err(|e| e.to_string()))
}

/// The functions of the files that fit a question for one function.
pub(super) fn names(home: &Path, root: &Path, said: &str, most: usize) -> Result<Vec<Names>, Fail> {
    with_index(home, root, |index| index.names(said, most).map_err(|e| e.to_string()))
}

/// The function each use of a name stands in. A map that is busy is not waited for.
pub(super) fn uses(home: &Path, root: &Path, name: &str) -> Uses {
    let Ok(mut open) = OPEN.try_lock() else { return Uses::new() };
    of_open(&mut open, home, root, |index| index.uses(name).map_err(|e| e.to_string())).unwrap_or_default()
}

/// Keeps the map of a project somebody works in up to date, or begins it; nobody waits for it.
pub(super) fn keep_fresh(home: &Path, root: &Path) {
    let fresh = throttle(root);
    if !fresh.used {
        used(home, root);
    }
    if fresh.checked || maps::rests(root) {
        return;
    }
    if wisply_code::mapped(home, root) {
        maps::ask(home, root, true);
    } else {
        maps::later(home, vec![root.to_path_buf()]);
    }
}

fn meaning(index: &mut Index, text: &str, files: usize) -> Result<String, String> {
    index.by_name(text, "closest by name, comment and body", files).map_err(|e| e.to_string())
}

fn answer(index: &mut Index, c: &Call) -> Result<String, String> {
    let db = |e: wisply_code::DbError| e.to_string();
    let pos = &c.pos;
    let sub = pos.first().map(|p| p.to_lowercase()).unwrap_or_default();
    match (sub.as_str(), pos.len()) {
        (_, 0) => index.overview().map_err(db),
        ("callers", 2) => index.callers(&pos[1]).map_err(db),
        ("outline", 2) => index.outline(&pos[1]).map_err(db),
        ("body", 2) => index.body(&pos[1]),
        ("path", 3) => index.path(&pos[1], &pos[2]).map_err(db),
        ("impact", 1) => index.impact(c.val("base"), c.on("tests")),
        _ => {
            let text = pos.join(" ");
            let files = c.val("max").and_then(|n| n.parse().ok()).map_or(FILES, |n: usize| n.clamp(1, MOST_FILES));
            if text.trim().contains(' ') {
                meaning(index, text.trim(), files)
            } else {
                index.lookup(text.trim()).map_err(db)
            }
        }
    }
}

fn last_used(home: &Path) -> Vec<PathBuf> {
    let mut all: Vec<(f64, PathBuf)> = active(home)
        .into_iter()
        .filter_map(|(p, at)| Some((at.as_f64()?, PathBuf::from(p))))
        .filter(|(_, p)| p.is_dir())
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    all.into_iter().map(|(_, p)| p).take(OTHERS + 1).collect()
}

fn pick(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<(PathBuf, String), Fail> {
    let place = c.val("project").map(String::from).unwrap_or_else(|| ctx.cwd.clone());
    if let Some(root) = wisply_memory::root_of(Path::new(&place)) {
        return Ok((root, String::new()));
    }
    let fail = || {
        Fail::hint(
            format!("no project here ({place})"),
            "run it inside a project folder, or wisply code ... --project <path>",
        )
    };
    if c.val("project").is_some() {
        return Err(fail());
    }
    let mut roots = last_used(&d.home).into_iter();
    let root = roots.next().ok_or_else(fail)?;
    let others: Vec<String> = roots.map(|p| p.display().to_string()).collect();
    let more = if others.is_empty() { String::new() } else { format!(", others: {}", others.join(", ")) };
    Ok((
        root.clone(),
        format!(
            "(no project in {place}, so the last used one: {}{more}; another with --project <path>)\n",
            root.display()
        ),
    ))
}

/// Answers at once, or beside the queue when the map is still read: one project that takes long holds no other up.
pub fn code(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<Out, Fail> {
    let (root, told) = pick(d, ctx, c)?;
    ctx.project = Some(root.clone());
    crate::scout::ready::warm(&d.home);
    let fresh = throttle(&root);
    if !fresh.used {
        used(&d.home, &root);
    }
    let look = !fresh.checked || needs_files(c) || !wisply_code::mapped(&d.home, &root) || missed(&d.home, &root, c);
    let asked = maps::ask(&d.home, &root, look);
    if let Some(state) = asked.ready() {
        return say(d, ctx, c, &root, &told, &state).map(Out::Text);
    }
    let c = c.clone();
    Ok(Out::Wait(Pending::soon(maps::LIMIT, FIRST_LOOK, LOOK, move |d, ctx, _| {
        asked.ready().map(|state| say(d, ctx, &c, &root, &told, &state)).transpose()
    })))
}

fn say(d: &Daemon, ctx: &mut Ctx, c: &Call, root: &Path, told: &str, state: &State) -> Result<String, Fail> {
    let note = state.note().unwrap_or_default();
    // The first map of a project is not even begun: opening it now would keep it from starting as a copy.
    if state.nothing_yet() || !wisply_code::mapped(&d.home, root) {
        return if state.running { Ok(format!("{told}{note}")) } else { Err(Fail::new(format!("no code map {note}"))) };
    }
    let text = with_index(&d.home, root, |index| answer(index, c))?;
    let note = if note.is_empty() { note } else { format!("\n{note}") };
    let lines = (c.pos.first().map(String::as_str) == Some("impact")).then_some(IMPACT_LINES);
    Ok(web::capped(d, ctx, &format!("{told}{text}{note}"), "code", lines, CODE_CHARS))
}

pub fn background(home: &Path) {
    {
        let Ok(mut last) = LAST_BG.lock() else { return };
        if last.is_some_and(|t| t.elapsed() < BG_EVERY) {
            return;
        }
        *last = Some(Instant::now());
    }
    if let Ok(mut open) = OPEN.try_lock() {
        open.retain(|_, (asked, _)| asked.elapsed() < KEEP_OPEN);
    }
    if wisply_code::drop_drives(home) > 0 {
        eprintln!("wisply: removed the code map of a whole drive");
    }
    let now = wisply_memory::now();
    let recent = active(home).into_iter().filter(|(_, at)| at.as_f64().is_some_and(|t| now - t < BG_RECENT_S));
    maps::later(home, recent.map(|(p, _)| PathBuf::from(p)).filter(|p| p.is_dir()).collect());
    tidy(home);
}

/// The first pass only starts the clock: after its start the daemon has better things to do. Never during a game.
fn tidy(home: &Path) {
    {
        let Ok(mut last) = LAST_TIDY.lock() else { return };
        let started = *last.get_or_insert_with(Instant::now);
        if started.elapsed() < TIDY_EVERY || !game::running().is_empty() {
            return;
        }
        *last = Some(Instant::now());
    }
    let done = wisply_code::tidy(home);
    if done.maps > 0 || done.bytes > TOLD_BYTES {
        eprintln!("wisply: code maps tidied, {} unused ones removed, {} MB free", done.maps, done.bytes / 1_000_000);
    }
}
