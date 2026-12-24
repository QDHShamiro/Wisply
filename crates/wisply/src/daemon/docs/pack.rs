//! The files of a library that is not on this PC: its own package from the registry it is published in, in the
//! version the project uses. Only the name and the version leave the PC, as with any install.

use std::io::Read;
use std::sync::LazyLock;
use std::time::Duration;

use flate2::read::{DeflateDecoder, GzDecoder};
use serde_json::Value;
use ureq::tls::{RootCerts, TlsConfig};

use super::find::{self, Kind, Lib, early, go_escape, newer};
use super::parts;

const WAIT: Duration = Duration::from_secs(20);
/// A package bigger than this is not worth the wait.
const PACKED: u64 = 60_000_000;
/// What one package may hold unpacked, against archives made to fill the memory.
const UNPACKED: usize = 150_000_000;
/// One file; the types of a browser are the biggest that still help.
pub const ONE: usize = 4_000_000;
const CENTRAL: &str = "https://repo1.maven.org/maven2/";
const PAPER: &str = "https://repo.papermc.io/repository/maven-public/";

static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
    ureq::Agent::config_builder()
        .timeout_global(Some(WAIT))
        .tls_config(TlsConfig::builder().root_certs(RootCerts::PlatformVerifier).build())
        .build()
        .into()
});

pub type Files = Vec<(String, String)>;

fn get(url: &str) -> Result<Vec<u8>, String> {
    let mut res = AGENT
        .get(url)
        .header("User-Agent", concat!("wisply/", env!("CARGO_PKG_VERSION")))
        .call()
        .map_err(|e| e.to_string())?;
    let mut raw = Vec::new();
    res.body_mut().as_reader().take(PACKED).read_to_end(&mut raw).map_err(|e| e.to_string())?;
    if raw.len() as u64 >= PACKED { Err("the package is too big".into()) } else { Ok(raw) }
}

fn json(url: &str) -> Result<Value, String> {
    serde_json::from_slice(&get(url)?).map_err(|e| e.to_string())
}

fn text(url: &str) -> Result<String, String> {
    Ok(String::from_utf8_lossy(&get(url)?).into_owned())
}

/// Registry names hold no characters that would lead to another address.
fn safe(name: &str) -> bool {
    !name.is_empty()
        && !name.contains("..")
        && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.@/~+!:".contains(c))
}

/// The library with its exact version and its files.
pub fn load(lib: &mut Lib) -> Result<Files, String> {
    if !safe(&lib.name) || lib.version.as_deref().is_some_and(|v| !safe(v)) {
        return Err(format!("\"{}\" is no library name", lib.name));
    }
    match lib.kind {
        Kind::Npm => npm(lib),
        Kind::Cargo => cargo(lib),
        Kind::Pip => pip(lib),
        Kind::Maven => maven(lib),
        Kind::Go => go(lib),
    }
}

/// The newest version a registry has, or why there is none.
pub fn latest(kind: Kind, name: &str) -> Result<String, String> {
    if !safe(name) {
        return Err("no library name".into());
    }
    let string = |v: &Value| v.as_str().map(String::from).ok_or_else(|| "no version named".to_string());
    match kind {
        Kind::Npm => string(&json(&format!("https://registry.npmjs.org/{name}/latest"))?["version"]),
        Kind::Pip => string(&json(&format!("https://pypi.org/pypi/{name}/json"))?["info"]["version"]),
        Kind::Go => string(&json(&format!("https://proxy.golang.org/{}/@latest", go_escape(name)))?["Version"]),
        Kind::Cargo => {
            let index = text(&format!("https://index.crates.io/{}", index_path(name)))?;
            find::best(&crates(&index), None, false).ok_or_else(|| "no version named".into())
        }
        Kind::Maven => Err("the version is unknown".into()),
    }
}

