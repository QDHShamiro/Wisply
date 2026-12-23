//! One line at session start that says what lies in the working folder: the kind of project, its files and the
//! test command. Without it a model spends its first calls on `ls`, `find` and `cat Cargo.toml`, and each call
//! re-reads the whole context.

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

const SKIP: &[&str] =
    &["target", "node_modules", "dist", "build", "out", "bin", "obj", "vendor", "venv", "__pycache__", "coverage"];
/// More files than this are summed up per folder instead of named.
const NAMED: usize = 40;
/// A folder of no known kind with fewer files than this needs no line: one `ls` shows as much.
const FEW: usize = 5;
/// Reading stops after this many entries; the line then only names the project.
const SCAN: usize = 600;
const BUDGET: Duration = Duration::from_millis(150);
const BIG: u64 = 256 * 1024;
const MAX_CHARS: usize = 300;

struct Seen {
    files: Vec<(String, u64)>,
    deep: BTreeMap<String, usize>,
    entries: usize,
    started: Instant,
}

impl Seen {
    fn full(&self) -> bool {
        self.entries >= SCAN || self.started.elapsed() > BUDGET
    }
}

pub fn line(cwd: &str) -> Option<String> {
    let root = Path::new(cwd);
    if cwd.is_empty() || !root.is_dir() || root.parent().is_none() || same(root, &home_dir()?) {
        return None;
    }
    let mut seen = Seen { files: Vec::new(), deep: BTreeMap::new(), entries: 0, started: Instant::now() };
    walk(root, "", 0, &mut seen);
    let kind = project(root);
    let full = seen.full();
    if kind.is_none() && (full || seen.files.len() < FEW) {
        return None;
    }
    let mut parts = Vec::new();
    if let Some(kind) = kind {
        parts.push(kind);
    }
    if !full {
        parts.extend(listing(&seen));
    }
    let count = if full { String::new() } else { format!(" ({} files)", seen.files.len()) };
    let text = format!("Folder here{count}: {}", parts.join(" | "));
    Some(clip(&text))
}

fn home_dir() -> Option<std::path::PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(Into::into)
}

fn same(a: &Path, b: &Path) -> bool {
    let norm = |p: &Path| p.to_string_lossy().replace('\\', "/").trim_end_matches('/').to_lowercase();
    norm(a) == norm(b)
}

fn walk(dir: &Path, rel: &str, depth: usize, seen: &mut Seen) {
    let Ok(read) = fs::read_dir(dir) else { return };
    let mut entries: Vec<_> = read.flatten().collect();
    entries.sort_by_key(std::fs::DirEntry::file_name);
    for e in entries {
        if seen.full() {
            return;
        }
        seen.entries += 1;
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = if rel.is_empty() { name.clone() } else { format!("{rel}/{name}") };
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            if SKIP.contains(&name.as_str()) {
                continue;
            }
            if depth < 2 {
                walk(&e.path(), &path, depth + 1, seen);
            } else {
                let n = fs::read_dir(e.path()).map(|r| r.count()).unwrap_or(0);
                seen.entries += n;
                *seen.deep.entry(path).or_default() += n;
            }
        } else if kind.is_file() {
            seen.files.push((path, e.metadata().map(|m| m.len()).unwrap_or(0)));
        }
    }
}

/// Files grouped by folder and ending (`src/{cart,tax}.rs`), big ones with their size; past `NAMED` files only
/// the top level is named and each folder is counted.
fn listing(seen: &Seen) -> Vec<String> {
    let mut out = Vec::new();
    if seen.files.len() > NAMED {
        let mut per: BTreeMap<&str, usize> = BTreeMap::new();
        for (path, size) in &seen.files {
            match path.split_once('/') {
                Some((top, _)) => *per.entry(top).or_default() += 1,
                None => out.push(named(path, *size)),
            }
        }
        out.extend(per.into_iter().map(|(dir, n)| format!("{dir}/ {n} files")));
        return out;
    }
    let mut groups: BTreeMap<(String, String), Vec<String>> = BTreeMap::new();
    for (path, size) in &seen.files {
        if *size >= BIG {
            out.push(named(path, *size));
            continue;
        }
        let (dir, file) = path.rsplit_once('/').map_or(("", path.as_str()), |(d, f)| (d, f));
        let (stem, ext) = file.rsplit_once('.').filter(|(s, _)| !s.is_empty()).unwrap_or((file, ""));
        groups.entry((dir.to_string(), ext.to_string())).or_default().push(stem.to_string());
    }
    let mut named_groups: Vec<String> = groups
        .into_iter()
        .map(|((dir, ext), stems)| {
            let dir = if dir.is_empty() { String::new() } else { format!("{dir}/") };
            let ext = if ext.is_empty() { String::new() } else { format!(".{ext}") };
            match stems.as_slice() {
                [one] => format!("{dir}{one}{ext}"),
                many => format!("{dir}{{{}}}{ext}", many.join(",")),
            }
        })
        .collect();
    named_groups.append(&mut out);
    named_groups.extend(seen.deep.iter().map(|(dir, n)| format!("{dir}/ {n} entries")));
    named_groups
}

fn named(path: &str, size: u64) -> String {
    if size < BIG {
        return path.to_string();
    }
    #[allow(clippy::cast_precision_loss)]
    let mb = size as f64 / 1_048_576.0;
    format!("{path} {mb:.1} MB")
}

