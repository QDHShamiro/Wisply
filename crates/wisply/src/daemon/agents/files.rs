//! Files between the paired phone and this PC. The phone sees the user's own folders (Downloads, Desktop, Documents,
//! Pictures) and the projects, never the whole disk, and nothing hidden or secret. What it sends goes to
//! `Downloads/Wisply` unless it names one of these folders, and never over a file that is there already.

use std::collections::HashSet;
use std::fs::{self, File, OpenOptions};
use std::io::{self, ErrorKind, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, UNIX_EPOCH};

use serde_json::{Value, json};
use wisply_pc::guard::{inside, norm, secret_name};

use super::api::{Api, Reply, fail};

/// One request carries at most this much; longer files come and go in parts.
pub const PART_MAX: usize = 8 * 1024 * 1024;
const FILE_MAX: u64 = 1024 * 1024 * 1024;
const LIST_MAX: usize = 500;
const NAME_MAX: usize = 120;
const TWINS_MAX: usize = 1000;
/// A file whose last part never came is thrown away after this.
const STALE: Duration = Duration::from_secs(24 * 3600);
const OWN: &str = "Wisply";
const RESERVED: [&str; 4] = ["con", "prn", "aux", "nul"];

static STORING: Mutex<()> = Mutex::new(());

pub fn route(api: &Api, method: &str, parts: &[&str], query: &str, body: &[u8]) -> Option<Reply> {
    Some(match (method, parts) {
        ("GET", ["v1", "files"]) => match param(query, "dir") {
            None => Reply::Json(200, json!({"roots": places(api).iter().map(Place::json).collect::<Vec<_>>()})),
            Some(dir) => list(api, &dir),
        },
        ("GET", ["v1", "file"]) => read(api, query),
        ("POST", ["v1", "files"]) => store(api, query, body),
        _ => return None,
    })
}

/// A value of the query, decoded.
pub fn param(query: &str, key: &str) -> Option<String> {
    let raw = query.split('&').filter_map(|kv| kv.split_once('=')).find(|(k, _)| *k == key)?.1;
    let (mut out, mut rest) = (Vec::with_capacity(raw.len()), raw.as_bytes());
    while let Some((&b, tail)) = rest.split_first() {
        let hex = || u8::from_str_radix(std::str::from_utf8(tail.get(..2)?).ok()?, 16).ok();
        match (b, hex()) {
            (b'%', Some(byte)) => {
                out.push(byte);
                rest = &tail[2..];
            }
            _ => {
                out.push(b);
                rest = tail;
            }
        }
    }
    String::from_utf8(out).ok().filter(|v| !v.is_empty())
}

struct Place {
    name: String,
    dir: PathBuf,
    project: bool,
}

impl Place {
    fn json(&self) -> Value {
        json!({"name": self.name, "dir": plain(&self.dir), "project": self.project})
    }
}

