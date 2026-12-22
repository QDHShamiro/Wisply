//! Wisply's own yt-dlp. It takes the folder build: the one-file program unpacks itself, and is scanned for
//! viruses, at every single start.

use std::fs::{self, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::json;
use sha2::{Digest, Sha256};

use super::super::game;
use super::super::media::tools;
use super::super::secure::zip::Zip;
use super::install::{self, Check, TOOLS};

const NAME: &str = "yt-dlp";
const REPO: &str = "yt-dlp/yt-dlp";
const SUMS: &str = "SHA2-256SUMS";
const FILE_MAX: u64 = 200_000_000;
const FIRST_START: Duration = Duration::from_secs(120);
const LOOK_AGAIN_S: u64 = 24 * 3600;

struct Got {
    version: String,
    new: bool,
}

/// The archive for this system and the program in it.
fn build() -> Option<(&'static str, &'static str)> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", _) => Some(("yt-dlp_win.zip", "yt-dlp.exe")),
        ("macos", _) => Some(("yt-dlp_macos.zip", "yt-dlp_macos")),
        ("linux", "x86_64") => Some(("yt-dlp_linux.zip", "yt-dlp_linux")),
        ("linux", "aarch64") => Some(("yt-dlp_linux_aarch64.zip", "yt-dlp_linux_aarch64")),
        _ => None,
    }
}

