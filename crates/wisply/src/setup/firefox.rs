//! The signed Firefox add-on: made and listed by the release, installed by `wisply setup firefox`.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::place::{self, GECKO_EXTENSION, GECKO_ID};

/// The file names of a release.
pub const XPI: &str = "wisply-firefox.xpi";
const UPDATES: &str = "firefox-updates.json";
const RELEASES: &str = "https://github.com/QDHShamiro/Wisply/releases";

/// Only the signed copy asks for updates: a temporary add-on is read from disk and has none.
fn signed_manifest(mut firefox: Value) -> Value {
    firefox["browser_specific_settings"]["gecko"]["update_url"] =
        json!(format!("{RELEASES}/latest/download/{UPDATES}"));
    firefox
}

/// What Firefox reads at `update_url`.
fn updates_file(version: &str, sha256: &str) -> Value {
    let manifest = place::firefox_manifest(&json!({}));
    let oldest = &manifest["browser_specific_settings"]["gecko"]["strict_min_version"];
    let update = json!({
        "version": version,
        "update_link": file_of(version),
        "update_hash": format!("sha256:{sha256}"),
        "applications": {"gecko": {"strict_min_version": oldest}},
    });
    json!({"addons": {GECKO_ID: {"updates": [update]}}})
}

fn file_of(version: &str) -> String {
    format!("{RELEASES}/download/v{version}/{XPI}")
}

fn pretty(value: &Value) -> io::Result<String> {
    serde_json::to_string_pretty(value).map_err(io::Error::other)
}

/// The folder the release signs: the copy setup makes for Firefox, with the update address.
fn pack(root: Option<&Path>, out: &Path) -> io::Result<PathBuf> {
    let root = root.filter(|r| r.join("extension").join("manifest.json").is_file());
    let root = root.ok_or_else(|| io::Error::other("no extension folder here -> set WISPLY_SOURCE to the source"))?;
    place::copy_extension(out, Some(root))?;
    let dir = out.join(GECKO_EXTENSION);
    let file = dir.join("manifest.json");
    let manifest = serde_json::from_str(&fs::read_to_string(&file)?).map_err(io::Error::other)?;
    fs::write(&file, pretty(&signed_manifest(manifest))?)?;
    Ok(dir)
}

fn write_updates(xpi: &Path, out: &Path) -> io::Result<()> {
    let sha256: String = Sha256::digest(fs::read(xpi)?).iter().map(|b| format!("{b:02x}")).collect();
    let version = wisply_core::ext_version(env!("CARGO_PKG_VERSION"));
    fs::write(out, pretty(&updates_file(version, &sha256))?)
}

/// The two steps of the release script: `setup --pack-firefox <dir>` and `setup --firefox-updates <xpi> <json>`.
pub fn command(args: &[String]) -> Option<ExitCode> {
    let at = args.iter().position(|a| a == "--pack-firefox" || a == "--firefox-updates")?;
    let rest: Vec<&Path> = args[at + 1..].iter().map(Path::new).collect();
    let done = match (args[at].as_str(), rest.as_slice()) {
        ("--pack-firefox", [out]) => pack(place::source_root().as_deref(), out).map(|_| ()),
        ("--firefox-updates", [xpi, out]) => write_updates(xpi, out),
        _ => Err(io::Error::other("usage: wisply setup --pack-firefox <dir> | --firefox-updates <xpi> <json>")),
    };
    Some(match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("wisply setup {}: {e}", args[at]);
            ExitCode::from(1)
        }
    })
}

/// Where a Firefox-like browser keeps its profiles, below the user's folder for program data.
fn profile_dirs(name: &str) -> &'static [&'static str] {
    let windows = cfg!(windows);
    let mac = cfg!(target_os = "macos");
    match name {
        "librewolf" if windows || mac => &["librewolf/Profiles"],
        "librewolf" => &[".librewolf"],
        "waterfox" if windows || mac => &["Waterfox/Profiles"],
        "waterfox" => &[".waterfox"],
        "zen" if windows || mac => &["zen/Profiles"],
        "zen" => &[".zen"],
        "floorp" if windows || mac => &["Floorp/Profiles"],
        "floorp" => &[".floorp"],
        _ if windows => &["Mozilla/Firefox/Profiles"],
        _ if mac => &["Firefox/Profiles"],
        _ => &[".mozilla/firefox", "snap/firefox/common/.mozilla/firefox"],
    }
}

fn data_dir() -> PathBuf {
    let var = |key: &str| std::env::var_os(key).map(PathBuf::from).unwrap_or_default();
    if cfg!(windows) {
        var("APPDATA")
    } else if cfg!(target_os = "macos") {
        var("HOME").join("Library").join("Application Support")
    } else {
        var("HOME")
    }
}

/// An installed add-on lies in its profile; a temporary one leaves no file there.
fn signed_in(profiles: &Path) -> bool {
    let file = format!("{GECKO_ID}.xpi");
    let Ok(list) = fs::read_dir(profiles) else { return false };
    list.flatten().any(|p| p.path().join("extensions").join(&file).is_file())
}

fn has_signed(name: &str) -> bool {
    let base = data_dir();
    profile_dirs(name).iter().any(|rel| signed_in(&base.join(rel)))
}

