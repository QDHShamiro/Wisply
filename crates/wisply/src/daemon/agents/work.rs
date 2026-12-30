//! What a session has to show besides its talk: the tasks Claude works through, and the changes that are not committed.

use std::collections::HashSet;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::{Value, json};
use wisply_core::Fail;

use super::board::safe_id;
use super::chat::cut;
use super::transcript::{claude_home, path_of, talks};

const REPOS_MAX: usize = 6;
const FILES_MAX: usize = 300;
const PATCH_MAX: usize = 60_000;
const NEW_FILE_MAX: u64 = 4 << 20;
/// What Git compares with where nothing was committed yet.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";
const WRITERS: &[&str] = &["Edit", "Write", "NotebookEdit"];

/// The task list Claude Code keeps for a session, or the plan another AI told.
pub fn tasks(sid: &str) -> Value {
    if !safe_id(sid) {
        return json!([]);
    }
    let told = fs::read_to_string(talks().join(format!("{sid}.plan.json"))).ok();
    let told = told.and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(Value::is_array);
    told.unwrap_or_else(|| tasks_in(&claude_home().join("tasks").join(sid)))
}

fn tasks_in(dir: &Path) -> Value {
    let mut list: Vec<(u64, Value)> = Vec::new();
    for file in fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()) {
        let number = file.file_stem().and_then(|n| n.to_str()).and_then(|n| n.parse().ok());
        let task = fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok());
        let (Some(number), Some(task)) = (number, task) else { continue };
        let state = task["status"].as_str().unwrap_or("");
        if let (Some(name), "pending" | "in_progress" | "completed") = (task["subject"].as_str(), state) {
            list.push((number, json!({"name": name, "about": task["description"], "state": state})));
        }
    }
    list.sort_by_key(|t| t.0);
    list.into_iter().map(|t| t.1).collect()
}

fn git(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    let mut cmd = Command::new("git");
    // Without the lock Git takes for a refresh of its index, it never stands in the way of Claude's own commands.
    cmd.args(["--no-optional-locks", "--literal-pathspecs", "-c", "core.quotePath=false", "-C"]).arg(root).args(args);
    cmd.stdin(Stdio::null()).stderr(Stdio::null());
    crate::hidden::hide(&mut cmd);
    cmd.output().ok().filter(|o| o.status.success()).map(|o| o.stdout)
}

fn repo_of(place: &Path) -> Option<PathBuf> {
    place.ancestors().find(|p| p.join(".git").exists()).map(Path::to_path_buf)
}

/// The folders of the files Claude wrote in this talk, the last one first.
fn touched(talk: &Path) -> Vec<PathBuf> {
    let Ok(file) = File::open(talk) else { return Vec::new() };
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut seen = HashSet::new();
    for line in BufReader::new(file).split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        if !line.contains(r#""type":"tool_use""#) || !line.contains(r#"_path":"#) {
            continue;
        }
        let Ok(e) = serde_json::from_str::<Value>(&line) else { continue };
        for block in e["message"]["content"].as_array().into_iter().flatten() {
            let input = &block["input"];
            let path = input["file_path"].as_str().or_else(|| input["notebook_path"].as_str());
            let writes = block["name"].as_str().is_some_and(|n| WRITERS.contains(&n));
            if let Some(dir) = path.filter(|_| writes).and_then(|p| Path::new(p).parent())
                && seen.insert(dir.to_path_buf())
            {
                dirs.push(dir.to_path_buf());
            }
        }
    }
    dirs.reverse();
    dirs
}

fn text(raw: &[u8]) -> Option<String> {
    (!raw.contains(&0)).then(|| String::from_utf8_lossy(raw).into_owned())
}

fn new_file(path: &Path) -> Option<String> {
    let small = fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() <= NEW_FILE_MAX);
    if small { text(&fs::read(path).ok()?) } else { None }
}

fn base(root: &Path) -> &'static str {
    if git(root, &["rev-parse", "--verify", "-q", "HEAD"]).is_some() { "HEAD" } else { EMPTY_TREE }
}

fn repo(root: &Path) -> Option<Value> {
    let known = git(root, &["diff", base(root), "--numstat", "-z", "--no-renames", "--no-ext-diff"])?;
    let new = git(root, &["ls-files", "-z", "-o", "--exclude-standard"]).unwrap_or_default();
    let (known, new) = (String::from_utf8_lossy(&known), String::from_utf8_lossy(&new));
    let known: Vec<&str> = known.split('\0').filter(|l| !l.is_empty()).collect();
    let new: Vec<&str> = new.split('\0').filter(|l| !l.is_empty()).collect();
    let count = known.len() + new.len();
    let changed = known.iter().filter_map(|line| {
        let mut parts = line.splitn(3, '\t');
        let (add, del, path) = (parts.next()?, parts.next()?, parts.next()?);
        let state = if root.join(path).exists() { "changed" } else { "deleted" };
        Some(json!({"path": path, "add": add.parse::<u64>().ok(), "del": del.parse::<u64>().ok(), "state": state}))
    });
    let added = new.iter().map(|path| {
        let lines = new_file(&root.join(path)).map(|t| t.lines().count());
        json!({"path": path, "add": lines, "del": lines.map(|_| 0), "state": "new"})
    });
    let files: Vec<Value> = changed.chain(added).take(FILES_MAX).collect();
    let branch = git(root, &["branch", "--show-current"]).unwrap_or_default();
    Some(json!({
        "root": root.display().to_string(),
        "branch": String::from_utf8_lossy(&branch).trim(),
        "more": count - files.len(),
        "files": files,
    }))
}

