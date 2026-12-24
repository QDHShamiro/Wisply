//! `wisply docs <library> ["question"]`: what the documentation of a library says, in the version the project uses.
//! The files the package tools already keep on this PC come first, else its package from the registry; no account,
//! no key, no AI model. When those do not answer, the library's own site is asked through its `llms.txt`.

mod find;
mod guide;
mod pack;
mod parts;

use std::cmp::Ordering;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::{Daemon, web};
use find::{Lib, Stores};
use parts::Part;

pub use find::{Kind, project_kind};

const USAGE: &str = "wisply docs axum \"read a json body\"";
/// An answer without `--max`.
const ROOM: usize = 4000;
const ROOM_MAX: usize = 40_000;
const PARTS: usize = 8;
/// A part this much weaker than the best one is left out.
const WEAK: f64 = 0.4;
/// Two parts that share this many of their words say the same.
const SAME: f64 = 0.8;
/// A namesake in another registry has to be this much better known than the one for the project's own language.
const HOME_BONUS: f64 = 100.0;
/// With less than this share of the question answered, the library's site is asked too.
const COVERED: f64 = 0.6;
const READ_WAIT: Duration = Duration::from_secs(6);
const READ_BYTES: usize = 60_000_000;
const READ_FILES: usize = 6000;
const KEPT: usize = 60;
/// Names people use that do not say where the library lives.
const KNOWN: &[(&str, &str)] = &[
    ("paper", "io.papermc.paper:paper-api"),
    ("paper-api", "io.papermc.paper:paper-api"),
    ("folia-api", "dev.folia:folia-api"),
    ("velocity-api", "com.velocitypowered:velocity-api"),
    ("adventure-api", "net.kyori:adventure-api"),
];

pub fn run(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let Some(word) = c.pos.first().map(|w| w.trim()).filter(|w| !w.is_empty()) else {
        return Err(Fail::hint("which library?", USAGE));
    };
    if word.contains(' ') {
        return Err(Fail::hint("the library comes first, then the question", USAGE));
    }
    let only = match c.val("from") {
        Some(w) => Some(
            Kind::named(w)
                .ok_or_else(|| Fail::hint(format!("--from {w}?"), format!("{USAGE} --from npm|pip|cargo|maven|go")))?,
        ),
        None => None,
    };
    let ask = Ask {
        word: word.into(),
        question: c.pos[1..].join(" ").trim().to_string(),
        only,
        room: web::number(c, "max")?.map_or(ROOM, |n| (n.max(500) as usize).min(ROOM_MAX)),
        online: !c.on("offline"),
    };
    let cwd = if ctx.cwd.is_empty() { std::env::current_dir().unwrap_or_default() } else { PathBuf::from(&ctx.cwd) };
    let user = user_home().unwrap_or_else(|| d.home.clone());
    answer(&d.home, &cwd, &Stores::of(&user), &ask)
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

pub struct Ask {
    pub word: String,
    pub question: String,
    pub only: Option<Kind>,
    pub room: usize,
    pub online: bool,
}

/// A library that was read: its parts, what it says about itself, and where the whole text is.
struct Book {
    lib: Lib,
    parts: Vec<Part>,
    about: guide::About,
    whole: String,
}

pub fn answer(home: &Path, cwd: &Path, stores: &Stores, ask: &Ask) -> Result<String, Fail> {
    let t0 = Instant::now();
    let book = open(home, cwd, stores, ask)?;
    let v = book.lib.version.clone().unwrap_or_default();
    let title = format!("{} {v} ({}, {})", book.lib.name, book.lib.kind.word(), book.lib.from);
    if ask.question.is_empty() {
        return Ok(overview(&book, &title, ask.room));
    }
    let mut all = book.parts;
    let mut found = choose(&all, &ask.question, ask.room);
    let mut site = String::new();
    if ask.online && found.covered < COVERED && !book.about.sites.is_empty() {
        let (more, from) = guide::read(&book.about.sites, &ask.question);
        if !more.is_empty() {
            all.extend(more);
            found = choose(&all, &ask.question, ask.room);
            site = format!(" and {from} (newest version)");
        }
    }
    if found.keep.is_empty() {
        let short = ask.word.rsplit(['/', ':']).next().unwrap_or(&ask.word);
        return Err(Fail::hint(
            format!("{title}: none of its {} parts has these words", all.len()),
            format!("the names the library uses, or wisply research \"{short} {}\"", ask.question),
        ));
    }
    let mut out = format!(
        "{title}{site}: {} of {} parts, {} ms\nwhole: {}",
        found.keep.len(),
        all.len(),
        t0.elapsed().as_millis(),
        book.whole
    );
    for (i, room) in found.keep {
        let p = &all[i];
        if room == 0 {
            out.push_str(&format!("\n\n[{}] the same for\n{}", p.place, p.text.lines().next().unwrap_or("")));
            continue;
        }
        let name = if p.text.contains(p.name.as_str()) { String::new() } else { format!(" · {}", p.name) };
        out.push_str(&format!("\n\n[{}{name}]\n{}", p.place, cut(&p.text, room)));
    }
    Ok(out)
}

fn cut(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.trim().to_string();
    }
    let short: String = text.chars().take(room).collect();
    let short = short.rsplit_once('\n').map_or(short.as_str(), |(s, _)| s);
    // An example cut in half still ends its fence, so the text after it does not read as code.
    let fence = if short.matches("```").count() % 2 == 1 { "\n```" } else { "" };
    format!("{}{fence}\n[...]", short.trim_end())
}

