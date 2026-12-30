use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use super::model::{Units, WRITE_1H, WRITE_5M, measured, percent, read_x};
use super::scan::{OTHER, Session};
use super::{pct, plan, short, state};
use crate::daemon::doctor::ai::{Env, skill_dirs, skill_sizes as skills, text_tokens as tokens};

const LONG_DESCRIPTION: usize = 250;
const BIG_BODY_TOKENS: usize = 3_000;
const LONG_LINE: usize = 120;
const MEMORY_TOKENS: usize = 2_000;
const MIN_LONG_LINE_TOKENS: usize = 500;
const MIN_EXTRA_TOKENS: usize = 50;
const MIN_SHARE: f64 = 0.05;
const EVERYWHERE: &str = "in every session";
const HERE: &str = "in every session of this folder";
const THERE: &str = "in every session there";
const QUIET: [&str; 3] = ["name-only", "off", "user-invocable-only"];
const TEXTS: &str = "texts";
const MANIFEST: &str = "manifest.json";
const UNDONE: &str = "undone";

#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub ok: bool,
    pub text: String,
    pub file: Option<PathBuf>,
}

fn memory(label: String, path: PathBuf, scope: &str) -> Option<Finding> {
    let text = fs::read_to_string(&path).ok()?;
    let size = tokens(text.chars().count());
    let index = scope == THERE && size >= MIN_LONG_LINE_TOKENS;
    let long = if index { text.lines().filter(|l| l.chars().count() > LONG_LINE).count() } else { 0 };
    let ok = size <= MEMORY_TOKENS && long == 0;
    let mut line = format!("{label}: {} tokens {scope}", short(size as u64));
    if size > MEMORY_TOKENS {
        line.push_str(&format!(" (limit {})", short(MEMORY_TOKENS as u64)));
    }
    if long > 0 {
        line.push_str(&format!(", index lines over {LONG_LINE} characters: {long}"));
    }
    Some(Finding { ok, text: line, file: (!ok).then_some(path) })
}

/// The tokens of a rules file that costs too much in every session.
pub fn too_long(path: &Path) -> Option<usize> {
    let size = tokens(fs::read_to_string(path).ok()?.chars().count());
    (size > MEMORY_TOKENS).then_some(size)
}

fn memories(env: &Env) -> Vec<Finding> {
    let rules = [
        ("CLAUDE.md (user)".to_string(), env.claude.join("CLAUDE.md"), EVERYWHERE),
        ("CLAUDE.md (project)".to_string(), env.cwd.join("CLAUDE.md"), HERE),
    ];
    let mut found: Vec<Finding> =
        rules.into_iter().filter_map(|(label, path, scope)| memory(label, path, scope)).collect();
    if !env.auto_memory() {
        return found;
    }
    let mut dirs: Vec<PathBuf> =
        fs::read_dir(env.claude.join("projects")).into_iter().flatten().flatten().map(|e| e.path()).collect();
    dirs.sort();
    let mut fine = 0;
    for dir in dirs {
        let name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        match memory(format!("MEMORY.md ({name})"), dir.join("memory").join("MEMORY.md"), THERE) {
            Some(one) if one.ok => fine += 1,
            Some(one) => found.push(one),
            None => {}
        }
    }
    if fine > 0 {
        found.push(Finding {
            ok: true,
            text: format!("project MEMORY.md files that are short enough: {fine}"),
            file: None,
        });
    }
    found
}

fn carried(sessions: &[Session]) -> BTreeMap<&str, (u64, Units)> {
    let mut all: BTreeMap<&str, (u64, Units)> = BTreeMap::new();
    for s in sessions {
        let starts: Vec<usize> = s.reqs.iter().enumerate().filter(|(_, r)| r.compacted).map(|(i, _)| i).collect();
        for (k, (c, from)) in s.compactions.iter().zip(&starts).enumerate() {
            let first = &s.reqs[*from];
            let write = if first.w5 > first.w1h { WRITE_5M } else { WRITE_1H };
            let rest = starts.get(k + 1).copied().unwrap_or(s.reqs.len()) - from - 1;
            for (name, chars) in &c.skills {
                let slot = all.entry(name.as_str()).or_insert((0, [0.0; OTHER + 1]));
                slot.0 += 1;
                slot.1[c.family.min(OTHER)] += plan::tokens(*chars) as f64 * (write + read_x(c.family) * rest as f64);
            }
        }
    }
    all
}

