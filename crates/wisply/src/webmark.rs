//! Which tested projects a session changed files in. `wisply test` checks their pages once Claude is done.
//! Both binaries carry this: the hook only writes a mark and starts the check, wisply-full opens the pages.

use std::env;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use crate::pyramid::words::{aside, bash_writes, edited_path};

const FULL: &str = if cfg!(windows) { "wisply-full.exe" } else { "wisply-full" };
const EDITS: [&str; 4] = ["Edit", "Write", "MultiEdit", "NotebookEdit"];
/// The command the hook starts; `wisply test` answers it.
pub const AFTER: &str = "_after";

pub fn folder(home: &Path) -> PathBuf {
    home.join("tests")
}

/// One spelling for a project folder, however a tool wrote it.
pub fn plain(path: &Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let text = text.strip_prefix("//?/").unwrap_or(&text).trim_end_matches('/');
    if cfg!(windows) { text.to_lowercase() } else { text.to_string() }
}

/// Where the tests of a project are kept.
pub fn place(home: &Path, project: &Path) -> PathBuf {
    folder(home).join(format!("{:016x}", crate::hook::fnv(&[&plain(project)])))
}

pub fn marks(home: &Path, sid: &str) -> PathBuf {
    folder(home).join("changed").join(format!("{:016x}", crate::hook::fnv(&[sid])))
}

/// The path behind links, for example `/private/tmp/x` for `/tmp/x` on a Mac. A file that is gone counts by its folder.
fn real(path: &Path) -> Option<PathBuf> {
    let found = path.ancestors().find_map(|p| fs::canonicalize(p).ok())?;
    let text = found.to_string_lossy();
    Some(text.strip_prefix(r"\\?\").map_or_else(|| found.clone(), PathBuf::from))
}

/// The nearest folder above a path that has tests. They are kept under the folder a program really runs in, while
/// Claude Code may name a link to it.
pub fn tested(home: &Path, path: &Path) -> Option<PathBuf> {
    let by =
        |path: &Path| path.ancestors().find(|p| p.parent().is_some() && place(home, p).is_dir()).map(Path::to_path_buf);
    by(path).or_else(|| by(&real(path)?))
}

fn changed(event: &Value) -> Option<PathBuf> {
    let input = &event["tool_input"];
    let cwd = Path::new(event["cwd"].as_str().unwrap_or_default());
    match event["tool_name"].as_str()? {
        "Bash" if bash_writes(input["command"].as_str()?) => Some(cwd.to_path_buf()),
        tool if EDITS.contains(&tool) => edited_path(input).filter(|p| !aside(p)).map(|p| cwd.join(p)),
        _ => None,
    }
}

pub fn note(home: &Path, event: &Value) {
    if !folder(home).is_dir() {
        return;
    }
    let Some(sid) = event["session_id"].as_str().filter(|s| !s.is_empty()) else { return };
    let Some(project) = changed(event).and_then(|p| tested(home, &p)) else { return };
    let (file, line) = (marks(home, sid), project.to_string_lossy().into_owned());
    if fs::read_to_string(&file).is_ok_and(|t| t.lines().any(|l| l == line)) {
        return;
    }
    let _ = fs::create_dir_all(folder(home).join("changed"));
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(&file) {
        let _ = writeln!(f, "{line}");
    }
}

/// Runs the tests of what this session changed, and gives back the answer for the hook.
pub fn stop(home: &Path, event: &Value) -> Option<String> {
    if event["hook_event_name"].as_str() != Some("Stop") {
        return None;
    }
    let sid = event["session_id"].as_str().filter(|s| !s.is_empty())?;
    if !marks(home, sid).is_file() {
        return None;
    }
    let mut run = Command::new(env::current_exe().ok()?.with_file_name(FULL));
    run.args(["test", AFTER, sid]).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const NO_WINDOW: u32 = 0x0800_0000;
        run.creation_flags(NO_WINDOW);
    }
    let out = run.output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_string();
    said.starts_with('{').then_some(said)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_changes_in_a_tested_project_leave_a_mark() {
        let home = env::temp_dir().join(format!("wisply-webmark-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        let project = if cfg!(windows) { PathBuf::from("C:\\work\\Shop") } else { PathBuf::from("/work/Shop") };
        let event = |tool: &str, input: Value, cwd: &Path| {
            json!({"session_id": "s1", "hook_event_name": "PostToolUse", "tool_name": tool, "tool_input": input,
                   "cwd": cwd.to_string_lossy()})
        };
        let edit = event("Edit", json!({"file_path": project.join("src/app.ts").to_string_lossy()}), &project);
        note(&home, &edit);
        assert!(!home.exists(), "without tests nothing is written");
        fs::create_dir_all(place(&home, &project)).unwrap();
        for quiet in [
            event("Read", json!({"file_path": project.join("a.ts").to_string_lossy()}), &project),
            event("Bash", json!({"command": "ls src"}), &project),
            event(
                "Edit",
                json!({"file_path": project.with_file_name("Other").join("a.ts").to_string_lossy()}),
                &project,
            ),
        ] {
            note(&home, &quiet);
        }
        assert!(!marks(&home, "s1").exists());
        note(&home, &edit);
        note(&home, &event("Bash", json!({"command": "sed -i s/a/b/ app.ts"}), &project.join("src")));
        let marked = fs::read_to_string(marks(&home, "s1")).unwrap();
        assert_eq!(marked.lines().collect::<Vec<_>>(), [project.to_string_lossy()]);
        assert!(stop(&home, &json!({"hook_event_name": "Stop", "session_id": "s2"})).is_none());
        assert!(stop(&home, &json!({"hook_event_name": "SubagentStop", "session_id": "s1"})).is_none());
        let _ = fs::remove_dir_all(&home);
    }

    #[cfg(unix)]
    #[test]
    fn a_project_named_by_a_link_is_the_same_project() {
        let base = env::temp_dir().join(format!("wisply-webmark-link-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(base.join("real/shop/src")).unwrap();
        std::os::unix::fs::symlink(base.join("real"), base.join("link")).unwrap();
        let (home, shop) = (base.join("home"), fs::canonicalize(base.join("real/shop")).unwrap());
        fs::create_dir_all(place(&home, &shop)).unwrap();
        assert_eq!(tested(&home, &base.join("link/shop/src")), Some(shop.clone()));
        assert_eq!(tested(&home, &base.join("link/shop/src/gone.ts")), Some(shop));
        assert_eq!(tested(&home, &base.join("link/other")), None);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn one_folder_has_one_place() {
        let home = Path::new("h");
        assert_eq!(place(home, Path::new("/work/shop/")), place(home, Path::new("/work/shop")));
        if cfg!(windows) {
            assert_eq!(place(home, Path::new("C:\\Work\\Shop")), place(home, Path::new("c:/work/shop/")));
        }
    }
}