fn overview(book: &Book, title: &str, room: usize) -> String {
    let is_readme = |p: &&Part| {
        let low = p.place.to_lowercase();
        !low.contains('/') && low.starts_with("readme") || low.ends_with("metadata")
    };
    let mut out = format!("{title}: {} parts\nwhole: {}", book.parts.len(), book.whole);
    if !book.about.text.is_empty() {
        out.push_str(&format!("\n{}", book.about.text));
    }
    let start = book.parts.iter().filter(is_readme).map(|p| p.text.as_str()).collect::<Vec<_>>().join("\n\n");
    let start = if start.is_empty() { book.parts.first().map_or(String::new(), |p| p.text.clone()) } else { start };
    out.push_str(&format!("\n\n{}", cut(&start, room / 2)));
    let mut heads = Vec::new();
    for p in book.parts.iter().filter(|p| !p.place.contains(".rs:") && !p.name.is_empty()) {
        if !heads.contains(&p.name.as_str()) {
            heads.push(&p.name);
        }
    }
    if heads.len() > 1 {
        out.push_str(&format!("\n\nalso in it: {}", cut_list(&heads, room / 4)));
    }
    out.push_str(&format!("\nask: wisply docs {} \"question\"", book.lib.name));
    out
}

fn cut_list(heads: &[&str], room: usize) -> String {
    let mut out = String::new();
    for h in heads {
        if out.chars().count() + h.chars().count() > room {
            out.push_str(", ...");
            break;
        }
        if !out.is_empty() {
            out.push_str(", ");
        }
        out.push_str(h);
    }
    out
}

struct Found {
    /// The chosen parts, best first, with the characters each may take. None: another form of a name that is
    /// already there with the same words, so its signature is enough.
    keep: Vec<(usize, usize)>,
    covered: f64,
}

/// `readFileSync` and `read_file_sync` as words, so a question in plain words finds the name.
fn words_of(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 8);
    let mut small = false;
    for c in name.chars() {
        if c.is_uppercase() && small {
            out.push(' ');
        }
        small = c.is_lowercase() || c.is_ascii_digit();
        out.push(if c.is_alphanumeric() { c } else { ' ' });
    }
    out
}

/// The words of a name or a question to compare them by, endings left out.
fn stems(text: &str) -> HashSet<String> {
    let low = words_of(text).to_lowercase();
    low.split_whitespace().filter(|w| w.len() > 2).map(|w| w.chars().take(6).collect()).collect()
}

/// Every three words in a row.
fn shape(text: &str) -> HashSet<String> {
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    if words.len() < 3 { HashSet::from([words.join(" ")]) } else { words.windows(3).map(|w| w.join(" ")).collect() }
}

fn says_the_same(a: &HashSet<String>, b: &HashSet<String>) -> bool {
    a.intersection(b).count() as f64 >= a.len().min(b.len()).max(1) as f64 * SAME
}

