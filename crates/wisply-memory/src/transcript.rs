use std::borrow::Cow;
use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::Path;
use std::sync::LazyLock;

use regex::{Captures, Regex};
use serde_json::Value;

use super::asked::asked;
use super::project::{fold, is_project, project_of};
use super::rows::{READ_AT_ONCE, own_row, side_row};
use super::text::scrub;

pub const CHUNK_CHARS: usize = 24_000;
const CHUNKS: usize = 8;
const TEXT_CHARS: usize = 1500;
const TOOL_CHARS: usize = 240;
const ARG_CHARS: usize = 160;
const ARG_KEYS: &[&str] = &["file_path", "path", "pattern", "skill", "url", "query", "prompt"];
const EDITS: &[&str] = &["Edit", "Write", "NotebookEdit"];
const EDIT_WEIGHT: usize = 3;
const LEAN_USER: usize = 700;
const LEAN_CLAUDE: usize = 320;
const LEAN_ERROR: usize = 160;
const LEAN_MIN_CLAUDE: usize = 40;
const LEAN_CMD: usize = 120;
const KEEP_CMDS: &[&str] =
    &["git commit", "git merge", "git push", "gh pr", "git revert", "git reset", "git checkout -b"];
const ASKED_CHARS: usize = 110;
const ANSWER_CHARS: usize = 220;

pub(super) static REMINDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?s)<system-reminder>.*?</system-reminder>|<local-command-caveat>.*?</local-command-caveat>")
        .expect("reminder pattern")
});
pub(super) static TAG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"</?[a-zA-Z][\w-]*(?:\s[^<>]*)?>").expect("tag pattern"));
static FILLER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(?:now |ok,? |okay,? |sure,? |alright,? |good,? |great,? )*(?:let me|let's|i'll|i will|i'm going to|lass mich|ich werde|jetzt|gleich|first,? )")
        .expect("filler pattern")
});
static DECISION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)because|root cause|instead|decid|chose|weil|ursache|stattdessen|entschied|fix|bug|found|finding|error|fehler|forbidden|never|nie ")
        .expect("decision pattern")
});
static FENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)```.*?(?:```|$)").expect("fence pattern"));
static SERVER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"--(?:profile|server)[ =]+([A-Za-z0-9][\w.-]*)").expect("server pattern"));
static ABSOLUTE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:[A-Za-z]:[\\/]|/)").expect("path pattern"));
static PULL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"https://github\.com/[\w.-]+/[\w.-]+/pull/\d+").expect("pull pattern"));
static FOLDER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)(?:^|[;&|(])[ \t]*cd[ \t]+(?:"([^"\n]+)"|'([^'\n]+)'|([^"'\s;&|)]+))"#).expect("folder pattern")
});

static BLOB: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[A-Za-z0-9+/=]{60,}").expect("blob pattern"));

#[derive(Debug, Default)]
pub struct Condensed {
    pub text: String,
    pub end: u64,
    pub title: String,
    pub paths: Vec<String>,
    pub servers: Vec<String>,
    pub more: bool,
    pub users: usize,
    pub edits: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Style {
    Full,
    Lean,
}

const BLOB_MIN: usize = 60;
const BLOB_RUN: usize = 24;

/// A picture or a key as base64 inside a word; a long path has short parts in one case.
fn without_blob(word: &str) -> Cow<'_, str> {
    if word.len() < BLOB_MIN {
        return Cow::Borrowed(word);
    }
    let dense = |part: &str| {
        let has = |test: fn(&u8) -> bool| part.as_bytes().iter().any(test);
        part.len() >= BLOB_RUN && has(u8::is_ascii_digit) && has(u8::is_ascii_uppercase) && has(u8::is_ascii_lowercase)
    };
    BLOB.replace_all(word, |found: &Captures| match &found[0] {
        run if run.split(['/', '+']).any(dense) => "[data]".to_string(),
        run => run.to_string(),
    })
}

pub fn cut(text: &str, n: usize) -> String {
    let s = text.split_whitespace().map(without_blob).collect::<Vec<_>>().join(" ");
    if s.chars().count() <= n { s } else { format!("{} …", s.chars().take(n).collect::<String>()) }
}

pub fn clean(text: &str) -> String {
    TAG.replace_all(&REMINDER.replace_all(text, ""), "").trim().to_string()
}

