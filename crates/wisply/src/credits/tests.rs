use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::cli::{plan_line, switch, wait_for_key};
use super::*;

const KEY: &str = "sk-ant-api03-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH-wxyz";
const OPENAI: &str = "sk-proj-abcdefghijklmnopqrstuvwxyz0123456789ABCDEFGH-wxyz";
const GEMINI: &str = "AIzaSyabcdefghijklmnopqrstuvwxyz0123456789";
const GEMINI_URL: &str = "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions";

fn dir(tag: &str) -> PathBuf {
    let d = env::temp_dir().join(format!("credits-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

fn env_of(cmd: &Command, key: &str) -> Option<Option<String>> {
    cmd.get_envs().find(|(k, _)| *k == key).map(|(_, v)| v.map(|v| v.to_string_lossy().to_string()))
}

fn on(budget: f64) -> Account {
    Account { on: true, budget, ..Account::default() }
}

fn save(home: &Path, id: &str, a: Account) {
    let mut s = Settings::load(home);
    s.accounts.insert(id.to_string(), a);
    s.save(home).unwrap();
}

fn put_key(home: &Path, id: &str, key: &str) {
    fs::write(home.join(kinds::find(id).unwrap().key_file()), format!("{key}\n")).unwrap();
}

#[test]
fn civil_dates_are_right() {
    assert_eq!(iso(0), "1970-01-01T00:00:00");
    assert_eq!(iso(1_797_000_000), "2026-12-11T14:40:00");
    assert_eq!(month_start(1_797_000_000), "2026-12-01T00:00:00");
    assert_eq!(iso(951_782_400), "2000-02-29T00:00:00");
}

#[test]
fn a_key_is_cut_to_its_last_four() {
    assert_eq!(tail(KEY), "wxyz");
}

#[test]
fn credits_off_leaves_the_environment_alone() {
    let home = dir("off");
    let mut cmd = Command::new("claude");
    assert_eq!(apply_in(&mut cmd, &home, &home), Route::Off);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), None);
    let mut cmd = Command::new("codex");
    assert_eq!(apply_codex(&mut cmd, &home), Route::Off);
    assert_eq!(env_of(&cmd, "CODEX_HOME"), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn credits_on_without_a_key_drops_a_stray_key_and_uses_the_subscription() {
    let home = dir("nokey");
    save(&home, "claude", on(0.0));
    let mut cmd = Command::new("claude");
    assert_eq!(apply_in(&mut cmd, &home, &home), Route::NoKey);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), Some(None));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_key_goes_into_the_process_while_the_budget_lasts() {
    let home = dir("api");
    put_key(&home, "claude", KEY);
    save(&home, "claude", on(0.0));
    let mut cmd = Command::new("claude");
    assert_eq!(apply_in(&mut cmd, &home, &home), Route::Spent, "a key without a budget of the user is never used");
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), Some(None));
    save(&home, "claude", on(200.0));
    let mut cmd = Command::new("claude");
    assert_eq!(apply_in(&mut cmd, &home, &home), Route::Api);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), Some(Some(KEY.to_string())));
    assert_eq!(env_of(&cmd, AUTH_TOKEN), Some(None));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_used_up_credit_falls_back_to_the_subscription() {
    let home = dir("spent");
    put_key(&home, "claude", KEY);
    save(&home, "claude", Account { base: 199.5, base_at: iso(now_secs()), ..on(200.0) });
    let mut cmd = Command::new("claude");
    assert_eq!(apply_in(&mut cmd, &home, &home), Route::Spent);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), Some(None));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_figure_from_an_earlier_month_is_not_counted() {
    let none = dir("empty");
    let old = Account { base: 150.0, base_at: "2020-01-05T10:00:00".into(), ..Account::default() };
    assert_eq!(used(kinds::claude(), &old, &none, &none, now_secs()), 0.0);
    let fresh = Account { base: 150.0, base_at: iso(now_secs()), ..Account::default() };
    assert_eq!(used(kinds::claude(), &fresh, &none, &none, now_secs()), 150.0);
    let _ = fs::remove_dir_all(&none);
}