fn choose(all: &[Part], question: &str, room: usize) -> Found {
    let texts: Vec<(String, String)> =
        all.iter().map(|p| (format!("{} {}", p.name, words_of(&p.name)), p.text.clone())).collect();
    let split = words_of(question);
    let plain = if split.split_whitespace().eq(question.split_whitespace()) { question } else { split.as_str() };
    let (scores, covered) = web::rank_parts(texts, plain);
    let wanted = stems(question);
    let asked: HashSet<String> = question
        .split(|c: char| !(c.is_alphanumeric() || c == '_'))
        .filter(|w| w.len() > 2)
        .map(str::to_lowercase)
        .collect();
    let held = |p: &Part| {
        let own = stems(p.name.rsplit('.').next().unwrap_or(""));
        (own.intersection(&wanted).count(), own.len())
    };
    let most = (0..all.len()).filter(|&i| scores[i] > 0.0).map(|i| held(&all[i]).0).max().unwrap_or(0);
    let weigh = |i: usize| {
        let (p, low) = (&all[i], all[i].place.to_lowercase());
        let last = p.name.rsplit('.').next().unwrap_or("").to_lowercase();
        let mut s = scores[i];
        // `teleportAsync` answers "teleport async" better than a `TELEPORT` that is only one of the two.
        let (held, own) = held(p);
        if held == most && held > 1 {
            s *= if held == own { 2.5 } else { 1.3 };
        } else if most < 2 && asked.contains(&last) {
            s *= 1.5;
        }
        if ["changelog", "changes", "history", "release", "migrat", "upgrad"].iter().any(|w| low.contains(w))
            && !["change", "new", "migrat", "upgrad", "version"].iter().any(|w| question.to_lowercase().contains(w))
        {
            s *= 0.4;
        }
        if p.text.to_lowercase().contains("deprecated") {
            s *= 0.7;
        }
        s
    };
    let mut order: Vec<(f64, usize)> = (0..all.len()).filter(|&i| scores[i] > 0.0).map(|i| (weigh(i), i)).collect();
    order.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(Ordering::Equal).then(a.1.cmp(&b.1)));
    let best = order.first().map_or(0.0, |o| o.0);
    let mut keep = Vec::new();
    let mut shown: Vec<(usize, HashSet<String>)> = Vec::new();
    let mut left = room;
    for (score, i) in order {
        if score < best * WEAK || keep.len() == PARTS || left < 200 {
            break;
        }
        let shape = shape(&all[i].text);
        if let Some((twin, _)) = shown.iter().find(|(_, s)| says_the_same(s, &shape)) {
            let first = |i: usize| all[i].text.lines().next().unwrap_or("");
            let form = !all[i].name.is_empty() && all[i].name == all[*twin].name && first(i) != first(*twin);
            if form && first(i).contains('(') {
                keep.push((i, 0));
                left -= first(i).chars().count().min(left);
            }
            continue;
        }
        shown.push((i, shape));
        let size = all[i].text.chars().count().min(left);
        keep.push((i, size));
        left -= size;
    }
    Found { keep, covered }
}

/// The library as the project uses it, else as the world does.
fn open(home: &Path, cwd: &Path, stores: &Stores, ask: &Ask) -> Result<Book, Fail> {
    let (name, version) = find::split_version(&ask.word);
    let mut name = name.to_string();
    let mut only = ask.only.or_else(|| by_name(&name)).or_else(|| by_question(&ask.question));
    if let Some(mut lib) = find::in_project(cwd, &name, only, stores) {
        if let Some(v) = version.filter(|v| !lib.version.as_deref().is_some_and(|have| find::fits(have, v, false))) {
            if lib.kind == Kind::Cargo
                && let Some(lib) = find::unpacked(stores, &lib.name, Some(v), false, "as asked")
            {
                return read(home, lib, ask.online);
            }
            (lib.version, lib.from, lib.at) = (Some(v.into()), "as asked".into(), Vec::new());
        }
        return read(home, lib, ask.online);
    }
    if only.is_none_or(|k| k == Kind::Maven)
        && let Some((_, full)) = KNOWN.iter().find(|(short, _)| *short == name.to_lowercase())
    {
        (name, only) = ((*full).to_string(), Some(Kind::Maven));
    }
    let guess = only.or_else(|| find::project_kind(cwd));
    if version.is_none()
        && guess.is_none_or(|k| k == Kind::Pip)
        && let Some(lib) = stores.python.iter().find_map(|s| find::in_site(s, &name, "installed Python"))
    {
        return read(home, lib, ask.online);
    }
    let here = if ask.online {
        version.is_some() && guess == Some(Kind::Cargo)
    } else {
        guess.is_none_or(|k| k == Kind::Cargo)
    };
    let from = if version.is_some() { "as asked" } else { "newest on this PC" };
    if here && let Some(lib) = find::unpacked(stores, &name, version, false, from) {
        return read(home, lib, ask.online);
    }
    if !ask.online {
        return Err(Fail::hint(format!("{name} is not on this PC"), "without --offline it is read from its registry"));
    }
    let lib = |kind: Kind| Lib {
        kind,
        name: name.clone(),
        version: version.map(String::from),
        from: if version.is_some() { "as asked".into() } else { "newest".into() },
        at: Vec::new(),
        repos: Vec::new(),
    };
    if let Some(kind) = only.or(guess.filter(|k| matches!(k, Kind::Maven | Kind::Go))) {
        match read(home, lib(kind), true) {
            Err(_) if only.is_none() => {}
            done => return done,
        }
    }
    let known = registries(&name, guess);
    let mut failed = None;
    for (at, kind) in known.iter().enumerate() {
        match read(home, lib(*kind), true) {
            Ok(mut book) => {
                let others: Vec<String> = known.iter().skip(at + 1).map(|k| format!("--from {}", k.word())).collect();
                if !others.is_empty() {
                    book.lib.from.push_str(&format!("; also {}", others.join(", ")));
                }
                return Ok(book);
            }
            Err(e) => failed = failed.or(Some(e)),
        }
    }
    Err(failed.unwrap_or_else(|| {
        Fail::hint(
            format!("no library {name} in this project or on npm, PyPI and crates.io"),
            "Java: group:artifact, Go: the module path",
        )
    }))
}