pub(super) fn user_text(text: &str, style: Style) -> String {
    match style {
        Style::Full => cut(text, TEXT_CHARS),
        Style::Lean => cut(&FENCE.replace_all(text, "[code]"), LEAN_USER),
    }
}

fn user_line(text: &str, style: Style) -> String {
    let text = user_text(text, style);
    if text.is_empty() { String::new() } else { format!("USER: {text}") }
}

fn shown(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub(super) fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Number(n) => n.as_f64().is_some_and(|x| x != 0.0),
    }
}

fn tool_line(name: &str, input: &Value) -> String {
    if name == "Bash" || name == "PowerShell" {
        return format!("{name}: {}", cut(&input.get("command").map(shown).unwrap_or_default(), TOOL_CHARS));
    }
    if let Some(v) = ARG_KEYS.iter().find_map(|k| input.get(*k).filter(|v| truthy(v))) {
        return format!("{name} {}", cut(&shown(v), ARG_CHARS));
    }
    format!("{name} {}", cut(&input.to_string(), ARG_CHARS))
}

fn result_text(c: &Value) -> String {
    match c.get("content") {
        Some(Value::Array(items)) => {
            items.iter().filter_map(|x| x.get("text").and_then(Value::as_str)).collect::<Vec<_>>().join(" ")
        }
        Some(Value::Null) | None => String::new(),
        Some(v) => shown(v),
    }
}

fn said(text: &str, lean: bool) -> String {
    let mut text = clean(text);
    if lean {
        text = FENCE.replace_all(&text, "[code]").into_owned();
    }
    let skip =
        lean && (text.chars().count() < LEAN_MIN_CLAUDE || (FILLER.is_match(&text) && !DECISION.is_match(&text)));
    if text.is_empty() || skip {
        String::new()
    } else {
        format!("CLAUDE: {}", cut(&text, if lean { LEAN_CLAUDE } else { TEXT_CHARS }))
    }
}

/// A path in `dir`, so the folder a command works in counts like a file that was read there. Git Bash writes `/c/x`.
fn inside(dir: &str) -> String {
    let dir = dir.trim_end_matches(['/', '\\']);
    match dir.as_bytes() {
        [b'/', drive, rest @ ..] if cfg!(windows) && drive.is_ascii_alphabetic() && matches!(rest, [] | [b'/', ..]) => {
            format!("{}:{}/*", drive.to_ascii_uppercase() as char, &dir[2..])
        }
        _ => format!("{dir}/*"),
    }
}

/// A command that opened a pull request answers with its address on a line of its own; a list of several is a search.
fn opened(result: &str) -> Option<String> {
    let mut links = result.lines().map(str::trim).filter(|l| PULL.find(l).is_some_and(|m| m.as_str() == *l));
    links.next().filter(|_| links.next().is_none()).map(|l| format!("LINK {l}"))
}

fn used(c: &Value, paths: &mut Vec<String>, servers: &mut Vec<String>, lean: bool) -> String {
    let name = c.get("name").and_then(Value::as_str).unwrap_or("");
    let input = c.get("input").cloned().unwrap_or(Value::Null);
    let file = ["file_path", "notebook_path", "path"].iter().find_map(|k| input.get(*k)).and_then(Value::as_str);
    if let Some(f) = file.filter(|f| ABSOLUTE.is_match(f)) {
        let times = if EDITS.contains(&name) { EDIT_WEIGHT } else { 1 };
        paths.extend(std::iter::repeat_n(f.to_string(), times));
    }
    if name == "Bash" || name == "PowerShell" {
        let cmd = input.get("command").map(shown).unwrap_or_default();
        servers.extend(SERVER.captures_iter(&cmd).map(|m| m[1].to_string()));
        let folder =
            FOLDER.captures(&cmd).and_then(|m| m.iter().skip(1).flatten().next().map(|dir| inside(dir.as_str())));
        paths.extend(folder.filter(|dir| ABSOLUTE.is_match(dir)));
    }
    if !lean {
        return format!("TOOL {}", tool_line(name, &input));
    }
    if EDITS.contains(&name) {
        return file.map(|f| format!("EDIT {}", cut(f, ARG_CHARS))).unwrap_or_default();
    }
    if name != "Bash" && name != "PowerShell" {
        return String::new();
    }
    let cmd = input.get("command").map(shown).unwrap_or_default();
    let kept = KEEP_CMDS.iter().filter_map(|k| cmd.find(k)).min();
    kept.map(|at| format!("RAN {}", cut(&cmd[at..], LEAN_CMD))).unwrap_or_default()
}

