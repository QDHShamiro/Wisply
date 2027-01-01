use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};

use crate::daemon::net;
use crate::setup::place::exe_name;

pub const REPO: &str = "QDHShamiro/Wisply";
const SUMS: &str = "SHA256SUMS.txt";
/// Older ones have no archive with every program, and none that gets back by itself.
const OLDEST: (u64, u64, u64) = (5, 0, 0);

pub struct Release {
    pub version: String,
    pub raw: Value,
}

pub fn parse(tag: &str) -> Option<(u64, u64, u64)> {
    let mut parts = tag.trim().trim_start_matches('v').split('.');
    let mut next = || parts.next()?.parse::<u64>().ok();
    let found = (next()?, next()?, next()?);
    parts.next().is_none().then_some(found)
}

pub fn newer(have: &str, tag: &str) -> bool {
    matches!((parse(have), parse(tag)), (Some(a), Some(b)) if b > a)
}

/// The newest release. GitHub's API answers 60 questions an hour per address; behind a shared one the checksum
/// list of the release says the same.
pub fn latest() -> Result<Release, String> {
    asked().or_else(|why| {
        let list = net::text(&format!("https://github.com/{REPO}/releases/latest/download/{SUMS}"));
        list.ok().and_then(|sums| listed(&sums)).ok_or(why)
    })
}

/// One version by its number, older ones too.
pub fn named(version: &str) -> Result<Release, String> {
    let found = parse(version).ok_or_else(|| format!("'{version}' is no version"))?;
    let (a, b, c) = found;
    if found < OLDEST {
        return Err(format!(
            "wisply {a}.{b}.{c} is too old to switch to, the oldest is {}.{}.{}",
            OLDEST.0, OLDEST.1, OLDEST.2
        ));
    }
    let list = net::text(&format!("https://github.com/{REPO}/releases/download/v{a}.{b}.{c}/{SUMS}"));
    let sums = list.map_err(|why| format!("no download of wisply {a}.{b}.{c} ({why})"))?;
    listed(&sums)
        .filter(|r| parse(&r.version) == Some(found))
        .ok_or_else(|| format!("the release {a}.{b}.{c} has no files for this"))
}

fn listed(sums: &str) -> Option<Release> {
    let names: Vec<&str> =
        sums.lines().filter_map(|l| Some(l.split_whitespace().nth(1)?.trim_start_matches('*'))).collect();
    let version = names.iter().find_map(|name| {
        let (a, b, c) = parse(name.strip_prefix("wisply-")?.split('-').next()?)?;
        Some(format!("{a}.{b}.{c}"))
    })?;
    let link = |name: &str| format!("https://github.com/{REPO}/releases/download/v{version}/{name}");
    let assets: Vec<Value> =
        names.iter().chain([&SUMS]).map(|name| json!({"name": name, "browser_download_url": link(name)})).collect();
    Some(Release { raw: json!({ "assets": assets }), version })
}

/// The checksum list comes with all the other files: a release without it is not ready to be offered.
fn whole(raw: &Value) -> bool {
    raw["assets"].as_array().is_some_and(|all| all.iter().any(|a| a["name"] == SUMS))
}

fn asked() -> Result<Release, String> {
    let raw = net::api(&format!("{REPO}/releases/latest"))?;
    let tag = raw["tag_name"].as_str().unwrap_or("");
    if !whole(&raw) {
        return Err(format!("the files of {tag} are still being built, try again later"));
    }
    let version = parse(tag)
        .map(|(a, b, c)| format!("{a}.{b}.{c}"))
        .ok_or_else(|| format!("release tag '{tag}' is no version"))?;
    Ok(Release { version, raw })
}

pub fn pack() -> Option<(&'static str, &'static str)> {
    match (env::consts::OS, env::consts::ARCH) {
        ("windows", "x86_64") => Some(("windows-x64", "zip")),
        ("macos", _) => Some(("macos-universal", "tar.gz")),
        ("linux", "x86_64") => Some(("linux-x64", "tar.gz")),
        ("linux", "aarch64") => Some(("linux-arm64", "tar.gz")),
        _ => None,
    }
}

fn tar() -> PathBuf {
    let system = env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32").join("tar.exe"));
    system.filter(|p| cfg!(windows) && p.is_file()).unwrap_or_else(|| PathBuf::from("tar"))
}

pub(crate) fn unpack(archive: &Path, into: &Path) -> Result<(), String> {
    let mut cmd = Command::new(tar());
    cmd.arg("-xf").arg(archive).arg("-C").arg(into).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    crate::hidden::hide(&mut cmd);
    let out = cmd.output().map_err(|e| format!("cannot run tar ({e})"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("tar could not unpack the release: {}", String::from_utf8_lossy(&out.stderr).trim()))
    }
}

pub fn runs_as(exe: &Path, version: &str) -> bool {
    let mut cmd = Command::new(exe);
    cmd.arg("--version").stdin(Stdio::null()).stderr(Stdio::null());
    crate::hidden::hide(&mut cmd);
    cmd.output().is_ok_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == version)
}

