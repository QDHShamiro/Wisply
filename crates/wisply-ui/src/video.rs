//! The page Videos: lists motion projects and runs the Wisply Editor for the one that is open.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;

use serde_json::json;

const PROGRAM: &str = if cfg!(windows) { "wisply-motion.exe" } else { "wisply-motion" };
const ENDING: &str = ".motion.json";
const LOCAL: &str = "http://127.0.0.1:";

/// The editor ends by itself when this window is gone: `--tied` watches the pipe held here.
struct Open {
    path: String,
    url: String,
    child: Child,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

pub fn run(home: &Path, argv: &[String]) -> (i32, String) {
    let arg = argv.get(2).map_or("", String::as_str).trim();
    match argv.get(1).map(String::as_str) {
        Some("list") => (0, list()),
        Some("new") => answer(fresh(arg).and_then(|p| open(home, &p))),
        Some("open") => answer(open(home, arg)),
        _ => (2, "err: video list, new <name> or open <file>".into()),
    }
}

fn answer(r: Result<String, String>) -> (i32, String) {
    match r {
        Ok(url) => (0, url),
        Err(e) => (1, format!("err: {e}")),
    }
}

fn own_dir() -> PathBuf {
    std::env::var_os("WISPLY_MOTION_HOME")
        .filter(|h| !h.is_empty())
        .map_or_else(|| wisply_proto::user_dir().join(".wisply-motion"), PathBuf::from)
}

fn list() -> String {
    let text = std::fs::read_to_string(own_dir().join("recent.txt")).unwrap_or_default();
    let rows: Vec<_> = text
        .lines()
        .filter_map(|line| {
            let path = Path::new(line);
            let at = path.metadata().ok()?.modified().ok()?.duration_since(UNIX_EPOCH).ok()?.as_secs();
            let name = path.file_name()?.to_str()?.strip_suffix(ENDING)?;
            Some(json!({ "path": line, "name": name, "folder": path.parent()?.to_string_lossy(), "at": at }))
        })
        .collect();
    json!(rows).to_string()
}

fn safe(name: &str) -> String {
    let keep = |c: char| if c.is_control() || "\\/:*?\"<>|".contains(c) { '-' } else { c };
    let name: String = name.chars().map(keep).take(60).collect();
    let name = name.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() { "Video".into() } else { name.into() }
}

fn fresh(name: &str) -> Result<String, String> {
    let (root, name) = (wisply_proto::user_dir().join("Videos").join("Wisply"), safe(name));
    let free = (1..)
        .map(|i| if i == 1 { name.clone() } else { format!("{name} {i}") })
        .find(|n| !root.join(n).exists())
        .unwrap_or_default();
    Ok(root.join(&free).join(format!("{free}{ENDING}")).to_string_lossy().into_owned())
}

fn program(home: &Path) -> Option<PathBuf> {
    let near = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join(PROGRAM)));
    near.into_iter().chain([home.join("bin").join(PROGRAM)]).find(|p| p.is_file())
}

fn open(home: &Path, path: &str) -> Result<String, String> {
    if !path.ends_with(ENDING) {
        return Err(format!("{path} is no video project ({ENDING})"));
    }
    let mut slot = OPEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(o) = slot.as_mut()
        && o.path == path
        && matches!(o.child.try_wait(), Ok(None))
    {
        return Ok(o.url.clone());
    }
    let exe = program(home).ok_or("wisply-motion is not installed, run wisply setup")?;
    let mut cmd = Command::new(exe);
    cmd.args(["studio", path, "--no-open", "--tied"]);
    cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    let mut child = cmd.spawn().map_err(|e| e.to_string())?;
    let mut line = String::new();
    if let Some(out) = child.stdout.take() {
        let _ = BufReader::new(out).read_line(&mut line);
    }
    let errors = child.stderr.take();
    let Some(url) = line.trim().strip_prefix("editor ").filter(|u| u.starts_with(LOCAL)) else {
        let _ = child.kill();
        let why = errors.and_then(|e| std::io::read_to_string(e).ok()).unwrap_or_default();
        let _ = child.wait();
        return Err(why.lines().next().unwrap_or("the editor did not start").trim_start_matches("error: ").into());
    };
    if let Some(mut e) = errors {
        std::thread::spawn(move || std::io::copy(&mut e, &mut std::io::sink()));
    }
    let url = url.to_string();
    *slot = Some(Open { path: path.into(), url: url.clone(), child });
    Ok(url)
}

/// Frames of the page: the editor and nothing else.
pub fn is_editor(url: &str) -> bool {
    OPEN.lock().is_ok_and(|o| o.as_ref().is_some_and(|o| url.starts_with(&o.url)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_become_safe_folders() {
        assert_eq!(safe("a/b: c?"), "a-b- c-");
        assert_eq!(safe(" .. "), "Video");
        assert_eq!(safe("Mein Übergang"), "Mein Übergang");
    }

    #[test]
    fn only_projects_open() {
        assert!(open(Path::new("."), "C:/x/notes.txt").is_err());
        assert!(!is_editor("http://127.0.0.1:1/"));
    }
}
