//! Permissions and questions of Claude Code that wait for an answer from the phone. They live in memory only: the hook
//! that waits asks again after a restart, and a question nobody waits for any more disappears by itself.

use std::path::Path;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Map, Value, json};

use super::events;
use super::model::last_folder;
use super::secret::hide;
use super::tasks::Answer;
use crate::call::{now, random_hex};
use crate::daemon::config;

const ID_LEN: usize = 12;
/// How long one request of the hook waits here before it asks again.
const BLOCK: Duration = Duration::from_secs(10);
/// A question whose hook was not heard of for this long is over.
const GONE: Duration = Duration::from_secs(20);
/// Whoever sits at the PC answers there; the phone is told after this.
const TELL: Duration = Duration::from_secs(15);
const LIFE_S: f64 = 43_200.0;
const OPEN_MAX: usize = 40;
const DETAIL_MAX: usize = 8000;
const TITLE_MAX: usize = 160;
const ESSENCE_MAX: usize = 300;

const ALLOW: &str = "Allow";
const ALWAYS: &str = "Always allow";
const DENY: &str = "Deny";

struct Item {
    id: String,
    entry: Value,
    created: f64,
    born: Instant,
    seen: Instant,
    told: bool,
    step: usize,
    answers: Map<String, Value>,
    reply: Option<Value>,
}

static ITEMS: Mutex<Vec<Item>> = Mutex::new(Vec::new());
static WAKE: Condvar = Condvar::new();

fn lock() -> MutexGuard<'static, Vec<Item>> {
    ITEMS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the hook asks for: `permission-open <json>`, `permission-wait <id>` or `permission-gone <id>`.
pub fn run(home: &Path, words: &[String]) -> Option<String> {
    let arg = words.get(1).map(String::as_str).unwrap_or("");
    match words.first()?.as_str() {
        "permission-open" => {
            let cfg = config::load(home);
            let on = config::on(&cfg, "phone_api") && config::on(&cfg, "phone_permit");
            Some(if on { open(arg).unwrap_or_default() } else { String::new() })
        }
        "permission-wait" => Some(wait(home, arg, BLOCK).to_string()),
        "permission-gone" => {
            lock().retain(|i| i.id != arg);
            Some(String::new())
        }
        _ => None,
    }
}

fn open(raw: &str) -> Option<String> {
    let entry: Value = serde_json::from_str(raw).ok()?;
    let tool = entry["tool"].as_str().filter(|t| !t.is_empty())?;
    if tool == "AskUserQuestion" && questions(&entry).is_empty() {
        return None;
    }
    let mut items = lock();
    items.retain(|i| i.seen.elapsed() < GONE);
    if items.len() >= OPEN_MAX {
        return None;
    }
    let (id, at) = (random_hex(ID_LEN), Instant::now());
    items.push(Item {
        id: id.clone(),
        entry,
        created: now(),
        born: at,
        seen: at,
        told: false,
        step: 0,
        answers: Map::new(),
        reply: None,
    });
    Some(id)
}

fn wait(home: &Path, id: &str, block: Duration) -> Value {
    let until = Instant::now() + block;
    let mut items = lock();
    loop {
        let Some(at) = items.iter().position(|i| i.id == id) else { return json!({"state": "unknown"}) };
        let now = Instant::now();
        items[at].seen = now;
        if items[at].reply.is_some() {
            let done = items.remove(at);
            return json!({"state": "answered", "reply": done.reply});
        }
        let tell = items[at].born + TELL;
        if !items[at].told && now >= tell {
            items[at].told = true;
            let text = essence(&items[at]);
            drop(items);
            events::emit(home, "ask", None, "Claude asks", &text, false);
            items = lock();
            continue;
        }
        if now >= until {
            return json!({"state": "open"});
        }
        let next = if items[at].told { until } else { until.min(tell) };
        items = WAKE.wait_timeout(items, next - now).unwrap_or_else(PoisonError::into_inner).0;
    }
}

pub fn list() -> Vec<Value> {
    let mut items = lock();
    items.retain(|i| i.seen.elapsed() < GONE);
    items.iter().filter(|i| i.reply.is_none()).map(view).collect()
}

