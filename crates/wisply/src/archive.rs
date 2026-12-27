use std::cell::Cell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use wisply_archive::{Archive, Error, Hit, Synced, discover, drop_stored};
use wisply_core::{Fail, OUT_CHARS};

use crate::daemon::{config_on, load_config};

pub const HELP: &str = "wisply archive                        how much is kept and how much room is left
wisply archive find \"<words>\" [--max n]   search every kept chat, code run and result
wisply archive get <n> [--out <file>]     one of them back, whole and unpacked
wisply archive sync                       keep what is new right now
wisply archive pack                       pack everything as small as it goes now, not in the background
wisply archive move <folder>              keep it in another folder from now on";

const DIR: &str = "kept";
const WARNING: &str = "archive-warning";
const STOP_FREE: u64 = 2 << 30;
const WARN_FREE: u64 = 10 << 30;
const LOOSE: u64 = 64 << 20;
const HITS: usize = 8;
const HITS_MAX: usize = 50;
const SEARCH: Duration = Duration::from_secs(20);
const RECALL: Duration = Duration::from_millis(400);
const RECALL_HITS: usize = 3;
const FIRST_ROUND: Duration = Duration::from_secs(60);
const ROUND: Duration = Duration::from_secs(600);
const LOOK_AT_DISK: Duration = Duration::from_secs(60);
const LOOK_FOR_GAME: Duration = Duration::from_secs(1);
const WORK: Duration = Duration::from_millis(50);
const REST: u32 = 3;
const REST_MAX: Duration = Duration::from_secs(3);

pub fn on(home: &Path) -> bool {
    config_on(&load_config(home), "archive")
}

pub fn dir(home: &Path) -> PathBuf {
    let set = crate::daemon::config::text(&load_config(home), "archive_dir");
    let set = set.trim();
    if set.is_empty() { home.join(DIR) } else { PathBuf::from(set) }
}

fn free_space(dir: &Path) -> Option<u64> {
    let dir = dir.to_string_lossy().to_lowercase();
    let disks = wisply_pc::plat::system().sample().disks;
    disks.iter().filter(|d| dir.starts_with(&d.mount.to_lowercase())).max_by_key(|d| d.mount.len()).map(|d| d.free)
}

fn size(bytes: u64) -> String {
    match bytes {
        b if b >= 1 << 30 => format!("{:.1} GB", b as f64 / f64::from(1 << 30)),
        b if b >= 1 << 20 => format!("{:.1} MB", b as f64 / f64::from(1 << 20)),
        b => format!("{} KB", b.div_ceil(1 << 10)),
    }
}

fn low(dir: &Path, free: u64) -> Option<String> {
    let more = "nothing is ever deleted -> free some room, or: wisply archive move <folder>";
    if free < STOP_FREE {
        Some(format!(
            "! only {} free for {}, nothing new is kept until there is room; {more}",
            size(free),
            dir.display()
        ))
    } else if free < WARN_FREE {
        Some(format!(
            "! only {} free for {}, keeping stops under {}; {more}",
            size(free),
            dir.display(),
            size(STOP_FREE)
        ))
    } else {
        None
    }
}

fn failed(e: Error) -> Fail {
    let text = e.to_string();
    if text.contains("locked") || text.contains("busy") {
        return Fail::hint("the archive is being written right now", "the same command in a minute");
    }
    Fail::hint(format!("archive: {text}"), "wisply archive")
}

