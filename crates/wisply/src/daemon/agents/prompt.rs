//! What a session with a screen of its own asks, in the same words as one on the direct way, and the keys that answer.
//! Claude Code keeps the questions with their hints in the state of the job; only the screen tells which one stands there.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::chat;
use super::setup;
#[cfg(windows)]
use super::term::{self, Term};
use super::transcript::{claude_home, path_of};
use crate::daemon::claude::claude_out;
#[cfg(windows)]
use wisply_core::Fail;

/// The window asks again and again, and each look at the screen starts a process.
const KEPT: Duration = Duration::from_secs(20);
/// The same while the screen does not show the question yet.
const KEPT_EMPTY: Duration = Duration::from_secs(1);
/// The choice that takes words of the user's own.
const OWN: [&str; 2] = ["Type something", "Tell Claude what to change"];
#[cfg(windows)]
const DRAWN: Duration = Duration::from_millis(1500);
#[cfg(windows)]
const SENDS: &str = "Submit answers";

type Kept = HashMap<String, (String, Instant, Value)>;
static KEEP: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

fn keep() -> MutexGuard<'static, Kept> {
    KEEP.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Claude breaks lines where its window ends, so only the letters count.
fn same(a: &str, b: &str) -> bool {
    let letters = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    let (a, b) = (letters(a), letters(b));
    !b.is_empty() && a.contains(&b)
}

/// Where the choice for own words stands, counted from 1.
pub fn own_at(options: &Value) -> Option<usize> {
    let all = options.as_array()?;
    all.iter().position(|o| o.as_str().is_some_and(|o| OWN.iter().any(|own| o.starts_with(own)))).map(|i| i + 1)
}

/// What a tool is to do, without the words Claude puts around it.
fn bare(text: &str) -> String {
    let mut lines: Vec<&str> = text.lines().collect();
    if lines.len() > 1 && lines[0].ends_with(" command") {
        lines.remove(0);
    }
    if lines.len() > 1 && lines.last().is_some_and(|l| l.starts_with("Do you want to ")) {
        lines.pop();
    }
    lines.join("\n")
}

/// The question on the screen, made whole with what Claude Code keeps about it.
fn whole(seen: Option<Value>, job: &Value, plan: &dyn Fn() -> Option<String>) -> Value {
    let mut v = seen.unwrap_or_else(|| json!({"text": "", "options": [], "many": false, "on": []}));
    let needs = job["needs"].as_str().unwrap_or("");
    v["needs"] = json!(needs);
    if let Some(what) = needs.strip_prefix("approve ") {
        if what == "plan" {
            v["kind"] = json!("plan");
            if let Some(text) = plan() {
                v["text"] = json!(text);
            }
        } else {
            v["kind"] = json!("tool");
            v["title"] = json!(what.split(':').next().unwrap_or(what));
            v["text"] = json!(bare(v["text"].as_str().unwrap_or("")));
        }
        return v;
    }
    let Some(asked) = job["block"]["questions"].as_array() else { return v };
    let at = asked.iter().position(|q| same(v["text"].as_str().unwrap_or(""), q["question"].as_str().unwrap_or("")));
    let unread = v["options"].as_array().is_none_or(Vec::is_empty);
    let Some(at) = at.or_else(|| (unread && asked.len() == 1).then_some(0)) else { return v };
    let known = asked[at]["options"].as_array().cloned().unwrap_or_default();
    let words = |key: &str| known.iter().map(|o| o[key].as_str().unwrap_or("").to_string()).collect::<Vec<_>>();
    let (mut options, hints) = (words("label"), words("description"));
    let rest = v["options"].as_array().into_iter().flatten().skip(options.len());
    options.extend(rest.filter_map(Value::as_str).map(String::from));
    (v["kind"], v["text"]) = (json!("question"), asked[at]["question"].clone());
    (v["options"], v["hints"]) = (json!(options), json!(hints));
    if asked.len() > 1 {
        v["step"] = json!([at + 1, asked.len()]);
    }
    v
}

/// Claude Code keeps the plan of a session in a file with the id of its talk in the name.
fn plan_of(sid: &str) -> Option<String> {
    let files = std::fs::read_dir(claude_home().join("plans")).ok()?.flatten();
    let mine = files.filter(|f| !sid.is_empty() && f.file_name().to_string_lossy().contains(sid));
    let newest = mine.max_by_key(|f| f.metadata().and_then(|m| m.modified()).ok())?;
    std::fs::read_to_string(newest.path()).ok()
}

