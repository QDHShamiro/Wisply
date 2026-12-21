//! The short name of a shell line for the not-cut list of `wisply insight`: the program of its first step that makes
//! output, with the subcommand of tools that have them (`git diff`) or the script a runner starts (`python bench.py`).
//! No arguments, paths or values go into the log.

/// Words that only start the real program: wrappers, timers and shell keywords.
const LEADS: &[&str] = &["rtk", "timeout", "time", "env", "nice", "sudo", "exec", "then", "do", "else", "if", "while"];
/// Steps whose own output is not worth naming.
const QUIET: &[&str] =
    &["cd", "pushd", "export", "set", "echo", "printf", "sleep", "true", "false", ":", "for", "done"];
/// Programs named together with their subcommand.
const TOOLS: &[&str] =
    &["git", "cargo", "npm", "pnpm", "yarn", "npx", "gh", "docker", "go", "dotnet", "wisply", "lighting", "kubectl"];
/// Programs named together with the script they run.
const RUNNERS: &[&str] = &["bash", "sh", "python", "python3", "py", "node", "pwsh", "powershell"];
/// Flags of `git` and friends that take the next word as their value.
const VALUED: &[&str] = &["-C", "-c", "-R", "--repo", "-p", "--manifest-path"];
const HEAD_CHARS: usize = 40;

fn program(word: &str) -> String {
    let base = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let base = base.strip_suffix(".exe").unwrap_or(base);
    base.to_ascii_lowercase()
}

fn lead(word: &str) -> bool {
    LEADS.contains(&word)
        || (word.contains('=') && !word.starts_with('-'))
        || word.trim_end_matches(['s', 'm']).parse::<f64>().is_ok()
}

/// The next word after the flags, `None` when the step ends first.
fn after_flags<'a>(words: &mut impl Iterator<Item = &'a str>) -> Option<&'a str> {
    while let Some(word) = words.next() {
        if VALUED.contains(&word) {
            words.next();
        } else if !word.starts_with('-') {
            return Some(word);
        }
    }
    None
}

fn named(name: String, words: &mut dyn Iterator<Item = &str>) -> String {
    let mut words = words.peekable();
    let next = if TOOLS.contains(&name.as_str()) {
        after_flags(&mut words).filter(|w| w.chars().all(|c| c.is_ascii_lowercase() || c == '-'))
    } else if RUNNERS.contains(&name.as_str()) {
        after_flags(&mut words).filter(|w| w.contains('.')).map(|w| w.rsplit(['/', '\\']).next().unwrap_or(w))
    } else {
        None
    };
    let full = match next {
        Some(word) => format!("{name} {word}"),
        None => name,
    };
    full.chars().take(HEAD_CHARS).collect()
}

/// The name of the first step of `cmd` that makes output, `""` when there is none.
pub(super) fn head(cmd: &str) -> String {
    for step in cmd.split(['\n', ';', '|', '&', '(', ')', '{', '}']) {
        let mut words = step.split_whitespace().map(|w| w.trim_matches(['"', '\'', '`'])).filter(|w| !w.is_empty());
        let Some(first) = words.by_ref().find(|w| !lead(w)) else { continue };
        let name = program(first);
        if QUIET.contains(&name.as_str()) || name.starts_with('#') {
            continue;
        }
        return named(name, &mut words);
    }
    String::new()
}

#[cfg(test)]
mod tests {
    use super::head;

    #[test]
    fn a_shell_line_is_named_by_its_first_real_program_without_arguments() {
        for (cmd, name) in [
            ("cat src/main.rs", "cat"),
            ("cd /e/x && rtk git -C /e/Wisply --no-pager diff HEAD~1", "git diff"),
            ("sed -n '1,80p' SPEC.md", "sed"),
            ("echo start; cargo test -p wisply-squeeze 2>&1 | tail -5", "cargo test"),
            ("W=~/.wisply/bin/wisply.exe; $W todo 298", "$w"),
            ("\"E:/Lighting/bin/lighting.exe\" recall x", "lighting recall"),
            ("timeout 900 bash C:/tmp/mem.sh - x", "bash mem.sh"),
            ("CARGO_BUILD_JOBS=3 python -I scripts/report.py none old", "python report.py"),
            ("gh pr checks 272 -R QDHShamiro/Wisply", "gh pr"),
            ("for f in *.rs; do wc -l $f; done", "wc"),
            ("ls -la", "ls"),
        ] {
            assert_eq!(head(cmd), name, "{cmd}");
        }
        assert_eq!(head("cd /e/x; echo hi"), "");
        assert_eq!(head(""), "");
        assert!(head(&format!("git {}", "a".repeat(80))).chars().count() <= super::HEAD_CHARS);
    }
}
