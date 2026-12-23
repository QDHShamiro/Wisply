use std::fs;
use std::path::Path;
use std::time::Instant;

use wisply_code::Index;
use wisply_squeeze::commas;

use super::{Fact, Job, Row, Tool};
use crate::daemon::Daemon;

pub const NAME: &str = "strip_ansi";
const ASK: &str = "remove colour escape codes from terminal output";
const WHY: &str = "closest by name, comment and body";
const ANSWER_FILES: usize = 8;
const MIN_WORD: usize = 5;
const TEST_FILE: &str = "tests.rs";
const MANIFEST: &str = "[package]\nname = \"squeeze\"\nversion = \"0.1.0\"\nedition = \"2024\"\n";
const WARM: &str = "pub fn warm() {}\n";

macro_rules! sources {
    ($($path:literal),* $(,)?) => {
        &[$((concat!("src/", $path), include_str!(concat!("../../../../../wisply-squeeze/src/", $path)))),*]
    };
}

pub const FILES: &[(&str, &str)] = sources![
    "json.rs",
    "lib.rs",
    "log.rs",
    "log/tests.rs",
    "oracle.rs",
    "pat.rs",
    "pat/norm.rs",
    "pat/shape.rs",
    "pat/tests.rs",
    "short.rs",
    "text.rs",
    "tool.rs",
    "web.rs",
];

pub fn name_facts() -> Vec<Fact> {
    let call = format!("{NAME}(");
    FILES
        .iter()
        .filter(|(path, _)| !path.ends_with(TEST_FILE))
        .flat_map(|(path, text)| {
            let call = call.clone();
            text.lines()
                .enumerate()
                .filter(move |(_, line)| line.contains(&call))
                .map(move |(n, _)| Fact::place(path.trim_start_matches("src/"), n + 1))
        })
        .collect()
}

pub fn grep(hit: impl Fn(&str) -> bool) -> String {
    let mut out = Vec::new();
    for (path, text) in FILES {
        out.extend(text.lines().enumerate().filter(|(_, l)| hit(l)).map(|(n, l)| format!("{path}:{}:{l}", n + 1)));
    }
    out.join("\n")
}

fn question_words() -> Vec<String> {
    ASK.split_whitespace().filter(|w| w.len() >= MIN_WORD).map(str::to_lowercase).collect()
}

fn write(root: &Path) -> std::io::Result<()> {
    for (path, text) in FILES {
        let file = root.join(path);
        if let Some(dir) = file.parent() {
            fs::create_dir_all(dir)?;
        }
        fs::write(file, text)?;
    }
    fs::write(root.join("Cargo.toml"), MANIFEST)
}

type Db<T> = Result<T, wisply_code::DbError>;

struct Asked {
    built: u128,
    read: usize,
    left: usize,
    name: (String, u128),
    meant: (String, u128),
}

fn mapped(d: &Daemon, root: &Path) -> Db<(Index, usize, u128)> {
    let mut index = Index::open(&d.home, root)?;
    let t = Instant::now();
    let read = index.refresh()?;
    Ok((index, read, t.elapsed().as_millis()))
}

fn thrown_away(index: Index) {
    let file = index.db.path().map(String::from);
    drop(index);
    for end in ["", "-wal", "-shm"] {
        let _ = file.as_ref().map(|f| fs::remove_file(format!("{f}{end}")));
    }
}

fn ask(d: &Daemon, base: &Path, root: &Path) -> Db<Asked> {
    let warm = base.join("warm").join("src");
    let _ = fs::create_dir_all(&warm).and_then(|()| fs::write(warm.join("lib.rs"), WARM));
    thrown_away(mapped(d, &base.join("warm"))?.0);
    let (mut index, read, built) = mapped(d, root)?;
    let left = index.left;
    let t = Instant::now();
    let name = index.lookup(NAME)?;
    let name = (name, t.elapsed().as_millis());
    let t = Instant::now();
    let meant = index.by_name(ASK, WHY, ANSWER_FILES)?;
    let meant = (meant, t.elapsed().as_millis());
    thrown_away(index);
    Ok(Asked { built, read, left, name, meant })
}

fn graphify(tool: &Tool, root: &Path, name: &mut Job, meaning: &mut Job, facts: &[Fact], meant: &[Fact]) {
    let Some((_, built)) = tool.run(&["extract", ".", "--no-description", "--no-label"], Some(root)) else {
        return;
    };
    name.rows.extend(tool.row(&format!("graphify explain {NAME}"), &["explain", NAME], Some(root), facts));
    meaning.rows.extend(tool.row("graphify query \"<question>\"", &["query", ASK], Some(root), meant));
    let note = format!(
        "graphify {} built its graph in {built} ms, without its LLM description pass (that pass needs an API key)",
        tool.version
    );
    name.notes.push(note.clone());
    meaning.notes.push(note);
}

pub fn jobs(d: &Daemon, base: &Path, alone: bool) -> Vec<Job> {
    let lines: usize = FILES.iter().map(|(_, t)| t.lines().count()).sum();
    let input = format!("{} Rust files, {} lines (wisply's own squeeze crate)", FILES.len(), commas(lines));
    let facts = name_facts();
    let meant = vec![Fact::text(NAME)];
    let mut name =
        Job::new("find code by name", format!("where is {NAME} defined and called, in {input}"), facts.len());
    let mut meaning = Job::new("find code by meaning", format!("\"{ASK}\", in {input}"), meant.len());
    name.rows.push(Row::hand(&format!("grep -rn {NAME}"), &grep(|l| l.contains(NAME)), &facts));
    let words = question_words();
    let by_words = grep(|l| {
        let low = l.to_lowercase();
        words.iter().any(|w| low.contains(w))
    });
    meaning.rows.push(Row::hand("grep the words of the question", &by_words, &meant));
    let whole: Vec<&str> = FILES.iter().map(|(_, t)| *t).collect();
    meaning.rows.push(Row::hand("read every file", &whole.join("\n"), &meant));
    let root = base.join("code");
    let asked = write(&root).map_err(|e| e.to_string()).and_then(|()| ask(d, base, &root).map_err(|e| e.to_string()));
    match asked {
        Ok(a) => {
            name.rows.push(Row::wisply(&format!("wisply code {NAME}"), &a.name.0, a.name.1, &facts));
            meaning.rows.push(Row::wisply("wisply code \"<question>\"", &a.meant.0, a.meant.1, &meant));
            let note = if a.read == 0 && a.left > 0 {
                format!(
                    "wisply could not load its Rust parser, {} files stayed unread (it downloads once, is the net down?)",
                    a.left
                )
            } else {
                format!("wisply built its code map in {} ms ({} files)", a.built, a.read)
            };
            name.notes.push(note.clone());
            meaning.notes.push(note);
        }
        Err(e) => {
            name.notes.push(format!("wisply could not build its code map ({e})"));
            meaning.notes.push(format!("wisply could not build its code map ({e})"));
        }
    }
    if let Some(tool) = Tool::find("graphify", alone) {
        graphify(&tool, &root, &mut name, &mut meaning, &facts, &meant);
    }
    vec![name, meaning]
}
