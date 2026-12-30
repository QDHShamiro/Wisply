use std::path::PathBuf;
use std::time::{Duration, UNIX_EPOCH};

use super::*;

const STAMPED: &str = "2026-03-01T10:00:00.000Z";
const LATER: u64 = 7_800;
const BIG: u64 = 158_000;

struct Case {
    home: PathBuf,
    path: PathBuf,
}

fn answered(stamp: &str, model: &str, tokens: u64, extra: &[(&str, &str)]) -> String {
    let mut row = json!({"type": "assistant", "isSidechain": false, "timestamp": stamp, "entrypoint": "cli",
        "message": {"model": model, "content": [{"type": "text", "text": "The export job moved to the new queue."}],
        "usage": {"input_tokens": 100, "cache_creation_input_tokens": 900, "cache_read_input_tokens": tokens - 1_100,
        "output_tokens": 100, "cache_creation": {"ephemeral_1h_input_tokens": 900, "ephemeral_5m_input_tokens": 0}}}});
    for (key, value) in extra {
        row[*key] = json!(value);
    }
    row.to_string()
}

fn opus(tokens: u64) -> String {
    answered(STAMPED, "claude-opus-5-5", tokens, &[])
}

fn at() -> u64 {
    u64::try_from(stamp_secs(&STAMPED[..STAMP]).unwrap()).unwrap()
}

impl Case {
    fn new(tag: &str, rows: &[String], crons: &[&str]) -> Self {
        let home = std::env::temp_dir().join(format!("lt-cold-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&home);
        fs::create_dir_all(&home).unwrap();
        let path = home.join("t.jsonl");
        fs::write(&path, rows.join("\n") + "\n").unwrap();
        let crons = crons.iter().map(ToString::to_string).collect();
        ledger::advance(&home, "s-1", &path, Some(crons));
        let case = Self { home, path };
        case.stopped(at());
        case
    }

    fn stopped(&self, when: u64) {
        let file = ledger::named(&self.home, "s-1", "json").unwrap();
        let open = File::options().write(true).open(file).unwrap();
        open.set_modified(UNIX_EPOCH + Duration::from_secs(when)).unwrap();
    }

    fn send(&self, prompt: &str, now: u64) -> Option<String> {
        let data = json!({"session_id": "s-1", "transcript_path": self.path.display().to_string()});
        check(&self.home, &data, prompt, now)
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.home);
    }
}

#[test]
fn a_cold_session_is_stopped_once_per_pause_with_the_price() {
    let case = Case::new("once", &[opus(BIG)], &[]);
    let told = case.send("now write the migration note", at() + LATER).unwrap();
    let told: Value = serde_json::from_str(&told).unwrap();
    assert_eq!(told["decision"], "block");
    let reason = told["reason"].as_str().unwrap();
    assert!(reason.contains("went cold (last answer 2 h 10 min ago)"), "{reason}");
    assert!(
        reason.contains("re-reads 158k tokens") && reason.contains("about $1.26 at API list prices instead of $0.03")
    );
    assert_eq!(case.send("now write the migration note", at() + LATER + 30), None);
    let next = answered("2026-03-02T10:00:00.000Z", "claude-opus-5-5", BIG, &[]);
    fs::write(&case.path, format!("{}\n{next}\n", opus(BIG))).unwrap();
    assert!(case.send("and the changelog line too", at() + 86_400 + LATER).is_some());
}

#[test]
fn nothing_is_stopped_that_is_warm_small_busy_or_not_typed_by_a_person() {
    let case = Case::new("warm", &[opus(BIG)], &[]);
    let prompt = "now write the migration note";
    assert_eq!(case.send(prompt, at() + PAUSE), None);
    for skipped in ["/clear", "/model sonnet", "! git status", "Stop hook feedback: check the tests", ""] {
        assert_eq!(case.send(skipped, at() + LATER), None, "{skipped}");
    }
    case.stopped(at() + LATER - 60);
    assert_eq!(case.send(prompt, at() + LATER), None, "the session answered a minute ago");
    case.stopped(at());
    fs::write(case.home.join("config.json"), r#"{"coldcache":false}"#).unwrap();
    assert_eq!(case.send(prompt, at() + LATER), None);
}

#[test]
fn only_the_last_answer_of_a_large_terminal_session_counts() {
    let case = Case::new("rows", &[opus(BIG)], &[]);
    let prompt = "now write the migration note";
    for rows in [
        vec![opus(20_000)],
        vec![answered(STAMPED, "claude-opus-5-5", BIG, &[("entrypoint", "sdk-cli")])],
        vec![answered(STAMPED, "claude-opus-5-5", BIG, &[("sessionKind", "bg")])],
        vec![opus(BIG), json!({"type": "system", "subtype": "compact_boundary"}).to_string()],
        vec![json!({"type": "user", "message": {"content": "hello there"}}).to_string()],
    ] {
        fs::write(&case.path, rows.join("\n") + "\n").unwrap();
        assert_eq!(case.send(prompt, at() + LATER), None, "{rows:?}");
    }
    fs::write(&case.path, opus(BIG) + "\n").unwrap();
    assert!(case.send(prompt, at() + LATER).is_some());
    assert_eq!(check(&case.home, &Value::Null, prompt, at() + LATER), None);
}

#[test]
fn a_scheduled_prompt_is_never_stopped() {
    let cron = "Mirror update: read the board and post it";
    let case = Case::new("cron", &[opus(BIG)], &[cron]);
    assert_eq!(case.send(&format!("{cron} to the channel"), at() + LATER), None);
    let woken = json!({"type": "assistant", "message": {"content": [{"type": "tool_use", "id": "t1",
        "name": "ScheduleWakeup", "input": {"delaySeconds": 3600, "prompt": "look at the deploy again please"}}]}});
    fs::write(&case.path, format!("{woken}\n{}\n", opus(BIG))).unwrap();
    assert_eq!(case.send("look at the deploy again please", at() + LATER), None);
    assert_eq!(case.send("go on", at() + LATER), None, "too short to tell it apart from the scheduled one");
    assert!(case.send("now write the migration note", at() + LATER).is_some());
}

#[test]
fn a_model_without_a_price_is_stopped_by_size_alone() {
    let unknown = |tokens| answered(STAMPED, "claude-next", tokens, &[]);
    let case = Case::new("unknown", &[unknown(WORTH_TOKENS - 1_000)], &[]);
    assert_eq!(case.send("now write the migration note", at() + LATER), None);
    fs::write(&case.path, unknown(BIG) + "\n").unwrap();
    let told = case.send("now write the migration note", at() + LATER).unwrap();
    assert!(told.contains("re-reads 158k tokens") && !told.contains('$'), "{told}");
}