/// How often a library was downloaded in a month, so the known one wins over a namesake.
pub fn loads(kind: Kind, name: &str) -> f64 {
    let ask = |url: String| if safe(name) { json(&url).unwrap_or_default() } else { Value::Null };
    let n = match kind {
        Kind::Npm => ask(format!("https://api.npmjs.org/downloads/point/last-month/{name}"))["downloads"].as_f64(),
        Kind::Pip => {
            let name = name.to_lowercase();
            ask(format!("https://pypistats.org/api/packages/{name}/recent"))["data"]["last_month"].as_f64()
        }
        Kind::Cargo => {
            // crates.io counts 90 days.
            let page = ask(format!("https://crates.io/api/v1/crates/{name}"));
            page["crate"]["recent_downloads"].as_f64().map(|n| n / 3.0)
        }
        Kind::Maven | Kind::Go => None,
    };
    n.unwrap_or(0.0)
}

/// Where the index of crates.io keeps a crate.
fn index_path(name: &str) -> String {
    let n = name.to_lowercase();
    match n.len() {
        1 => format!("1/{n}"),
        2 => format!("2/{n}"),
        3 => format!("3/{}/{n}", &n[..1]),
        _ => format!("{}/{}/{n}", &n[..2], &n[2..4]),
    }
}

/// The versions in the index of crates.io that were not taken back.
fn crates(index: &str) -> Vec<String> {
    let all = index.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok()).filter(|v| v["yanked"] != true);
    all.filter_map(|v| v["vers"].as_str().map(String::from)).collect()
}

fn versions(kind: Kind, name: &str) -> Result<Vec<String>, String> {
    if kind == Kind::Cargo {
        return Ok(crates(&text(&format!("https://index.crates.io/{}", index_path(name)))?));
    }
    let page = json(&format!("https://registry.npmjs.org/{name}"))?;
    Ok(page["versions"].as_object().map(|v| v.keys().cloned().collect()).unwrap_or_default())
}

/// One exact version: the newest, or the newest that fits when only its first numbers were named.
pub fn version_of(lib: &mut Lib) -> Result<String, String> {
    match lib.version.as_deref() {
        None => {
            lib.version = Some(latest(lib.kind, &lib.name)?);
            lib.from = "newest".into();
        }
        Some(want) if matches!(lib.kind, Kind::Npm | Kind::Cargo) && find::short(want) && safe(&lib.name) => {
            let all = versions(lib.kind, &lib.name)?;
            let found = find::best(&all, Some(want), lib.wide());
            lib.version = Some(found.ok_or_else(|| format!("it has no version {want}"))?);
        }
        Some(_) => {}
    }
    Ok(lib.version.clone().unwrap_or_default())
}

fn npm(lib: &mut Lib) -> Result<Files, String> {
    let v = version_of(lib)?;
    let tarball = |name: &str, v: &str| {
        let file = name.rsplit('/').next().unwrap_or(name);
        format!("https://registry.npmjs.org/{name}/-/{file}-{v}.tgz")
    };
    let mut files = untar(&get(&tarball(&lib.name, &v))?);
    if !files.iter().any(|(p, _)| parts::is_types(p)) && !lib.name.starts_with("@types/") {
        let types = format!("@types/{}", lib.name.trim_start_matches('@').replace('/', "__"));
        if let Ok(raw) = latest(Kind::Npm, &types).and_then(|v| get(&tarball(&types, &v))) {
            files.extend(untar(&raw).into_iter().filter(|(p, _)| parts::is_types(p)));
        }
    }
    Ok(files)
}

fn cargo(lib: &mut Lib) -> Result<Files, String> {
    let v = version_of(lib)?;
    let name = &lib.name;
    Ok(untar(&get(&format!("https://static.crates.io/crates/{name}/{name}-{v}.crate"))?))
}

