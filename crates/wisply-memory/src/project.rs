use std::collections::HashMap;
use std::env;
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex, RwLock};

use super::family;

const BUILD_FILES: &[&str] = &[
    "pom.xml",
    "build.gradle",
    "build.gradle.kts",
    "Cargo.toml",
    "package.json",
    "pyproject.toml",
    "requirements.txt",
    "go.mod",
    "setup.py",
    "composer.json",
    "Gemfile",
    "CMakeLists.txt",
    "Makefile",
];
const SYSTEM: &[&str] = &["SystemRoot", "ProgramFiles", "ProgramFiles(x86)", "ProgramData", "LOCALAPPDATA", "APPDATA"];
const MONOREPO_MIN: usize = 3;
const CACHE_MAX: usize = 8192;
const MIRROR: [&str; 2] = ["sftp", "server"];
const SCRATCH: &[&str] = &["AppData", ".claude", ".cache", ".local", "Downloads", ".wisply"];

static NAMES: LazyLock<Mutex<HashMap<String, String>>> = LazyLock::new(|| Mutex::new(HashMap::new()));
static KNOWN: LazyLock<RwLock<Vec<String>>> = LazyLock::new(|| RwLock::new(Vec::new()));
static MONO: LazyLock<Mutex<HashMap<PathBuf, bool>>> = LazyLock::new(|| Mutex::new(HashMap::new()));

fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/');
    if cfg!(windows) { s.to_lowercase() } else { s.to_string() }
}

fn same(a: &Path, b: &Path) -> bool {
    key(a) == key(b)
}

fn under(p: &Path, root: &Path) -> bool {
    let (p, root) = (key(p), key(root));
    p == root || p.starts_with(&format!("{root}/"))
}

pub(super) fn home() -> PathBuf {
    let var = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    env::var_os(var).map(PathBuf::from).unwrap_or_default()
}

fn built(d: &Path) -> bool {
    BUILD_FILES.iter().any(|f| d.join(f).exists())
}

fn monorepo(root: &Path) -> bool {
    if let Some(known) = MONO.lock().ok().and_then(|m| m.get(root).copied()) {
        return known;
    }
    let found = root
        .read_dir()
        .map(|dir| dir.flatten().filter(|e| e.path().is_dir() && built(&e.path())).count() >= MONOREPO_MIN)
        .unwrap_or(false);
    if let Ok(mut m) = MONO.lock() {
        m.insert(root.to_path_buf(), found);
    }
    found
}

fn name(p: &Path) -> String {
    p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned())
}

fn scratch(p: &Path, home: &Path) -> bool {
    let tmp = env::temp_dir();
    same(p, home) || under(p, &tmp) || SCRATCH.iter().any(|s| under(p, &home.join(s)))
}

/// A whole drive, the home folder, a folder of the system, or one above them. A stray `pom.xml` there makes it no
/// project: its map would hold every file of the computer.
pub fn too_wide(p: &Path) -> bool {
    p.parent().is_none()
        || under(&home(), p)
        || SYSTEM.iter().filter_map(env::var_os).any(|d| !d.is_empty() && under(Path::new(&d), p))
}

pub fn root_of(p: &Path) -> Option<PathBuf> {
    let home = home();
    let git = p.ancestors().take_while(|d| !same(d, &home)).find(|d| d.join(".git").exists() && !too_wide(d));
    let Some(root) = git else {
        return p.ancestors().find(|d| !same(d, &home) && built(d) && !too_wide(d)).map(Path::to_path_buf);
    };
    if !same(p, root)
        && monorepo(root)
        && let Some(first) = p.strip_prefix(root).ok().and_then(|rest| rest.components().next())
    {
        let child = root.join(first);
        if built(&child) {
            return Some(child);
        }
    }
    Some(root.to_path_buf())
}

/// Whether the folder belongs to something with a repository or a build file, or to the copy of a server.
pub(crate) fn is_project(p: &Path) -> bool {
    mirror(p).is_some() || root_of(p).is_some()
}

fn main_of(root: &Path) -> PathBuf {
    let Ok(text) = std::fs::read_to_string(root.join(".git")) else { return root.to_path_buf() };
    let dir = text.trim().strip_prefix("gitdir:").unwrap_or_default().trim().replace('\\', "/");
    match dir.rsplit_once("/.git/worktrees/") {
        Some((main, _)) if !main.is_empty() => PathBuf::from(main),
        _ => root.to_path_buf(),
    }
}

