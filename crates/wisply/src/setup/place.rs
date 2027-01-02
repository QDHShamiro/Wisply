use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use base64::Engine;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

pub const HOST_NAME: &str = "dev.qdhshamiro.wisply";
/// The add-on id Firefox knows Wisply by (manifest browser_specific_settings.gecko.id).
pub const GECKO_ID: &str = "wisply@qdhshamiro.dev";
/// Folder in the Wisply home with the extension made for Firefox.
pub const GECKO_EXTENSION: &str = "extension-firefox";
pub const MAIN: &str = "wisply";
pub const FULL: &str = "wisply-full";
pub const EXES: &[&str] = &[MAIN, FULL, "wisply-ui", "wisply-task", "wisply-browser", "wisply-forge", "wisply-motion"];
/// The body shapes the 3D engine builds people from. They lie next to the programs.
pub const BODY: &str = "human.bin";
const SOURCE_DEPTH: usize = 4;
const REFERENCES: &str = "references";
const ASIDE: usize = 9;
const BLOCKLIST: &str = "paypal.com\npaypal.me\nstripe.com\ncheckout.stripe.com\nklarna.com\nsofort.com\ngiropay.de\n\
paysafecard.com\nwise.com\nrevolut.com\nn26.com\nbunq.com\nsparkasse.de\ndkb.de\ning.de\ncomdirect.de\ncommerzbank.de\n\
deutsche-bank.de\npostbank.de\nconsorsbank.de\nvolksbank.de\nvr.de\ntargobank.de\nsantander.de\nhypovereinsbank.de\n\
bankofamerica.com\nchase.com\nwellsfargo.com\n";

pub fn exe_name(stem: &str) -> String {
    if cfg!(windows) { format!("{stem}.exe") } else { stem.to_string() }
}

pub fn client_exe() -> io::Result<PathBuf> {
    let me = std::env::current_exe()?;
    let thin = me.with_file_name(exe_name(MAIN));
    let is_full = me.file_stem().is_some_and(|n| n == FULL);
    Ok(if is_full && thin.is_file() { thin } else { me })
}

pub fn source_root() -> Option<PathBuf> {
    if let Some(dir) = std::env::var_os("WISPLY_SOURCE")
        .map(PathBuf::from)
        .filter(|d| d.join("extension").join("manifest.json").is_file())
    {
        return Some(dir);
    }
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .skip(1)
        .take(SOURCE_DEPTH)
        .find(|d| d.join("extension").join("manifest.json").is_file())
        .map(Path::to_path_buf)
}

pub fn extension_id(manifest: &Value) -> Option<String> {
    let key = manifest["key"].as_str()?;
    let raw = base64::engine::general_purpose::STANDARD.decode(key.trim()).ok()?;
    let digest = Sha256::digest(&raw);
    Some(digest.iter().take(16).flat_map(|b| [b >> 4, b & 15]).map(|n| char::from(b'a' + n)).collect())
}

fn read_json(path: &Path) -> Option<Value> {
    serde_json::from_str(&fs::read_to_string(path).ok()?).ok()
}

pub fn write_if_changed(path: &Path, data: &[u8]) -> io::Result<bool> {
    if fs::read(path).is_ok_and(|old| old == data) {
        return Ok(false);
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, data)?;
    Ok(true)
}

pub(crate) fn copy_tree(src: &Path, dst: &Path) -> io::Result<()> {
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let to = dst.join(entry.file_name());
        if entry.file_type()?.is_dir() {
            copy_tree(&entry.path(), &to)?;
        } else {
            write_if_changed(&to, &fs::read(entry.path())?)?;
        }
    }
    Ok(())
}