/// The project kind and its test command, read from the manifest in the folder itself.
fn project(root: &Path) -> Option<String> {
    let read = |name: &str| fs::read_to_string(root.join(name)).ok();
    if let Some(toml) = read("Cargo.toml") {
        let what = if toml.contains("[workspace]") {
            "Rust workspace".to_string()
        } else {
            toml_name(&toml).map_or_else(|| "Rust crate".to_string(), |n| format!("Rust crate {n}"))
        };
        return Some(format!("{what}, test: cargo test"));
    }
    if let Some(json) = read("package.json") {
        let v: serde_json::Value = serde_json::from_str(&json).unwrap_or_default();
        let name = v["name"].as_str().map_or(String::new(), |n| format!(" {n}"));
        let test = if v["scripts"]["test"].is_string() { ", test: npm test" } else { "" };
        return Some(format!("Node package{name}{test}"));
    }
    if root.join("pom.xml").is_file() {
        return Some("Maven project, test: mvn test".into());
    }
    if root.join("build.gradle").is_file() || root.join("build.gradle.kts").is_file() {
        let run = if root.join("gradlew").is_file() { "./gradlew test" } else { "gradle test" };
        return Some(format!("Gradle project, test: {run}"));
    }
    if root.join("go.mod").is_file() {
        return Some("Go module, test: go test ./...".into());
    }
    if root.join("pyproject.toml").is_file() || root.join("setup.py").is_file() {
        return Some("Python project, test: pytest".into());
    }
    None
}

fn toml_name(toml: &str) -> Option<String> {
    let mut in_package = false;
    for line in toml.lines().map(str::trim) {
        if line.starts_with('[') {
            in_package = line == "[package]";
        } else if in_package && let Some(rest) = line.strip_prefix("name") {
            let value = rest.trim_start().strip_prefix('=')?.trim().trim_matches('"');
            return Some(value.to_string());
        }
    }
    None
}

fn clip(text: &str) -> String {
    if text.chars().count() <= MAX_CHARS {
        return text.to_string();
    }
    let cut: String = text.chars().take(MAX_CHARS - 1).collect();
    format!("{}…", cut.trim_end())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(tag: &str) -> std::path::PathBuf {
        let p = std::env::temp_dir().join(format!("wisply-folder-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn a_crate_folder_names_its_files_and_test_command_in_one_line() {
        let p = folder("crate");
        fs::write(p.join("Cargo.toml"), "[package]\nname = \"shop\"\nversion = \"0.1.0\"\n\n[dependencies]\n").unwrap();
        for f in ["src/cart.rs", "src/lib.rs", "src/tax.rs", "tests/cart.rs", "target/debug/x.rlib", ".git/HEAD"] {
            let path = p.join(f);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "x").unwrap();
        }
        fs::create_dir_all(p.join("logs")).unwrap();
        fs::write(p.join("logs/app.log"), vec![b'a'; 600 * 1024]).unwrap();
        let line = line(&p.to_string_lossy()).unwrap();
        assert!(line.starts_with("Folder here (6 files): Rust crate shop, test: cargo test | "), "{line}");
        assert!(line.contains("src/{cart,lib,tax}.rs") && line.contains("tests/cart.rs"), "{line}");
        assert!(line.contains("logs/app.log 0.6 MB") && line.contains("Cargo.toml"), "{line}");
        assert!(!line.contains("target") && !line.contains(".git"), "{line}");
        let _ = fs::remove_dir_all(&p);
    }

    #[test]
    fn many_files_are_counted_per_folder_and_an_empty_folder_says_nothing() {
        let p = folder("many");
        assert_eq!(line(&p.to_string_lossy()), None);
        fs::create_dir_all(p.join("docs")).unwrap();
        for i in 0..50 {
            fs::write(p.join(format!("docs/page{i}.md")), "x").unwrap();
        }
        fs::write(p.join("README.md"), "x").unwrap();
        let line = line(&p.to_string_lossy()).unwrap();
        assert_eq!(line, "Folder here (51 files): README.md | docs/ 50 files");
        let _ = fs::remove_dir_all(&p);
    }

    #[test]
    fn a_few_loose_files_get_no_line_and_a_known_project_always_does() {
        let p = folder("few");
        for name in ["a.txt", "b.txt", "c.txt", "d.txt"] {
            fs::write(p.join(name), "x").unwrap();
        }
        assert_eq!(line(&p.to_string_lossy()), None);
        fs::write(p.join("e.txt"), "x").unwrap();
        assert!(line(&p.to_string_lossy()).is_some_and(|l| l.starts_with("Folder here (5 files): ")));
        let _ = fs::remove_dir_all(&p);
        let p = folder("one");
        fs::write(p.join("Cargo.toml"), "[package]\nname = \"shop\"\n").unwrap();
        assert!(line(&p.to_string_lossy()).is_some_and(|l| l.starts_with("Folder here (1 files): Rust crate shop")));
        let _ = fs::remove_dir_all(&p);
    }

    #[test]
    fn the_home_folder_and_a_drive_root_are_left_out() {
        if let Some(home) = home_dir() {
            assert_eq!(line(&home.to_string_lossy()), None);
        }
        assert_eq!(line(if cfg!(windows) { "C:\\" } else { "/" }), None);
    }
}