fn plain(path: &Path) -> String {
    let text = path.to_string_lossy();
    let text = text
        .strip_prefix(r"\\?\UNC\")
        .map_or_else(|| text.strip_prefix(r"\\?\").unwrap_or(&text).to_string(), |rest| format!(r"\\{rest}"));
    if cfg!(windows) { text.replace('\\', "/") } else { text }
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from)
}

/// What stays closed whatever is asked for: the whole home, the whole disk and the folder Wisply keeps its own data in.
struct Limits {
    home: String,
    wisply: String,
}

impl Limits {
    fn of(api: &Api) -> Limits {
        let real = |dir: PathBuf| norm(&fs::canonicalize(&dir).unwrap_or(dir));
        Limits { home: user_home().map(real).unwrap_or_default(), wisply: real(api.home.clone()) }
    }

    fn root(&self, dir: &Path) -> Option<PathBuf> {
        let dir = fs::canonicalize(dir).ok().filter(|d| d.is_dir())?;
        let key = norm(&dir);
        let whole =
            key.len() < 3 || inside(&self.home, &key) || inside(&self.wisply, &key) || inside(&key, &self.wisply);
        (!whole).then_some(dir)
    }
}

fn own(api: &Api) -> impl Iterator<Item = Place> {
    api.backend.folders().into_iter().map(|(name, dir)| Place { name, dir, project: false })
}

fn projects(api: &Api) -> impl Iterator<Item = Place> {
    api.backend.projects().into_iter().filter_map(|p| {
        Some(Place { name: p["name"].as_str()?.to_string(), dir: PathBuf::from(p["dir"].as_str()?), project: true })
    })
}

fn places(api: &Api) -> Vec<Place> {
    let limits = Limits::of(api);
    let mut seen = HashSet::new();
    own(api)
        .chain(projects(api))
        .filter_map(|p| Some(Place { dir: limits.root(&p.dir)?, ..p }))
        .filter(|p| seen.insert(norm(&p.dir)))
        .collect()
}

pub(super) fn private(name: &str) -> bool {
    let low = name.to_lowercase();
    low.starts_with('.') || secret_name(&low) || ["credentials", "secrets", "id_"].iter().any(|s| low.starts_with(s))
}

#[cfg(windows)]
fn hidden(meta: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    const HIDDEN: u32 = 2;
    meta.file_attributes() & HIDDEN != 0
}

#[cfg(not(windows))]
fn hidden(_: &fs::Metadata) -> bool {
    false
}

/// The real path when the phone may see it. Links are followed first, so none leads out of the folders.
pub(super) fn find(api: &Api, raw: &str) -> Option<PathBuf> {
    let real = fs::canonicalize(raw).ok()?;
    let (path, limits) = (norm(&real), Limits::of(api));
    if inside(&path, &limits.wisply) {
        return None;
    }
    let opens = |p: Place| {
        let Some(root) = limits.root(&p.dir).map(|r| norm(&r)).filter(|r| inside(&path, r)) else { return false };
        !path[root.len()..].split('/').any(|part| !part.is_empty() && private(part))
    };
    // The projects are many folders to look at, so the user's own four come first.
    (own(api).any(opens) || projects(api).any(opens)).then_some(real)
}

fn list(api: &Api, dir: &str) -> Reply {
    let Some(dir) = find(api, dir) else { return fail(403, "not a shared folder") };
    let Ok(entries) = fs::read_dir(&dir) else { return fail(404, "not found") };
    let mut items: Vec<(bool, i64, String, u64)> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = fs::metadata(e.path()).ok().filter(|m| !private(&name) && !hidden(m))?;
            let at = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok());
            Some((!meta.is_dir(), at.map_or(0, |d| d.as_secs() as i64), name, meta.len()))
        })
        .collect();
    // Folders by name, then the newest files.
    items.sort_by_key(|(file, at, name, _)| (*file, if *file { -at } else { 0 }, name.to_lowercase()));
    let more = items.len().saturating_sub(LIST_MAX);
    items.truncate(LIST_MAX);
    let items: Vec<Value> = items
        .iter()
        .map(|(file, at, name, size)| {
            let path = plain(&dir.join(name));
            json!({"name": name, "path": path, "dir": !file, "size": if *file { *size } else { 0 }, "at": at})
        })
        .collect();
    let up = dir.parent().map(plain).filter(|up| find(api, up).is_some());
    Reply::Json(200, json!({"dir": plain(&dir), "up": up, "items": items, "more": more}))
}

fn read(api: &Api, query: &str) -> Reply {
    let Some(path) = param(query, "path").and_then(|p| find(api, &p)) else { return fail(403, "not a shared file") };
    let number = |key: &str| param(query, key).and_then(|v| v.parse::<u64>().ok());
    let max = number("max").unwrap_or(PART_MAX as u64).clamp(1, PART_MAX as u64);
    let part = || -> io::Result<(Vec<u8>, u64)> {
        let mut file = File::open(&path)?;
        let size = file.metadata()?.len();
        file.seek(SeekFrom::Start(number("from").unwrap_or(0)))?;
        let mut data = Vec::new();
        file.take(max).read_to_end(&mut data)?;
        Ok((data, size))
    };
    match part() {
        Ok((data, size)) if path.is_file() => Reply::Bytes(data, size),
        _ => fail(404, "not found"),
    }
}

/// The name without anything a disk or a shell could trip over.
fn clean(name: &str) -> String {
    let last = name.rsplit(['/', '\\']).next().unwrap_or("");
    let kept: String = last.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    let kept = kept.trim_start_matches(['.', ' ']).trim_end_matches(['.', ' ']);
    let (stem, ext) = split(kept);
    let ext: String = ext.chars().take(20).collect();
    let stem: String = stem.chars().take(NAME_MAX - ext.chars().count()).collect();
    let low = stem.to_lowercase();
    let port = low.len() == 4 && (low.starts_with("com") || low.starts_with("lpt"));
    match stem.trim() {
        "" => format!("file{ext}"),
        stem if port || RESERVED.contains(&low.as_str()) => format!("_{stem}{ext}"),
        stem => format!("{stem}{ext}"),
    }
}