#[test]
fn the_percent_text_matches_the_known_plan_value() {
    let mut s = Settings::default();
    assert_eq!(plan_line(&s), "one weekly plan limit is worth about $1300 of API use");
    s.accounts.insert("claude".into(), on(200.0));
    let text = plan_line(&s);
    assert!(text.contains("15.4 % of one weekly plan limit") && text.contains("3.5 % of a month"), "{text}");
}

#[test]
fn settings_survive_a_save_and_a_broken_file_gives_the_defaults() {
    let home = dir("save");
    let mut s = Settings { week: 900.0, ..Settings::default() };
    s.accounts.insert("openai".into(), Account { on: true, budget: 50.0, base: 3.0, ..Account::default() });
    s.save(&home).unwrap();
    assert_eq!(Settings::load(&home), s);
    fs::write(home.join(FILE), "{broken").unwrap();
    assert_eq!(Settings::load(&home), Settings::default());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn codex_gets_its_own_home_while_the_credit_lasts() {
    let home = dir("codex");
    put_key(&home, "openai", OPENAI);
    save(&home, "openai", on(20.0));
    fs::create_dir_all(codex::dir(&home)).unwrap();
    fs::write(codex::dir(&home).join("auth.json"), "{}").unwrap();
    let mut cmd = Command::new("codex");
    assert_eq!(apply_codex(&mut cmd, &home), Route::Api);
    assert_eq!(env_of(&cmd, "CODEX_HOME"), Some(Some(codex::dir(&home).to_string_lossy().to_string())));
    save(
        &home,
        "openai",
        Account { on: true, budget: 20.0, base: 19.5, base_at: iso(now_secs()), ..Account::default() },
    );
    let mut cmd = Command::new("codex");
    assert_eq!(apply_codex(&mut cmd, &home), Route::Spent);
    assert_eq!(env_of(&cmd, "CODEX_HOME"), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn a_provider_without_a_limit_never_runs_on_its_key() {
    let home = dir("nolimit");
    put_key(&home, "gemini", GEMINI);
    save(&home, "gemini", on(0.0));
    assert_eq!(route_for(kinds::find("gemini").unwrap(), &home, &home), Route::Spent);
    assert_eq!(job_key_in(&home, "GEMINI_API_KEY"), None);
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn an_ai_job_takes_the_credit_key_and_counts_its_answers_until_the_limit() {
    let home = dir("job");
    put_key(&home, "gemini", GEMINI);
    save(
        &home,
        "gemini",
        Account { on: true, budget: 1.0 + 0.003, price_in: 1.0, price_out: 2.0, ..Account::default() },
    );
    assert_eq!(job_key_in(&home, "GEMINI_API_KEY").as_deref(), Some(GEMINI));
    assert_eq!(job_key_in(&home, "CLAUDE_NOT_A_KEY"), None);
    assert_eq!(job_key_in(&home, "ANTHROPIC_API_KEY"), None);
    meter_in(&home, Some("someone-elses-key"), GEMINI_URL, 1_000_000, 0);
    assert_eq!(job_key_in(&home, "GEMINI_API_KEY").as_deref(), Some(GEMINI), "a foreign key is not counted");
    meter_in(&home, Some(GEMINI), "http://127.0.0.1:8080/v1/chat/completions", 1_000_000, 0);
    assert_eq!(job_key_in(&home, "GEMINI_API_KEY").as_deref(), Some(GEMINI), "a local model is not counted");
    meter_in(&home, Some(GEMINI), GEMINI_URL, 1_000_000, 0);
    assert_eq!(job_key_in(&home, "GEMINI_API_KEY"), None, "$1 of $1.003 is used, the reserve is reached");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn on_needs_a_key_and_a_limit_and_off_works_without() {
    let home = dir("switch");
    let words = |w: &[&str]| w.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    assert!(switch(&home, &words(&["openai"]), true).unwrap_err().contains("no OpenAI key"));
    assert!(switch(&home, &[], true).unwrap_err().contains("no API key"));
    put_key(&home, "openai", OPENAI);
    assert!(switch(&home, &words(&["codex"]), true).unwrap_err().contains("no monthly limit"));
    save(&home, "openai", Account { budget: 20.0, ..Account::default() });
    assert!(switch(&home, &words(&["openai"]), true).unwrap().contains("OpenAI credit on"));
    assert!(Settings::load(&home).account(kinds::openai()).on);
    assert!(switch(&home, &[], false).unwrap().contains("Claude credit off"));
    assert!(!Settings::load(&home).account(kinds::openai()).on);
    assert!(switch(&home, &words(&["bogus"]), true).unwrap_err().contains("unknown provider"));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_status_line_shows_only_credits_in_use_and_keeps_them_for_ten_minutes() {
    let home = dir("line");
    let at = now_secs();
    let line = |at: i64| {
        let (text, fresh) = kept(&home, at);
        (said(&text, false), fresh)
    };
    assert_eq!(line(at), (None, false), "nothing was counted yet");
    count(&home, &home, at);
    assert_eq!(line(at), (None, true), "no credit is in use, and that is known now");
    put_key(&home, "openai", OPENAI);
    save(&home, "openai", on(20.0));
    assert!(!line(at).1, "a change of the settings drops the figures");
    count(&home, &home, at);
    assert_eq!(line(at + LINE_CACHE_S), (Some("credit OpenAI $20".into()), true));
    assert_eq!(said(&kept(&home, at).0, true).as_deref(), Some("Guthaben OpenAI $20"));
    fs::remove_file(home.join("credits.openai.key")).unwrap();
    assert_eq!(
        line(at + LINE_CACHE_S + 1),
        (Some("credit OpenAI $20".into()), false),
        "the old figures stand until the count is done"
    );
    count(&home, &home, at + LINE_CACHE_S + 1);
    assert_eq!(line(at + LINE_CACHE_S + 1), (None, true));
    put_key(&home, "openai", OPENAI);
    save(&home, "openai", Account { base: 19.5, base_at: iso(at), ..on(20.0) });
    count(&home, &home, at);
    assert_eq!(line(at), (None, true), "a used-up credit is not shown");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn the_clipboard_is_read_until_a_key_shows_up() {
    let mut seen =
        vec!["the command itself".to_string(), String::new(), KEY.to_string(), "later".to_string()].into_iter();
    let read = || Ok(seen.next().unwrap());
    let got = wait_for_key(kinds::claude(), read, 10, std::time::Duration::ZERO);
    assert_eq!(got.as_deref(), Ok(KEY));
    assert_eq!(seen.next().as_deref(), Some("later"), "it stops reading once it has the key");
    let got = wait_for_key(kinds::claude(), || Ok("still not a key".into()), 3, std::time::Duration::ZERO);
    assert_eq!(got.as_deref(), Ok("still not a key"), "without a key the last text goes to the usual error");
    assert_eq!(
        wait_for_key(kinds::claude(), || Err("no clipboard".into()), 3, std::time::Duration::ZERO),
        Err("no clipboard".into())
    );
}

#[test]
fn a_background_session_gets_no_key_and_says_it_runs_on_the_plan() {
    let home = dir("bg");
    let mut cmd = Command::new("claude");
    assert_eq!(apply_background_in(&mut cmd, &home, &home), Route::Off);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), None, "credits off: the environment is left alone");
    save(&home, "claude", on(200.0));
    put_key(&home, "claude", KEY);
    let mut cmd = Command::new("claude");
    assert_eq!(apply_background_in(&mut cmd, &home, &home), Route::Api);
    assert_eq!(env_of(&cmd, "ANTHROPIC_API_KEY"), Some(None), "no key goes in, a stray one is dropped");
    assert!(note_background(Route::Api).contains("on your plan"));
    assert_eq!(note_background(Route::Off), "");
    assert_eq!(note_background(Route::Spent), note(Route::Spent));
    let _ = fs::remove_dir_all(&home);
}