fn round(home: &Path, tight: bool, stop: &dyn Fn() -> bool) -> Result<Synced, Fail> {
    let dir = dir(home);
    let free = free_space(&dir);
    let _ = match free.and_then(|free| low(&dir, free)) {
        Some(warning) => fs::write(home.join(WARNING), warning),
        None => fs::remove_file(home.join(WARNING)),
    };
    if free.is_some_and(|free| free < STOP_FREE) {
        return Err(Fail::hint(
            format!("less than {} free for {}", size(STOP_FREE), dir.display()),
            "free some room, or: wisply archive move <folder>",
        ));
    }
    let archive = Archive::open(&dir).map_err(failed)?;
    let user = wisply_proto::is_default_home(home).then(wisply_proto::user_dir);
    let sources = discover(user.as_deref(), home);
    let looked = Cell::new(Instant::now());
    let full = Cell::new(false);
    let halt = || {
        if looked.get().elapsed() >= LOOK_AT_DISK {
            looked.set(Instant::now());
            full.set(free_space(&dir).is_some_and(|free| free < STOP_FREE));
        }
        full.get() || stop()
    };
    let got = archive.sync(&sources, &halt).map_err(failed)?;
    drop_stored(home, &archive);
    if tight {
        archive.press(&halt).map_err(failed)?;
    }
    Ok(got)
}

pub fn start(home: PathBuf, playing: fn() -> bool) {
    if !wisply_proto::is_default_home(&home) {
        return;
    }
    let _ = thread::Builder::new().name("archive".into()).spawn(move || {
        behind();
        thread::sleep(FIRST_ROUND);
        let mut said = String::new();
        loop {
            if on(&home) && !playing() {
                let now =
                    round(&home, true, &calm(&playing, thread::sleep)).err().map(|e| e.text()).unwrap_or_default();
                if now != said && !now.is_empty() {
                    eprintln!("{} {now}", wisply_core::local_now());
                }
                said = now;
            }
            thread::sleep(ROUND);
        }
    });
}

/// Asked between two pieces of work, this keeps the round quiet: it rests three times as long as it worked, and it
/// looks for a game once a second, because looking at every window for each of ten thousand files costs seconds.
fn calm(playing: &dyn Fn() -> bool, rest: impl Fn(Duration)) -> impl Fn() -> bool {
    let looked = Cell::new(Instant::now());
    let since = Cell::new(Instant::now());
    let found = Cell::new(false);
    move || {
        let worked = since.get().elapsed();
        if worked >= WORK {
            rest((worked * REST).min(REST_MAX));
            since.set(Instant::now());
        }
        if looked.get().elapsed() >= LOOK_FOR_GAME {
            looked.set(Instant::now());
            found.set(playing());
        }
        found.get()
    }
}

fn behind() {
    #[cfg(windows)]
    {
        unsafe extern "system" {
            fn GetCurrentThread() -> isize;
            fn SetThreadPriority(thread: isize, priority: i32) -> i32;
        }
        const THREAD_MODE_BACKGROUND_BEGIN: i32 = 0x0001_0000;
        unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
    }
}

pub fn warning(home: &Path) -> Option<String> {
    on(home).then(|| fs::read_to_string(home.join(WARNING)).ok()).flatten()
}

pub fn start_line(home: &Path) -> Option<String> {
    warning(home).or_else(|| {
        (on(home) && dir(home).join(wisply_archive::FILE).is_file())
            .then(|| "Every earlier chat and code run is kept: wisply archive find \"<words>\", then get <n>.".into())
    })
}

fn line(hit: &Hit) -> String {
    let [year, month, day, ..] = wisply_core::local_parts(hit.changed as f64 / 1000.0);
    let mut tail: Vec<&str> = hit.path.rsplit('/').take(2).collect();
    tail.reverse();
    format!(
        "#{} {} {year}-{month:02}-{day:02} {}: {}",
        hit.doc,
        hit.kind,
        tail.join("/"),
        wisply_memory::scrub(&hit.line)
    )
}

fn search(home: &Path, words: &str, max: usize, within: Duration) -> Result<Vec<Hit>, Error> {
    let Some(archive) = Archive::read(&dir(home))? else { return Ok(Vec::new()) };
    let until = Instant::now() + within;
    archive.find(words, max, &|| Instant::now() >= until)
}

