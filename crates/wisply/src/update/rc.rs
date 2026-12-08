//! `wisply rc --here [off]`: Remote Control for the session the user is in, with Wisply Auto on.
//!
//! Claude Code allows Remote Control only while a session talks to api.anthropic.com itself, and it has no switch for
//! a session behind a local base URL like the Weiche. So `/wisply:rc` restarts the same session in the same terminal
//! (the steps of `wisply update --restart`) with the settings of `auto::direct`: straight to Anthropic, Remote Control
//! on, on the model and effort Wisply Auto chose last for it. `off` restarts it behind the Weiche again.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;

use super::restart::{Again, clean_id, plain_path, plain_word};
use crate::daemon::auto::record;

const USAGE: &str = "wisply rc --here [off] [--session <id>]   (in Claude: /wisply:rc, /wisply:rc off)";
/// How far back in `requests.jsonl` the newest request of the session is looked for.
const TAIL_BYTES: u64 = 2 * 1024 * 1024;
/// A choice older than this (with no request row to check it) says nothing about the model in use now.
const LAST_FRESH_S: u64 = 2 * 3600;

fn say(text: impl AsRef<str>) -> ExitCode {
    println!("{}", text.as_ref());
    ExitCode::SUCCESS
}

fn err(text: impl AsRef<str>) -> ExitCode {
    println!("err: {}", text.as_ref());
    ExitCode::from(1)
}

struct Ask {
    off: bool,
    session: Option<String>,
}

fn parse(args: &[String]) -> Result<Ask, String> {
    let mut ask = Ask { off: false, session: None };
    let mut rest = args.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--here" | "on" | "--on" => {}
            "off" | "--off" | "auto" => ask.off = true,
            "--session" => ask.session = Some(rest.next().cloned().unwrap_or_default()),
            "" => {}
            other => return Err(format!("unknown rc option '{other}' -> {USAGE}")),
        }
    }
    Ok(ask)
}

/// Is this process inside a session that `/wisply:rc` or `wisply rc` started straight to Anthropic?
fn direct_now() -> bool {
    std::env::var_os("WISPLY_DIRECT").is_some_and(|v| !v.is_empty())
}

/// Claude Code's own record of a running session: `<config dir>/sessions/<pid>.json` with its `sessionId`.
fn session_of(claude_pid: u32) -> Option<String> {
    let dir = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from).or_else(|| {
        std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".claude"))
    })?;
    let text = std::fs::read_to_string(dir.join("sessions").join(format!("{claude_pid}.json"))).ok()?;
    let row: Value = serde_json::from_str(&text).ok()?;
    row["sessionId"].as_str().filter(|s| clean_id(s)).map(String::from)
}

fn word(v: &Value) -> Option<String> {
    v.as_str().filter(|w| plain_word(w)).map(String::from)
}

/// The newest request row of this session in the tail of `requests.jsonl`.
fn newest_row(home: &Path, session: &str) -> Option<Value> {
    let mut file = std::fs::File::open(home.join("auto").join(record::FILE)).ok()?;
    let len = file.metadata().ok()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL_BYTES))).ok()?;
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).ok()?;
    let text = String::from_utf8_lossy(&raw);
    let needle = format!("\"session\":\"{session}\"");
    text.lines()
        .rev()
        .filter(|l| l.contains(&needle))
        .find_map(|l| serde_json::from_str::<Value>(l).ok().filter(|r| r["session"] == session))
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// The model and effort to restart on: what Wisply Auto chose for the newest request of this session. A session on a
/// model of its own gets none: on resume the settings decide, as before.
pub fn last_choice(home: &Path, session: &str) -> (Option<String>, Option<String>) {
    if let Some(row) = newest_row(home, session) {
        return if row["routed"] == true { (word(&row["model"]), word(&row["effort"])) } else { (None, None) };
    }
    match record::read_last(home, session) {
        Some(c) if now().saturating_sub(c["at"].as_u64().unwrap_or(0)) <= LAST_FRESH_S => {
            (word(&c["model"]), word(&c["effort"]))
        }
        _ => (None, None),
    }
}

/// Did the session run on Wisply Auto before `/wisply:rc`? Its newest request through the Weiche says so (a Remote
/// Control session sends none there); without one, a choice file of its own does.
fn was_on_auto(home: &Path, session: &str) -> bool {
    match newest_row(home, session) {
        Some(row) => row["routed"] == true,
        None => record::read_last(home, session).is_some(),
    }
}

/// "Sonnet medium" for the reply, "the model from the settings" without a choice.
fn shown(model: Option<&str>, effort: Option<&str>) -> String {
    let Some(m) = model else { return "the model from your settings".into() };
    let name = [("opus", "Opus"), ("sonnet", "Sonnet"), ("haiku", "Haiku")]
        .into_iter()
        .find(|(k, _)| m.contains(k))
        .map_or(m, |(_, n)| n);
    match effort {
        Some(e) => format!("{name} {e}"),
        None => name.to_string(),
    }
}

/// What the restarted session starts with, or the answer when there is nothing to restart.
fn again_for(home: &Path, off: bool, session: &str) -> Result<Again, ExitCode> {
    if off {
        let model = was_on_auto(home, session).then(|| crate::daemon::auto::MODEL.to_string());
        return Ok(Again::Auto { model });
    }
    let Some(file) = crate::daemon::auto::direct(home) else {
        return Err(say(
            "Wisply Auto is off for this session (Claude talks to Anthropic itself), so Claude Code's own \
             /remote-control works here: type /remote-control",
        ));
    };
    let settings = file.display().to_string().replace('\\', "/");
    if !plain_path(&settings) {
        return Err(err(format!("the settings path {settings} cannot be passed to Claude safely")));
    }
    let (model, effort) = last_choice(home, session);
    Ok(Again::Rc { settings, model, effort })
}