fn pip(lib: &mut Lib) -> Result<Files, String> {
    let v = version_of(lib)?;
    let info = json(&format!("https://pypi.org/pypi/{}/{v}/json", lib.name))?;
    let empty = Vec::new();
    let urls = info["urls"].as_array().unwrap_or(&empty);
    // A wheel for every system is the smallest; the sources come next, a wheel with binaries last.
    let rank = |u: &Value| {
        let name = u["filename"].as_str().unwrap_or("");
        let binary = u["packagetype"] == "bdist_wheel";
        (
            if name.ends_with("-any.whl") {
                0
            } else if binary {
                2
            } else {
                1
            },
            u["size"].as_u64().unwrap_or(0),
        )
    };
    let best = urls
        .iter()
        .filter(|u| {
            let name = u["filename"].as_str().unwrap_or("");
            name.ends_with(".whl") || name.ends_with(".tar.gz")
        })
        .min_by_key(|u| rank(u))
        .ok_or("PyPI has no files of it")?;
    let url = best["url"].as_str().unwrap_or("");
    let raw = get(url)?;
    let mut files = if url.ends_with(".whl") { unzip(&raw) } else { untar(&raw) };
    if let Some(readme) = info["info"]["description"].as_str().filter(|d| d.len() > 200)
        && !files.iter().any(|(p, _)| p.to_lowercase().contains("readme") || p.ends_with("METADATA"))
    {
        files.push(("README.md".into(), readme.into()));
    }
    Ok(files)
}

fn go(lib: &mut Lib) -> Result<Files, String> {
    let v = version_of(lib)?;
    unzip_named(&get(&format!("https://proxy.golang.org/{}/@v/{}.zip", go_escape(&lib.name), go_escape(&v)))?, '@')
}

fn unzip_named(raw: &[u8], cut: char) -> Result<Files, String> {
    // Every path starts with `module@version/`.
    let strip = |p: String| match p.split_once(cut).and_then(|(_, r)| r.split_once('/')) {
        Some((_, rest)) => rest.to_string(),
        None => p,
    };
    Ok(unzip(raw).into_iter().map(|(p, t)| (strip(p), t)).collect())
}

fn maven(lib: &mut Lib) -> Result<Files, String> {
    let (group, artifact) = lib.name.split_once(':').ok_or("Maven needs group:artifact")?;
    let base = format!("{}/{artifact}", group.replace('.', "/"));
    let mut repos = lib.repos.clone();
    repos.extend([CENTRAL.to_string(), PAPER.to_string()]);
    let mut seen = Vec::new();
    let mut why = String::from("no repository has its sources");
    for repo in repos {
        let repo = format!("{}/", repo.trim_end_matches('/'));
        if !repo.starts_with("https://") || seen.contains(&repo) {
            continue;
        }
        let version = match &lib.version {
            Some(v) => Some(v.clone()),
            None => text(&format!("{repo}{base}/maven-metadata.xml")).ok().and_then(|x| newest_maven(&x)),
        };
        if let Some(v) = version {
            let name = if v.ends_with("-SNAPSHOT") {
                text(&format!("{repo}{base}/{v}/maven-metadata.xml")).ok().and_then(|x| snapshot(&x))
            } else {
                Some(v.clone())
            };
            match name
                .ok_or_else(|| why.clone())
                .and_then(|n| get(&format!("{repo}{base}/{v}/{artifact}-{n}-sources.jar")))
            {
                Ok(raw) => {
                    if lib.version.is_none() {
                        lib.from = "newest".into();
                    }
                    lib.version = Some(v);
                    return Ok(unzip(&raw));
                }
                Err(e) if !e.contains("404") => why = e,
                Err(_) => {}
            }
        }
        seen.push(repo);
    }
    Err(why)
}

fn newest_maven(xml: &str) -> Option<String> {
    let all: Vec<&str> =
        xml.split("<version>").skip(1).filter_map(|p| p.split_once("</version>")).map(|(v, _)| v.trim()).collect();
    let done = all.iter().filter(|v| !early(v)).max_by(|a, b| newer(a, b));
    done.or_else(|| all.iter().max_by(|a, b| newer(a, b))).map(|v| (*v).to_string())
}

/// The file name a snapshot has today: `1.21.4-R0.1-20250101.010203-7`.
fn snapshot(xml: &str) -> Option<String> {
    xml.split("<snapshotVersion>").skip(1).find_map(|b| {
        let b = b.split("</snapshotVersion>").next()?;
        b.contains("<classifier>sources</classifier>").then_some(())?;
        Some(b.split_once("<value>")?.1.split_once("</value>")?.0.trim().to_string())
    })
}

