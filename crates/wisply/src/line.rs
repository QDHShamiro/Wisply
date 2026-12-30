//! A command line that an AI sends as one text (the MCP tool, code mode). A shell would have cut `fill ...; click ...`
//! into two commands; here Wisply has to do it, or the second command ends up as text in a field.

use wisply_core::is_command;
use wisply_proto::{own, steps, words};

/// Commands whose text often comes without quotes: a `;` in it may belong to it.
const FREE: [&str; 6] = ["remember", "todo", "reply", "js", "call", "learn"];
const SCRIPT_FLAGS: [&str; 2] = ["--keep-going", "--quiet"];

pub fn name(command: &str) -> &str {
    own(command.trim_start().trim_start_matches('?')).split_whitespace().next().unwrap_or_default()
}

fn is_script(name: &str) -> bool {
    matches!(name, "do" | "batch")
}

/// The commands of one line. It is only cut when every part starts with a command, so a value with a `;` stays whole.
pub fn commands(line: &str) -> Vec<String> {
    let line = line.trim();
    let first = name(line);
    let parts = if is_script(first) { Vec::new() } else { steps(line, is_command) };
    let whole = match parts.as_slice() {
        [] => true,
        // `snap;` is `snap`, but the `;` at the end of a typed text stays.
        [_] => is_command(first),
        [before @ .., _] => before.iter().any(|p| FREE.contains(&name(p)) && !p.contains(['"', '\''])),
    };
    if whole || !parts.iter().all(|p| is_command(name(p))) { vec![line.to_string()] } else { parts }
}

/// One command as words.
pub fn argv(command: &str) -> Result<Vec<String>, String> {
    let command = own(command).trim();
    if let Some((name, rest)) = command.split_once(char::is_whitespace)
        && is_script(name)
        && let Some(argv) = script(name, rest.trim())
    {
        return Ok(argv);
    }
    let mut argv = words(command)?;
    if argv.first().is_some_and(|a| a == "wisply" || a == "lighting") {
        argv.remove(0);
    }
    Ok(argv)
}

/// `do` with its steps exactly as they were written: without quotes around them, or in quotes of the same kind as the
/// ones inside (the JSON of the call takes the backslashes away). None when plain words are right: steps in proper
/// quotes, or options that belong to the whole line.
fn script(name: &str, rest: &str) -> Option<Vec<String>> {
    let (mut rest, mut flags) = (rest, Vec::new());
    loop {
        let front = rest.split_once(' ').filter(|(flag, _)| SCRIPT_FLAGS.contains(flag));
        let back =
            rest.rsplit_once(' ').map(|(left, flag)| (flag, left)).filter(|(flag, _)| SCRIPT_FLAGS.contains(flag));
        let Some((flag, left)) = front.or(back) else { break };
        flags.push(flag.to_string());
        rest = left.trim();
    }
    let steps = match rest.chars().next()? {
        _ if rest.contains("--env") => return None,
        '"' | '\'' if words(rest).is_ok_and(|w| w.len() == 1) => return None,
        q @ ('"' | '\'') => rest.strip_prefix(q)?.strip_suffix(q)?,
        _ => rest,
    };
    is_command(self::name(steps)).then(|| [vec![name.to_string(), steps.to_string()], flags].concat())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &str, want: &[&str]) {
        assert_eq!(commands(line), want, "{line}");
    }

    fn one(line: &str, want: &[&str]) {
        assert_eq!(argv(line).unwrap(), want, "{line}");
    }

    #[test]
    fn a_line_with_several_commands_is_cut_and_a_value_with_a_semicolon_is_not() {
        split(r#"fill "Name=Lena Vogt" --submit; text"#, &[r#"fill "Name=Lena Vogt" --submit"#, "text"]);
        split(r#"wisply open x.de && wisply snap -f "a; b""#, &["wisply open x.de", r#"wisply snap -f "a; b""#]);
        split("click e3\n?click \"Later\"\nsnap", &["click e3", "?click \"Later\"", "snap"]);
        split("type e4 hi; press Enter", &["type e4 hi", "press Enter"]);
        split("type e4 salt; pepper", &["type e4 salt; pepper"]);
        split("type e4 int x = 5;", &["type e4 int x = 5;"]);
        split("remember the shop closes at 8; open points stay", &["remember the shop closes at 8; open points stay"]);
        split(r#"remember "the shop closes at 8"; snap"#, &[r#"remember "the shop closes at 8""#, "snap"]);
        split("js let a = 1; text", &["js let a = 1; text"]);
        split("snap;", &["snap"]);
        split(r#"scout "where is the login?"; snap"#, &[r#"scout "where is the login?""#, "snap"]);
        split(r#"recall "login"; scout "the login""#, &[r#"recall "login""#, r#"scout "the login""#]);
        split("nonsense; snap", &["nonsense; snap"]);
        split(r#"do "click e3; snap""#, &[r#"do "click e3; snap""#]);
        split("  ", &[""]);
    }

    #[test]
    fn do_gets_its_steps_as_they_were_written() {
        let steps = r#"fill "Name=Lena Vogt" "Plan=Team"; click "Save all""#;
        one(&format!("do {steps}"), &["do", steps]);
        one(&format!("do \"{steps}\" --quiet"), &["do", steps, "--quiet"]);
        one(&format!("wisply batch --keep-going '{steps}'"), &["batch", "--keep-going", steps]);
        one(r#"do "fill \"Name=Lena Vogt\"; snap""#, &["do", r#"fill "Name=Lena Vogt"; snap"#]);
        one(r#"do "click e3; type e4 hi""#, &["do", "click e3; type e4 hi"]);
        one(r#"do "type e4 @secret; snap" --env PASS"#, &["do", "type e4 @secret; snap", "--env", "PASS"]);
        one("do", &["do"]);
        one("wisply click \"Sign in\"", &["click", "Sign in"]);
        one("wisply", &[]);
    }
}
