//! The model, the effort and the mode of one session, chosen on its own screen. Typed as a command, `/model haiku`
//! would become the default of every new session; the picker behind `/model` has a key for this session only.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, PoisonError};
#[cfg(windows)]
use std::thread;
#[cfg(windows)]
use std::time::{Duration, Instant};

use regex::Regex;
use serde_json::{Value, json};
#[cfg(windows)]
use wisply_core::Fail;

#[cfg(windows)]
use super::chat;
#[cfg(windows)]
use super::term::{self, Term};
use super::transcript::claude_home;
#[cfg(windows)]
use super::transcript::path_of;

const TITLE: &str = "Select model";
const FOOT: &str = "to navigate";
const SURE: &str = "Switch model?";
const MORE: &str = "More models";
/// How far above the input line a note of Claude can begin.
const NOTE_LINES: usize = 4;
const LEVELS: &[&str] = &["low", "medium", "high", "xhigh", "max"];
/// The mode as Claude Code calls it on its command line, and on its screen.
pub const MODES: &[(&str, &str)] = &[
    ("default", "manual mode on"),
    ("acceptEdits", "accept edits on"),
    ("plan", "plan mode on"),
    ("auto", "auto mode on"),
    ("bypassPermissions", "bypass permissions on"),
];
const FOOT_LINES: usize = 4;
#[cfg(windows)]
const OPENS: Duration = Duration::from_secs(12);
#[cfg(windows)]
const MOVES: Duration = Duration::from_secs(4);
/// A busy computer lets Claude answer a command late.
#[cfg(windows)]
const ANSWERS: Duration = Duration::from_secs(25);
#[cfg(windows)]
const WRITTEN: Duration = Duration::from_secs(1);
#[cfg(windows)]
const STEPS: usize = 40;
#[cfg(windows)]
const ESC: &str = "\x1b";

static ROW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*(❯)?\s*(?:\d+\.|([▸▾]))\s+(\S.*?)(?:\s{2,}.*)?$").expect("row"));
static EFFORT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*\S\s+(\w+) effort\b").expect("effort"));

#[derive(Default)]
pub struct Want<'a> {
    pub model: &'a str,
    pub effort: &'a str,
    pub mode: &'a str,
    /// `on`, `off` or nothing to leave ultracode as it is.
    pub ultra: &'a str,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Picker {
    rows: Vec<String>,
    at: usize,
    /// "More models" is there and still closed.
    closed: bool,
    effort: String,
}

/// The model picker, once it stands complete on the screen.
fn picker(screen: &str) -> Option<Picker> {
    let lines: Vec<&str> = screen.lines().collect();
    let from = lines.iter().rposition(|l| l.trim() == TITLE)?;
    let len = lines[from..].iter().position(|l| l.contains(FOOT))?;
    let mut p = Picker::default();
    let mut at = None;
    for line in &lines[from..from + len] {
        if let Some(m) = ROW.captures(line) {
            if m.get(1).is_some() {
                at = Some(p.rows.len());
            }
            p.closed |= m.get(2).is_some_and(|c| c.as_str() == "▸");
            p.rows.push(m[3].trim_end_matches('✔').trim().to_string());
        } else if let Some(m) = EFFORT.captures(line) {
            p.effort = m[1].to_lowercase();
        }
    }
    p.at = at?;
    Some(p)
}

fn plain(model: &str) -> String {
    let low = model.to_lowercase().replace(['-', '.'], " ");
    let words = low.split_whitespace().filter(|w| *w != "claude" && !(w.len() == 8 && w.parse::<u32>().is_ok()));
    words.collect::<Vec<_>>().join(" ")
}

/// Where a model stands: by its whole name, or by its first word for a short name like `opus`.
fn place(rows: &[String], want: &str) -> Option<usize> {
    let want = plain(want);
    let short = !want.contains(|c: char| c.is_ascii_digit());
    let begins = |r: &String| short && plain(r).split(' ').next() == Some(want.as_str());
    rows.iter().position(|r| plain(r) == want).or_else(|| rows.iter().position(begins))
}

/// The mode in the line below the input.
fn mode_on(screen: &str) -> &'static str {
    let foot: Vec<&str> = screen.lines().rev().filter(|l| !l.trim().is_empty()).take(FOOT_LINES).collect();
    MODES.iter().find(|(_, text)| foot.iter().any(|l| l.contains(text))).map_or(MODES[0].0, |m| m.0)
}

/// What Claude Code keeps about a background session.
pub fn job(id: &str) -> Value {
    let file = claude_home().join("jobs").join(id).join("state.json");
    std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// The flags Claude Code keeps to start a session again.
fn flags(id: &str) -> Vec<String> {
    job(id)["respawnFlags"].as_array().into_iter().flatten().filter_map(Value::as_str).map(String::from).collect()
}

fn flag<'a>(flags: &'a [String], name: &str) -> Option<&'a str> {
    flags.iter().rposition(|f| f == name).and_then(|i| flags.get(i + 1)).map(String::as_str)
}