fn by_name(name: &str) -> Option<Kind> {
    if name.contains(':') {
        Some(Kind::Maven)
    } else if name.starts_with('@') {
        Some(Kind::Npm)
    } else if name.split('/').next().is_some_and(|h| h.contains('.')) && name.contains('/') {
        Some(Kind::Go)
    } else {
        None
    }
}

fn by_question(question: &str) -> Option<Kind> {
    question
        .to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !["go", "node", "crate", "maven", "npm", "pip"].contains(w))
        .find_map(Kind::named)
}

/// The registries that know this name, asked at the same time: the best known library first, and the one for the
/// project's own language before a namesake elsewhere.
fn registries(name: &str, own: Option<Kind>) -> Vec<Kind> {
    let mut found: Vec<(Kind, f64)> = thread::scope(|s| {
        let jobs = [Kind::Npm, Kind::Pip, Kind::Cargo].map(|k| {
            let loads = s.spawn(move || pack::loads(k, name));
            (k, s.spawn(move || pack::latest(k, name).is_ok()), loads)
        });
        jobs.into_iter()
            .filter_map(|(k, there, loads)| there.join().unwrap_or(false).then(|| (k, loads.join().unwrap_or(0.0))))
            .collect()
    });
    by_fame(&mut found, own);
    found.into_iter().map(|(k, _)| k).collect()
}

fn by_fame(found: &mut [(Kind, f64)], own: Option<Kind>) {
    let fame = |(k, n): &(Kind, f64)| if Some(*k) == own { (n + 1.0) * HOME_BONUS } else { *n };
    found.sort_by(|a, b| fame(b).total_cmp(&fame(a)));
}

fn read(home: &Path, mut lib: Lib, online: bool) -> Result<Book, Fail> {
    if !lib.at.is_empty() {
        let files = on_disk(&lib.at);
        let parts = all_parts(&files);
        if !parts.is_empty() {
            let whole = show(&lib.at[lib.at.len() - 1]);
            return Ok(Book { about: guide::about(&files), lib, parts, whole });
        }
    }
    if let Some(book) = again(home, &lib) {
        return Ok(book);
    }
    if !online {
        return Err(Fail::hint(
            format!("{} is not on this PC", lib.name),
            "without --offline it is read from its registry",
        ));
    }
    let (name, word) = (lib.name.clone(), lib.kind.word());
    let missing = |e: String| {
        let what = format!("{name} not found on {word}: {}", web::head(&e, 120));
        Fail::hint(what, format!("wisply research \"{name} documentation\""))
    };
    if matches!(lib.kind, Kind::Npm | Kind::Cargo) && lib.version.as_deref().is_none_or(find::short) {
        pack::version_of(&mut lib).map_err(missing)?;
        if let Some(book) = again(home, &lib) {
            return Ok(book);
        }
    }
    let files = pack::load(&mut lib).map_err(missing)?;
    let parts = all_parts(&files);
    if parts.is_empty() {
        return Err(Fail::hint(
            format!("the package {} has no documentation in it", lib.name),
            format!("wisply research \"{} documentation\"", lib.name),
        ));
    }
    let about = guide::about(&files);
    let file = kept(home, &lib);
    keep(&file, &about, &parts);
    Ok(Book { lib, parts, about, whole: show(&file) })
}