fn mirror(p: &Path) -> Option<String> {
    let parts: Vec<String> = p.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
    parts
        .windows(MIRROR.len() + 1)
        .find(|w| w.iter().zip(MIRROR).all(|(a, b)| a.eq_ignore_ascii_case(b)))
        .map(|w| w[MIRROR.len()].clone())
        .filter(|n| !n.is_empty())
}

pub fn know(names: Vec<String>) {
    if let Ok(mut k) = KNOWN.write() {
        *k = names;
    }
    if let Ok(mut m) = NAMES.lock() {
        m.clear();
    }
}

pub(crate) fn fold(name: String) -> String {
    if name.is_empty() {
        return name;
    }
    match KNOWN.read() {
        Ok(k) => family::root(&name, &k),
        Err(_) => name,
    }
}

fn find(p: &Path) -> String {
    if let Some(profile) = mirror(p) {
        return profile;
    }
    match root_of(p) {
        Some(root) => name(&main_of(&root)),
        None if scratch(p, &home()) => String::new(),
        None => name(p),
    }
}

pub fn project_of(cwd: &str) -> String {
    if cwd.is_empty() {
        return String::new();
    }
    if let Some(known) = NAMES.lock().ok().and_then(|m| m.get(cwd).cloned()) {
        return known;
    }
    let found = fold(find(Path::new(cwd)));
    if let Ok(mut m) = NAMES.lock() {
        if m.len() >= CACHE_MAX {
            m.clear();
        }
        m.insert(cwd.to_string(), found.clone());
    }
    found
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn projects_come_from_git_roots_build_files_and_monorepos() {
        let base = home().join(format!("ltm-proj-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let repo = base.join("Shop");
        for app in ["api", "web", "admin"] {
            fs::create_dir_all(repo.join(app).join("src")).unwrap();
            fs::write(repo.join(app).join("package.json"), "{}").unwrap();
        }
        fs::create_dir_all(repo.join(".git")).unwrap();
        fs::create_dir_all(repo.join("docs")).unwrap();
        let plain = base.join("Tool").join("deep");
        fs::create_dir_all(&plain).unwrap();
        fs::write(base.join("Tool").join("Cargo.toml"), "").unwrap();
        let tree = base.join("Shop-fix").join("src");
        fs::create_dir_all(&tree).unwrap();
        let main_git = repo.join(".git").join("worktrees").join("Shop-fix");
        fs::write(base.join("Shop-fix").join(".git"), format!("gitdir: {}\n", main_git.display())).unwrap();
        let sub = base.join("Lib");
        fs::create_dir_all(&sub).unwrap();
        fs::write(sub.join(".git"), "gitdir: ../Shop/.git/modules/Lib\n").unwrap();
        let s = |p: &Path| p.to_string_lossy().into_owned();
        assert_eq!(project_of(&s(&tree)), "Shop");
        assert_eq!(project_of(&s(&sub)), "Lib");
        assert_eq!(project_of(&s(&repo.join("web").join("src"))), "web");
        assert_eq!(project_of(&s(&repo.join("docs"))), "Shop");
        assert_eq!(project_of(&s(&repo)), "Shop");
        assert_eq!(project_of(&s(&plain)), "Tool");
        assert_eq!(project_of(&s(&home())), "");
        assert_eq!(project_of(&s(&home().join("Downloads").join("x"))), "");
        assert_eq!(project_of(""), "");
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_whole_drive_and_the_folder_of_all_users_are_no_project() {
        let home = home();
        assert!(home.ancestors().all(too_wide), "the home folder and everything above it");
        assert!(!too_wide(&home.join("Shop")));
        if cfg!(windows) {
            assert!(["C:\\", "C:/", "Q:\\"].iter().all(|d| too_wide(Path::new(d))));
            assert!(!too_wide(Path::new("Q:\\Games")));
        }
    }

    #[test]
    fn server_mirrors_and_known_families_name_the_project() {
        let s = |p: &Path| p.to_string_lossy().into_owned();
        let mirror = home().join(".claude").join("skills").join("sftp").join("sftp").join("server").join("famsrv");
        let file = mirror.join("plugins").join("X").join("config.yml");
        assert_eq!(super::mirror(&file).as_deref(), Some("famsrv"));
        assert_eq!(super::mirror(&home().join(".claude").join("skills")), None);
        assert_eq!(project_of(&s(&file)), "famsrv");
        know(vec!["FamSrv".into(), "FamSrvStore".into()]);
        assert_eq!(project_of(&s(&file)), "FamSrv");
        assert_eq!(fold("FamSrvStore".into()), "FamSrv");
        assert_eq!(fold("Other".into()), "Other");
        assert_eq!(project_of(&s(&home().join(".claude"))), "");
        know(Vec::new());
    }
}