fn ultra_flag(flags: &[String]) -> bool {
    let settings = flag(flags, "--settings").and_then(|s| serde_json::from_str::<Value>(s).ok());
    settings.is_some_and(|s| s["ultracode"] == true)
}

/// What Claude last said on its screen about ultracode, and when. At work it says so only there, and the talk has it with
/// the next message.
// ponytail: kept in memory, so after a restart of Wisply in between only that next message tells.
static TOLD: LazyLock<Mutex<HashMap<String, (bool, i64)>>> = LazyLock::new(Mutex::default);

pub fn told_ultra(id: &str) -> Option<(bool, i64)> {
    TOLD.lock().unwrap_or_else(PoisonError::into_inner).get(id).copied()
}

/// If the note right above the input line says that ultracode is what was asked for.
fn noted(screen: &str, want: &str) -> bool {
    let lines: Vec<&str> = screen.lines().collect();
    let input = lines.iter().rposition(|l| l.starts_with('❯')).unwrap_or(0);
    let start = format!("Ultracode {want}");
    lines[input.saturating_sub(NOTE_LINES)..input].iter().any(|l| l.trim_start().starts_with(&start))
}

/// The flags a session was started with beside those `now_set` knows, like more folders or its own permissions.
pub fn other_flags(id: &str) -> Vec<String> {
    others(flags(id))
}

fn others(flags: Vec<String>) -> Vec<String> {
    let ultra = ultra_flag(&flags);
    let mut own = false;
    let mut other = |f: &String| {
        if f.starts_with('-') {
            own = matches!(
                f.as_str(),
                "--model" | "--effort" | "--permission-mode" | "--name" | "--resume" | "--session-id"
            ) || (ultra && f == "--settings");
        }
        !own
    };
    flags.into_iter().filter(|f| other(f)).collect()
}

/// If the session begins with ultracode each time its process starts.
pub fn starts_ultra(id: &str) -> bool {
    ultra_flag(&flags(id))
}

/// What a session was last set to.
pub fn now_set(id: &str) -> Value {
    let flags = flags(id);
    let flag = |name: &str| flag(&flags, name);
    json!({
        "model": flag("--model").unwrap_or(""),
        "effort": flag("--effort").unwrap_or(""),
        "mode": flag("--permission-mode").unwrap_or(""),
    })
}

/// If everything wanted is written down. A mode goes through others on its way, and `opus` is written by its long name.
#[cfg(windows)]
fn stands(now: &Value, before: &Value, want: &Want) -> bool {
    let is = |name: &str, value: &str| value.is_empty() || now[name] == value;
    let model = now["model"].as_str().unwrap_or("");
    is("effort", want.effort)
        && is("mode", want.mode)
        && (model.contains(want.model) || now["model"] != before["model"])
}

/// Claude Code writes a change down a moment after its screen shows it.
#[cfg(windows)]
pub fn written(id: &str, before: &Value, want: &Want) -> Value {
    let until = Instant::now() + WRITTEN;
    loop {
        let mut now = now_set(id);
        if stands(&now, before, want) {
            return now;
        }
        if Instant::now() >= until {
            // The screen has shown the mode already, only the note is late.
            if !want.mode.is_empty() {
                now["mode"] = json!(want.mode);
            }
            return now;
        }
        thread::sleep(WRITTEN / 20);
    }
}

pub fn known_mode(mode: &str) -> bool {
    MODES.iter().any(|m| m.0 == mode)
}

pub fn known_level(effort: &str) -> bool {
    LEVELS.contains(&effort)
}

#[cfg(windows)]
fn next(term: &Term, before: &Picker) -> Option<Picker> {
    term.see(MOVES, |s| picker(s).filter(|p| p != before))
}

#[cfg(windows)]
fn to_model(term: &Term, mut p: Picker, want: &str) -> Result<Picker, Fail> {
    for _ in 0..STEPS {
        let goal = match place(&p.rows, want) {
            Some(i) => i,
            None if p.closed => p.rows.iter().position(|r| r == MORE).unwrap_or(p.at),
            None => return Err(Fail::new(format!("Claude offers no model '{want}' in this session"))),
        };
        if goal == p.at && !(p.closed && p.rows[goal] == MORE) {
            return Ok(p);
        }
        term.press(match goal.cmp(&p.at) {
            std::cmp::Ordering::Equal => "\r",
            std::cmp::Ordering::Less => "\x1b[A",
            std::cmp::Ordering::Greater => "\x1b[B",
        })?;
        if let Some(new) = next(term, &p) {
            p = new;
        }
    }
    Err(Fail::new("the model list of Claude did not move"))
}