fn screen(id: &str) -> String {
    #[cfg(windows)]
    if let Some(term) = term::shown(id) {
        return term.screen();
    }
    claude_out(&["logs", id]).unwrap_or_default()
}

/// A single question is known without the screen, which would cost a process: the job names it, and the talk tells if
/// it takes several choices.
fn alone(job: &Value, talk: &dyn Fn() -> Option<Value>) -> Option<Value> {
    let [asked] = job["block"]["questions"].as_array()?.as_slice() else { return None };
    if job["needs"].as_str().is_some_and(|n| n.starts_with("approve ")) || asked["options"].as_array()?.is_empty() {
        return None;
    }
    let talk = talk()?;
    let said = talk.as_array()?.iter().find(|q| q["question"] == asked["question"])?;
    Some(json!({"text": asked["question"], "options": [], "many": said["multiSelect"] == true, "on": []}))
}

/// What a session asks right now.
pub fn read(id: &str, sid: &str, waits: &str) -> Value {
    let job = setup::job(id);
    let stamp = format!("{} {} {waits}", job["updatedAt"], job["needs"]);
    if let Some((of, at, v)) = keep().get(id) {
        let empty = v["options"].as_array().is_none_or(Vec::is_empty);
        if *of == stamp && at.elapsed() < if empty { KEPT_EMPTY } else { KEPT } {
            return v.clone();
        }
    }
    let known = alone(&job, &|| chat::asked(&path_of(sid)?));
    let own = known.is_some();
    let mut v = whole(known.or_else(|| chat::question(&screen(id))), &job, &|| plan_of(sid));
    v["waits"] = json!(waits);
    // Without a choice for it, own words go to Claude as a message after a no.
    v["own"] = json!(own_at(&v["options"]).is_some() || v["kind"] == "tool" || own);
    keep().insert(id.to_string(), (stamp, Instant::now(), v.clone()));
    v
}

#[cfg_attr(not(windows), allow(dead_code))]
pub fn forget(id: &str) {
    keep().remove(id);
}

/// The choice the mark stands on.
#[cfg(windows)]
fn marked(screen: &str) -> Option<usize> {
    screen.lines().rev().find_map(|l| l.trim_start().strip_prefix('❯')?.trim_start().split_once('.')?.0.parse().ok())
}

/// The keys that leave just `picked` ticked.
#[cfg_attr(not(windows), allow(dead_code))]
fn flips(picked: &[usize], on: &[u64]) -> Vec<String> {
    let is_on = |n: usize| on.contains(&(n as u64));
    (1..=9).filter(|n| picked.contains(n) != is_on(*n)).map(|n| n.to_string()).collect()
}

/// Answers the question on the screen: with choices, with own words where there is a choice for them, or both.
#[cfg(windows)]
pub fn answer(id: &str, dir: &str, picked: &[usize], own: &str) -> Result<(), Fail> {
    let none = || Fail::new("the question is not on Claude's screen any more: look again");
    let done = term::drive(id, dir, |term| {
        let q = term.see(DRAWN, chat::question).ok_or_else(none)?;
        let many = q["many"] == true;
        if !many && own.is_empty() {
            let [one] = picked else { return Err(Fail::new("this question takes one choice")) };
            term.press(&one.to_string())?;
        } else {
            if many {
                let on: Vec<u64> = q["on"].as_array().into_iter().flatten().filter_map(Value::as_u64).collect();
                for key in flips(picked, &on) {
                    term.tap(&key)?;
                }
            }
            if own.is_empty() {
                term.tap("\x1b[C")?;
            } else {
                let at = own_at(&q["options"]).ok_or_else(none)?;
                write(term, at, many, own)?;
            }
        }
        if q["many"] == true || setup::job(id)["block"]["questions"].as_array().is_some_and(|a| a.len() > 1) {
            // All are answered: the last page only asks if they may be sent.
            if term.see(DRAWN, |s| s.contains(SENDS).then_some(())).is_some() {
                term.tap("\r")?;
            }
        }
        Ok(())
    });
    forget(id);
    done
}