/// The folder of a version, `None` when its name could not be a plain folder name.
fn folder(version: &str) -> Option<String> {
    let plain = version.starts_with(|c: char| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    plain.then(|| format!("{NAME}-{version}"))
}

/// Wisply's own copy: the unpacked folder, else the one-file program an older Wisply installed.
pub fn own(home: &Path) -> Option<PathBuf> {
    let bin = home.join("bin");
    let unpacked = || {
        let entry = install::entry(home, NAME)?;
        entry["tree"].as_str()?;
        Some(bin.join(folder(entry["version"].as_str()?)?).join(build()?.1)).filter(|p| p.is_file())
    };
    unpacked().or_else(|| Some(bin.join(install::exe(NAME))).filter(|p| p.is_file()))
}

fn feed(hash: &mut Sha256, name: &str, data: &[u8]) {
    hash.update(name.as_bytes());
    hash.update([0u8]);
    hash.update((data.len() as u64).to_le_bytes());
    hash.update(data);
}

fn walk(dir: &Path, below: &str, out: &mut Vec<String>) -> Option<()> {
    for entry in fs::read_dir(dir).ok()? {
        let entry = entry.ok()?;
        let name = format!("{below}{}", entry.file_name().to_str()?);
        if entry.file_type().ok()?.is_dir() {
            walk(&entry.path(), &format!("{name}/"), out)?;
        } else if entry.file_name() != ".DS_Store" {
            out.push(name);
        }
    }
    Some(())
}

/// One hash over every file of a folder: name, length, content, in the order of the names.
fn tree_hash(dir: &Path) -> Option<String> {
    let mut names = Vec::new();
    walk(dir, "", &mut names)?;
    names.sort();
    let mut hash = Sha256::new();
    for name in names {
        feed(&mut hash, &name, &fs::read(dir.join(&name)).ok()?);
    }
    Some(install::hex(&hash.finalize()))
}

pub(super) fn check(home: &Path, version: String, want: &str) -> Check {
    let Some(name) = folder(&version) else { return Check::Changed("its record is damaged".into()) };
    match tree_hash(&home.join("bin").join(&name)) {
        Some(got) if got == want => Check::Verified(version),
        Some(_) => Check::Changed(format!("{name} differs from what doctor installed")),
        None => Check::Changed(format!("{name} is gone")),
    }
}

fn inside(name: &str) -> bool {
    let name = name.strip_suffix('/').unwrap_or(name);
    !name.contains(['\\', ':', '\0']) && name.split('/').all(|part| !matches!(part, "" | "." | ".."))
}

/// Unpacks an archive into a folder and returns the hash that folder must have.
fn unpack(archive: &Path, dir: &Path) -> Result<String, String> {
    let mut zip = Zip::open(archive)?;
    if let Some(bad) = zip.entries.iter().find(|e| !inside(&e.name)) {
        return Err(format!("the archive has a file outside its folder ({})", bad.name));
    }
    let mut order: Vec<(String, u64, usize)> = zip
        .entries
        .iter()
        .enumerate()
        .filter(|(_, e)| !e.name.ends_with('/'))
        .map(|(i, e)| (e.name.clone(), e.size, i))
        .collect();
    order.sort();
    let mut hash = Sha256::new();
    for (name, size, i) in order {
        let data = zip.read(i, FILE_MAX).filter(|d| d.len() as u64 == size);
        let data = data.ok_or_else(|| format!("cannot unpack {name}"))?;
        let to = dir.join(&name);
        fs::create_dir_all(to.parent().unwrap_or(dir))
            .and_then(|()| fs::write(&to, &data))
            .map_err(|e| format!("cannot write {} ({e})", to.display()))?;
        feed(&mut hash, &name, &data);
    }
    Ok(install::hex(&hash.finalize()))
}

/// Removes the one-file program and older folders. A program that still runs stays, with its folder, until the
/// next time.
fn tidy(bin: &Path, keep: &str) {
    let _ = fs::remove_file(bin.join(install::exe(NAME)));
    for entry in fs::read_dir(bin).into_iter().flatten().flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let version = name.strip_prefix("yt-dlp-").and_then(folder);
        if version.as_deref() != Some(name.as_str()) || name == keep || !entry.path().is_dir() {
            continue;
        }
        let program = build().map(|(_, program)| entry.path().join(program));
        if program.is_none_or(|p| !p.is_file() || fs::remove_file(p).is_ok()) {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Gets the newest release unless it is here already. One process at a time: a second one waits, then finds it.
fn get(home: &Path) -> Result<Got, String> {
    let (archive, program) = build().ok_or("no yt-dlp build for this system, install it with pip install yt-dlp")?;
    let bin = home.join("bin");
    fs::create_dir_all(&bin).map_err(|e| e.to_string())?;
    let gate = OpenOptions::new().create(true).truncate(false).write(true).open(bin.join("yt-dlp.lock"));
    let gate = gate.map_err(|e| format!("cannot write in {} ({e})", bin.display()))?;
    let _ = gate.lock();
    let release = install::api(&format!("{REPO}/releases/latest"))?;
    let version = release["tag_name"].as_str().unwrap_or("?").to_string();
    let name = folder(&version).ok_or_else(|| format!("the newest yt-dlp has an odd version ({version})"))?;
    let entry = install::entry(home, NAME).filter(|e| e["tree"].is_string() && e["version"] == version.as_str());
    if entry.is_some() && matches!(install::verify(home, &TOOLS[0]), Check::Verified(_)) {
        tidy(&bin, &name);
        return Ok(Got { version, new: false });
    }
    let sums = install::text(&install::asset_url(&release, SUMS)?)?;
    let want = install::sum_for(&sums, archive).ok_or_else(|| format!("{SUMS} lists no {archive}"))?;
    let (part, dir) = (bin.join(format!("{archive}.part")), bin.join(&name));
    let done = install::asset_url(&release, archive)
        .and_then(|url| install::download(&url, &part, &want))
        .and_then(|()| put(&part, &dir, program));
    let _ = fs::remove_file(&part);
    let noted = done.and_then(|tree| {
        let entry = json!({"version": version.as_str(), "tree": tree, "at": install::seconds()});
        install::note(home, NAME, entry).map_err(|e| format!("cannot write in {} ({e})", bin.display()))
    });
    if let Err(why) = noted {
        let _ = fs::remove_dir_all(&dir);
        return Err(why);
    }
    tidy(&bin, &name);
    Ok(Got { version, new: true })
}

/// Unpacks the archive, compares the folder with it and starts the program once.
fn put(archive: &Path, dir: &Path, program: &str) -> Result<String, String> {
    let _ = fs::remove_dir_all(dir);
    let tree = unpack(archive, dir)?;
    if tree_hash(dir).as_ref() != Some(&tree) {
        return Err(format!("{} does not hold what the archive has", dir.display()));
    }
    let program = dir.join(program);
    install::executable(&program);
    let ran = tools::run(&program, &["--version".to_string()], FIRST_START).map_err(|f| f.msg)?;
    if !ran.ok || ran.out.trim().is_empty() {
        return Err(format!("the new yt-dlp does not start ({})", ran.why()));
    }
    Ok(tree)
}

/// `wisply doctor --fix`: what was done, in one line.
pub fn fix(home: &Path) -> Result<String, String> {
    let Got { version, new } = get(home)?;
    Ok(if new {
        format!("yt-dlp {version} installed in {} (SHA-256 checked)", home.join("bin").display())
    } else {
        format!("yt-dlp {version} is current")
    })
}

/// After a failed run: true when a newer yt-dlp is in place now. Sites change often and only the newest version
/// knows them, so the own copy is compared with the release list, at most once a day.
pub fn refreshed(home: &Path) -> bool {
    let Some(mut entry) = install::entry(home, NAME).filter(|_| own(home).is_some()) else { return false };
    let last = ["at", "checked"].iter().filter_map(|k| entry[*k].as_u64()).max().unwrap_or(0);
    let now = install::seconds();
    if now.saturating_sub(last) < LOOK_AGAIN_S {
        return false;
    }
    entry["checked"] = json!(now);
    let _ = install::note(home, NAME, entry);
    get(home).is_ok_and(|got| got.new)
}

/// Exchanges a one-file copy from an older Wisply for the folder build: in the background, once per daemon, and
/// not while a game runs.
pub fn modernize(home: &Path) {
    static ASKED: AtomicBool = AtomicBool::new(false);
    let old = install::entry(home, NAME).is_some_and(|e| e["tree"].is_null());
    if !old || !game::running().is_empty() || ASKED.swap(true, Ordering::Relaxed) {
        return;
    }
    let home = home.to_path_buf();
    thread::spawn(move || {
        if let Err(why) = get(&home) {
            eprintln!("wisply daemon: yt-dlp stays the slower one-file program ({why})");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::super::super::secure::zip;
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let home = std::env::temp_dir().join(format!("wisply-ytdlp-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join("bin")).unwrap();
        home
    }

    #[test]
    fn an_archive_is_unpacked_and_every_change_in_its_folder_shows() {
        let home = fresh("unpack");
        let (archive, dir) = (home.join("a.zip"), home.join("bin").join("yt-dlp-2026.12.12"));
        let files: [(&str, &[u8]); 4] =
            [("tool", b"run"), ("_internal/b/c.txt", b"deep"), ("_internal/b/", b""), ("_internal/a.txt", b"hello")];
        fs::write(&archive, zip::build(&files)).unwrap();
        let tree = unpack(&archive, &dir).unwrap();
        assert_eq!(fs::read(dir.join("_internal").join("b").join("c.txt")).unwrap(), b"deep");
        install::note(&home, NAME, json!({"version": "2026.12.12", "tree": tree, "at": 1})).unwrap();
        let state = || install::verify(&home, &TOOLS[0]);
        assert!(matches!(state(), Check::Verified(v) if v == "2026.12.12"));
        fs::write(dir.join(".DS_Store"), b"finder").unwrap();
        assert!(matches!(state(), Check::Verified(_)));
        fs::write(dir.join("_internal").join("extra.txt"), b"").unwrap();
        assert!(matches!(state(), Check::Changed(why) if why.contains("differs")));
        fs::remove_file(dir.join("_internal").join("extra.txt")).unwrap();
        fs::write(dir.join("tool"), b"RUN").unwrap();
        assert!(matches!(state(), Check::Changed(_)));
        fs::remove_dir_all(&dir).unwrap();
        assert!(matches!(state(), Check::Changed(why) if why.contains("is gone")));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn nothing_is_written_outside_the_folder() {
        for bad in ["../x", "a/../../x", "/etc/x", "a//b", "C:/x", "a\\b", "./x", ""] {
            assert!(!inside(bad), "{bad}");
        }
        assert!(inside("_internal/") && inside("_internal/a.b/c"));
        let home = fresh("outside");
        let archive = home.join("a.zip");
        fs::write(&archive, zip::build(&[("ok.txt", b"1"), ("../out.txt", b"2")])).unwrap();
        assert!(unpack(&archive, &home.join("bin").join("x")).unwrap_err().contains("../out.txt"));
        assert!(!home.join("bin").join("x").exists() && !home.join("bin").join("out.txt").exists());
        for bad in ["", "?", "../1", "v1", "1/2", "1\\2"] {
            assert_eq!(folder(bad), None, "{bad}");
        }
        assert_eq!(folder("2026.12.12").as_deref(), Some("yt-dlp-2026.12.12"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn the_folder_goes_before_the_one_file_program_and_old_ones_are_removed() {
        let Some((_, program)) = build() else { return };
        let home = fresh("own");
        let bin = home.join("bin");
        assert_eq!(own(&home), None);
        fs::write(bin.join(install::exe(NAME)), b"one file").unwrap();
        assert_eq!(own(&home), Some(bin.join(install::exe(NAME))));
        for version in ["2026.11.01", "2026.12.12"] {
            fs::create_dir_all(bin.join(format!("yt-dlp-{version}"))).unwrap();
            fs::write(bin.join(format!("yt-dlp-{version}")).join(program), b"tool").unwrap();
        }
        fs::create_dir_all(bin.join("yt-dlp-notes")).unwrap();
        assert_eq!(own(&home), Some(bin.join(install::exe(NAME))));
        install::note(&home, NAME, json!({"version": "2026.12.12", "tree": "x", "at": 1})).unwrap();
        let new = bin.join("yt-dlp-2026.12.12").join(program);
        assert_eq!(own(&home), Some(new.clone()));
        tidy(&bin, "yt-dlp-2026.12.12");
        assert_eq!(own(&home), Some(new.clone()));
        assert!(!bin.join(install::exe(NAME)).exists() && !bin.join("yt-dlp-2026.11.01").exists());
        assert!(bin.join("yt-dlp-notes").is_dir());
        fs::remove_file(new).unwrap();
        assert_eq!(own(&home), None);
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_copy_checked_within_a_day_is_not_checked_again() {
        let home = fresh("again");
        assert!(!refreshed(&home));
        fs::write(home.join("bin").join(install::exe(NAME)), b"one file").unwrap();
        assert!(!refreshed(&home), "nothing is recorded: not Wisply's to exchange");
        let entry = json!({"version": "2026.01.01", "at": 1, "checked": install::seconds() - 60});
        install::note(&home, NAME, entry.clone()).unwrap();
        assert!(!refreshed(&home));
        assert_eq!(install::entry(&home, NAME), Some(entry));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    #[ignore = "downloads about 24 MB from GitHub"]
    fn the_real_archive_is_unpacked_recorded_and_starts() {
        let home = fresh("real");
        fs::write(home.join("bin").join(install::exe(NAME)), b"one file").unwrap();
        let got = fix(&home).unwrap();
        assert!(got.contains("installed") && got.contains("SHA-256 checked"), "{got}");
        assert!(matches!(install::verify(&home, &TOOLS[0]), Check::Verified(_)));
        let program = own(&home).unwrap();
        assert!(program.parent().unwrap().join("_internal").is_dir());
        assert!(!home.join("bin").join(install::exe(NAME)).exists());
        assert!(fix(&home).unwrap().ends_with("is current"));
        let _ = fs::remove_dir_all(&home);
    }
}