#[cfg(windows)]
fn to_effort(term: &Term, mut p: Picker, want: &str) -> Result<Picker, Fail> {
    let level = |e: &str| LEVELS.iter().position(|l| *l == e);
    for _ in 0..LEVELS.len() * 2 {
        if p.effort == want {
            return Ok(p);
        }
        if p.effort.is_empty() {
            return Err(Fail::new("this model has no effort to choose"));
        }
        term.press(if level(&p.effort) > level(want) { "\x1b[D" } else { "\x1b[C" })?;
        let Some(new) = next(term, &p) else { break };
        p = new;
    }
    Err(Fail::new(format!("this model has no effort '{want}'")))
}

#[cfg(windows)]
fn choose(term: &Term, want: &Want) -> Result<(), Fail> {
    term::command(term, "/model")?;
    let quiet = || Fail::new("Claude did not open its model list: try again when it is done with this turn");
    let mut p = term.see(OPENS, picker).ok_or_else(quiet)?;
    if !want.model.is_empty() {
        p = to_model(term, p, want.model)?;
    }
    if !want.effort.is_empty() {
        to_effort(term, p, want.effort)?;
    }
    term.press("s")?;
    let gone = |s: &str| (s.contains(SURE) || picker(s).is_none()).then(|| s.contains(SURE));
    if term.see(OPENS, gone).ok_or_else(quiet)? {
        term.press("1")?;
        term.see(OPENS, |s| (!s.contains(SURE)).then_some(())).ok_or_else(quiet)?;
    }
    Ok(())
}

#[cfg(windows)]
fn to_mode(term: &Term, want: &str) -> Result<(), Fail> {
    for _ in 0..=MODES.len() {
        let at = term.see(MOVES, |s| Some(mode_on(s))).unwrap_or("");
        if at == want {
            return Ok(());
        }
        term.press("\x1b[Z")?;
        term.see(MOVES, |s| (mode_on(s) != at).then_some(()));
    }
    Err(Fail::new("Claude does not offer this mode in this session"))
}

/// Turns ultracode on or off for this session. What came of it stands in the talk, at work only on the screen.
#[cfg(windows)]
fn to_ultra(term: &Term, sid: &str, want: &str) -> Result<(), Fail> {
    let from = path_of(sid).and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
    let command = format!("/effort ultracode {want}");
    term::command(term, &command)?;
    let until = Instant::now() + ANSWERS;
    let mut enter = Instant::now() + MOVES;
    while Instant::now() < until {
        let said = path_of(sid).and_then(|f| chat::after(&f, from)).unwrap_or_default();
        let notes =
            said["items"].as_array().into_iter().flatten().filter(|i| i["k"] == "note" || i["k"] == chat::SETTING);
        let about = |t: &&str| t.contains("ltracode") || t.contains("ffort");
        if let Some(text) = notes.filter_map(|i| i["text"].as_str()).rfind(about) {
            let done = text.to_lowercase().starts_with(&format!("ultracode {want}"));
            return if done { Ok(()) } else { Err(Fail::new(text)) };
        }
        let screen = term.screen();
        if noted(&screen, want) {
            return Ok(());
        }
        // Claude can miss the Enter while it starts; then the command still stands in the input line.
        if Instant::now() > enter && term::input(&screen) == Some(command.as_str()) {
            term.press("\r")?;
            enter = Instant::now() + MOVES;
        }
        thread::sleep(WRITTEN / 5);
    }
    Err(Fail::new("Claude did not answer: try again when it is done with this turn"))
}

