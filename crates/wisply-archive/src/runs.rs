use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;

use serde_json::json;
use wisply_memory::scrub_code;

use crate::Archive;
use crate::ingest::name;

const DIR: &str = "runs";

pub struct Run<'a> {
    pub sid: &'a str,
    pub cwd: &'a str,
    pub routine: &'a str,
    pub ok: bool,
    pub args: &'a str,
    pub code: &'a str,
    pub out: &'a str,
}

pub fn note(home: &Path, run: &Run) -> std::io::Result<()> {
    let at = wisply_core::local_now();
    let row = json!({
        "at": at,
        "sid": run.sid,
        "cwd": run.cwd,
        "routine": run.routine,
        "ok": run.ok,
        "args": scrub_code(run.args),
        "code": scrub_code(run.code),
        "out": scrub_code(run.out),
    });
    let dir = home.join(DIR);
    fs::create_dir_all(&dir)?;
    let file = dir.join(format!("{}.jsonl", &at[..10]));
    let line = format!("{row}\n");
    OpenOptions::new().create(true).append(true).open(file)?.write_all(line.as_bytes())
}

pub fn drop_stored(home: &Path, archive: &Archive) -> usize {
    let today = format!("{}.jsonl", &wisply_core::local_now()[..10]);
    let Ok(entries) = fs::read_dir(home.join(DIR)) else { return 0 };
    let mut gone = 0;
    for path in entries.flatten().map(|e| e.path()) {
        if path.file_name().is_some_and(|f| f.to_string_lossy() == today.as_str()) {
            continue;
        }
        let Ok(raw) = fs::read(&path) else { continue };
        let doc: Option<i64> = archive
            .db
            .query_row("SELECT id FROM doc WHERE path=?1 ORDER BY id DESC LIMIT 1", [name(&path)], |r| r.get(0))
            .ok();
        let stored = doc.and_then(|d| archive.get(d).ok().flatten());
        if stored.is_some_and(|(_, bytes)| bytes == raw) && fs::remove_file(&path).is_ok() {
            gone += 1;
        }
    }
    gone
}