/// Types own words into their line of the list. On the way there no letter may fall on another choice.
#[cfg(windows)]
fn write(term: &Term, at: usize, many: bool, own: &str) -> Result<(), Fail> {
    let stands = |s: &str| (marked(s) == Some(at)).then_some(());
    if many {
        for _ in 0..12 {
            if stands(&term.screen()).is_some() {
                break;
            }
            let from = marked(&term.screen()).unwrap_or(0);
            term.press(if from < at { "\x1b[B" } else { "\x1b[A" })?;
            term.see(DRAWN, |s| (marked(s) != Some(from)).then_some(()));
        }
    } else {
        term.press(&at.to_string())?;
    }
    term.see(DRAWN, stands).ok_or_else(|| Fail::new("Claude takes no answer of your own right now"))?;
    let before = term.screen();
    term.paste(own)?;
    term.see(DRAWN, |s| (s != before).then_some(()));
    term.tap("\r")?;
    // With several choices, Enter only leaves the line, and the next one goes on.
    if many { term.tap("\r") } else { Ok(()) }
}

/// Says no without a reason, so that the session takes a message again.
#[cfg(windows)]
pub fn refuse(id: &str, dir: &str) -> Result<(), Fail> {
    term::press(id, dir, &["\x1b"])?;
    forget(id);
    term::close(id);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seen(text: &str, options: &[&str]) -> Option<Value> {
        Some(json!({"text": text, "options": options, "many": false, "on": []}))
    }

    #[test]
    fn a_question_gets_its_hints_and_whole_words() {
        let option = |label: &str, about: &str| json!({"label": label, "description": about});
        let job = json!({"needs": "answer: Which color?", "block": {"questions": [
            {"question": "Which fruit?", "options": [option("Pear", "Sweet")]},
            {"question": "Which color do you want?", "options": [option("Red as the evening sun", "Warm"), option("Blue", "")]},
        ]}});
        let v =
            whole(seen("Which color do\nyou want?", &["Red as the", "Blue", "Type something else"]), &job, &|| None);
        assert_eq!(v["options"], json!(["Red as the evening sun", "Blue", "Type something else"]));
        assert_eq!(
            (v["hints"][0].as_str(), v["step"].clone(), own_at(&v["options"])),
            (Some("Warm"), json!([2, 2]), Some(3))
        );
        let page = whole(seen("Color: Red", &["Submit answers", "Cancel"]), &job, &|| None);
        assert!(page["options"][0] == "Submit answers" && page["kind"].is_null());
        assert_eq!(whole(None, &job, &|| None)["options"], json!([]));
    }

    #[test]
    fn a_single_question_needs_no_screen() {
        let ask = |many: bool| json!({"question": "Which?", "multiSelect": many, "options": [{"label": "Pear"}]});
        let job = |asked: Value| json!({"needs": "answer: Which?", "block": {"questions": asked}});
        let one = job(json!([{"question": "Which?", "options": [{"label": "Pear"}]}]));
        let v = whole(alone(&one, &|| Some(json!([ask(true)]))), &one, &|| None);
        assert!(v["options"] == json!(["Pear"]) && v["many"] == true && v["kind"] == "question");
        assert!(alone(&one, &|| Some(json!([ask(false)]))).is_some_and(|v| v["many"] == false));
        assert!(alone(&one, &|| None).is_none() && alone(&one, &|| Some(json!([{"question": "Old?"}]))).is_none());
        assert!(alone(&job(json!([ask(false), ask(false)])), &|| Some(json!([ask(false)]))).is_none());
    }

    #[test]
    fn a_tool_and_a_plan_are_known_by_what_the_job_needs() {
        let tool = whole(
            seen("Bash command\nmkdir x\nDo you want to proceed?", &["Yes", "No"]),
            &json!({"needs": "approve Bash: mkdir x"}),
            &|| None,
        );
        assert!(tool["kind"] == "tool" && tool["title"] == "Bash" && tool["text"] == "mkdir x");
        let plan = whole(seen("half a", &["Yes"]), &json!({"needs": "approve plan"}), &|| Some("# All".into()));
        assert!(plan["kind"] == "plan" && plan["text"] == "# All");
    }

    #[cfg(windows)]
    #[test]
    fn the_mark_and_the_ticks_are_read() {
        assert_eq!(marked("❯ old\n  Which?\n    1. [ ] a\n  ❯ 4. [✔] own\n       Next"), Some(4));
        assert_eq!(marked("❯ old\n    1. [ ] a\n  ❯    Next"), None);
        assert_eq!(flips(&[1, 3], &[1, 2]), ["2", "3"]);
    }
}