fn restarting(again: &Again) -> ExitCode {
    match again {
        Again::Rc { model, effort, .. } => say(format!(
            "restarting this session in about a second: the same chat opens again in this terminal with Remote \
             Control on (claude.ai/code or the Claude app), straight to Anthropic on {}. Wisply Auto stays on for \
             your other sessions; /wisply:rc off brings it back here",
            shown(model.as_deref(), effort.as_deref())
        )),
        _ => {
            say("restarting this session in about a second: the same chat opens again in this terminal behind Wisply \
             Auto, Remote Control off")
        }
    }
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    let ask = match parse(args) {
        Ok(ask) => ask,
        Err(why) => return err(why),
    };
    let direct = direct_now();
    if ask.off && !direct {
        return say("this session is not a Remote Control session of Wisply: it runs on your settings already");
    }
    if !ask.off && direct {
        return say(
            "Remote Control is on in this session already (straight to Anthropic): claude.ai/code or the Claude app \
             shows it. Back to Wisply Auto: /wisply:rc off",
        );
    }
    let target = super::restart::target();
    let session =
        ask.session.filter(|s| !s.is_empty()).or_else(|| target.as_ref().and_then(|t| session_of(t.claude_pid())));
    let Some(session) = session.filter(|s| clean_id(s)) else {
        return err(format!("could not tell which session this is -> {USAGE}"));
    };
    let again = match again_for(home, ask.off, &session) {
        Ok(again) => again,
        Err(code) => return code,
    };
    let Some(target) = target else {
        return err(format!(
            "this Claude was not started from a terminal Wisply can restart -> close it and run: {}",
            again.line(&session)
        ));
    };
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    if !super::restart::restart(home, &target, &session, &cwd, &again) {
        return err(format!("could not start the restart helper -> close Claude and run: {}", again.line(&session)));
    }
    restarting(&again)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wisply-rc-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("auto")).unwrap();
        dir
    }

    fn argv(line: &str) -> Vec<String> {
        line.split(' ').map(String::from).collect()
    }

    #[test]
    fn on_off_and_a_session_are_read_and_anything_else_is_refused() {
        let ask = parse(&argv("--here")).unwrap();
        assert!(!ask.off && ask.session.is_none());
        assert!(parse(&argv("--here off")).unwrap().off);
        assert!(parse(&argv("--here --off --session abc-1")).unwrap().session.as_deref() == Some("abc-1"));
        assert!(parse(&argv("--here now")).is_err());
    }

    #[test]
    fn the_newest_row_of_the_session_decides_the_model() {
        let home = scratch("rows");
        let rows = [
            r#"{"at":1,"session":"s1","model":"claude-opus-5-5","effort":"xhigh","routed":true}"#,
            r#"{"at":2,"session":"s2","model":"claude-haiku-5-5","effort":null,"routed":true}"#,
            r#"{"at":3,"session":"s1","model":"claude-sonnet-5-5","effort":"medium","routed":true}"#,
            r#"{"at":4,"session":"s3","model":"claude-opus-5-5","effort":"high","routed":false}"#,
        ];
        std::fs::write(home.join("auto").join(record::FILE), rows.join("\n") + "\n").unwrap();
        assert_eq!(last_choice(&home, "s1"), (Some("claude-sonnet-5-5".into()), Some("medium".into())));
        assert_eq!(last_choice(&home, "s2"), (Some("claude-haiku-5-5".into()), None));
        // A session on a model of its own keeps it: nothing is passed, the settings decide.
        assert_eq!(last_choice(&home, "s3"), (None, None));
        assert_eq!(last_choice(&home, "s9"), (None, None));
        // `off` brings a chat that was on Wisply Auto back to it; a resumed chat would keep the RC model otherwise.
        let back = |s: &str| match again_for(&home, true, s) {
            Ok(Again::Auto { model }) => model,
            _ => panic!("off restarts behind the Weiche"),
        };
        assert_eq!(back("s1").as_deref(), Some("wisply-auto"));
        assert_eq!(back("s3"), None);
        assert_eq!(back("s9"), None);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn without_rows_only_a_fresh_choice_counts() {
        let home = scratch("last");
        let dir = home.join("auto").join("last");
        std::fs::create_dir_all(&dir).unwrap();
        let fresh = serde_json::json!({"at": now(), "model": "claude-opus-5-5", "effort": "high"});
        std::fs::write(record::last_file(&home, "s1"), fresh.to_string()).unwrap();
        let old = serde_json::json!({"at": 5, "model": "claude-opus-5-5", "effort": "high"});
        std::fs::write(record::last_file(&home, "s2"), old.to_string()).unwrap();
        assert_eq!(last_choice(&home, "s1"), (Some("claude-opus-5-5".into()), Some("high".into())));
        assert_eq!(last_choice(&home, "s2"), (None, None));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn a_strange_model_name_never_reaches_the_shell() {
        let home = scratch("odd");
        let row = r#"{"at":1,"session":"s1","model":"x; rm -rf ~","effort":"high","routed":true}"#;
        std::fs::write(home.join("auto").join(record::FILE), format!("{row}\n")).unwrap();
        assert_eq!(last_choice(&home, "s1"), (None, Some("high".into())));
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_reply_names_the_model() {
        assert_eq!(shown(Some("claude-sonnet-5-5"), Some("medium")), "Sonnet medium");
        assert_eq!(shown(Some("claude-haiku-5-5"), None), "Haiku");
        assert_eq!(shown(None, None), "the model from your settings");
    }
}