pub fn decisive(text: &str) -> bool {
    DECISION.is_match(text)
}

fn answers(d: &Value) -> Vec<String> {
    let result = d.get("toolUseResult").filter(|r| r.get("questions").is_some_and(Value::is_array));
    let given = result.and_then(|r| r.get("answers")).and_then(Value::as_object);
    let line = |(asked, answer): (&String, &Value)| {
        format!("ANSWER: {} -> {}", cut(&clean(asked), ASKED_CHARS), cut(&clean(&shown(answer)), ANSWER_CHARS))
    };
    given.into_iter().flatten().map(line).collect()
}

fn spoken(text: &str, lean: bool, out: &mut Vec<String>) {
    out.push(said(text, lean));
    if lean {
        out.extend(PULL.find_iter(text).map(|m| format!("LINK {}", m.as_str())));
    }
}

fn pieces(d: &Value, kind: &str, paths: &mut Vec<String>, servers: &mut Vec<String>, style: Style) -> Vec<String> {
    let lean = style == Style::Lean;
    let content = d.get("message").and_then(|m| m.get("content"));
    let mut out = vec![user_line(&asked(d), style)];
    if kind == "user" {
        out.extend(answers(d));
    }
    if let Some(text) = content.and_then(Value::as_str).filter(|_| kind == "assistant") {
        spoken(text, lean, &mut out);
    }
    for c in content.and_then(Value::as_array).into_iter().flatten() {
        match c.get("type").and_then(Value::as_str) {
            Some("text") if kind == "assistant" => {
                spoken(c.get("text").and_then(Value::as_str).unwrap_or(""), lean, &mut out);
            }
            Some("tool_use") => out.push(used(c, paths, servers, lean)),
            Some("tool_result") if c.get("is_error").is_some_and(truthy) => {
                out.push(format!("ERROR: {}", cut(&result_text(c), if lean { LEAN_ERROR } else { TOOL_CHARS })));
            }
            Some("tool_result") if lean => out.extend(opened(&result_text(c))),
            _ => {}
        }
    }
    out.retain(|piece| !piece.is_empty());
    out
}

fn turn(d: &Value, kind: &str, found: &[String]) -> bool {
    let text = |v: Option<&Value>| !clean(v.and_then(Value::as_str).unwrap_or("")).is_empty();
    match (kind, d.get("message").and_then(|m| m.get("content"))) {
        ("attachment", _) => !found.is_empty(),
        ("user", Some(Value::Array(items))) => {
            items.iter().any(|c| c.get("type").and_then(Value::as_str) == Some("text") && text(c.get("text")))
        }
        ("user", content) => text(content),
        _ => false,
    }
}

pub fn condense(path: &Path, offset: u64, limit: Option<usize>) -> std::io::Result<Condensed> {
    condense_as(path, offset, limit, Style::Lean)
}

pub fn condense_as(path: &Path, offset: u64, limit: Option<usize>, style: Style) -> std::io::Result<Condensed> {
    let limit = limit.unwrap_or(CHUNK_CHARS * CHUNKS);
    let mut file = BufReader::with_capacity(READ_AT_ONCE, File::open(path)?);
    file.seek(SeekFrom::Start(offset))?;
    let mut out = Condensed { end: offset, ..Condensed::default() };
    let (mut parts, mut size, mut raw) = (Vec::new(), 0usize, Vec::new());
    loop {
        raw.clear();
        if file.read_until(b'\n', &mut raw)? == 0 || !raw.ends_with(b"\n") {
            break;
        }
        if size >= limit {
            out.more = true;
            break;
        }
        out.end += raw.len() as u64;
        if own_row(&raw) || side_row(&raw) {
            continue;
        }
        let Ok(d) = serde_json::from_slice::<Value>(&raw) else { continue };
        let kind = d.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "ai-title" {
            if let Some(t) = d.get("aiTitle").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                out.title = t.to_string();
            }
            continue;
        }
        let side = ["isMeta", "isSidechain"].iter().any(|k| d.get(*k).is_some_and(truthy));
        if !["user", "assistant", "attachment"].contains(&kind) || side {
            continue;
        }
        let found = pieces(&d, kind, &mut out.paths, &mut out.servers, style);
        out.users += usize::from(turn(&d, kind, &found));
        for piece in found {
            if style == Style::Lean && parts.last() == Some(&piece) {
                continue;
            }
            if style == Style::Lean && piece.starts_with("EDIT ") && parts.contains(&piece) {
                continue;
            }
            out.edits += usize::from(piece.starts_with("EDIT "));
            size += piece.chars().count() + 1;
            parts.push(piece);
        }
    }
    out.text = scrub(&parts.join("\n"));
    Ok(out)
}

