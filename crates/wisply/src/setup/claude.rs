use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use super::{about, claude_env};
use crate::daemon::config;

/// What Claude Code needs to run Wisply without a prompt: the CLI, the CLI behind rtk and the plugin's MCP tool.
pub const RULES: [&str; 3] = ["Bash(wisply *)", "Bash(rtk wisply *)", "mcp__plugin_wisply_wisply__wisply"];

/// The Wisply rules for CLAUDE.md and AGENTS.md.
pub const BLOCK: [&str; 6] = [
    "## Wisply",
    "- Browser/PC: the wisply skill (`wisply` command); Claude in Chrome only as a fallback.",
    "- Task builds on earlier decisions, fixes or habits: `wisply recall \"<words, also in English>\"`; save learnings with `wisply remember`.",
    "- Several steps: one `wisply codemode` script, not many single calls. First `wisply routines -f <word>`;",
    "  a fitting one runs with `wisply run <name> k=v`. A new one gets `--name <what-it-does>`, values `--arg k=v`.",
    "- Read a file before editing it. No polling in short loops; wait for the notification.",
];

/// The "Several steps" lines of BLOCK: the plugin's session start says them, see `start_says_it`.
const STEPS: std::ops::Range<usize> = 3..5;

/// The one line older setups wrote; the block takes its place.
const OLD_RECALL: &str = "- Task builds on earlier decisions, fixes or habits: `wisply recall \"<words>\"`; save learnings with `wisply remember`.";
const OLD_LINE: &str = "- **Browser/PC:** use the wisply skill (`wisply` command) for all browser and desktop UI work; Claude in Chrome only as a fallback.";

/// The user CLAUDE.md next to the settings file (honors CLAUDE_CONFIG_DIR).
pub fn memory_file() -> PathBuf {
    claude_env::settings_file().with_file_name("CLAUDE.md")
}

/// Codex's AGENTS.md (honors CODEX_HOME). Setup only writes it when it is there.
pub fn agents_file() -> PathBuf {
    crate::update::codex_dir().join("AGENTS.md")
}

fn object<'a>(map: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Map<String, Value>> {
    map.entry(key).or_insert_with(|| Value::Object(Map::new())).as_object_mut()
}

/// Adds the rules from RULES that `permissions.allow` lacks and returns them; every other rule stays.
pub fn allow(file: &Path) -> Result<Vec<&'static str>, String> {
    let mut map = claude_env::load(file)?;
    let by_hand = || format!("{}: permissions.allow is not a list, add {} by hand", file.display(), RULES.join(", "));
    let perms = object(&mut map, "permissions").ok_or_else(by_hand)?;
    let list = perms.entry("allow").or_insert_with(|| Value::Array(Vec::new())).as_array_mut().ok_or_else(by_hand)?;
    let added: Vec<&str> = RULES.iter().copied().filter(|r| !list.iter().any(|v| v.as_str() == Some(r))).collect();
    if added.is_empty() {
        return Ok(added);
    }
    list.extend(added.iter().map(|r| Value::from(*r)));
    claude_env::save(file, map)?;
    Ok(added)
}

/// Sets how freely Claude Code works when a session starts. True when that is new.
pub fn start_mode(file: &Path, mode: &str) -> Result<bool, String> {
    let mut map = claude_env::load(file)?;
    let perms = object(&mut map, "permissions")
        .ok_or_else(|| format!("{}: permissions has an unknown form, left alone", file.display()))?;
    if perms.get("defaultMode").and_then(Value::as_str) == Some(mode) {
        return Ok(false);
    }
    perms.insert("defaultMode".into(), mode.into());
    claude_env::save(file, map)?;
    Ok(true)
}

/// Takes the RULES out of `permissions.allow` again (uninstall). True when one was there.
pub fn disallow(file: &Path) -> Result<bool, String> {
    if !file.is_file() {
        return Ok(false);
    }
    let mut map = claude_env::load(file)?;
    let Some(list) = map.get_mut("permissions").and_then(|p| p.get_mut("allow")).and_then(Value::as_array_mut) else {
        return Ok(false);
    };
    let before = list.len();
    list.retain(|v| !v.as_str().is_some_and(|r| RULES.contains(&r)));
    if list.len() == before {
        return Ok(false);
    }
    claude_env::save(file, map)?;
    Ok(true)
}

pub fn read(file: &Path) -> Result<String, String> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(String::new()),
        Err(e) => Err(format!("cannot read {}: {e}", file.display())),
    }
}

fn write(file: &Path, lines: &[&str], eol: &str) -> Result<(), String> {
    let mut out = lines.join(eol);
    if !out.is_empty() {
        out.push_str(eol);
    }
    save(file, &out)
}

