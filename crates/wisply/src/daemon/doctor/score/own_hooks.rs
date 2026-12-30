//! The user's own hooks on Windows: a command that is only a program with its words does not need a shell. Claude Code
//! starts the program itself then, which took 72 instead of 134 ms per call on our PC.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value, json};

use crate::hookform;
use crate::setup::claude_env;

/// Signs a shell gives a meaning. With one of them the line stays with the shell.
const SHELL: &str = "|&;<>$`*?~(){}[]!#%\r\n";
/// Words the shell runs itself, and the shells.
const INNER: [&str; 20] = [
    "bash", "sh", "cmd", "cd", "echo", "exit", "test", "true", "false", "export", "source", "eval", "exec", "set",
    "printf", "type", "command", "env", "pwd", "read",
];
/// Windows puts empty stand-ins for missing programs there.
const STAND_INS: &str = "windowsapps";

/// The words of a line as a shell reads them, or none when only a shell can run it.
fn words(line: &str) -> Option<Vec<String>> {
    let mut out: Vec<String> = Vec::new();
    let (mut word, mut open, mut quote) = (String::new(), false, None);
    let mut signs = line.trim().chars().peekable();
    while let Some(c) = signs.next() {
        match (quote, c) {
            (Some(q), _) if c == q => quote = None,
            (Some('"'), '$' | '`') => return None,
            (Some('"'), '\\') if signs.peek().is_some_and(|n| "\"\\$`".contains(*n)) => return None,
            (Some(_), _) => word.push(c),
            (None, '"' | '\'') => (quote, open) = (Some(c), true),
            (None, ' ' | '\t') => {
                if open || !word.is_empty() {
                    out.push(std::mem::take(&mut word));
                }
                open = false;
            }
            (None, '\\') => return None,
            (None, _) if SHELL.contains(c) => return None,
            (None, _) => word.push(c),
        }
    }
    if quote.is_some() {
        return None;
    }
    if open || !word.is_empty() {
        out.push(word);
    }
    (!out.is_empty()).then_some(out)
}

/// `/c/x` is a path only for the shell; the program itself needs `C:/x`.
fn windows_path(word: &str) -> Option<String> {
    let Some(rest) = word.strip_prefix('/') else { return Some(word.to_string()) };
    let mut signs = rest.chars();
    let drive = signs.next().filter(char::is_ascii_alphabetic)?;
    let rest = signs.as_str();
    rest.starts_with('/').then(|| format!("{}:{rest}", drive.to_ascii_uppercase()))
}

fn program(name: &str, find: &dyn Fn(&str) -> Option<PathBuf>) -> Option<PathBuf> {
    if name.contains('=') || INNER.contains(&name.to_lowercase().trim_end_matches(".exe")) {
        return None;
    }
    let path = if name.contains(['/', '\\']) { PathBuf::from(windows_path(name)?) } else { find(name)? };
    let exe = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe"));
    let real = path.is_absolute() && path.is_file() && !path.to_string_lossy().to_lowercase().contains(STAND_INS);
    let shell = path.file_stem().is_some_and(|s| INNER.contains(&s.to_string_lossy().to_lowercase().as_str()));
    (exe && real && !shell).then_some(path)
}

fn direct(line: &str, find: &dyn Fn(&str) -> Option<PathBuf>) -> Option<(String, Vec<String>)> {
    let all = words(line)?;
    let (first, rest) = all.split_first()?;
    let exe = program(first, find)?.to_string_lossy().replace('\\', "/");
    Some((exe, rest.iter().map(|w| windows_path(w)).collect::<Option<_>>()?))
}

/// Every hook that a shell starts for nothing gets the direct form. How many that were.
fn change(settings: &mut Map<String, Value>, find: &dyn Fn(&str) -> Option<PathBuf>) -> usize {
    let mut count = 0;
    let groups = settings.get_mut("hooks").and_then(Value::as_object_mut).into_iter().flatten();
    let hooks = groups
        .filter_map(|(_, groups)| groups.as_array_mut())
        .flatten()
        .filter_map(|group| group.get_mut("hooks")?.as_array_mut())
        .flatten()
        .filter_map(Value::as_object_mut);
    for hook in hooks {
        let command = hook.get("type").is_some_and(|t| t == "command");
        if !command || hook.contains_key("args") || hook.contains_key("shell") {
            continue;
        }
        let Some((exe, args)) = hook.get("command").and_then(Value::as_str).and_then(|line| direct(line, find)) else {
            continue;
        };
        hook.insert("command".into(), json!(exe));
        hook.insert("args".into(), json!(args));
        count += 1;
    }
    count
}