pub fn chunks(text: &str) -> Vec<String> {
    chunks_of(text, CHUNK_CHARS)
}

pub fn chunks_of(text: &str, limit: usize) -> Vec<String> {
    let limit = limit.max(1);
    let (mut out, mut cur, mut size) = (Vec::new(), Vec::<String>::new(), 0usize);
    let pieces = text.split('\n').flat_map(|line| {
        let chars: Vec<char> = line.chars().collect();
        if chars.len() <= limit {
            vec![line.to_string()]
        } else {
            chars.chunks(limit).map(|c| c.iter().collect()).collect()
        }
    });
    for line in pieces {
        let n = line.chars().count();
        if size + n > limit && !cur.is_empty() {
            out.push(cur.join("\n"));
            cur.clear();
            size = 0;
        }
        cur.push(line);
        size += n + 1;
    }
    if !cur.is_empty() {
        out.push(cur.join("\n"));
    }
    out
}

fn vote(seen: &mut Vec<(String, usize)>, name: String) {
    if name.is_empty() {
        return;
    }
    match seen.iter_mut().find(|(n, _)| *n == name) {
        Some((_, c)) => *c += 1,
        None => seen.push((name, 1)),
    }
}

fn winner(seen: Vec<(String, usize)>) -> String {
    let best = seen.iter().map(|(_, c)| *c).max().unwrap_or(0);
    seen.into_iter().find(|(_, c)| *c == best).map(|(n, _)| n).unwrap_or_default()
}

pub fn project_of_files(paths: &[String]) -> String {
    project_of_work(paths, &[])
}