fn own_skills(env: &Env, sessions: &[Session], settings: &Map<String, Value>) -> Vec<Finding> {
    let modes = settings.get("skillOverrides").and_then(Value::as_object);
    let quiet =
        |name: &str| modes.and_then(|m| m.get(name)).and_then(Value::as_str).is_some_and(|m| QUIET.contains(&m));
    let (again, total) = (carried(sessions), measured(sessions));
    let dirs = skill_dirs(env);
    let mut bodies: Vec<(f64, Finding)> = Vec::new();
    let mut words: Vec<(usize, Finding)> = Vec::new();
    let mut checked = 0;
    for info in skills(env) {
        checked += 1;
        let dir = dirs.iter().find(|d| d.file_name().is_some_and(|n| n.to_string_lossy() == info.name));
        let file = dir.map(|d| d.join("SKILL.md"));
        let extra = tokens(info.description.saturating_sub(LONG_DESCRIPTION));
        if extra >= MIN_EXTRA_TOKENS && !quiet(&info.name) {
            let text = format!(
                "skill {}: description {} characters, {LONG_DESCRIPTION} is enough ({extra} tokens too many in every session)",
                info.name, info.description
            );
            words.push((extra, Finding { ok: false, text, file: file.clone() }));
        }
        let (sent, units) = again.get(info.name.as_str()).copied().unwrap_or_default();
        let (body, share) = (tokens(info.body), percent(&units, &total));
        if body > BIG_BODY_TOKENS && share >= MIN_SHARE {
            let text = format!(
                "skill {}: {} of the cost in 14 days, the {} token body was sent again after {sent} compactions: move reference parts into files it reads on demand",
                info.name,
                pct(share),
                short(body as u64)
            );
            bodies.push((share, Finding { ok: false, text, file }));
        }
    }
    bodies.sort_by(|a, b| b.0.total_cmp(&a.0).then_with(|| a.1.text.cmp(&b.1.text)));
    words.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.text.cmp(&b.1.text)));
    let found: Vec<Finding> = bodies.into_iter().map(|(_, f)| f).chain(words.into_iter().map(|(_, f)| f)).collect();
    if found.is_empty() {
        return vec![Finding {
            ok: true,
            text: format!("{checked} own skills: descriptions and bodies are fine"),
            file: None,
        }];
    }
    found
}

pub fn findings(env: &Env, sessions: &[Session], settings: &Map<String, Value>) -> Vec<Finding> {
    let mut all = memories(env);
    all.extend(own_skills(env, sessions, settings));
    all
}

pub fn failing(all: &[Finding]) -> usize {
    all.iter().filter(|f| !f.ok).count()
}

pub fn snapshot(home: &Path, all: &[Finding], now: u64) -> Result<(PathBuf, usize), String> {
    let mut files: Vec<&PathBuf> = all.iter().filter(|f| !f.ok).filter_map(|f| f.file.as_ref()).collect();
    files.sort();
    files.dedup();
    let dir = state::dir(home).join(TEXTS).join(now.to_string());
    let mut manifest = Vec::new();
    for (n, file) in files.iter().enumerate() {
        let body = fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let copy = format!("{n:03}-{}", file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default());
        wisply_core::save(dir.join(&copy), body).map_err(|e| format!("{}: {e}", dir.display()))?;
        manifest.push(json!({"file": file.to_string_lossy(), "copy": copy}));
    }
    let list = Value::Array(manifest).to_string();
    wisply_core::save(dir.join(MANIFEST), list).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok((dir, files.len()))
}

pub fn restore(dir: &Path) -> Result<Vec<String>, String> {
    let text = fs::read_to_string(dir.join(MANIFEST)).map_err(|e| format!("{}: {e}", dir.display()))?;
    let manifest: Value = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", dir.display()))?;
    let mut lines = Vec::new();
    for entry in manifest.as_array().into_iter().flatten() {
        let (Some(file), Some(copy)) =
            (entry.get("file").and_then(Value::as_str), entry.get("copy").and_then(Value::as_str))
        else {
            continue;
        };
        let old = fs::read(dir.join(copy)).map_err(|e| format!("{copy}: {e}"))?;
        let now = fs::read(file).unwrap_or_default();
        if now == old {
            lines.push(format!("unchanged {file}"));
            continue;
        }
        wisply_core::save(dir.join(UNDONE).join(copy), now).map_err(|e| format!("{copy}: {e}"))?;
        wisply_core::save(file, old).map_err(|e| format!("{file}: {e}"))?;
        lines.push(format!("put back {file}"));
    }
    lines.push(format!("the versions from before the undo are in {}", dir.join(UNDONE).display()));
    Ok(lines)
}

#[cfg(test)]
pub mod tests {
    use super::super::scan::{Compaction, Req};
    use super::*;