fn split(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => name.split_at(i),
        _ => (name, ""),
    }
}

fn broken(e: &io::Error) -> Reply {
    if e.kind() == ErrorKind::StorageFull { fail(507, "the disk is full") } else { fail(500, "could not save") }
}

fn store(api: &Api, query: &str, body: &[u8]) -> Reply {
    let id = param(query, "id").filter(|i| (8..=40).contains(&i.len()) && i.bytes().all(|b| b.is_ascii_alphanumeric()));
    let offset = param(query, "offset").and_then(|v| v.parse::<u64>().ok());
    let (Some(id), Some(offset)) = (id, offset) else { return fail(400, "id and offset needed") };
    let _one = STORING.lock().unwrap_or_else(PoisonError::into_inner);
    let parts = parts_dir(&api.home);
    if let Err(e) = fs::create_dir_all(&parts) {
        return broken(&e);
    }
    if offset == 0 {
        tidy(&parts);
    }
    let part = parts.join(format!("{id}.part"));
    let have = fs::metadata(&part).map_or(0, |m| m.len());
    if have != offset {
        return Reply::Json(409, json!({"error": "wrong offset", "at": have}));
    }
    if have + body.len() as u64 > FILE_MAX {
        let _ = fs::remove_file(&part);
        return fail(413, "files up to 1 GB");
    }
    let add = || -> io::Result<()> {
        let mut file = OpenOptions::new().create(true).append(true).open(&part)?;
        file.write_all(body).inspect_err(|_| {
            let _ = file.set_len(have);
        })
    };
    if let Err(e) = add() {
        return broken(&e);
    }
    if param(query, "end").as_deref() != Some("1") {
        return Reply::Json(200, json!({"at": have + body.len() as u64}));
    }
    let Some(dir) = target(api, param(query, "dir").as_deref()) else { return fail(403, "not a shared folder") };
    match place(&part, &dir, &clean(&param(query, "name").unwrap_or_default())) {
        Ok(path) => {
            api.backend.received(&path);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            Reply::Json(200, json!({"name": name, "path": plain(&path), "dir": plain(&dir)}))
        }
        Err(e) => broken(&e),
    }
}

pub fn parts_dir(home: &Path) -> PathBuf {
    home.join("agents").join("uploads")
}

fn tidy(parts: &Path) {
    for e in fs::read_dir(parts).into_iter().flatten().flatten() {
        let old =
            e.metadata().and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > STALE);
        if old {
            let _ = fs::remove_file(e.path()).or_else(|_| fs::remove_dir_all(e.path()));
        }
    }
}

fn target(api: &Api, dir: Option<&str>) -> Option<PathBuf> {
    if let Some(dir) = dir {
        return find(api, dir).filter(|d| d.is_dir());
    }
    let limits = Limits::of(api);
    let own = own(api).find_map(|p| limits.root(&p.dir))?.join(OWN);
    fs::create_dir_all(&own).ok()?;
    Some(own)
}