pub fn copy_extension(home: &Path, root: Option<&Path>) -> io::Result<Option<String>> {
    let Some(src) = root.map(|r| r.join("extension")).filter(|s| s.join("manifest.json").is_file()) else {
        return Ok(read_json(&home.join("extension").join("manifest.json")).as_ref().and_then(extension_id));
    };
    let dst = home.join("extension");
    copy_tree(&src, &dst)?;
    let mut manifest = read_json(&dst.join("manifest.json")).unwrap_or_else(|| json!({}));
    manifest["version"] = json!(wisply_core::ext_version(env!("CARGO_PKG_VERSION")));
    let text = serde_json::to_string_pretty(&manifest).map_err(io::Error::other)?;
    write_if_changed(&dst.join("manifest.json"), text.as_bytes())?;
    let gecko = home.join(GECKO_EXTENSION);
    copy_tree(&src, &gecko)?;
    let text = serde_json::to_string_pretty(&firefox_manifest(&manifest)).map_err(io::Error::other)?;
    write_if_changed(&gecko.join("manifest.json"), text.as_bytes())?;
    Ok(extension_id(&manifest))
}

/// The same extension for Firefox: an add-on id instead of a key, and manifest v2, because its page in the
/// background stays and can hold a request, which gecko.js needs in place of the debugger Firefox does not have.
pub fn firefox_manifest(chromium: &Value) -> Value {
    let mut m = chromium.clone();
    if let Some(o) = m.as_object_mut() {
        o.remove("key");
        o.remove("minimum_chrome_version");
        o.insert("manifest_version".into(), json!(2));
        o.insert("background".into(), json!({"scripts": ["gecko-first.js", "background.js"], "type": "module"}));
        let hosts = o.remove("host_permissions");
        if let Some(Value::Array(perms)) = o.get_mut("permissions") {
            perms.retain(|p| p != "debugger");
            perms.extend([json!("webRequest"), json!("webRequestBlocking")]);
            perms.extend(hosts.iter().filter_map(Value::as_array).flatten().cloned());
        }
        o.insert(
            "browser_specific_settings".into(),
            json!({"gecko": {"id": GECKO_ID, "strict_min_version": "128.0",
                             "data_collection_permissions": {"required": ["none"]}}}),
        );
    }
    m
}

pub fn copy_skill(root: Option<&Path>, dst: &Path) -> io::Result<()> {
    match root.map(|r| r.join("skills").join("wisply")).filter(|s| s.is_dir()) {
        Some(src) => {
            copy_tree(&src, dst)?;
            drop_old_references(&src.join(REFERENCES), &dst.join(REFERENCES));
            Ok(())
        }
        None => Err(io::Error::other("the skill files are missing next to wisply")),
    }
}

fn drop_old_references(src: &Path, dst: &Path) {
    if !src.is_dir() {
        return;
    }
    let Ok(list) = fs::read_dir(dst) else { return };
    for path in list.flatten().map(|e| e.path()) {
        let ours = path.is_file() && path.extension().is_some_and(|e| e == "md");
        if ours && path.file_name().is_some_and(|n| !src.join(n).exists()) {
            let _ = fs::remove_file(&path);
        }
    }
}

pub fn blocklist(home: &Path) -> io::Result<()> {
    let path = home.join("blocklist.txt");
    if path.exists() { Ok(()) } else { fs::write(path, BLOCKLIST) }
}

pub fn copy_exes(home: &Path) -> io::Result<(PathBuf, bool)> {
    let bin = home.join("bin");
    let me = std::env::current_exe()?;
    let dst = bin.join(exe_name(MAIN));
    let from = me.parent().map(Path::to_path_buf).unwrap_or_default();
    if same_file(&from, &bin) {
        return Ok((dst, false));
    }
    fs::create_dir_all(&bin)?;
    let mut daemon_new = false;
    for stem in EXES {
        let sibling = from.join(exe_name(stem));
        let src = if sibling.is_file() {
            sibling
        } else if matches!(*stem, MAIN | FULL) {
            me.clone()
        } else {
            continue;
        };
        if replace(&src, &bin.join(exe_name(stem)))? {
            daemon_new |= matches!(*stem, MAIN | FULL);
        }
    }
    copy_body(&from, source_root().as_deref(), &bin)?;
    Ok((dst, daemon_new))
}

/// A release has the body shapes next to its programs, a build from source in the folder of the engine.
fn copy_body(from: &Path, root: Option<&Path>, bin: &Path) -> io::Result<bool> {
    let source = root.map(|r| r.join("crates").join("wisply-forge").join("assets").join(BODY));
    match [Some(from.join(BODY)), source].into_iter().flatten().find(|p| p.is_file()) {
        Some(src) => replace(&src, &bin.join(BODY)),
        None => Ok(false),
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(x), Ok(y)) => x == y,
        _ => false,
    }
}