pub fn save(file: &Path, text: &str) -> Result<(), String> {
    if let Some(dir) = file.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("cannot create {}: {e}", dir.display()))?;
    }
    wisply_core::save(file, text).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

pub fn eol(text: &str) -> &'static str {
    if text.contains("\r\n") { "\r\n" } else { "\n" }
}

/// True when each Claude Code session gets the several-steps rule from the plugin's session start hook.
pub fn start_says_it(settings: &Path, home: &Path) -> bool {
    let map = claude_env::load(settings).unwrap_or_default();
    let plugins = map.get("enabledPlugins").and_then(Value::as_object);
    let plugin = plugins.is_some_and(|p| p.iter().any(|(k, v)| k.starts_with("wisply@") && *v == true));
    let hooks = map.get("disableAllHooks").and_then(Value::as_bool) != Some(true);
    let cfg = config::load(home);
    plugin && hooks && config::on(&cfg, "memory") && config::on(&cfg, "codemode")
}

fn block(short: bool) -> Vec<&'static str> {
    BLOCK.iter().enumerate().filter(|(i, _)| !short || !STEPS.contains(i)).map(|(_, l)| *l).collect()
}

/// Where the block stands, also with the line about recall as setup wrote it before.
fn find(lines: &[&str], block: &[&str]) -> Option<usize> {
    let same = |l: &str, b: &str| l.trim_end() == b || (b == BLOCK[2] && l.trim_end() == OLD_RECALL);
    lines.windows(block.len()).position(|w| w.iter().zip(block).all(|(l, b)| same(l, b)))
}

/// Puts the block at the end of the file, in place of the old one-line rule. A block setup wrote before is changed
/// to the wanted length; a file with other lines about Wisply stays as it is. Keeps the file's line endings.
pub fn add_block(file: &Path, short: bool) -> Result<bool, String> {
    let text = read(file)?;
    let (wanted, other) = (block(short), block(!short));
    let mut lines: Vec<&str> = text.lines().collect();
    for old in [&other, &wanted] {
        let Some(at) = find(&lines, old) else { continue };
        if lines[at..at + old.len()].iter().map(|l| l.trim_end()).eq(wanted.iter().copied()) {
            return Ok(false);
        }
        lines.splice(at..at + old.len(), wanted.iter().copied());
        write(file, &lines, eol(&text))?;
        return Ok(true);
    }
    let theirs = |l: &str| l.trim_end() != OLD_LINE && !about::marker(l) && l.to_lowercase().contains("wisply");
    if text.lines().any(theirs) {
        return Ok(false);
    }
    let mut lines: Vec<&str> = text.lines().filter(|l| l.trim_end() != OLD_LINE).collect();
    while lines.last().is_some_and(|l| l.trim().is_empty()) {
        lines.pop();
    }
    if !lines.is_empty() {
        lines.push("");
    }
    lines.extend(wanted);
    write(file, &lines, eol(&text))?;
    Ok(true)
}

