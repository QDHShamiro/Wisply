//! Which version of a library the project uses, and where its files already are on this PC.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

/// A project's files are looked for this many folders up, and never above the folder with `.git`.
const UP: usize = 8;
const MANIFEST: &str = "Cargo.toml";

static POM_DEP: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<dependency>(.*?)</dependency>"));
static POM_REPO: LazyLock<Regex> = LazyLock::new(|| re(r"(?s)<repository>.*?<url>\s*(https?://[^<\s]+)\s*</url>"));
static GRADLE_DEP: LazyLock<Regex> = LazyLock::new(|| re(r#"["']([\w.-]+):([\w.-]+):([^"':@\s]+)["':@]"#));
static GRADLE_REPO: LazyLock<Regex> =
    LazyLock::new(|| re(r#"(?:\burl\b|\bmaven\b)[^"'\n]{0,30}["'](https?://[^"'\s]+)["']"#));
static PIN: LazyLock<Regex> = LazyLock::new(|| re(r"^[\^~=v><\s]*(\d[\w.+-]*)$"));

/// The folder cargo unpacks a crate into: name and version.
static CRATE_DIR: LazyLock<Regex> = LazyLock::new(|| re(r"^(.+?)-(\d+\.\d+\.\d+.*)$"));

fn re(p: &str) -> Regex {
    Regex::new(p).expect("pattern")
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Npm,
    Cargo,
    Pip,
    Maven,
    Go,
}

pub const KINDS: &[(&str, Kind)] =
    &[("npm", Kind::Npm), ("pip", Kind::Pip), ("cargo", Kind::Cargo), ("maven", Kind::Maven), ("go", Kind::Go)];

impl Kind {
    pub fn word(self) -> &'static str {
        KINDS.iter().find(|(_, k)| *k == self).map_or("", |(w, _)| w)
    }

    pub fn named(word: &str) -> Option<Kind> {
        let word = match word {
            "node" | "js" | "ts" | "javascript" | "typescript" => "npm",
            "python" | "py" | "pypi" => "pip",
            "rust" | "crates" | "crate" => "cargo",
            "java" | "kotlin" | "gradle" => "maven",
            "golang" => "go",
            w => w,
        };
        KINDS.iter().find(|(w, _)| *w == word).map(|(_, k)| *k)
    }
}

#[derive(Clone, Debug)]
pub struct Lib {
    pub kind: Kind,
    /// As its registry knows it; `group:artifact` for Maven, the module path for Go.
    pub name: String,
    pub version: Option<String>,
    /// The file that named the version.
    pub from: String,
    /// Folders and archives with its files on this PC.
    pub at: Vec<PathBuf>,
    /// The project's own Maven repositories.
    pub repos: Vec<String>,
}

impl Lib {
    /// Cargo.toml names the oldest version that will do, a person the one they mean.
    pub fn wide(&self) -> bool {
        self.from == MANIFEST
    }
}

/// Where the package tools keep what they downloaded.
pub struct Stores {
    pub cargo: PathBuf,
    pub maven: Vec<PathBuf>,
    pub gradle: Vec<PathBuf>,
    pub go: PathBuf,
    pub python: Vec<PathBuf>,
}

impl Stores {
    pub fn of(home: &Path) -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let mut maven: Vec<PathBuf> = [Some(home.join(".m2")), var("MAVEN_HOME").map(|m| m.join("conf"))]
            .into_iter()
            .flatten()
            .filter_map(|dir| local_repository(&fs::read_to_string(dir.join("settings.xml")).ok()?))
            .collect();
        maven.push(home.join(".m2").join("repository"));
        Self {
            cargo: var("CARGO_HOME").unwrap_or_else(|| home.join(".cargo")),
            maven,
            gradle: [var("GRADLE_USER_HOME"), Some(home.join(".gradle"))].into_iter().flatten().collect(),
            go: var("GOMODCACHE")
                .unwrap_or_else(|| var("GOPATH").unwrap_or_else(|| home.join("go")).join("pkg").join("mod")),
            python: pythons(home),
        }
    }
}

fn local_repository(settings: &str) -> Option<PathBuf> {
    let inner = settings.split_once("<localRepository>")?.1.split_once("</localRepository>")?.0.trim();
    (!inner.is_empty() && !inner.contains("${")).then(|| PathBuf::from(inner))
}

/// The package folders of the Python installations outside a project.
fn pythons(home: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let local = home.join("AppData").join("Local").join("Programs").join("Python");
    for (dir, tail) in [
        (local, "Lib/site-packages"),
        (home.join(".local").join("lib"), "site-packages"),
        (PathBuf::from("/usr/lib"), "dist-packages"),
        (PathBuf::from("/usr/local/lib"), "site-packages"),
        (PathBuf::from("/opt/homebrew/lib"), "site-packages"),
    ] {
        let mut found: Vec<PathBuf> = names(&dir)
            .into_iter()
            .filter(|n| n.to_lowercase().starts_with("python"))
            .map(|n| dir.join(n).join(tail))
            .filter(|p| p.is_dir())
            .collect();
        found.sort_by(|a, b| newer(&b.to_string_lossy(), &a.to_string_lossy()));
        out.extend(found);
    }
    out
}

fn names(dir: &Path) -> Vec<String> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()
}

fn numbers(v: &str) -> Vec<u64> {
    v.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
}

/// Orders versions by their numbers, a pre-release before its release.
pub fn newer(a: &str, b: &str) -> std::cmp::Ordering {
    let parse = |v: &str| (numbers(v), !early(v));
    let ((a, a_done), (b, b_done)) = (parse(a), parse(b));
    let base = |v: &[u64]| [v.first().copied(), v.get(1).copied(), v.get(2).copied()].map(|n| n.unwrap_or(0));
    base(&a).cmp(&base(&b)).then(a_done.cmp(&b_done)).then(a.cmp(&b))
}

/// Is this a version before a release?
pub fn early(v: &str) -> bool {
    let low = v.to_lowercase();
    ["alpha", "beta", "rc", "dev", "pre", "canary", "next", "snapshot", "nightly", "-m"].iter().any(|w| low.contains(w))
}

/// `2.12` means some 2.12.x, only `2.12.1` is one release.
pub fn short(v: &str) -> bool {
    v.split(['-', '+']).next().is_some_and(|v| v.split('.').count() < 3)
}

/// Does this version answer for the wanted one? `2.12` stands for every 2.12.x, `wide` also for the later ones that
/// cargo takes for it.
pub fn fits(have: &str, want: &str, wide: bool) -> bool {
    if have.strip_prefix(want).is_some_and(|rest| rest.is_empty() || rest.starts_with(['.', '+'])) {
        return true;
    }
    let (h, w) = (numbers(have), numbers(want));
    let lead = w.iter().position(|n| *n > 0).unwrap_or(w.len().saturating_sub(1));
    wide && !early(have) && h.len() > lead && w.len() > lead && h[..=lead] == w[..=lead] && newer(have, want).is_ge()
}

/// The newest of these versions, or the newest that fits; one before a release only when there is no other.
pub fn best(all: &[String], want: Option<&str>, wide: bool) -> Option<String> {
    let fit = || all.iter().filter(move |v| want.is_none_or(|w| fits(v, w, wide)));
    fit().filter(|v| !early(v)).max_by(|a, b| newer(a, b)).or_else(|| fit().max_by(|a, b| newer(a, b))).cloned()
}

/// `name@version`, where a scoped npm name keeps its first `@`.
pub fn split_version(word: &str) -> (&str, Option<&str>) {
    match word.rfind('@') {
        Some(i) if i > 0 && i + 1 < word.len() => (&word[..i], Some(&word[i + 1..])),
        _ => (word.trim_end_matches('@'), None),
    }
}

/// Looks for a library in one folder of a project.
type Look = fn(&Path, &str, &Stores) -> Option<Lib>;

/// The library as the project around `cwd` uses it, nearest folder first.
pub fn in_project(cwd: &Path, name: &str, only: Option<Kind>, stores: &Stores) -> Option<Lib> {
    let looks: &[(Kind, Look)] =
        &[(Kind::Npm, npm), (Kind::Cargo, cargo), (Kind::Maven, maven), (Kind::Pip, pip), (Kind::Go, go)];
    for dir in cwd.ancestors().take(UP) {
        for (kind, look) in looks {
            if only.is_none_or(|k| k == *kind)
                && let Some(lib) = look(dir, name, stores)
            {
                return Some(lib);
            }
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

/// Without a project that names it: what kind of project is this?
pub fn project_kind(cwd: &Path) -> Option<Kind> {
    const MARKS: &[(&str, Kind)] = &[
        ("package.json", Kind::Npm),
        ("Cargo.toml", Kind::Cargo),
        ("pom.xml", Kind::Maven),
        ("build.gradle", Kind::Maven),
        ("build.gradle.kts", Kind::Maven),
        ("pyproject.toml", Kind::Pip),
        ("requirements.txt", Kind::Pip),
        ("go.mod", Kind::Go),
    ];
    for dir in cwd.ancestors().take(UP) {
        if let Some((_, kind)) = MARKS.iter().find(|(f, _)| dir.join(f).is_file()) {
            return Some(*kind);
        }
        if dir.join(".git").exists() {
            break;
        }
    }
    None
}

fn lib(kind: Kind, name: &str, version: Option<String>, from: &str, at: Vec<PathBuf>) -> Lib {
    Lib { kind, name: name.into(), version, from: from.into(), at, repos: Vec::new() }
}

/// A version that stands for one release, not for a range.
fn pinned(text: &str) -> Option<String> {
    PIN.captures(text.trim()).map(|c| c[1].to_string())
}

/// `../x` and the like never leave the folder they are looked up in.
fn plain(name: &str) -> bool {
    !name.is_empty() && !name.split(['/', '\\']).any(|s| s.is_empty() || s == "." || s == "..") && !name.contains(':')
}

fn npm(dir: &Path, name: &str, _: &Stores) -> Option<Lib> {
    if !plain(name) {
        return None;
    }
    let modules = dir.join("node_modules");
    let json = |p: PathBuf| serde_json::from_str::<Value>(&fs::read_to_string(p).ok()?).ok();
    let folder = modules.join(name);
    if let Some(v) = json(folder.join("package.json")) {
        let mut at = vec![folder];
        let types = modules.join("@types").join(name.trim_start_matches('@').replace('/', "__"));
        if types.is_dir() {
            at.push(types);
        }
        return Some(lib(Kind::Npm, name, v["version"].as_str().map(String::from), "node_modules", at));
    }
    let package = json(dir.join("package.json"))?;
    ["dependencies", "devDependencies", "peerDependencies", "optionalDependencies"]
        .iter()
        .find_map(|k| package[*k][name].as_str())
        .map(|v| lib(Kind::Npm, name, pinned(v), "package.json", Vec::new()))
}

/// Cargo and pip take `-`, `_` and `.` for the same.
pub fn same(a: &str, b: &str) -> bool {
    let flat = |s: &str| s.to_lowercase().replace(['_', '.'], "-");
    flat(a) == flat(b)
}

/// A crate cargo has unpacked on this PC, the newest that fits.
pub fn unpacked(stores: &Stores, name: &str, want: Option<&str>, wide: bool, from: &str) -> Option<Lib> {
    let src = stores.cargo.join("registry").join("src");
    let mut there: Vec<(String, String, PathBuf)> = Vec::new();
    for index in names(&src).into_iter().map(|r| src.join(r)) {
        there.extend(names(&index).into_iter().filter_map(|folder| {
            let c = CRATE_DIR.captures(&folder).filter(|c| same(&c[1], name))?;
            Some((c[1].to_string(), c[2].to_string(), index.join(&folder)))
        }));
    }
    let versions: Vec<String> = there.iter().map(|t| t.1.clone()).collect();
    let version = best(&versions, want, wide)?;
    let (real, version, at) = there.into_iter().find(|t| t.1 == version)?;
    Some(lib(Kind::Cargo, &real, Some(version), from, vec![at]))
}

/// The version a project without a lock file asks for in its Cargo.toml.
fn required(dir: &Path, name: &str, stores: &Stores) -> Option<Lib> {
    // The lock file of the workspace knows it better.
    if dir.ancestors().skip(1).take(UP).any(|d| d.join("Cargo.lock").is_file()) {
        return None;
    }
    let doc: toml::Value = fs::read_to_string(dir.join(MANIFEST)).ok()?.parse().ok()?;
    let tables = ["dependencies", "dev-dependencies", "build-dependencies"]
        .iter()
        .filter_map(|t| doc.get(t))
        .chain(doc.get("workspace").and_then(|w| w.get("dependencies")));
    let (real, want) = tables.filter_map(toml::Value::as_table).flatten().find_map(|(key, v)| {
        let real = v.get("package").and_then(toml::Value::as_str).unwrap_or(key);
        let version = v.as_str().or_else(|| v.get("version")?.as_str())?;
        (same(key, name) || same(real, name)).then(|| (real.to_string(), version.trim()))
    })?;
    let (wide, want) = (!want.starts_with('='), pinned(want));
    unpacked(stores, &real, want.as_deref(), wide, MANIFEST)
        .or_else(|| Some(lib(Kind::Cargo, &real, want, MANIFEST, Vec::new())))
}

fn cargo(dir: &Path, name: &str, stores: &Stores) -> Option<Lib> {
    let Ok(lock) = fs::read_to_string(dir.join("Cargo.lock")) else { return required(dir, name, stores) };
    let (real, version) = locked(&lock, name, true)?;
    let folder = format!("{real}-{version}");
    let src = stores.cargo.join("registry").join("src");
    let at = names(&src).into_iter().map(|r| src.join(r).join(&folder)).find(|p| p.is_dir());
    Some(lib(Kind::Cargo, &real, Some(version), "Cargo.lock", at.into_iter().collect()))
}

/// The newest version of a package in a lock file. Cargo gives the crates of the project itself no `source`:
/// with `sourced` those do not count.
fn locked(lock: &str, name: &str, sourced: bool) -> Option<(String, String)> {
    let value = |block: &str, key: &str| {
        block.lines().find_map(|l| Some(l.strip_prefix(key)?.strip_prefix(" = \"")?.trim_end_matches('"').to_string()))
    };
    lock.split("[[package]]")
        .skip(1)
        .filter(|b| !sourced || b.contains("\nsource = "))
        .filter_map(|b| Some((value(b, "name").filter(|n| same(n, name))?, value(b, "version")?)))
        .max_by(|a, b| newer(&a.1, &b.1))
}

fn pip(dir: &Path, name: &str, _: &Stores) -> Option<Lib> {
    for env in [".venv", "venv", "env"] {
        let root = dir.join(env);
        let mut sites = vec![root.join("Lib").join("site-packages")];
        let unix = root.join("lib");
        sites.extend(names(&unix).into_iter().map(|n| unix.join(n).join("site-packages")));
        if let Some(found) = sites.iter().find_map(|s| in_site(s, name, env)) {
            return Some(found);
        }
    }
    for file in ["uv.lock", "poetry.lock"] {
        let lock = fs::read_to_string(dir.join(file)).unwrap_or_default();
        if let Some((real, version)) = locked(&lock, name, false) {
            return Some(lib(Kind::Pip, &real, Some(version), file, Vec::new()));
        }
    }
    let wanted = |line: &str| {
        let line = line.split(['#', ';']).next().unwrap_or("").trim().trim_matches([' ', ',', '"', '\'']);
        let end = line.find(|c: char| !(c.is_alphanumeric() || "-_.".contains(c))).unwrap_or(line.len());
        let (found, rest) = line.split_at(end);
        same(found, name).then(|| {
            let rest = rest.trim_start();
            let rest = if rest.starts_with('[') { rest.split_once(']').map_or("", |r| r.1) } else { rest };
            rest.trim().strip_prefix("==").and_then(pinned)
        })
    };
    for file in ["requirements.txt", "requirements-dev.txt", "pyproject.toml"] {
        let text = fs::read_to_string(dir.join(file)).unwrap_or_default();
        if let Some(version) = text.lines().find_map(wanted) {
            return Some(lib(Kind::Pip, name, version, file, Vec::new()));
        }
    }
    None
}

/// A package in one site-packages folder, with the folders it brought.
pub fn in_site(site: &Path, name: &str, from: &str) -> Option<Lib> {
    let info = names(site).into_iter().find(|n| {
        n.strip_suffix(".dist-info").and_then(|n| n.rsplit_once('-')).is_some_and(|(found, _)| same(found, name))
    })?;
    let (real, version) = info.strip_suffix(".dist-info")?.rsplit_once('-')?;
    let record = fs::read_to_string(site.join(&info).join("RECORD")).unwrap_or_default();
    let mut at = vec![site.join(&info)];
    for line in record.lines() {
        let path = line.split(',').next().unwrap_or("");
        let top = path.split('/').next().unwrap_or("");
        if !path.ends_with(".py") && !path.ends_with(".pyi") || top == ".." || top.contains(".dist-info") {
            continue;
        }
        let top = site.join(top);
        if !at.contains(&top) {
            at.push(top);
        }
    }
    Some(lib(Kind::Pip, real, Some(version.to_string()), from, at))
}

fn maven(dir: &Path, name: &str, stores: &Stores) -> Option<Lib> {
    let read = |f: &str| fs::read_to_string(dir.join(f)).unwrap_or_default();
    let pom = read("pom.xml");
    let gradle = ["build.gradle.kts", "build.gradle"].iter().map(|f| read(f)).collect::<Vec<_>>().join("\n");
    let settings = ["settings.gradle.kts", "settings.gradle"].iter().map(|f| read(f)).collect::<Vec<_>>().join("\n");
    let found = in_pom(&pom, name)
        .map(|f| (f, "pom.xml"))
        .or_else(|| in_gradle(&gradle, name).map(|f| (f, "build.gradle")))
        .or_else(|| in_catalog(&read("gradle/libs.versions.toml"), name).map(|f| (f, "libs.versions.toml")))?;
    let ((group, artifact, version), from) = found;
    let mut out = lib(Kind::Maven, &format!("{group}:{artifact}"), version, from, Vec::new());
    out.repos.extend(POM_REPO.captures_iter(&pom).map(|c| c[1].to_string()));
    for text in [&gradle, &settings] {
        out.repos.extend(GRADLE_REPO.captures_iter(text).map(|c| c[1].to_string()));
    }
    if let Some(v) = &out.version {
        out.at = sources_jar(&group, &artifact, v, stores).into_iter().collect();
    }
    Some(out)
}

type Named = (String, String, Option<String>);

/// `luckperms` finds `net.luckperms:api`: the whole name first, then a part of it.
fn best_named(all: Vec<Named>, name: &str) -> Option<Named> {
    let low = name.to_lowercase();
    let rank = |(g, a, _): &Named| {
        let (g, a) = (g.to_lowercase(), a.to_lowercase());
        if a == low || format!("{g}:{a}") == low {
            0
        } else if a.starts_with(&low) {
            1
        } else if g.rsplit('.').next() == Some(low.as_str()) {
            2
        } else if a.contains(&low) {
            3
        } else {
            9
        }
    };
    all.into_iter().filter(|n| rank(n) < 9).min_by_key(rank)
}

fn in_pom(pom: &str, name: &str) -> Option<Named> {
    let tag = |block: &str, t: &str| {
        let (open, close) = (format!("<{t}>"), format!("</{t}>"));
        Some(block.split_once(&open)?.1.split_once(&close)?.0.trim().to_string())
    };
    let resolve = |v: String| match v.strip_prefix("${").and_then(|v| v.strip_suffix('}')) {
        Some("project.version") => tag(pom, "version"),
        Some(key) => tag(pom, key),
        None => Some(v),
    };
    let all = POM_DEP
        .captures_iter(pom)
        .filter_map(|c| {
            let version = tag(&c[1], "version").and_then(resolve).filter(|v| !v.contains("${"));
            Some((tag(&c[1], "groupId")?, tag(&c[1], "artifactId")?, version))
        })
        .collect();
    best_named(all, name)
}

fn in_gradle(text: &str, name: &str) -> Option<Named> {
    let all = GRADLE_DEP
        .captures_iter(text)
        .map(|c| (c[1].to_string(), c[2].to_string(), Some(c[3].to_string()).filter(|v| !v.contains(['$', '+', '[']))))
        .collect();
    best_named(all, name)
}

fn in_catalog(text: &str, name: &str) -> Option<Named> {
    let all: toml::Value = toml::from_str(text).ok()?;
    let str_of = |v: &toml::Value, k: &str| v.get(k).and_then(toml::Value::as_str).map(String::from);
    let libs = all.get("libraries")?.as_table()?;
    let list = libs
        .values()
        .filter_map(|l| {
            if let Some(line) = l.as_str() {
                let mut it = line.splitn(3, ':').map(String::from);
                return Some((it.next()?, it.next()?, it.next()));
            }
            let (group, artifact) = match str_of(l, "module") {
                Some(m) => m.split_once(':').map(|(g, a)| (g.to_string(), a.to_string()))?,
                None => (str_of(l, "group")?, str_of(l, "name")?),
            };
            let version = str_of(l, "version").or_else(|| {
                let key = l.get("version")?.get("ref")?.as_str()?;
                all.get("versions")?.get(key)?.as_str().map(String::from)
            });
            Some((group, artifact, version))
        })
        .collect();
    best_named(list, name)
}

fn sources_jar(group: &str, artifact: &str, version: &str, stores: &Stores) -> Option<PathBuf> {
    let jar = |n: &String| n.starts_with(artifact) && n.ends_with("-sources.jar");
    let in_maven = stores.maven.iter().find_map(|repo| {
        let dir = group.split('.').fold(repo.clone(), |p, s| p.join(s)).join(artifact).join(version);
        names(&dir).into_iter().filter(jar).max().map(|n| dir.join(n))
    });
    in_maven.or_else(|| {
        stores.gradle.iter().find_map(|home| {
            let dir = home.join("caches/modules-2/files-2.1").join(group).join(artifact).join(version);
            names(&dir).into_iter().find_map(|hash| {
                let dir = dir.join(hash);
                names(&dir).into_iter().find(jar).map(|n| dir.join(n))
            })
        })
    })
}

fn go(dir: &Path, name: &str, stores: &Stores) -> Option<Lib> {
    let text = fs::read_to_string(dir.join("go.mod")).ok()?;
    let (path, version) = text.lines().find_map(|l| {
        let l = l.trim().trim_start_matches("require ").trim();
        let (path, version) = l.split_once(' ')?;
        let version = version.split_whitespace().next()?;
        (version.starts_with('v') && go_named(path, name)).then(|| (path.to_string(), version.to_string()))
    })?;
    let folder = stores.go.join(format!("{}@{version}", go_escape(&path)));
    let at = folder.is_dir().then_some(folder).into_iter().collect();
    Some(lib(Kind::Go, &path, Some(version), "go.mod", at))
}

/// `gin` is `github.com/gin-gonic/gin`, `chi` is `github.com/go-chi/chi/v5`.
fn go_named(path: &str, name: &str) -> bool {
    let bare = match path.rsplit_once("/v") {
        Some((p, n)) if !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => p,
        _ => path,
    };
    path == name || bare == name || bare.rsplit('/').next() == Some(name)
}

/// Go writes capital letters in paths as `!` and the small letter.
pub fn go_escape(path: &str) -> String {
    path.chars().fold(String::new(), |mut out, c| {
        if c.is_ascii_uppercase() {
            out.push('!');
        }
        out.push(c.to_ascii_lowercase());
        out
    })
}