pub fn replace(src: &Path, dst: &Path) -> io::Result<bool> {
    let data = fs::read(src)?;
    if fs::read(dst).is_ok_and(|old| old == data) {
        return Ok(false);
    }
    let fresh = dst.with_extension("new");
    fs::write(&fresh, data)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&fresh, fs::Permissions::from_mode(0o755))?;
    }
    let old = dst.with_extension("old");
    sweep(&old);
    clear(&old);
    let _ = fs::rename(dst, &old);
    if fs::rename(&fresh, dst).is_err() {
        let copied = fs::copy(&fresh, dst);
        let _ = fs::remove_file(&fresh);
        copied?;
    }
    Ok(true)
}

fn aside(path: &Path, n: usize) -> PathBuf {
    path.with_extension(format!("old{n}"))
}

fn sweep(path: &Path) {
    for n in 1..=ASIDE {
        let _ = fs::remove_file(aside(path, n));
    }
}

pub fn clear(path: &Path) -> bool {
    if fs::remove_file(path).is_ok() || !path.exists() {
        return true;
    }
    (1..=ASIDE).map(|n| aside(path, n)).any(|spot| !spot.exists() && fs::rename(path, &spot).is_ok())
}

/// Removes a program that `replace` put there, and what that left beside it. One that still runs goes the next time.
pub fn drop_program(path: &Path) {
    let old = path.with_extension("old");
    sweep(&old);
    let _ = fs::remove_file(&old);
    clear(path);
}

pub fn host_json(home: &Path) -> PathBuf {
    home.join(format!("{HOST_NAME}.json"))
}

/// Firefox wants its own host file: allowed_extensions with the add-on id instead of allowed_origins.
pub fn gecko_host_json(home: &Path) -> PathBuf {
    home.join(format!("{HOST_NAME}.firefox.json"))
}

pub fn write_host(home: &Path, exe: &Path, ext_id: Option<&str>) -> io::Result<()> {
    let origins: Vec<String> = ext_id.map(|id| format!("chrome-extension://{id}/")).into_iter().collect();
    let manifest = json!({
        "name": HOST_NAME,
        "description": "Wisply native host",
        "path": exe.display().to_string(),
        "type": "stdio",
        "allowed_origins": origins,
    });
    let text = serde_json::to_string_pretty(&manifest).map_err(io::Error::other)?;
    write_if_changed(&host_json(home), text.as_bytes())?;
    let mut gecko = manifest;
    if let Some(o) = gecko.as_object_mut() {
        o.remove("allowed_origins");
        o.insert("allowed_extensions".into(), json!([GECKO_ID]));
    }
    let text = serde_json::to_string_pretty(&gecko).map_err(io::Error::other)?;
    write_if_changed(&gecko_host_json(home), text.as_bytes()).map(|_| ())
}

/// Where one browser looks for native host files: (browser, folder of the browser, host folder, Firefox?).
/// Chromium: ~/.config/<host>/NativeMessagingHosts (macOS: ~/Library/Application Support/<host>/...).
/// Firefox on Linux: ~/<host>/native-messaging-hosts, e.g. ~/.mozilla/native-messaging-hosts.
#[cfg(not(windows))]
pub fn browser_dirs() -> Vec<(&'static str, PathBuf, PathBuf, bool)> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let macos = cfg!(target_os = "macos");
    let base = if macos {
        home.join("Library").join("Application Support")
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).unwrap_or_else(|| home.join(".config"))
    };
    let mut out = Vec::new();
    for b in crate::browsers::all() {
        let gecko = b.gecko();
        for rel in b.hosts {
            let root = if gecko && !macos { &home } else { &base };
            let dir = rel.split('/').fold(root.clone(), |dir, part| dir.join(part));
            let sub = if gecko && !macos { "native-messaging-hosts" } else { "NativeMessagingHosts" };
            out.push((b.name, dir.clone(), dir.join(sub), gecko));
        }
    }
    out
}