pub fn recalled(home: &Path, words: &str) -> Option<String> {
    if !on(home) {
        return None;
    }
    let hits = search(home, words, RECALL_HITS, RECALL).ok().filter(|h| !h.is_empty())?;
    let rows: Vec<String> = hits.iter().map(line).collect();
    Some(format!("Kept from earlier work (whole: wisply archive get <n>):\n{}", rows.join("\n")))
}

fn status(home: &Path) -> Result<String, Fail> {
    let dir = dir(home);
    let mut out = Vec::new();
    match Archive::read(&dir).map_err(failed)? {
        Some(archive) => {
            let info = archive.info().map_err(failed)?;
            out.push(format!(
                "archive: {} files, {} of them chats, {} kept in {} ({})",
                info.docs,
                info.chats,
                size(info.bytes),
                size(info.disk),
                dir.display()
            ));
            if info.loose >= LOOSE {
                out.push(format!("still to be packed tight: {}, in the background", size(info.loose)));
            }
        }
        None => out.push(format!("archive: nothing kept yet ({}) -> try: wisply archive sync", dir.display())),
    }
    if let Some(free) = free_space(&dir) {
        out.push(low(&dir, free).unwrap_or_else(|| format!("free on that disk: {}", size(free))));
    }
    if !on(home) {
        out.push("keeping is off -> try: wisply config archive on".into());
    }
    Ok(out.join("\n"))
}

fn option<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

fn find(home: &Path, args: &[String]) -> Result<String, Fail> {
    let max = option(args, "--max").and_then(|n| n.parse().ok()).unwrap_or(HITS).min(HITS_MAX);
    let mut words = Vec::new();
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        if a == "--max" {
            rest.next();
        } else {
            words.push(a.as_str());
        }
    }
    let words = words.join(" ");
    if words.trim().is_empty() {
        return Err(Fail::hint("archive find takes the words to look for", "wisply archive find \"whatsapp send\""));
    }
    let hits = search(home, &words, max, SEARCH).map_err(failed)?;
    if hits.is_empty() {
        return Ok(format!("nothing kept matches \"{words}\""));
    }
    let mut out: Vec<String> = hits.iter().map(line).collect();
    out.push("whole file: wisply archive get <n> [--out <file>]".into());
    Ok(out.join("\n"))
}

fn full(path: &str) -> PathBuf {
    let path = PathBuf::from(path);
    if path.is_absolute() { path } else { env::current_dir().unwrap_or_default().join(path) }
}

fn get(home: &Path, args: &[String]) -> Result<String, Fail> {
    let usage = || Fail::hint("archive get takes the number a search showed", "wisply archive find \"<words>\"");
    let doc: i64 = args.first().and_then(|a| a.trim_start_matches('#').parse().ok()).ok_or_else(usage)?;
    let archive = Archive::read(&dir(home)).map_err(failed)?.ok_or_else(usage)?;
    let (from, bytes) = archive.get(doc).map_err(failed)?.ok_or_else(usage)?;
    if let Some(to) = option(args, "--out") {
        let to = full(to);
        if to.exists() {
            return Err(Fail::hint(format!("{} is already there", to.display()), "another file name"));
        }
        fs::write(&to, &bytes).map_err(|e| Fail::new(format!("cannot write {} ({e})", to.display())))?;
        return Ok(format!("saved {} to {} (was {from})", size(bytes.len() as u64), to.display()));
    }
    let whole = format!("wisply archive get {doc} --out <file>");
    let Ok(text) = String::from_utf8(bytes) else {
        return Err(Fail::hint(format!("#{doc} is not text ({from})"), whole));
    };
    let shown: String = text.chars().take(OUT_CHARS).collect();
    let cut = shown.len() < text.len();
    let shown = wisply_memory::scrub(&shown);
    Ok(if cut { format!("{shown}\n... {} in all -> {whole}", size(text.len() as u64)) } else { shown })
}

