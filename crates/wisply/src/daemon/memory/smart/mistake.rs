//! Which red results are mistakes. A search without a hit, a list with one name missing at the end or a time limit ends
//! red as well, and so does a step that the app wants to ask about first. That says nothing about how well the AI worked.

use std::sync::LazyLock;

use regex::Regex;

const TAGS: [&str; 2] = ["<tool_use_error>", "</tool_use_error>"];
const EXIT: &str = "Exit code";
const TRACEBACK: &str = "Traceback (most recent call last)";
/// Only follows from something else: another call failed, or the user said no.
const NO_FAULT: [&str; 3] = ["Cancelled: parallel tool call", "The user doesn", "Permission to use"];
/// The app or a hook held the step back to ask or to check it. That is a rule of this PC and not a mistake.
const HELD_BACK: [&str; 12] = [
    "checked before it runs",
    "in braces can run any code",
    "requires approval",
    "require approval",
    "require explicit approval",
    "needs approval",
    "requested permissions to",
    "Permission for this",
    "auto mode classifier",
    "not a judgement against",
    "changes working directory",
    "hook error:",
];
/// An error stands at the start of its line. Further in, or behind a quote, it is mostly text that a command printed.
const LINE_MAX: usize = 300;

static SAYS_ERROR: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r#"(?i)^[^"'(`|]{0,60}?(?:\b(?:error|fatal|panic|exception)(?:\[\w+\])?:|\w(?:error|exception)\b)|^error\b|"#,
        r"no such file or directory|command not found|is not recognized|permission denied|unexpected eof|syntax error|",
        r"panicked at|cannot (?:find|access|open|stat)\b"
    ))
    .expect("error pattern")
});
static PYTHON_ENDS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[\w.]+(?:Error|Exception|Interrupt|Exit)\b").expect("python pattern"));

/// Most of these are pictures and outputs that are read in the same moment in which they are made.
const PATHS: &str = "Read only paths you have seen in a listing, otherwise run Glob first, and read what a command \
                     makes only after it succeeded";
/// What helps against the mistakes that every AI makes, found by a part of their text.
const ADVICE: [(&str, &str); 9] = [
    ("File does not exist", PATHS),
    ("o such file or directory", PATHS),
    // `python -I` does not read PYTHONIOENCODING or PYTHONUTF8, the switch works with it too.
    ("UnicodeEncodeError", "Start Python with -X utf8"),
    ("UnicodeDecodeError", "Start Python with -X utf8"),
    ("has not been read yet", "Read a file before you change it"),
    ("has been modified since read", "Read a file again right before you change it"),
    ("String to replace not found", "Copy the old text of an edit from a fresh read"),
    ("command not found", "Check with command -v whether a program is there"),
    ("ModuleNotFoundError", "Check whether a Python package is there before a script needs it"),
];

pub fn advice(text: &str) -> Option<&'static str> {
    ADVICE.iter().find(|(part, _)| text.contains(part)).map(|(_, help)| *help)
}

/// The line that says what went wrong, or nothing when nobody made a mistake.
pub fn mistake(text: &str) -> Option<String> {
    let text = TAGS.iter().fold(text.to_string(), |t, tag| t.replace(tag, ""));
    let mut lines = text.lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
    let first = *lines.peek()?;
    let shell = first.starts_with(EXIT);
    if NO_FAULT.iter().any(|n| first.starts_with(n)) || !shell && HELD_BACK.iter().any(|h| first.contains(h)) {
        return None;
    }
    if shell {
        lines.next();
    } else if !first.starts_with(TRACEBACK) {
        return Some(first.to_string());
    }
    while let Some(line) = lines.next() {
        if line.starts_with(TRACEBACK) {
            let rest: Vec<&str> = lines.collect();
            return rest.iter().find(|l| PYTHON_ENDS.is_match(l)).or(rest.last()).map(ToString::to_string);
        }
        let head: String = line.chars().take(LINE_MAX).collect();
        if SAYS_ERROR.is_match(&head) {
            return Some(head);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_red_result_without_an_error_is_no_mistake() {
        for fine in [
            "",
            "Exit code 1",
            "Exit code 1\nnms\npaper-server.jar",
            "Exit code 2\n513:**Why drive a live Editor** `list`, and `eval` round-trip",
            "Exit code 1\nsrc/a.rs:7:    return Err(\"error: no name\");",
            "Exit code 124\n(Bash returned no output. A program that `timeout` stops can lose what it has printed)",
            "<tool_use_error>Cancelled: parallel tool call Bash(ls) errored</tool_use_error>",
            "A variable in this command can't be checked before it runs",
            "This Bash command contains multiple operations. The following part requires approval: npm test",
            "Claude requested permissions to edit C:\\a.rs which is a sensitive file.",
            "PreToolUse:Bash hook error: edits are locked",
        ] {
            assert_eq!(mistake(fine), None, "{fine}");
        }
    }

    #[test]
    fn the_line_that_says_what_went_wrong_is_found() {
        for (text, line) in [
            ("<tool_use_error>File does not exist.</tool_use_error>", "File does not exist."),
            (
                "Exit code 2\na.txt\nls: cannot access 'b': No such file or directory",
                "ls: cannot access 'b': No such file or directory",
            ),
            ("Exit code 101\n   Compiling x\nerror[E0308]: mismatched types\nmore", "error[E0308]: mismatched types"),
            (
                "Exit code 1\nok\nTraceback (most recent call last):\n  File \"a\", line 1\nKeyError: 'rows'\nrc 1",
                "KeyError: 'rows'",
            ),
            (
                "Traceback (most recent call last):\n  File \"a\"\njson.decoder.JSONDecodeError: Extra data",
                "json.decoder.JSONDecodeError: Extra data",
            ),
            ("Exit code 1\njava.lang.AssertionError: Timed out", "java.lang.AssertionError: Timed out"),
            ("Exit code 127\nbash: foo: command not found", "bash: foo: command not found"),
            ("Exit code 1\nerror: this step requires approval", "error: this step requires approval"),
        ] {
            assert_eq!(mistake(text).as_deref(), Some(line), "{text}");
        }
    }
}