fn on_path(name: &str) -> Option<PathBuf> {
    super::super::ai::find_program(&[name])
}

/// Claude Code starts a hook itself only from one version on; `version` is what `claude --version` says.
fn able(version: &str) -> bool {
    let number = version.split_whitespace().next().unwrap_or("").replace('.', "-");
    cfg!(windows) && hookform::knows_args(&format!("claude-code_{number}"))
}

/// How many hooks could start without a shell.
pub fn count(file: &Path, version: &str) -> usize {
    if !able(version) {
        return 0;
    }
    claude_env::load(file).map_or(0, |mut settings| change(&mut settings, &on_path))
}

pub fn repair(file: &Path) -> Result<usize, String> {
    let mut settings = claude_env::load(file)?;
    let count = change(&mut settings, &on_path);
    if count > 0 {
        claude_env::save(file, settings)?;
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_with_a_meaning_for_the_shell_stays_with_it() {
        assert_eq!(
            words(r#"python "C:\my files\a.py" -x '' b"#).unwrap(),
            ["python", r"C:\my files\a.py", "-x", "", "b"]
        );
        for line in [
            "a | b",
            "a && b",
            "a > b",
            "a $HOME",
            r#"a "$HOME/x""#,
            "a ~/x",
            "a *.py",
            r"C:\x\a.exe b",
            "a 'b",
            "",
            r#"a "b\"c""#,
            "a %USERPROFILE%",
            "a; b",
            "a # b",
        ] {
            assert_eq!(words(line), None, "{line}");
        }
    }

    #[test]
    fn a_path_of_the_shell_becomes_one_of_windows() {
        assert_eq!(windows_path("/c/x/a.py").as_deref(), Some("C:/x/a.py"));
        assert_eq!(windows_path("C:/x").as_deref(), Some("C:/x"));
        assert_eq!(windows_path("--flag").as_deref(), Some("--flag"));
        assert_eq!((windows_path("/tmp/x"), windows_path("/c")), (None, None));
    }

    #[cfg(windows)]
    #[test]
    fn only_simple_hooks_change_and_everything_else_stays() {
        let dir = std::env::temp_dir().join(format!("wisply-own-hooks-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("WindowsApps")).unwrap();
        for name in ["python.exe", "bash.exe", "node.cmd", "WindowsApps/py.exe"] {
            std::fs::write(dir.join(name), "x").unwrap();
        }
        let find = |name: &str| {
            let names = [format!("{name}.exe"), format!("{name}.cmd"), format!("WindowsApps/{name}.exe")];
            names.iter().map(|n| dir.join(n)).find(|p| p.is_file())
        };
        let hook = |line: &str| json!({"type": "command", "command": line, "timeout": 5});
        let lines =
            ["python C:/h/a.py --x", "bash a.sh", "node a.js", "py a.py", "python a.py | tee b", "A=1 python a.py"];
        let mut settings = json!({"model": "opus", "hooks": {
            "Stop": [{"hooks": lines.map(hook)}],
            "PreToolUse": [{"matcher": "Bash", "hooks": [
                {"type": "command", "command": "python", "args": ["b.py"]},
                {"type": "command", "command": "python b.py", "shell": "powershell"},
                {"type": "prompt", "prompt": "python b.py"},
            ]}],
        }});
        let before = settings.clone();
        assert_eq!(change(settings.as_object_mut().unwrap(), &find), 1);
        let exe = dir.join("python.exe").to_string_lossy().replace('\\', "/");
        let mut wanted = before;
        wanted["hooks"]["Stop"][0]["hooks"][0] =
            json!({"type": "command", "command": exe, "timeout": 5, "args": ["C:/h/a.py", "--x"]});
        assert_eq!(settings, wanted);
        assert_eq!(change(settings.as_object_mut().unwrap(), &find), 0, "a second time there is nothing left");
        assert!(able("2.1.358 (Claude Code)") && !able("2.1.138 (Claude Code)") && !able("2.0.1") && !able(""));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