/// Folders of a real project (a repository, a build file) decide; the name of another folder counts only without one.
pub fn project_of_work(paths: &[String], servers: &[String]) -> String {
    let (mut projects, mut plain): (Vec<(String, usize)>, Vec<(String, usize)>) = (Vec::new(), Vec::new());
    let mut known: HashMap<&Path, (String, bool)> = HashMap::new();
    for f in paths {
        let Some(parent) = Path::new(f).parent().filter(|_| Path::new(f).is_absolute()) else { continue };
        let (name, real) =
            known.entry(parent).or_insert_with(|| (project_of(&parent.to_string_lossy()), is_project(parent)));
        vote(if *real { &mut projects } else { &mut plain }, name.clone());
    }
    let mut seen = if projects.is_empty() { plain } else { projects };
    for name in servers {
        vote(&mut seen, fold(name.clone()));
    }
    winner(seen)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::super::project::home;
    use super::*;

    #[test]
    fn picture_data_leaves_a_line_and_paths_stay() {
        let picture = "/9j/4AAQSkZJRgABAQAAAQABAAD/4gHYSUNDX1BST0ZJTEUAAQEAAAHIAAAAAAQwAABtbnRyUkdCIFhZWiAH4AAB";
        assert_eq!(cut(&format!("Exit code 2 B64:{picture} and more"), 60), "Exit code 2 B64:[data] and more");
        for whole in [
            "C:/Users/Somebody/AppData/Local/Temp/claude/s/850062749051/scratchpad/deeper/and/deeper/still/file.txt",
            "src/main/java/dev/example/ArenaScoreboardUpdateListenerImplementation/ScoreboardUpdateListener",
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        ] {
            assert_eq!(cut(whole, 200), whole);
        }
    }

    #[test]
    fn transcripts_are_condensed_like_2x() {
        let dir = std::env::temp_dir().join(format!("ltm-transcript-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lines = [
            r#"{"type":"ai-title","aiTitle":"Cart fix"}"#,
            r#"{"type":"user","message":{"content":"fix the <b>cart</b><system-reminder>noise</system-reminder>"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"On it"},{"type":"tool_use","name":"Edit","input":{"file_path":"C:/x/a.rs"}}]}}"#,
            r#"{"type":"user","isMeta":true,"message":{"content":"skip"}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","is_error":true,"content":[{"type":"text","text":"boom   token: abcdef123"}]}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"cargo   test"}}]}}"#,
        ];
        let body = lines.join("\n") + "\n{\"type\":\"user\"";
        let path = dir.join("t.jsonl");
        fs::write(&path, &body).unwrap();
        let c = condense_as(&path, 0, None, Style::Full).unwrap();
        let want = "USER: fix the cart\nCLAUDE: On it\nTOOL Edit C:/x/a.rs\nERROR: boom token: [secret]\nTOOL Bash: cargo test";
        assert_eq!(c.text, want);
        assert_eq!((c.title.as_str(), c.more, c.paths.len()), ("Cart fix", false, 3));
        assert_eq!(c.end as usize, body.len() - "{\"type\":\"user\"".len());
        let again = condense(&path, c.end, None).unwrap();
        assert!(again.text.is_empty() && again.end == c.end);
        let small = condense(&path, 0, Some(10)).unwrap();
        assert!(small.more && small.text.starts_with("USER: fix the cart") && small.end < c.end);
        assert_eq!(cut("a  b\nc", 10), "a b c");
        assert_eq!(cut("abcdef", 3), "abc …");
        let long = format!("{}\n{}", "a".repeat(CHUNK_CHARS - 5), "b".repeat(10));
        assert_eq!(chunks(&long).len(), 2);
        assert_eq!(chunks("x\ny"), ["x\ny"]);
        assert_eq!(chunks_of("abcdefg\nhi", 3), ["abc", "def", "g", "hi"]);
        assert_eq!(chunks_of("ab\ncd\nefgh", 6), ["ab\ncd", "efgh"]);
        assert!(chunks_of(&"ü".repeat(25), 10).iter().all(|p| p.chars().count() <= 10));
        let lean = condense(&path, 0, None).unwrap();
        assert_eq!(
            lean.text,
            "USER: fix the cart
EDIT C:/x/a.rs
ERROR: boom token: [secret]"
        );
        assert_eq!((lean.users, lean.edits), (1, 1));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_folder_of_a_command_names_the_project_and_a_plain_folder_does_not() {
        let base = home().join(format!("ltm-folder-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let (shop, shots) = (base.join("my work").join("shop"), base.join("shots"));
        fs::create_dir_all(&shop).unwrap();
        fs::create_dir_all(&shots).unwrap();
        fs::write(shop.join("Cargo.toml"), "").unwrap();
        let unix = shop.to_string_lossy().replace('\\', "/");
        let work = |cmd: &str| {
            let (mut paths, mut servers) = (Vec::new(), Vec::new());
            let c = serde_json::json!({"name": "Bash", "input": {"command": cmd}});
            used(&c, &mut paths, &mut servers, true);
            paths
        };
        let picture = shots.join("a.png").display().to_string();
        for cmd in [format!("cd '{unix}'; cargo test"), format!("export A=1; cd \"{unix}/\" && ls")] {
            let mut paths = vec![picture.clone(), picture.clone(), picture.clone()];
            paths.extend(work(&cmd));
            assert_eq!(project_of_work(&paths, &[]), "shop", "{cmd}");
        }
        assert_eq!(project_of_work(&[picture], &[]), "shots");
        assert_eq!(work("cd /work/shop; ls"), ["/work/shop/*"]);
        assert!(work("cd src; ls").is_empty() && work("cd $HERE").is_empty() && work("abcd /x").is_empty());
        #[cfg(windows)]
        assert_eq!(work("cd /c/work/shop && ls"), ["C:/work/shop/*"]);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_command_that_opened_a_pull_request_leaves_its_link() {
        let link = "https://github.com/o/r/pull/12";
        assert_eq!(opened(&format!("Creating pull request for a into main\n\n{link}\n")), Some(format!("LINK {link}")));
        assert_eq!(opened(&format!("{link}\nhttps://github.com/o/r/pull/13")), None);
        assert_eq!(opened(&format!("see {link} for more")), None);
    }

    #[test]
    fn shell_commands_name_their_server_profile() {
        let dir = std::env::temp_dir().join(format!("ltm-servers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lines = [
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"python sftp.py get x.yml --profile alpha-srv"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Bash","input":{"command":"sftp.py worker status --server=alpha-srv"}}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"C:/x/a.rs","command":"--profile nope"}}]}}"#,
        ];
        let path = dir.join("t.jsonl");
        fs::write(
            &path,
            lines.join(
                "
",
            ) + "
",
        )
        .unwrap();
        for style in [Style::Full, Style::Lean] {
            let c = condense_as(&path, 0, None, style).unwrap();
            assert_eq!(c.servers, vec!["alpha-srv".to_string(), "alpha-srv".to_string()]);
        }
        assert_eq!(project_of_work(&[], &["alpha-srv".to_string()]), "alpha-srv");
        assert_eq!(project_of_work(&[], &[]), "");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn answers_to_questions_and_pull_request_links_are_kept() {
        let dir = std::env::temp_dir().join(format!("ltm-answers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let lines = [
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t1","content":"The user answered"}]},"toolUseResult":{"questions":[{"question":"Which queue?"}],"answers":{"Which  queue?":"The new <b>worker</b> queue"}}}"#,
            r#"{"type":"user","message":{"content":[{"type":"tool_result","tool_use_id":"t2","content":"ok"}]},"toolUseResult":{"answers":{"not a question":"x"}}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Shipped as https://github.com/o/r/pull/12 and merged, see https://github.com/o/r/issues/3."}]}}"#,
        ];
        let path = dir.join("t.jsonl");
        fs::write(&path, lines.join("\n") + "\n").unwrap();
        let lean = condense(&path, 0, None).unwrap();
        let want = "ANSWER: Which queue? -> The new worker queue\nCLAUDE: Shipped as https://github.com/o/r/pull/12 and merged, see https://github.com/o/r/issues/3.\nLINK https://github.com/o/r/pull/12";
        assert_eq!((lean.text.as_str(), lean.users), (want, 0));
        let full = condense_as(&path, 0, None, Style::Full).unwrap();
        assert!(full.text.starts_with("ANSWER: Which queue? -> ") && !full.text.contains("LINK "), "{}", full.text);
        assert!(decisive("Root cause: the lock") && decisive("weil es sonst hängt") && !decisive("All green now."));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn measure_transcripts() {
        let list = std::env::var("WISPLY_MEASURE").unwrap_or_default();
        for f in list.split(',').filter(|f| !f.is_empty()) {
            let path = Path::new(f);
            let name = path.file_name().map(|n| n.to_string_lossy().chars().take(8).collect::<String>());
            let t = std::time::Instant::now();
            let full = match condense_as(path, 0, None, Style::Full) {
                Ok(c) => c,
                Err(e) => {
                    println!("MEASURE skip {f}: {e}");
                    continue;
                }
            };
            let full_ms = t.elapsed().as_millis();
            let span = std::env::temp_dir().join(format!("measure-span-{}.jsonl", std::process::id()));
            let mut head = Vec::new();
            std::io::Read::read_to_end(&mut std::io::Read::take(File::open(path).unwrap(), full.end), &mut head)
                .unwrap();
            std::fs::write(&span, head).unwrap();
            let t = std::time::Instant::now();
            let lean = condense_as(&span, 0, None, Style::Lean).unwrap();
            let lean_ms = t.elapsed().as_millis();
            let _ = std::fs::remove_file(&span);
            if std::env::var("WISPLY_SHOW").is_ok() {
                println!("SHOW {}", lean.text.chars().take(1400).collect::<String>());
            }
            let row = [(&full, full_ms), (&lean, lean_ms)].map(|(c, ms)| {
                format!(
                    "{} chars ~{} tok {}ms users={} edits={}",
                    c.text.chars().count(),
                    c.text.len() / 4,
                    ms,
                    c.users,
                    c.edits
                )
            });
            println!("MEASURE {} | full {} | lean {}", name.unwrap_or_default(), row[0], row[1]);
        }
    }
}