/// The documentation files of a `.tar.gz`, without its top folder.
pub fn untar(raw: &[u8]) -> Files {
    let mut all = Vec::new();
    let _ = GzDecoder::new(raw).take(UNPACKED as u64).read_to_end(&mut all);
    let mut entries = Vec::new();
    let (mut at, mut long) = (0, None);
    while at + 512 <= all.len() {
        let head = &all[at..at + 512];
        if head.iter().all(|b| *b == 0) {
            break;
        }
        let field = |a: usize, b: usize| {
            let raw = &head[a..b];
            String::from_utf8_lossy(&raw[..raw.iter().position(|c| *c == 0).unwrap_or(raw.len())]).into_owned()
        };
        let Ok(size) = usize::from_str_radix(field(124, 136).trim(), 8) else { break };
        let start = at + 512;
        let Some(end) = start.checked_add(size).filter(|e| *e <= all.len()) else { break };
        let body = &all[start..end];
        at = start + size.div_ceil(512) * 512;
        match head[156] {
            b'L' => long = Some(String::from_utf8_lossy(body).trim_end_matches('\0').to_string()),
            b'x' => long = pax_path(body).or(long),
            b'0' | 0 => {
                let prefix = if &head[257..262] == b"ustar" { field(345, 500) } else { String::new() };
                let short = if prefix.is_empty() { field(0, 100) } else { format!("{prefix}/{}", field(0, 100)) };
                let path = long.take().unwrap_or(short);
                let path = path.split_once('/').map_or(path.as_str(), |(_, rest)| rest).to_string();
                entries.push((path, start..end));
            }
            _ => long = None,
        }
    }
    let types = entries.iter().any(|(p, _)| parts::is_types(p));
    entries
        .into_iter()
        .filter(|(p, r)| r.len() <= ONE && parts::wanted(p, types))
        .map(|(p, r)| (p, String::from_utf8_lossy(&all[r]).into_owned()))
        .collect()
}

/// `27 path=some/long/name\n` in the header of a long name.
fn pax_path(body: &[u8]) -> Option<String> {
    let text = String::from_utf8_lossy(body);
    text.lines().find_map(|l| Some(l.split_once(' ')?.1.strip_prefix("path=")?.to_string()))
}

/// The documentation files of a zip, wheel or jar, by its list at the end.
pub fn unzip(raw: &[u8]) -> Files {
    let n16 = |at: usize| raw.get(at..at + 2).map_or(0, |b| usize::from(u16::from_le_bytes([b[0], b[1]])));
    let n32 = |at: usize| raw.get(at..at + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let from = raw.len().saturating_sub(66_000);
    let Some(end) = raw[from..].windows(4).rposition(|w| w == b"PK\x05\x06").map(|p| p + from) else {
        return Vec::new();
    };
    let mut entries = Vec::new();
    let mut at = n32(end + 16);
    while raw.get(at..at + 4) == Some(b"PK\x01\x02".as_slice()) {
        let (method, packed, size, name, extra, note, local) =
            (n16(at + 10), n32(at + 20), n32(at + 24), n16(at + 28), n16(at + 30), n16(at + 32), n32(at + 42));
        let path =
            raw.get(at + 46..at + 46 + name).map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
        entries.push((path, method, packed, size, local));
        at += 46 + name + extra + note;
    }
    let types = entries.iter().any(|e| parts::is_types(&e.0));
    let mut out = Vec::new();
    let mut total = 0;
    for (path, method, packed, size, local) in entries {
        if size > ONE || !parts::wanted(&path, types) || total + size > UNPACKED {
            continue;
        }
        let start = local + 30 + n16(local + 26) + n16(local + 28);
        let Some(body) = start.checked_add(packed).and_then(|end| raw.get(start..end)) else { continue };
        let mut text = Vec::with_capacity(size);
        let read = if method == 8 {
            DeflateDecoder::new(body).take(ONE as u64).read_to_end(&mut text)
        } else {
            body.take(ONE as u64).read_to_end(&mut text)
        };
        if read.is_ok() {
            total += text.len();
            out.push((path, String::from_utf8_lossy(&text).into_owned()));
        }
    }
    out
}