/// For `wisply doctor`, about a connected Firefox.
pub fn kind(name: &str) -> &'static str {
    if has_signed(name) {
        "signed add-on, it stays"
    } else {
        "temporary add-on, gone when the browser closes -> wisply setup firefox"
    }
}

/// How `wisply setup <firefox>` gets the add-on in.
#[derive(Debug, PartialEq)]
enum Way {
    Installed,
    Signed { exe: PathBuf, file: PathBuf },
    ByHand,
}

fn way(installed: bool, exe: Option<PathBuf>, signed: impl FnOnce() -> Result<PathBuf, String>) -> Way {
    if installed {
        return Way::Installed;
    }
    match exe.map(|exe| (exe, signed())) {
        Some((exe, Ok(file))) => Way::Signed { exe, file },
        _ => Way::ByHand,
    }
}

/// The signed file of this very version. An error: the release has none, or no network.
fn download(home: &Path) -> Result<PathBuf, String> {
    let (file, part) = (home.join(XPI), home.join("wisply-firefox.part"));
    let got = crate::daemon::net::fetch(&file_of(env!("CARGO_PKG_VERSION")), &part)
        .and_then(|_| fs::rename(&part, &file).map_err(|e| e.to_string()));
    let _ = fs::remove_file(&part);
    got.map(|()| file)
}

fn open(home: &Path, exe: &Path, file: &Path) {
    let file = file.display().to_string();
    let log = home.join("daemon.log");
    let app = exe.to_string_lossy();
    match app.split_once(".app/") {
        Some((base, _)) if cfg!(target_os = "macos") => {
            let app = format!("{base}.app");
            crate::spawn::detached(Path::new("/usr/bin/open"), &["-a", &app, &file], home, &log)
        }
        _ => crate::spawn::detached(exe, &[&file], exe.parent().unwrap_or(home), &log),
    };
}

/// True: the signed add-on is there or the browser now asks for it, so no step by hand is left.
pub fn offer(home: &Path, name: &str) -> bool {
    match way(has_signed(name), crate::daemon::browser_exe(name), || download(home)) {
        Way::Installed => {
            println!("{name} has the signed Wisply add-on, it updates by itself | then run: wisply status")
        }
        Way::Signed { exe, file } => {
            open(home, &exe, &file);
            println!("one click left: {name} asks to add Wisply, press Add (signed by Mozilla, it stays)");
            println!("no question there? drag {} into a {name} window | then run: wisply status", file.display());
        }
        Way::ByHand => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fresh(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-fox-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn only_the_signed_copy_asks_for_updates() {
        let dir = fresh("pack");
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let packed = pack(Some(&root), &dir).unwrap();
        let manifest: Value = serde_json::from_str(&fs::read_to_string(packed.join("manifest.json")).unwrap()).unwrap();
        let gecko = &manifest["browser_specific_settings"]["gecko"];
        assert_eq!(gecko["id"], GECKO_ID);
        assert_eq!(gecko["update_url"], format!("{RELEASES}/latest/download/firefox-updates.json"));
        assert_eq!(manifest["version"], wisply_core::ext_version(env!("CARGO_PKG_VERSION")));
        assert!(packed.join("background.js").is_file() && manifest.get("key").is_none());
        let temporary = place::firefox_manifest(&json!({}));
        assert!(temporary["browser_specific_settings"]["gecko"].get("update_url").is_none());
        assert!(pack(Some(&dir.join("none")), &dir).is_err());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_updates_file_names_the_signed_file_of_its_version() {
        let dir = fresh("updates");
        fs::write(dir.join(XPI), b"abc").unwrap();
        write_updates(&dir.join(XPI), &dir.join(UPDATES)).unwrap();
        let text: Value = serde_json::from_str(&fs::read_to_string(dir.join(UPDATES)).unwrap()).unwrap();
        let update = &text["addons"][GECKO_ID]["updates"][0];
        let version = wisply_core::ext_version(env!("CARGO_PKG_VERSION"));
        assert_eq!(update["version"], version);
        assert_eq!(update["update_link"], format!("{RELEASES}/download/v{version}/{XPI}"));
        assert_eq!(update["update_hash"], "sha256:ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert!(update["applications"]["gecko"]["strict_min_version"].is_string());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_signed_file_is_used_only_when_there_is_one() {
        let exe = || Some(PathBuf::from("firefox"));
        let found = || Ok(PathBuf::from(XPI));
        assert_eq!(way(false, exe(), found), Way::Signed { exe: "firefox".into(), file: XPI.into() });
        assert_eq!(way(false, exe(), || Err("download answered 404".into())), Way::ByHand);
        assert_eq!(way(false, None, || unreachable!("no browser, no download")), Way::ByHand);
        assert_eq!(way(true, exe(), || unreachable!("installed, no download")), Way::Installed);
    }

    #[test]
    fn a_signed_add_on_is_seen_in_its_profile() {
        let dir = fresh("profiles");
        fs::create_dir_all(dir.join("abc.default").join("extensions")).unwrap();
        assert!(!signed_in(&dir) && !signed_in(&dir.join("none")));
        fs::write(dir.join("abc.default").join("extensions").join(format!("{GECKO_ID}.xpi")), b"x").unwrap();
        assert!(signed_in(&dir));
        let _ = fs::remove_dir_all(&dir);
    }
}