/// 404 when nobody waits for this answer any more, 409 when it belongs to a question that is already answered.
pub fn answer(id: &str, a: &Answer) -> Result<Value, u16> {
    let mut items = lock();
    let item = items.iter_mut().find(|i| i.id == id && i.reply.is_none() && i.seen.elapsed() < GONE).ok_or(404u16)?;
    if a.step.is_some_and(|s| s != item.step) {
        return Err(409);
    }
    let asked = questions(&item.entry);
    let Some(question) = asked.get(item.step) else {
        let (reply, word) = decide(&item.entry, a);
        item.reply = Some(reply);
        drop(items);
        WAKE.notify_all();
        return Ok(json!({"id": id, "answer": word, "state": "answered"}));
    };
    let said = if a.note.is_empty() { a.text.clone() } else { format!("{} ({})", a.text, a.note) };
    item.answers.insert(text(&question["question"]).to_string(), json!(said));
    item.step += 1;
    if item.step < asked.len() {
        return Ok(view(item));
    }
    item.reply = Some(json!({"do": "answers", "answers": item.answers}));
    drop(items);
    WAKE.notify_all();
    Ok(json!({"id": id, "answer": said, "state": "answered"}))
}

/// Only an exact word allows something. Every other text is a no that tells Claude what to do instead.
fn decide(entry: &Value, a: &Answer) -> (Value, &'static str) {
    let word = a.text.trim_end_matches(['.', '!']).to_lowercase();
    match word.as_str() {
        "allow" | "yes" | "y" | "ok" | "okay" | "ja" | "j" | "erlauben" => (json!({"do": "allow"}), ALLOW),
        "always allow" | "always" | "immer" | "immer erlauben" if !text(&entry["always"]).is_empty() => {
            (json!({"do": "always"}), ALWAYS)
        }
        "deny" | "no" | "n" | "nein" | "ablehnen" => (json!({"do": "deny", "note": a.note}), DENY),
        _ => {
            let note = if a.note.is_empty() { a.text.clone() } else { format!("{} ({})", a.text, a.note) };
            (json!({"do": "deny", "note": note}), DENY)
        }
    }
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or("")
}

fn questions(entry: &Value) -> &[Value] {
    match entry["input"]["questions"].as_array() {
        Some(list) if entry["tool"] == "AskUserQuestion" => list,
        _ => &[],
    }
}

fn view(item: &Item) -> Value {
    let entry = &item.entry;
    let cut = |s: &str, max: usize| cut(&hide(s), max);
    let mut v = json!({
        "id": item.id, "state": "open", "created": item.created, "deadline": item.created + LIFE_S,
        "tool": entry["tool"], "project": last_folder(text(&entry["cwd"])), "helper": entry["helper"] == true,
        "question": essence(item), "step": item.step,
    });
    let asked = questions(entry);
    let more = if let Some(q) = asked.get(item.step) {
        let options: Vec<Value> = q["options"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|o| json!({"label": o["label"], "text": cut(text(&o["description"]), ESSENCE_MAX)}))
            .collect();
        let choices: Vec<&Value> = options.iter().map(|o| &o["label"]).collect();
        json!({
            "kind": "question", "title": cut(text(&q["question"]), DETAIL_MAX), "header": text(&q["header"]),
            "multi": q["multiSelect"] == true, "choices": choices, "options": options, "of": asked.len(),
        })
    } else {
        let (title, detail) = shown(entry);
        let always = text(&entry["always"]);
        let choices = if always.is_empty() { vec![ALLOW, DENY] } else { vec![ALLOW, ALWAYS, DENY] };
        json!({
            "kind": "permit", "title": cut(&title, TITLE_MAX), "detail": cut(&detail, DETAIL_MAX),
            "always": cut(always, ESSENCE_MAX), "choices": choices, "of": 1,
        })
    };
    if let (Value::Object(all), Value::Object(more)) = (&mut v, more) {
        all.extend(more);
    }
    v
}

/// The question in one short text, for a notification and for apps that show nothing else.
fn essence(item: &Item) -> String {
    let entry = &item.entry;
    let what = match questions(entry).get(item.step) {
        Some(q) => text(&q["question"]).to_string(),
        None => {
            let (title, detail) = shown(entry);
            let first = detail.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim();
            if first.is_empty() || title.contains(first) { title } else { format!("{title}: {first}") }
        }
    };
    let project = last_folder(text(&entry["cwd"]));
    let all = if project.is_empty() { what } else { format!("{project}: {what}") };
    cut(&hide(&all), ESSENCE_MAX)
}

fn cut(s: &str, max: usize) -> String {
    let count = s.chars().count();
    if count <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    format!("{}… ({} more characters)", head.trim_end(), count - max)
}