#[cfg(not(windows))]
pub fn register(home: &Path, installed: &[&str]) -> Vec<&'static str> {
    let chromium = fs::read(host_json(home)).unwrap_or_default();
    let firefox = fs::read(gecko_host_json(home)).unwrap_or_default();
    let mut names: Vec<&'static str> = Vec::new();
    for (name, dir, hosts, gecko) in browser_dirs() {
        let wanted = dir.exists() || installed.contains(&name);
        let data = if gecko { &firefox } else { &chromium };
        if wanted && write_if_changed(&hosts.join(format!("{HOST_NAME}.json")), data).is_ok() && !names.contains(&name)
        {
            names.push(name);
        }
    }
    names
}

#[cfg(not(windows))]
pub fn unregister() {
    for (_, _, hosts, _) in browser_dirs() {
        let _ = fs::remove_file(hosts.join(format!("{HOST_NAME}.json")));
    }
}

#[cfg(windows)]
pub use super::reg::{add_to_path, lead_path, leave_path, register, unregister};

#[cfg(not(windows))]
pub fn add_to_path(exe: &Path) -> io::Result<Option<PathBuf>> {
    let home = std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default();
    let dir = home.join(".local").join("bin");
    let link = dir.join(MAIN);
    if fs::read_link(&link).is_ok_and(|to| to == exe) || (link.exists() && !link.is_symlink()) {
        return Ok(None);
    }
    fs::create_dir_all(&dir)?;
    if link.is_symlink() {
        fs::remove_file(&link)?;
    }
    std::os::unix::fs::symlink(exe, &link)?;
    Ok(Some(link))
}

/// Behind the line that puts a folder first on the PATH in the start file of a shell.
#[cfg(not(windows))]
const MARK: &str = "# Wisply: plain claude, `wisply config agents_claude off` takes this away";

/// The start files that a shell of this user reads, and whether one may be made.
#[cfg(not(windows))]
fn shell_files(home: &Path) -> Vec<(PathBuf, bool)> {
    let zsh = std::env::var("SHELL").is_ok_and(|s| s.ends_with("/zsh"));
    let fish = home.join(".config").join("fish");
    let own = (fish.join("conf.d").join("wisply.fish"), fish.is_dir());
    vec![(home.join(".zshrc"), zsh), (home.join(".bashrc"), false), (home.join(".bash_profile"), false), own]
}

#[cfg(not(windows))]
fn lead_in(home: &Path, dir: &Path) -> io::Result<()> {
    use std::io::Write;
    let quoted = format!("'{}'", dir.display().to_string().replace('\'', r"'\''"));
    for (file, make) in shell_files(home) {
        let text = fs::read_to_string(&file).unwrap_or_default();
        if text.contains(MARK) || !(make || file.is_file()) {
            continue;
        }
        let line = match file.extension() {
            Some(_) => format!("set -gx PATH {quoted} $PATH {MARK}\n"),
            None => format!("export PATH={quoted}:\"$PATH\" {MARK}\n"),
        };
        if let Some(folder) = file.parent() {
            fs::create_dir_all(folder)?;
        }
        let gap = if text.is_empty() || text.ends_with('\n') { "" } else { "\n" };
        fs::OpenOptions::new().create(true).append(true).open(&file)?.write_all(format!("{gap}{line}").as_bytes())?;
    }
    Ok(())
}

#[cfg(not(windows))]
fn leave_in(home: &Path) -> io::Result<()> {
    for (file, _) in shell_files(home) {
        let Ok(text) = fs::read_to_string(&file) else { continue };
        if text.contains(MARK) {
            // Written in place: such a file is often a link into a folder with all settings of the user.
            let kept: String = text.split_inclusive('\n').filter(|l| !l.contains(MARK)).collect();
            fs::write(&file, kept)?;
        }
    }
    Ok(())
}

/// Puts this folder first on the PATH in new terminals.
#[cfg(not(windows))]
pub fn lead_path(dir: &Path) -> io::Result<()> {
    lead_in(&std::env::home_dir().ok_or(io::ErrorKind::NotFound)?, dir)
}