/// Sets what is asked for, on the hidden terminal of the session.
#[cfg(windows)]
pub fn set(id: &str, sid: &str, dir: &str, want: &Want) -> Result<(), Fail> {
    term::drive(id, dir, |term| {
        if !(want.model.is_empty() && want.effort.is_empty()) {
            choose(term, want).inspect_err(|_| {
                // Without a list on the screen, Escape would stop Claude at its work.
                if term::panel(&term.screen()) {
                    let _ = term.press(ESC);
                }
            })?;
        }
        if !want.mode.is_empty() {
            to_mode(term, want.mode)?;
        }
        if !want.ultra.is_empty() {
            to_ultra(term, sid, want.ultra)?;
            // Whole seconds: the next one is later than all the talk says so far.
            let said = (want.ultra == "on", (super::board::now() + 1) * 1000);
            TOLD.lock().unwrap_or_else(PoisonError::into_inner).insert(id.to_string(), said);
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const OPEN: &str = "  Select model\n  old\n❯ /model\n▔▔▔▔▔▔▔▔▔▔▔\n  Select model
  Your pick is the default for new sessions. For other models, use --model.

    1.  Default (recommended)  Opus 5.6 · For complex work and everyday tasks
    2.  Opus 5.6               For complex work and everyday tasks
    3.  Fable 5.2              For your toughest challenges
  ❯ 4.  Sonnet 5.6 ✔           Most efficient for simpler tasks
    5.  Haiku 5.5              Fastest for quick answers
    ▸   More models

  ◉ xHigh effort ←/→ to adjust
  Use /fast to turn on fast mode (Opus 5.5).
  ↑/↓ to navigate · s to use this session only · enter to save · esc to cancel";

    #[test]
    #[cfg(windows)]
    fn a_mode_on_the_way_is_not_the_wanted_one() {
        let set = |model: &str, mode: &str| json!({"model": model, "effort": "low", "mode": mode});
        let plan = Want { mode: "plan", ..Want::default() };
        assert!(!stands(&set("haiku", "acceptEdits"), &set("haiku", "default"), &plan));
        assert!(stands(&set("haiku", "plan"), &set("haiku", "default"), &plan));
        let opus = Want { model: "opus", ..Want::default() };
        assert!(!stands(&set("haiku", "plan"), &set("haiku", "plan"), &opus));
        assert!(stands(&set("claude-opus-x", "plan"), &set("claude-opus-x", "plan"), &opus));
    }

    #[test]
    fn the_picker_is_read_from_the_screen() {
        let p = picker(OPEN).unwrap();
        let rows = ["Default (recommended)", "Opus 5.6", "Fable 5.2", "Sonnet 5.6", "Haiku 5.5", MORE];
        assert_eq!(
            (p.rows.clone(), p.at, p.closed, p.effort.as_str()),
            (rows.map(String::from).into(), 3, true, "xhigh")
        );
        assert_eq!(picker(OPEN.split("  ↑/↓").next().unwrap()), None);
        let more = OPEN
            .replace("  ❯ 4.", "    4.")
            .replace("    ▸   More models", "  ❯ ▾   More models\n    10. Opus 5   Old");
        let more = picker(&more.replace("  ◉ xHigh effort ←/→ to adjust\n", "")).unwrap();
        assert_eq!((more.at, more.closed, more.rows[6].as_str(), more.effort.as_str()), (5, false, "Opus 5", ""));
        assert_eq!((place(&more.rows, "claude-opus-5"), place(&p.rows, "claude-opus-5")), (Some(6), None));
    }

    #[test]
    fn a_model_is_found_by_every_name_it_has() {
        let rows = picker(OPEN).unwrap().rows;
        for (want, at) in [("opus", 1), ("Sonnet 5.6", 3), ("claude-haiku-5-5", 4), ("default", 0), ("fable", 2)] {
            assert_eq!(place(&rows, want), Some(at), "{want}");
        }
        assert_eq!(place(&["Haiku 4.5".into()], "claude-haiku-4-5-20251001"), Some(0));
        assert_eq!((place(&rows, "opus 5"), place(&rows, "son")), (None, None));
    }

    #[test]
    fn a_session_can_start_with_ultracode() {
        let flags = |text: &str| ["--model", "opus", "--settings", text].map(String::from);
        assert!(ultra_flag(&flags(r#"{"ultracode":true}"#)) && !ultra_flag(&flags(r#"{"ultracode":false}"#)));
        assert!(!ultra_flag(&flags("settings.json")) && !ultra_flag(&flags("x")[..3]) && !starts_ultra("../x"));
    }

    #[test]
    fn a_session_keeps_the_flags_wisply_does_not_set() {
        let kept = |line: &str| others(line.split(' ').map(String::from).collect()).join(" ");
        assert_eq!(
            kept("--name a --add-dir x y --model opus --allowedTools Bash"),
            "--add-dir x y --allowedTools Bash"
        );
        assert_eq!(kept("--settings strict.json --effort low"), "--settings strict.json");
        assert_eq!(kept(r#"--settings {"ultracode":true} --add-dir x"#), "--add-dir x");
    }

    #[test]
    fn at_work_claude_answers_right_above_the_input() {
        let screen = "● Ultracode on is what I would take\n1\n2\n3\n● Improvising…\n      Ultracode off. Effort stays xhigh.\n──── probe ─\n❯\n──\n";
        assert!(noted(screen, "off") && !noted(screen, "on"));
        assert!(!noted("Ultracode off\n1\n2\n3\n4\n❯", "off") && !noted("Ultracode off", "off"));
    }

    #[test]
    fn the_mode_stands_below_the_input() {
        assert_eq!(
            mode_on("plan mode on\n1\n2\n❯\n──\n  main | x\n  ⏵⏵ accept edits on (shift+tab to cycle)\n\n"),
            "acceptEdits"
        );
        assert_eq!((mode_on("❯\n  ⏸ plan mode on"), mode_on("❯\n  ? for shortcuts")), ("plan", "default"));
    }
}