/// What an earlier question about this version downloaded.
fn again(home: &Path, lib: &Lib) -> Option<Book> {
    lib.version.as_ref()?;
    let file = kept(home, lib);
    let (about, parts) = unpack(&fs::read_to_string(&file).ok()?);
    Some(Book { lib: lib.clone(), parts, about, whole: show(&file) })
}

fn show(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn all_parts(files: &pack::Files) -> Vec<Part> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for (path, text) in files {
        // Packages often bring the same types twice, for both kinds of modules.
        out.extend(parts::of(path, text).into_iter().filter(|p| seen.insert((p.name.clone(), p.text.clone()))));
    }
    out
}

fn on_disk(at: &[PathBuf]) -> pack::Files {
    let until = Instant::now() + READ_WAIT;
    let mut out = Vec::new();
    for root in at {
        if root.is_file() {
            out.extend(fs::read(root).map(|raw| pack::unzip(&raw)).unwrap_or_default());
            continue;
        }
        let mut files = Vec::new();
        let mut dirs = vec![root.clone()];
        while let Some(dir) = dirs.pop() {
            for e in fs::read_dir(&dir).into_iter().flatten().flatten() {
                let Ok(kind) = e.file_type() else { continue };
                let path = e.path();
                let name = parts::inside(root, &path);
                if kind.is_dir() && parts::enters(&name) {
                    dirs.push(path);
                } else if kind.is_file() {
                    files.push((name, path));
                }
            }
            if files.len() > READ_FILES * 4 || Instant::now() > until {
                break;
            }
        }
        files.sort();
        let types = files.iter().any(|(n, _)| parts::is_types(n));
        let info = root.to_string_lossy().ends_with(".dist-info");
        let mut size: usize = out.iter().map(|(_, t): &(String, String)| t.len()).sum();
        for (name, path) in
            files.into_iter().filter(|(n, _)| (info && n == "METADATA") || parts::wanted(n, types)).take(READ_FILES)
        {
            if size > READ_BYTES || Instant::now() > until {
                break;
            }
            let small = fs::metadata(&path).is_ok_and(|m| m.len() <= pack::ONE as u64);
            if let Some(raw) = small.then(|| fs::read(&path).ok()).flatten() {
                size += raw.len();
                out.push((name, String::from_utf8_lossy(&raw).into_owned()));
            }
        }
    }
    out
}

/// What was downloaded stays, one file for each version: a version never changes.
fn kept(home: &Path, lib: &Lib) -> PathBuf {
    let flat =
        |s: &str| s.chars().map(|c| if c.is_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect::<String>();
    let v = lib.version.as_deref().unwrap_or("");
    home.join("docs").join(lib.kind.word()).join(format!("{}-{}.md", flat(&lib.name), flat(v)))
}

const MARK: &str = "\n\n@@ ";

fn keep(file: &Path, about: &guide::About, parts: &[Part]) {
    let Some(dir) = file.parent() else { return };
    let mut text = format!("{}\n{}", about.text.replace('\n', " "), about.sites.join(" "));
    for p in parts {
        text.push_str(&format!("{MARK}{} | {}\n{}", p.place, p.name, p.text.replace("\n@@ ", "\n @@ ")));
    }
    let _ = fs::create_dir_all(dir);
    let _ = wisply_core::save(file, &text);
    let mut old: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    old.sort();
    let extra = old.len().saturating_sub(KEPT);
    for (_, path) in old.into_iter().take(extra) {
        let _ = fs::remove_file(path);
    }
}

fn unpack(text: &str) -> (guide::About, Vec<Part>) {
    let mut it = text.split(MARK);
    let (about, sites) = it.next().unwrap_or("").split_once('\n').unwrap_or(("", ""));
    let about = guide::About { text: about.into(), sites: sites.split_whitespace().map(String::from).collect() };
    let parts = it
        .filter_map(|p| {
            let (head, text) = p.split_once('\n')?;
            let (place, name) = head.split_once(" | ")?;
            Some(Part { place: place.into(), name: name.into(), text: text.into() })
        })
        .collect();
    (about, parts)
}

#[cfg(test)]
mod tests;