#[cfg(not(windows))]
pub fn leave_path(_: &Path) -> io::Result<()> {
    leave_in(&std::env::home_dir().ok_or(io::ErrorKind::NotFound)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn the_shells_get_one_line_and_lose_only_that_one() {
        let home = std::env::temp_dir().join(format!("wisply-shells-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(home.join(".config/fish")).unwrap();
        fs::write(home.join(".bashrc"), "alias x=y").unwrap();
        let dir = Path::new("/home/it's/.wisply/claude");
        lead_in(&home, dir).unwrap();
        lead_in(&home, dir).unwrap();
        let read = |name: &str| fs::read_to_string(home.join(name)).unwrap();
        let line = format!("export PATH='/home/it'\\''s/.wisply/claude':\"$PATH\" {MARK}\n");
        assert_eq!(read(".bashrc"), format!("alias x=y\n{line}"));
        assert!(read(".config/fish/conf.d/wisply.fish").starts_with("set -gx PATH '/home/it"));
        assert!(!home.join(".bash_profile").exists(), "a new one would hide .profile");
        leave_in(&home).unwrap();
        assert_eq!((read(".bashrc").as_str(), read(".config/fish/conf.d/wisply.fish").as_str()), ("alias x=y\n", ""));
        fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_extension_id_comes_from_the_manifest_key_like_chrome() {
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string("../../extension/manifest.json").unwrap()).unwrap();
        assert_eq!(extension_id(&manifest).as_deref(), Some("gndlnbibcgfnkhgfipjpnpaadkghhgeg"));
        assert_eq!(extension_id(&json!({})), None);
    }

    #[test]
    fn the_firefox_manifest_is_version_two_with_an_add_on_id_and_no_service_worker() {
        let manifest: Value =
            serde_json::from_str(&fs::read_to_string("../../extension/manifest.json").unwrap()).unwrap();
        let fox = firefox_manifest(&manifest);
        assert_eq!(fox["browser_specific_settings"]["gecko"]["id"], GECKO_ID);
        assert_eq!(fox["manifest_version"], 2);
        assert_eq!(fox["background"], json!({"scripts": ["gecko-first.js", "background.js"], "type": "module"}));
        assert!(fox.get("key").is_none() && fox.get("minimum_chrome_version").is_none());
        let perms = fox["permissions"].as_array().unwrap();
        assert!(!perms.contains(&json!("debugger")) && perms.contains(&json!("nativeMessaging")));
        assert!(["webRequest", "webRequestBlocking", "<all_urls>"].iter().all(|p| perms.contains(&json!(p))));
        assert!(fox.get("host_permissions").is_none());
    }

    #[test]
    fn the_body_shapes_come_from_the_release_first_and_from_the_source_else() {
        let dir = std::env::temp_dir().join(format!("wisply-body-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let (from, root, bin) = (dir.join("release"), dir.join("source"), dir.join("bin"));
        fs::create_dir_all(&from).unwrap();
        fs::create_dir_all(&bin).unwrap();
        assert!(!copy_body(&from, Some(&root), &bin).unwrap(), "nothing to copy is no error");
        write_if_changed(&root.join("crates/wisply-forge/assets").join(BODY), b"source").unwrap();
        assert!(copy_body(&from, Some(&root), &bin).unwrap());
        assert_eq!(fs::read(bin.join(BODY)).unwrap(), b"source");
        fs::write(from.join(BODY), b"release").unwrap();
        assert!(copy_body(&from, Some(&root), &bin).unwrap());
        assert_eq!(fs::read(bin.join(BODY)).unwrap(), b"release");
        assert_eq!(fs::read(bin.join(BODY).with_extension("old")).unwrap(), b"source");
        assert!(!copy_body(&from, None, &bin).unwrap(), "the same file is not written again");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn copies_skip_unchanged_files_and_the_host_points_at_the_exe() {
        let dir = std::env::temp_dir().join(format!("lt-place-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        assert!(write_if_changed(&dir.join("a/b.txt"), b"x").unwrap());
        assert!(!write_if_changed(&dir.join("a/b.txt"), b"x").unwrap());
        write_host(&dir, &dir.join("bin").join(exe_name(MAIN)), Some("abc")).unwrap();
        let host = read_json(&host_json(&dir)).unwrap();
        assert_eq!(host["allowed_origins"], json!(["chrome-extension://abc/"]));
        let fox = read_json(&gecko_host_json(&dir)).unwrap();
        assert_eq!(fox["allowed_extensions"], json!([GECKO_ID]));
        assert_eq!((fox["path"].clone(), fox.get("allowed_origins")), (host["path"].clone(), None));
        assert!(host["path"].as_str().unwrap().ends_with(&exe_name(MAIN)));
        blocklist(&dir).unwrap();
        assert!(fs::read_to_string(dir.join("blocklist.txt")).unwrap().contains("paypal.com"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_program_is_never_seen_half_written() {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        const SIZE: usize = 8 << 20;
        let dir = std::env::temp_dir().join(format!("wisply-whole-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let (src, dst, done) = (dir.join("src"), dir.join(exe_name(MAIN)), AtomicBool::new(false));
        fs::write(&dst, vec![0; SIZE]).unwrap();
        let sizes = std::thread::scope(|s| {
            let watch = s.spawn(|| {
                let mut sizes = std::collections::BTreeSet::new();
                while !done.load(Relaxed) {
                    sizes.extend(fs::metadata(&dst).map(|m| m.len()));
                }
                sizes
            });
            for n in 1..=5 {
                fs::write(&src, vec![n; SIZE]).unwrap();
                assert!(replace(&src, &dst).unwrap());
            }
            done.store(true, Relaxed);
            watch.join().unwrap()
        });
        assert_eq!(sizes.into_iter().collect::<Vec<_>>(), [SIZE as u64]);
        assert!(!dst.with_extension("new").exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[cfg(windows)]
    #[test]
    fn a_program_is_replaced_while_the_kept_and_the_current_one_still_run() {
        use std::process::{Command, Stdio};
        let dir = std::env::temp_dir().join(format!("lt-busy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let ping = PathBuf::from(std::env::var_os("SystemRoot").unwrap()).join("System32").join("PING.EXE");
        let dst = dir.join(exe_name(MAIN));
        let old = dst.with_extension("old");
        let start = |exe: &Path| {
            Command::new(exe)
                .args(["-n", "60", "127.0.0.1"])
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .spawn()
                .unwrap()
        };
        fs::copy(&ping, &dst).unwrap();
        let mut kept = start(&dst);
        fs::rename(&dst, &old).unwrap();
        fs::copy(&ping, &dst).unwrap();
        let mut current = start(&dst);
        let src = dir.join("new");
        fs::write(&src, "new").unwrap();
        let swapped = replace(&src, &dst);
        let _ = (kept.kill(), current.kill(), kept.wait(), current.wait());
        assert!(swapped.unwrap());
        assert_eq!(fs::read(&dst).unwrap(), b"new");
        assert_eq!(fs::read(&old).unwrap(), fs::read(&ping).unwrap());
        fs::write(&src, "newer").unwrap();
        assert!(replace(&src, &dst).unwrap());
        assert_eq!(fs::read(&old).unwrap(), b"new");
        assert!(!aside(&old, 1).exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_skill_copy_drops_reference_files_the_new_skill_no_longer_has() {
        let dir = std::env::temp_dir().join(format!("lt-skillcopy-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let src = dir.join("root/skills/wisply");
        let dst = dir.join("app/skills/wisply");
        fs::create_dir_all(src.join("references")).unwrap();
        fs::write(src.join("SKILL.md"), "new").unwrap();
        fs::write(src.join("references/web.md"), "web").unwrap();
        fs::create_dir_all(dst.join("references")).unwrap();
        fs::write(dst.join("references/advanced.md"), "old").unwrap();
        fs::write(dst.join("references/notes.txt"), "mine").unwrap();
        fs::write(dst.join("own.md"), "mine").unwrap();
        copy_skill(Some(&dir.join("root")), &dst).unwrap();
        assert!(!dst.join("references/advanced.md").exists());
        assert_eq!(fs::read_to_string(dst.join("references/web.md")).unwrap(), "web");
        assert_eq!(fs::read_to_string(dst.join("SKILL.md")).unwrap(), "new");
        assert!(dst.join("references/notes.txt").exists() && dst.join("own.md").exists());
        assert!(copy_skill(Some(&dir.join("none")), &dst).is_err());
        assert!(dst.join("references/web.md").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