/// Takes the block (or the old line) out again (uninstall); lines the user wrote stay.
pub fn remove_block(file: &Path) -> Result<bool, String> {
    let Ok(text) = fs::read_to_string(file) else { return Ok(false) };
    let mut lines: Vec<&str> = text.lines().collect();
    let before = lines.len();
    let ours = [block(false), block(true)];
    if let Some((at, len)) = ours.iter().find_map(|b| Some((find(&lines, b)?, b.len()))) {
        lines.drain(at..at + len);
        if at > 0 && lines[at - 1].trim().is_empty() {
            lines.remove(at - 1);
        }
    }
    lines.retain(|l| l.trim_end() != OLD_LINE);
    if lines.len() == before {
        return Ok(false);
    }
    write(file, &lines, eol(&text))?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-claude-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn allow_adds_only_the_missing_rules_and_keeps_the_rest() {
        let dir = temp("allow");
        let file = dir.join("settings.json");
        fs::write(
            &file,
            r#"{"model":"x","permissions":{"allow":["Bash(git *)","Bash(wisply *)"],"deny":["Read(.env)"]}}"#,
        )
        .unwrap();
        assert_eq!(allow(&file).unwrap(), vec!["Bash(rtk wisply *)", "mcp__plugin_wisply_wisply__wisply"]);
        let v: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["model"], "x");
        assert_eq!(v["permissions"]["deny"][0], "Read(.env)");
        assert_eq!(v["permissions"]["allow"].as_array().unwrap().len(), 4);
        assert!(allow(&file).unwrap().is_empty());
        fs::remove_file(&file).unwrap();
        assert_eq!(allow(&file).unwrap().len(), 3);
        fs::write(&file, r#"{"permissions":{"allow":"Bash"}}"#).unwrap();
        assert!(allow(&file).unwrap_err().contains("by hand"));
        fs::write(
            &file,
            r#"{"permissions":{"allow":["Bash(git *)","Bash(wisply *)","mcp__plugin_wisply_wisply__wisply"]}}"#,
        )
        .unwrap();
        assert!(disallow(&file).unwrap() && !disallow(&file).unwrap());
        let v: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!(v["permissions"]["allow"], serde_json::json!(["Bash(git *)"]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_start_mode_is_set_next_to_the_other_rights() {
        let dir = temp("mode");
        let file = dir.join("settings.json");
        fs::write(&file, r#"{"model":"x","permissions":{"deny":["Read(.env)"]}}"#).unwrap();
        assert!(start_mode(&file, "auto").unwrap() && !start_mode(&file, "auto").unwrap());
        let v: Value = serde_json::from_str(&fs::read_to_string(&file).unwrap()).unwrap();
        assert_eq!((&v["permissions"]["defaultMode"], &v["model"]), (&"auto".into(), &"x".into()));
        assert_eq!(v["permissions"]["deny"][0], "Read(.env)");
        fs::write(&file, r#"{"permissions":7}"#).unwrap();
        assert!(start_mode(&file, "auto").unwrap_err().contains("left alone"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_block_goes_in_once_and_never_next_to_own_wisply_rules() {
        let dir = temp("block");
        let file = dir.join("CLAUDE.md");
        let (crlf, lf) = (BLOCK.join("\r\n"), BLOCK.join("\n"));
        fs::write(&file, "# Me\r\n- be short").unwrap();
        assert!(add_block(&file, false).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), format!("# Me\r\n- be short\r\n\r\n{crlf}\r\n"));
        assert!(!add_block(&file, false).unwrap());
        fs::write(&file, "- run `Wisply recall` first\n").unwrap();
        assert!(!add_block(&file, false).unwrap());
        fs::write(&file, format!("# Me\n{OLD_LINE}\n- be short\n")).unwrap();
        assert!(add_block(&file, false).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), format!("# Me\n- be short\n\n{lf}\n"));
        fs::remove_file(&file).unwrap();
        assert!(add_block(&file, false).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), format!("{lf}\n"));
        fs::write(&file, format!("# Me\r\n\r\n{crlf}\r\n- own wisply rule\r\n")).unwrap();
        assert!(remove_block(&file).unwrap() && !remove_block(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "# Me\r\n- own wisply rule\r\n");
        fs::write(&file, format!("# Me\n{OLD_LINE}\n")).unwrap();
        assert!(remove_block(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "# Me\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_steps_rule_is_left_out_only_where_the_session_start_says_it() {
        let home = temp("start-says");
        let settings = home.join("settings.json");
        let says = |json: &str, cfg: &str| {
            fs::write(&settings, json).unwrap();
            fs::write(home.join("config.json"), cfg).unwrap();
            start_says_it(&settings, &home)
        };
        let plugin = r#"{"enabledPlugins":{"wisply@wisply":true}}"#;
        assert!(says(plugin, "{}"));
        assert!(!says(plugin, r#"{"memory":false}"#));
        assert!(!says(plugin, r#"{"codemode":false}"#));
        assert!(!says(r#"{"enabledPlugins":{"wisply@wisply":false,"other@wisply":true}}"#, "{}"));
        assert!(!says(r#"{"enabledPlugins":{"wisply@wisply":true},"disableAllHooks":true}"#, "{}"));
        assert!(!says("{}", "{}"));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn a_block_setup_wrote_changes_its_length_and_own_lines_stay() {
        let dir = temp("short");
        let file = dir.join("CLAUDE.md");
        let (full, short) = (block(false).join("\r\n"), block(true).join("\r\n"));
        assert!(!short.contains("codemode") && short.contains("wisply recall") && full.contains("codemode"));
        let around = |b: &str| format!("# Me\r\n\r\n{b}\r\n- own wisply rule\r\n");
        fs::write(&file, around(&full)).unwrap();
        assert!(!add_block(&file, false).unwrap());
        assert!(add_block(&file, true).unwrap() && !add_block(&file, true).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), around(&short));
        assert!(add_block(&file, false).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), around(&full));
        let before = |b: &str| around(b).replace(BLOCK[2], OLD_RECALL);
        fs::write(&file, before(&full)).unwrap();
        assert!(add_block(&file, false).unwrap() && !add_block(&file, false).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), around(&full), "the line about recall is brought up to date");
        fs::write(&file, before(&full)).unwrap();
        assert!(remove_block(&file).unwrap(), "and an old block can still be taken out");
        fs::write(&file, around(&short)).unwrap();
        assert!(remove_block(&file).unwrap() && !remove_block(&file).unwrap());
        assert_eq!(fs::read_to_string(&file).unwrap(), "# Me\r\n- own wisply rule\r\n");
        let _ = fs::remove_dir_all(&dir);
    }
}
