use std::fs;
use std::path::{Path, PathBuf};

use super::{Env, Level, Row, row};

const CHARS_PER_TOKEN: usize = 4;
const WARN_CHARS: usize = 40_000;
const KILO: f64 = 1000.0;

fn sanitized(cwd: &Path) -> String {
    cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

pub fn instruction_files(env: &Env) -> Vec<PathBuf> {
    let mut files = vec![env.claude.join("CLAUDE.md")];
    for dir in env.cwd.ancestors() {
        files.extend([dir.join("CLAUDE.md"), dir.join("CLAUDE.local.md"), dir.join(".claude").join("CLAUDE.md")]);
    }
    if env.auto_memory() {
        files.push(env.claude.join("projects").join(sanitized(&env.cwd)).join("memory").join("MEMORY.md"));
    }
    let mut seen: Vec<PathBuf> = Vec::new();
    for file in files.into_iter().filter(|f| f.is_file()) {
        let key = fs::canonicalize(&file).unwrap_or_else(|_| file.clone());
        if !seen.contains(&key) {
            seen.push(key);
        }
    }
    seen
}

fn chars_of(path: &Path) -> usize {
    fs::read_to_string(path).map_or(0, |t| t.chars().count())
}

fn tokens(chars: usize) -> usize {
    chars / CHARS_PER_TOKEN
}

fn k(n: usize) -> String {
    if n as f64 >= KILO { format!("{:.1}k", n as f64 / KILO) } else { n.to_string() }
}

pub fn rows(env: &Env) -> Vec<Row> {
    let files = instruction_files(env);
    let mut rows = Vec::new();
    let mut parts = Vec::new();
    for file in &files {
        let chars = chars_of(file);
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        parts.push(format!("{name} {} chars (~{} tokens est.)", k(chars), k(tokens(chars))));
        if chars > WARN_CHARS {
            rows.push(row(
                Level::Warn,
                "context",
                format!(
                    "{} is {} chars, over the {} size Claude Code warns about",
                    file.display(),
                    k(chars),
                    k(WARN_CHARS)
                ),
                "cut what a session can read from the code itself, move task workflows into a skill",
            ));
        }
    }
    let loaded = if parts.is_empty() { "no instruction files".to_string() } else { parts.join(", ") };
    rows.insert(0, row(Level::Ok, "context", format!("loaded in every session here: {loaded}"), ""));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn instruction_files_are_named_and_a_big_one_is_a_warning() {
        let root = std::env::temp_dir().join(format!("lt-cd-context-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let (claude, cwd) = (root.join("claude"), root.join("proj"));
        let env =
            Env { user: root.clone(), claude: claude.clone(), config: root.join(".claude.json"), cwd: cwd.clone() };
        let memory = claude.join("projects").join(sanitized(&cwd)).join("memory");
        fs::create_dir_all(&memory).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        fs::write(claude.join("CLAUDE.md"), "x".repeat(400)).unwrap();
        fs::write(cwd.join("CLAUDE.md"), "y".repeat(40_001)).unwrap();
        fs::write(memory.join("MEMORY.md"), "- note\n").unwrap();
        let found = rows(&env);
        let text = &found[0].text;
        assert!(
            text.contains("CLAUDE.md 400 chars (~100 tokens est.)") && text.contains("MEMORY.md 7 chars"),
            "{text}"
        );
        assert!(found.iter().any(|r| r.level == Level::Warn && r.text.contains("40.0k chars")), "{}", found[1].text);
        fs::write(claude.join("settings.json"), r#"{"autoMemoryEnabled":false}"#).unwrap();
        assert!(!rows(&env)[0].text.contains("MEMORY.md"));
        assert_eq!(sanitized(Path::new("C:\\Users\\Gigabyte")), "C--Users-Gigabyte");
        fs::remove_dir_all(&root).unwrap();
    }
}