/// What is not committed yet: where Claude wrote files, and in the folder of the session.
pub fn changes(sid: &str, dir: &str) -> Value {
    let places = path_of(sid).map(|p| touched(&p)).unwrap_or_default();
    let mut roots: Vec<PathBuf> = Vec::new();
    for root in places.iter().map(PathBuf::as_path).chain([Path::new(dir)]).filter_map(repo_of) {
        if !roots.contains(&root) {
            roots.push(root);
        }
    }
    let repos: Vec<Value> = roots.iter().take(REPOS_MAX).filter_map(|r| repo(r)).collect();
    json!({"git": !roots.is_empty(), "repos": repos})
}

/// The changed lines of one file, the way Git writes them.
pub fn patch(root: &str, path: &str) -> Result<String, Fail> {
    let root = Path::new(root);
    let inside = Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
    if !inside || path.is_empty() || !root.is_absolute() || !root.join(".git").exists() {
        return Err(Fail::new("no such file in this project"));
    }
    let args = ["diff", base(root), "--no-color", "--no-ext-diff", "--no-textconv", "--no-renames", "--", path];
    let known = git(root, &args).unwrap_or_default();
    if !known.is_empty() {
        return Ok(cut(&String::from_utf8_lossy(&known), PATCH_MAX));
    }
    let whole = new_file(&root.join(path)).unwrap_or_default();
    Ok(cut(&whole.lines().map(|l| format!("+{l}")).collect::<Vec<_>>().join("\n"), PATCH_MAX))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-work-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn tasks_come_in_their_order() {
        let dir = folder("tasks");
        for (n, state) in [(10, "pending"), (2, "completed"), (3, "in_progress"), (4, "deleted")] {
            let task = json!({"id": n.to_string(), "subject": format!("t{n}"), "description": "d", "status": state});
            fs::write(dir.join(format!("{n}.json")), task.to_string()).unwrap();
        }
        fs::write(dir.join(".lock"), "").unwrap();
        let list = tasks_in(&dir);
        let names: Vec<&str> = list.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert_eq!((names, &list[1]["state"]), (vec!["t2", "t3", "t10"], &json!("in_progress")));
        assert_eq!((tasks("../x"), tasks_in(&dir.join("none"))), (json!([]), json!([])));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn changes_are_what_is_not_committed() {
        let dir = folder("git");
        let run = |args: &[&str]| git(&dir, args).map(|_| ());
        run(&["init", "-q"]).unwrap();
        fs::write(dir.join("a.txt"), "one\ntwo\n").unwrap();
        run(&["add", "a.txt"]).unwrap();
        let first = repo(&dir).unwrap();
        assert_eq!(first["files"], json!([{"path": "a.txt", "add": 2, "del": 0, "state": "changed"}]));
        run(&["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "commit", "-qm", "x"])
            .unwrap();
        fs::write(dir.join("a.txt"), "one\nTWO\n").unwrap();
        fs::write(dir.join("ü b.txt"), "new\n").unwrap();
        fs::write(dir.join("c.bin"), [0, 1]).unwrap();
        let v = repo(&dir).unwrap();
        let find = |p: &str| v["files"].as_array().unwrap().iter().find(|f| f["path"] == p).cloned().unwrap();
        assert_eq!(find("a.txt"), json!({"path": "a.txt", "add": 1, "del": 1, "state": "changed"}));
        assert_eq!(find("ü b.txt"), json!({"path": "ü b.txt", "add": 1, "del": 0, "state": "new"}));
        assert_eq!(find("c.bin")["add"], Value::Null);
        let root = dir.display().to_string();
        let text = patch(&root, "a.txt").unwrap();
        assert!(text.contains("\n-two\n+TWO"), "{text}");
        assert_eq!(patch(&root, "ü b.txt").unwrap(), "+new");
        assert!(patch(&root, "../x").is_err() && patch(&root, "").is_err() && patch(r"C:\nowhere", "a").is_err());
        fs::remove_file(dir.join("a.txt")).unwrap();
        assert_eq!(repo(&dir).unwrap()["files"][0]["state"], "deleted");
        assert_eq!(repo_of(&dir.join("deep/er")), Some(dir.clone()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn only_written_files_count_as_touched() {
        let dir = folder("touched");
        let call = |tool: &str, path: &str| json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "name": tool, "input": {"file_path": path}}]}});
        let lines = [call("Edit", "/a/one.rs"), call("Read", "/b/two.rs"), call("Write", "/c/x"), call("Edit", "/a/z")];
        let talk = dir.join("t.jsonl");
        fs::write(&talk, lines.map(|l| l.to_string()).join("\n")).unwrap();
        assert_eq!(touched(&talk), [PathBuf::from("/c"), PathBuf::from("/a")]);
        fs::remove_dir_all(dir).unwrap();
    }
}