pub fn stage(home: &Path, release: &Release) -> Result<PathBuf, String> {
    let (pack, ext) = pack().ok_or("this system has no release build, update by hand")?;
    let v = &release.version;
    let name = format!("wisply-{v}-{pack}.{ext}");
    let sums = net::text(&net::asset_url(&release.raw, SUMS)?)?;
    let want = net::sum_for(&sums, &name).ok_or_else(|| format!("{SUMS} lists no {name}"))?;
    let _staging = super::apply::staging(home)?;
    let work = home.join("update").join(v);
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).map_err(|e| format!("cannot write {} ({e})", work.display()))?;
    let archive = work.join(&name);
    net::download(&net::asset_url(&release.raw, &name)?, &archive, &want)?;
    unpack(&archive, &work)?;
    let _ = fs::remove_file(&archive);
    let root = work.join(format!("wisply-{v}-{pack}"));
    let exe = root.join(exe_name("wisply"));
    if !root.join(exe_name("wisply-full")).is_file() {
        let _ = fs::remove_dir_all(&work);
        return Err(format!("the unpacked release has no {}", exe_name("wisply-full")));
    }
    if !runs_as(&exe, v) {
        let _ = fs::remove_dir_all(&work);
        return Err(format!("the unpacked {} does not run as {v}", exe_name("wisply")));
    }
    Ok(root)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_release_without_its_files_is_not_offered() {
        assert!(whole(&json!({"assets": [{"name": "wisply.exe"}, {"name": SUMS}]})));
        assert!(!whole(&json!({"assets": []})));
        assert!(!whole(&json!({"tag_name": "v9.9.9"})));
    }

    #[test]
    fn versions_compare_by_number_and_odd_tags_are_ignored() {
        assert_eq!(parse("v3.0.1"), Some((3, 0, 1)));
        assert_eq!(parse("3.10.0"), Some((3, 10, 0)));
        assert!(newer("3.0.1", "v3.1.0") && newer("3.9.0", "3.10.0") && newer("3.0.1", "4.0.0"));
        assert!(!newer("3.1.0", "v3.1.0") && !newer("3.1.0", "3.0.9") && !newer("3.1.0", ""));
        for odd in ["v3.1", "v3.1.0-rc1", "nightly", "3.1.0.1", "3.x.0"] {
            assert_eq!(parse(odd), None, "{odd}");
        }
    }

    #[test]
    fn only_a_version_that_can_come_back_is_fetched() {
        assert!(named("nightly").err().unwrap().contains("is no version"));
        assert!(named("v4.7.0").err().unwrap().contains("too old to switch to, the oldest is 5.0.0"));
    }

    #[test]
    fn the_checksum_list_of_a_release_names_its_version_and_files() {
        let hash = "0f".repeat(32);
        let sums = format!(
            "{hash}  wisply-linux-x64\n{hash}  wisply-5.9.0-windows-x64.zip\n{hash} *wisply-5.9.0-source.zip\n{hash}  wisply.exe\n"
        );
        let found = listed(&sums).unwrap();
        assert_eq!(found.version, "5.9.0");
        let page = "https://github.com/QDHShamiro/Wisply/releases/download/v5.9.0";
        for name in ["wisply-5.9.0-windows-x64.zip", "wisply-5.9.0-source.zip", SUMS] {
            assert_eq!(net::asset_url(&found.raw, name), Ok(format!("{page}/{name}")));
        }
        assert!(listed("").is_none() && listed("<html>404</html>").is_none());
    }

    #[test]
    fn the_readme_lines_fetch_programs_the_release_has() {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..");
        let read = |file: &str| fs::read_to_string(repo.join(file)).unwrap();
        let workflow = read(".github/workflows/release.yml");
        let clients: Vec<&str> = workflow.lines().filter_map(|l| l.trim().strip_prefix("client: ")).collect();
        assert_eq!(clients, ["wisply.exe", "wisply-macos", "wisply-linux-x64", "wisply-linux-arm64"]);
        let mut pages = vec!["README.md".to_string()];
        pages.extend(["de", "es", "ja", "zh-CN"].map(|l| format!("docs/i18n/README.{l}.md")));
        for page in pages {
            let text = read(&page);
            let lines: Vec<&str> = text.lines().filter(|l| l.starts_with("curl") && l.ends_with("setup")).collect();
            for part in
                ["download/wisply.exe; ./wisply.exe setup", "download/wisply-macos ", "download/wisply-linux-$("]
            {
                assert_eq!(lines.iter().filter(|l| l.contains(part)).count(), 1, "{page}: {part}");
            }
        }
    }

    #[test]
    fn the_release_pack_matches_the_workflow_names() {
        let (pack, ext) = pack().unwrap();
        assert!(["windows-x64", "macos-universal", "linux-x64", "linux-arm64"].contains(&pack));
        assert_eq!(ext, if cfg!(windows) { "zip" } else { "tar.gz" });
    }
}