    pub fn scratch(tag: &str) -> (PathBuf, Env) {
        let root = std::env::temp_dir().join(format!("wisply-lean-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        let claude = root.join("claude");
        let cwd = root.join("work");
        fs::create_dir_all(claude.join("skills")).unwrap();
        fs::create_dir_all(&cwd).unwrap();
        let env = Env { user: root.clone(), claude: claude.clone(), config: claude.join(".claude.json"), cwd };
        (root, env)
    }

    pub fn skill(env: &Env, name: &str, description: &str, body: &str) {
        let dir = env.claude.join("skills").join(name);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("SKILL.md"), format!("---\nname: {name}\ndescription: {description}\n---\n{body}")).unwrap();
    }

    #[test]
    fn long_texts_fail_with_their_cost_and_quiet_skills_are_skipped() {
        let (root, env) = scratch("check");
        fs::write(env.claude.join("CLAUDE.md"), "short rules\n").unwrap();
        let memory = env.claude.join("projects").join("C--work").join("memory");
        fs::create_dir_all(&memory).unwrap();
        fs::write(memory.join("MEMORY.md"), format!("- {}\n", "x".repeat(9_000))).unwrap();
        for (project, body) in
            [("C--calm", "- [note](note.md)\n".to_string()), ("C--wide", format!("- {}\n", "y".repeat(2_000)))]
        {
            let dir = env.claude.join("projects").join(project).join("memory");
            fs::create_dir_all(&dir).unwrap();
            fs::write(dir.join("MEMORY.md"), body).unwrap();
        }
        fs::write(env.cwd.join("CLAUDE.md"), "z".repeat(1_000)).unwrap();
        fs::create_dir_all(env.claude.join("memory")).unwrap();
        fs::write(env.claude.join("memory").join("MEMORY.md"), "x".repeat(20_000)).unwrap();
        skill(&env, "talky", &"d".repeat(650), "body");
        skill(&env, "wordy", &"d".repeat(440), "body");
        skill(&env, "hidden", &"d".repeat(650), "body");
        skill(&env, "heavy", "short", &"b".repeat(16_000));
        skill(&env, "calm", "short", &"b".repeat(16_000));
        let settings: Map<String, Value> =
            serde_json::from_str(r#"{"skillOverrides":{"hidden":"name-only"}}"#).unwrap();
        let resent = Compaction { skills: vec![("heavy".to_string(), 16_000)], ..Compaction::default() };
        let rare = Compaction { skills: vec![("calm".to_string(), 16_000)], ..Compaction::default() };
        let mut compactions = vec![resent; 300];
        compactions.push(rare);
        let turn = |compacted: bool| Req { ctx: 200_000, read: 200_000, compacted, ..Req::default() };
        let reqs = (0..3_010).map(|i| turn(i % 10 == 0)).collect();
        let sessions = [Session { reqs, compactions, ..Session::default() }];
        let all = findings(&env, &sessions, &settings);
        let texts: Vec<(bool, &str)> = all.iter().map(|f| (f.ok, f.text.as_str())).collect();
        assert_eq!(
            texts,
            [
                (true, "CLAUDE.md (user): 3 tokens in every session"),
                (true, "CLAUDE.md (project): 250 tokens in every session of this folder"),
                (false, "MEMORY.md (C--wide): 501 tokens in every session there, index lines over 120 characters: 1"),
                (
                    false,
                    "MEMORY.md (C--work): 2.3k tokens in every session there (limit 2.0k), index lines over 120 characters: 1"
                ),
                (true, "project MEMORY.md files that are short enough: 1"),
                (
                    false,
                    "skill heavy: 9.8 % of the cost in 14 days, the 4.0k token body was sent again after 300 compactions: move reference parts into files it reads on demand"
                ),
                (
                    false,
                    "skill talky: description 650 characters, 250 is enough (100 tokens too many in every session)"
                ),
            ]
        );
        assert_eq!(failing(&all), 4);
        fs::write(env.claude.join("settings.json"), r#"{"autoMemoryEnabled":false}"#).unwrap();
        let rest = findings(&env, &sessions, &settings);
        assert!(failing(&rest) == 2 && rest.iter().all(|f| !f.text.contains("MEMORY.md")));
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn texts_are_copied_before_a_rewrite_and_undo_puts_them_back() {
        let (root, env) = scratch("texts");
        let file = env.claude.join("CLAUDE.md");
        fs::write(&file, "x".repeat(9_000)).unwrap();
        let all = findings(&env, &[], &Map::new());
        assert_eq!(all.len(), 2);
        assert!(all[1].ok && all[1].text.starts_with("0 own skills"));
        let (dir, count) = snapshot(&root, &all, 77).unwrap();
        assert_eq!(count, 1);
        assert_eq!(restore(&dir).unwrap()[0], format!("unchanged {}", file.to_string_lossy()));
        fs::write(&file, "short").unwrap();
        assert_eq!(restore(&dir).unwrap()[0], format!("put back {}", file.to_string_lossy()));
        assert_eq!(fs::read_to_string(&file).unwrap().len(), 9_000);
        assert_eq!(fs::read_to_string(dir.join("undone").join("000-CLAUDE.md")).unwrap(), "short");
        let _ = fs::remove_dir_all(root);
    }
}