/// A path the way it is said inside the project.
fn near(path: &str, cwd: &str) -> String {
    let (path, cwd) = (path.replace('\\', "/"), cwd.replace('\\', "/"));
    let cwd = cwd.trim_end_matches('/');
    let inside = path.get(..cwd.len()).is_some_and(|head| !cwd.is_empty() && head.eq_ignore_ascii_case(cwd));
    match path.get(cwd.len()..).and_then(|rest| rest.strip_prefix('/')).filter(|_| inside) {
        Some(rest) => rest.to_string(),
        None => path,
    }
}

fn change(edit: &Value) -> String {
    let side = |key: &str, mark: char| -> String {
        text(&edit[key]).lines().map(|l| format!("{mark} {l}\n")).collect::<String>()
    };
    let all = if edit["replace_all"] == true { "(everywhere)\n" } else { "" };
    format!("{all}{}{}", side("old_string", '-'), side("new_string", '+'))
}

/// A heading and what exactly would happen.
fn shown(entry: &Value) -> (String, String) {
    let (tool, input) = (text(&entry["tool"]), &entry["input"]);
    let word = |key: &str| text(&input[key]);
    let file = |key: &str| near(word(key), text(&entry["cwd"]));
    let plain = || match input {
        Value::Object(map) if map.is_empty() => String::new(),
        Value::Null => String::new(),
        other => serde_json::to_string_pretty(other).unwrap_or_default(),
    };
    match tool {
        "Bash" | "PowerShell" => {
            let why = word("description");
            (if why.is_empty() { format!("Run in {tool}") } else { why.to_string() }, word("command").to_string())
        }
        "Edit" => (format!("Change {}", file("file_path")), change(input)),
        "MultiEdit" => {
            let edits = input["edits"].as_array().into_iter().flatten().map(change).collect::<Vec<_>>();
            (format!("Change {}", file("file_path")), edits.join("\n"))
        }
        "Write" => (format!("Write {}", file("file_path")), word("content").to_string()),
        "NotebookEdit" => (format!("Change {}", file("notebook_path")), word("new_source").to_string()),
        "Read" => (format!("Read {}", file("file_path")), String::new()),
        "Glob" | "Grep" => {
            let place = file("path");
            let place = if place.is_empty() { String::new() } else { format!(" in {place}") };
            (format!("Search for {}{place}", word("pattern")), String::new())
        }
        "WebFetch" => (format!("Open {}", word("url")), word("prompt").to_string()),
        "WebSearch" => (format!("Search the web for {}", word("query")), String::new()),
        "Skill" => (format!("Use the skill {}", word("skill")), word("args").to_string()),
        _ => match tool.strip_prefix("mcp__").and_then(|t| t.split_once("__")) {
            Some((server, name)) => (format!("Use {name} of {server}"), plain()),
            None => (format!("Use {tool}"), plain()),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SOON: Duration = Duration::from_millis(5);

    fn said(text: &str) -> Answer {
        Answer { text: text.into(), note: String::new(), step: None }
    }

    fn bash(always: &str) -> String {
        json!({"tool": "Bash", "cwd": "E:\\work\\shop", "always": always,
            "input": {"command": "npm test\nrm -r dist", "description": "Run the tests"}})
        .to_string()
    }

    fn of(id: &str) -> Option<Value> {
        list().into_iter().find(|v| v["id"] == id)
    }

    #[test]
    fn a_permission_is_shown_answered_once_and_then_gone() {
        let home = std::env::temp_dir();
        let id = open(&bash("Bash(npm test:*)")).unwrap();
        let v = of(&id).unwrap();
        assert_eq!(
            (&v["kind"], &v["title"], &v["project"]),
            (&json!("permit"), &json!("Run the tests"), &json!("shop"))
        );
        assert_eq!(v["question"], "shop: Run the tests: npm test");
        assert_eq!(v["detail"], "npm test\nrm -r dist");
        assert_eq!(v["choices"], json!(["Allow", "Always allow", "Deny"]));
        assert_eq!(wait(&home, &id, SOON), json!({"state": "open"}));
        assert_eq!(answer(&id, &said("allow")).unwrap()["answer"], "Allow");
        assert!(of(&id).is_none());
        assert_eq!(answer(&id, &said("deny")).unwrap_err(), 404);
        assert_eq!(wait(&home, &id, SOON), json!({"state": "answered", "reply": {"do": "allow"}}));
        assert_eq!(wait(&home, &id, SOON), json!({"state": "unknown"}));
    }

    #[test]
    fn only_an_exact_yes_allows() {
        let with = serde_json::from_str::<Value>(&bash("Bash(npm test:*)")).unwrap();
        let without = serde_json::from_str::<Value>(&bash("")).unwrap();
        for yes in ["Allow", "ja", "OK", "Yes!"] {
            assert_eq!(decide(&with, &said(yes)).0, json!({"do": "allow"}), "{yes}");
        }
        assert_eq!(decide(&with, &said("Always allow")).0, json!({"do": "always"}));
        assert_eq!(decide(&without, &said("always")).0["do"], "deny");
        for other in ["ja aber ohne rm", "allow it later", "yes no", "👍"] {
            assert_eq!(decide(&with, &said(other)).0, json!({"do": "deny", "note": other}), "{other}");
        }
        let no = Answer { text: "Deny".into(), note: "use pnpm".into(), step: None };
        assert_eq!(decide(&with, &no).0, json!({"do": "deny", "note": "use pnpm"}));
    }

    #[test]
    fn questions_come_one_after_the_other_and_a_double_tap_is_refused() {
        let q = |text: &str, multi: bool| {
            json!({"question": text, "header": "Look", "multiSelect": multi,
                "options": [{"label": "Blue", "description": "calm"}, {"label": "Red", "description": "loud"}]})
        };
        let entry =
            json!({"tool": "AskUserQuestion", "cwd": "", "input": {"questions": [q("One?", false), q("Two?", true)]}});
        let id = open(&entry.to_string()).unwrap();
        let v = of(&id).unwrap();
        assert_eq!((&v["kind"], &v["question"], &v["of"]), (&json!("question"), &json!("One?"), &json!(2)));
        assert_eq!(v["options"][0], json!({"label": "Blue", "text": "calm"}));
        let first = Answer { text: "Blue".into(), note: String::new(), step: Some(0) };
        let next = answer(&id, &first).unwrap();
        assert_eq!((&next["title"], &next["multi"], &next["step"]), (&json!("Two?"), &json!(true), &json!(1)));
        assert_eq!(answer(&id, &first).unwrap_err(), 409);
        answer(&id, &said("Blue, Red")).unwrap();
        let got = wait(&std::env::temp_dir(), &id, SOON);
        assert_eq!(got["reply"], json!({"do": "answers", "answers": {"One?": "Blue", "Two?": "Blue, Red"}}));
        assert!(open(&json!({"tool": "AskUserQuestion", "input": {}}).to_string()).is_none());
    }

    #[test]
    fn an_answer_wakes_the_hook_at_once_and_a_closed_dialog_leaves_the_list() {
        let home = std::env::temp_dir();
        let id = open(&bash("")).unwrap();
        let (mine, at) = (id.clone(), Instant::now());
        let hook = std::thread::spawn(move || wait(&std::env::temp_dir(), &mine, BLOCK));
        std::thread::sleep(Duration::from_millis(50));
        answer(&id, &said("no")).unwrap();
        assert_eq!(hook.join().unwrap()["reply"]["do"], "deny");
        assert!(at.elapsed() < Duration::from_secs(5));
        let id = open(&bash("")).unwrap();
        run(&home, &["permission-gone".into(), id.clone()]).unwrap();
        assert!(of(&id).is_none());
        assert_eq!(answer(&id, &said("yes")).unwrap_err(), 404);
        assert!(run(&home, &["permission-other".into()]).is_none());
    }

    #[test]
    fn every_tool_says_what_would_happen_and_keys_stay_on_the_pc() {
        let show = |tool: &str, input: Value| shown(&json!({"tool": tool, "cwd": "E:/work/shop", "input": input}));
        let edit = json!({"file_path": "e:\\Work\\shop\\src\\a.rs", "old_string": "a", "new_string": "b\nc"});
        assert_eq!(show("Edit", edit), ("Change src/a.rs".into(), "- a\n+ b\n+ c\n".into()));
        assert_eq!(show("Read", json!({"file_path": "E:/work/shopping/x"})).0, "Read E:/work/shopping/x");
        assert_eq!(show("Grep", json!({"pattern": "foo"})).0, "Search for foo");
        let mcp = show("mcp__github__create_issue", json!({"title": "x"}));
        assert_eq!((mcp.0.as_str(), mcp.1.contains("\"title\": \"x\"")), ("Use create_issue of github", true));
        let secret = json!({"tool": "Bash", "cwd": "E:/shop", "input": {"command": "curl -H 'Authorization: Bearer abcdefghijklmnop12345'"}});
        let id = open(&secret.to_string()).unwrap();
        let v = of(&id).unwrap().to_string();
        assert!(!v.contains("abcdefghijklmnop12345") && v.contains("[secret]"), "{v}");
        assert!(cut(&"x".repeat(20), 10).ends_with("(10 more characters)"));
    }
}