fn relocate(home: &Path, args: &[String]) -> Result<String, Fail> {
    let to = args.first().ok_or_else(|| Fail::hint("archive move takes a folder", "wisply archive move E:/kept"))?;
    let (from, to) = (dir(home), full(to));
    if from == to {
        return Ok(format!("it is already in {}", to.display()));
    }
    let had = from.join(wisply_archive::FILE).is_file();
    if had {
        Archive::open(&from).and_then(|a| a.copy_to(&to)).map_err(failed)?;
    }
    let set = ["archive_dir".to_string(), to.to_string_lossy().replace('\\', "/")];
    crate::daemon::config::command(home, &set)?;
    let left =
        if had { format!("; the old copy stays in {}, delete it yourself", from.display()) } else { String::new() };
    Ok(format!("ok, kept in {} from now on{left}", to.display()))
}

fn command(home: &Path, args: &[String]) -> Result<String, Fail> {
    let rest = &args[1.min(args.len())..];
    match args.first().map(String::as_str).unwrap_or("status") {
        "status" => status(home),
        "find" => find(home, rest),
        "get" => get(home, rest),
        what @ ("sync" | "pack") => {
            let got = round(home, what == "pack", &|| false)?;
            let failed = if got.failed == 0 { String::new() } else { format!(", {} could not be read", got.failed) };
            Ok(format!("kept {} new or grown files, {}{failed}\n{}", got.files, size(got.bytes), status(home)?))
        }
        "move" => relocate(home, rest),
        "help" | "-h" | "--help" => Ok(HELP.into()),
        other => Err(Fail::hint(format!("archive has no '{other}'"), "wisply archive help")),
    }
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    match command(home, args) {
        Ok(text) => {
            println!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{}", e.text());
            ExitCode::from(1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(tag: &str) -> PathBuf {
        let home = env::temp_dir().join(format!("lt-archive-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("out")).unwrap();
        home
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn a_quiet_round_rests_and_seldom_looks_for_a_game() {
        let (looks, rested) = (Cell::new(0), Cell::new(Duration::ZERO));
        let playing = || {
            looks.set(looks.get() + 1);
            true
        };
        let stop = calm(&playing, |time| rested.set(rested.get() + time));
        assert!((0..10_000).all(|_| !stop()) && looks.get() == 0);
        thread::sleep(LOOK_FOR_GAME);
        assert!(stop() && stop());
        assert_eq!(looks.get(), 1);
        assert!(rested.get() >= REST_MAX);
    }

    #[test]
    fn kept_work_is_found_and_comes_back() {
        let home = home("cmd");
        fs::write(home.join("out").join("a.txt"), "the pelican routine sends the mail\n").unwrap();
        assert!(command(&home, &[]).unwrap().contains("nothing kept yet"));
        assert!(command(&home, &words(&["sync"])).unwrap().starts_with("kept 1 new or grown files"));
        assert!(command(&home, &words(&["pack"])).unwrap().starts_with("kept 0 new or grown files"));
        let found = command(&home, &words(&["find", "pelican", "mail"])).unwrap();
        assert!(found.starts_with("#1 result ") && found.contains("out/a.txt: the pelican routine"), "{found}");
        assert_eq!(command(&home, &words(&["get", "1"])).unwrap(), "the pelican routine sends the mail\n");
        assert!(recalled(&home, "pelican").unwrap().contains("#1 result"));
        assert!(recalled(&home, "walrus").is_none());
        let new = home.join("elsewhere");
        assert!(command(&home, &words(&["move", new.to_str().unwrap()])).unwrap().starts_with("ok, kept in"));
        assert_eq!(dir(&home), PathBuf::from(new.to_string_lossy().replace('\\', "/")));
        assert!(command(&home, &words(&["find", "pelican"])).unwrap().contains("#1 result"));
        fs::remove_dir_all(&home).unwrap();
    }
}