/// Moves the finished file to its place. The empty file that is made first keeps the name free of a race.
fn place(part: &Path, dir: &Path, name: &str) -> io::Result<PathBuf> {
    let (stem, ext) = split(name);
    for n in 1..=TWINS_MAX {
        let path = dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") });
        match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
        let moved = fs::rename(part, &path).or_else(|_| fs::copy(part, &path).map(drop));
        let _ = fs::remove_file(if moved.is_ok() { part } else { &path });
        return moved.map(|()| path);
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Downloads first: what the phone sends goes there.
pub fn user_folders() -> Vec<(String, PathBuf)> {
    ["Downloads", "Desktop", "Documents", "Pictures"]
        .iter()
        .filter_map(|name| Some((name.to_string(), known(name)?)))
        .collect()
}

#[cfg(windows)]
fn known(name: &str) -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{
        FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, KF_FLAG_DEFAULT,
        SHGetKnownFolderPath,
    };
    let id = match name {
        "Downloads" => &FOLDERID_Downloads,
        "Desktop" => &FOLDERID_Desktop,
        "Documents" => &FOLDERID_Documents,
        _ => &FOLDERID_Pictures,
    };
    unsafe {
        let raw = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let path = raw.to_string().ok();
        CoTaskMemFree(Some(raw.0 as *const _));
        path.map(PathBuf::from)
    }
}

#[cfg(not(windows))]
fn known(name: &str) -> Option<PathBuf> {
    let home = user_home()?;
    let key = match name {
        "Downloads" => "XDG_DOWNLOAD_DIR=",
        "Desktop" => "XDG_DESKTOP_DIR=",
        "Documents" => "XDG_DOCUMENTS_DIR=",
        _ => "XDG_PICTURES_DIR=",
    };
    let named = fs::read_to_string(home.join(".config").join("user-dirs.dirs")).unwrap_or_default();
    let dir = named.lines().find_map(|l| l.trim().strip_prefix(key)).map(|v| v.trim_matches('"').to_string());
    Some(match dir {
        Some(dir) => match dir.strip_prefix("$HOME") {
            Some(rest) => home.join(rest.trim_start_matches('/')),
            None => PathBuf::from(dir),
        },
        None => home.join(name),
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::super::api::fake::Fake;
    use super::super::auth::Auth;
    use super::*;

    struct Pc {
        api: Api,
        root: PathBuf,
        down: PathBuf,
    }

    fn pc(tag: &str) -> Pc {
        let root = std::env::temp_dir().join(format!("wisply-files-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (home, down) = (root.join("home"), root.join("Downloads"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(down.join("sub")).unwrap();
        let fake = Fake { folders: vec![("Downloads".into(), down.clone())], ..Fake::default() };
        let api = Api { home: home.clone(), auth: Auth::new(&home), backend: Box::new(Arc::new(fake)) };
        Pc { api, root, down }
    }

    impl Pc {
        fn go(&self, method: &str, path: &str, query: &str, body: &[u8]) -> (u16, Value) {
            match route(&self.api, method, &["v1", path], query, body).unwrap() {
                Reply::Json(code, v) => (code, v),
                Reply::Bytes(data, size) => (200, json!([String::from_utf8(data).unwrap(), size])),
                _ => panic!("{path}"),
            }
        }

        fn open(&self, path: &Path) -> (u16, Value) {
            self.go("GET", "file", &format!("path={}", path.display().to_string().replace(' ', "%20")), b"")
        }
    }

    impl Drop for Pc {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }

    #[test]
    fn a_query_is_decoded_and_a_broken_one_does_no_harm() {
        assert_eq!(param("a=1&name=Mein%20Clip%20%C3%BC.mp4", "name").as_deref(), Some("Mein Clip ü.mp4"));
        assert_eq!(param("name=100%", "name").as_deref(), Some("100%"));
        assert_eq!(param("name=%zz", "name").as_deref(), Some("%zz"));
        assert_eq!(param("name=%2", "name").as_deref(), Some("%2"));
        assert_eq!(param("name=", "name"), None);
        assert_eq!(param("name=%ff", "name"), None);
    }

    #[test]
    fn only_shared_folders_open_and_secrets_are_not_even_listed() {
        let pc = pc("list");
        for name in ["a.txt", ".env", "server.key", "credentials - Kopie.txt", "id_rsa"] {
            fs::write(pc.down.join(name), name).unwrap();
        }
        fs::create_dir_all(pc.down.join(".git")).unwrap();
        fs::write(pc.down.join(".git").join("config"), "x").unwrap();
        fs::write(pc.root.join("outside.txt"), "x").unwrap();
        let (_, roots) = pc.go("GET", "files", "", b"");
        assert_eq!((&roots["roots"][0]["name"], &roots["roots"][1]), (&json!("Downloads"), &Value::Null));
        let dir = roots["roots"][0]["dir"].as_str().unwrap().to_string();
        let (code, all) = pc.go("GET", "files", &format!("dir={dir}"), b"");
        let names: Vec<&str> = all["items"].as_array().unwrap().iter().map(|i| i["name"].as_str().unwrap()).collect();
        assert_eq!((code, names), (200, vec!["sub", "a.txt"]));
        assert_eq!(all["up"], Value::Null);
        let (_, sub) = pc.go("GET", "files", &format!("dir={dir}/sub"), b"");
        assert_eq!(sub["up"], json!(dir));
        assert_eq!(pc.open(&pc.down.join("a.txt")), (200, json!(["a.txt", 5])));
        for bad in [
            pc.down.join(".env"),
            pc.down.join("server.key"),
            pc.down.join(".git").join("config"),
            pc.down.join("..").join("outside.txt"),
            pc.root.join("outside.txt"),
            pc.root.clone(),
            pc.down.join("missing"),
        ] {
            assert_eq!(pc.open(&bad).0, 403, "{}", bad.display());
        }
        assert_eq!(pc.open(&pc.down.join("sub")).0, 404);
    }

    #[test]
    fn a_project_opens_wherever_it_lies_but_not_what_is_secret_in_it() {
        let mut pc = pc("project");
        let project = pc.down.join(".tools").join("shop");
        fs::create_dir_all(project.join(".git")).unwrap();
        for file in [project.join("a.txt"), project.join(".env"), pc.down.join(".tools").join("b.txt")] {
            fs::write(file, "x").unwrap();
        }
        assert_eq!(pc.open(&project.join("a.txt")).0, 403);
        let folders = vec![("Downloads".to_string(), pc.down.clone())];
        let fake = Fake { folders, project: Some(project.clone()), ..Fake::default() };
        pc.api.backend = Box::new(Arc::new(fake));
        assert_eq!(pc.open(&project.join("a.txt")), (200, json!(["x", 1])));
        for closed in [project.join(".env"), project.join(".git"), pc.down.join(".tools").join("b.txt")] {
            assert_eq!(pc.open(&closed).0, 403, "{}", closed.display());
        }
    }

    #[test]
    fn a_long_file_is_read_in_parts() {
        let pc = pc("parts");
        let file = pc.down.join("long name.txt");
        fs::write(&file, "0123456789").unwrap();
        let at = |rest: &str| {
            let path = file.display().to_string().replace(' ', "%20");
            pc.go("GET", "file", &format!("path={path}&{rest}"), b"").1
        };
        assert_eq!(at("from=0&max=4"), json!(["0123", 10]));
        assert_eq!(at("from=8&max=4"), json!(["89", 10]));
        assert_eq!(at("from=99"), json!(["", 10]));
    }

    #[test]
    fn a_file_arrives_in_parts_and_never_replaces_another() {
        let pc = pc("store");
        let send =
            |id: &str, rest: &str, body: &str| pc.go("POST", "files", &format!("id={id}&{rest}"), body.as_bytes());
        assert_eq!(send("aaaa1111", "name=p.txt&offset=0", "one "), (200, json!({"at": 4})));
        let (code, v) = send("aaaa1111", "name=p.txt&offset=0", "one ");
        assert_eq!((code, &v["at"]), (409, &json!(4)));
        let (code, v) = send("aaaa1111", "name=p.txt&offset=4&end=1", "two");
        assert_eq!((code, &v["name"]), (200, &json!("p.txt")));
        assert_eq!(fs::read_to_string(pc.down.join("Wisply").join("p.txt")).unwrap(), "one two");
        let (_, v) = send("bbbb2222", "name=..%5C..%2Fp.txt&offset=0&end=1", "new");
        assert_eq!(v["name"], "p (2).txt");
        assert_eq!(fs::read_to_string(pc.down.join("Wisply").join("p.txt")).unwrap(), "one two");
        let sub = format!("name=q.txt&offset=0&end=1&dir={}", plain(&pc.down.join("sub")));
        assert_eq!(send("cccc3333", &sub, "x").0, 200);
        assert!(pc.down.join("sub").join("q.txt").is_file());
        let out = format!("name=q.txt&offset=0&end=1&dir={}", plain(&pc.root));
        assert_eq!(send("dddd4444", &out, "x").0, 403);
        assert_eq!(send("../x", "name=q&offset=0", "x").0, 400);
        assert_eq!(send("eeee5555", "name=q", "x").0, 400);
    }

    #[test]
    fn names_from_the_phone_are_made_safe() {
        for (raw, want) in [
            ("photo.jpg", "photo.jpg"),
            ("../../evil.sh", "evil.sh"),
            ("C:\\x\\y.txt", "y.txt"),
            ("a<b>:c?.txt", "a_b__c_.txt"),
            (".htaccess", "htaccess"),
            ("", "file"),
            ("nul.txt", "_nul.txt"),
            ("COM1", "_COM1"),
            ("ends. ", "ends"),
        ] {
            assert_eq!(clean(raw), want, "{raw}");
        }
        assert!(clean(&format!("{}.jpeg", "x".repeat(400))).ends_with("x.jpeg"));
    }

    #[test]
    fn the_whole_home_folder_and_wisplys_own_are_never_shared() {
        let mut pc = pc("roots");
        let mut folders = vec![("Home".to_string(), user_home().unwrap()), ("Wisply".into(), pc.api.home.clone())];
        folders.push(("Above".into(), pc.root.clone()));
        folders.push(("Down".into(), pc.down.clone()));
        folders.push(("Twin".into(), pc.down.join("sub").join("..")));
        pc.api.backend = Box::new(Arc::new(Fake { folders, ..Fake::default() }));
        let names: Vec<String> = places(&pc.api).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["Down"]);
    }
}
