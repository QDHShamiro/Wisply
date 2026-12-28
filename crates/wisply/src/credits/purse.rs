//! The Claude credit for the sessions of the window: `claude -p` with an API key is paid from the monthly API credit,
//! Claude Code in a terminal and with `--bg` is not. The user picks it for a session, so it does not need the switch
//! `wisply credits on`, only a key and a monthly limit.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Account, DAY_S, RESERVE, Settings, claude_home, cli, iso, kinds, now_secs, read_key, tail, used};

/// Counting looks at every talk of the month.
const COUNT_AGE: Duration = Duration::from_secs(20);
static COUNTED: Mutex<Count> = Mutex::new(Count { at: None, usd: 0.0, round: 0, busy: false });

struct Count {
    at: Option<Instant>,
    usd: f64,
    /// Goes up with every change of the settings, so a count that began before it is not kept.
    round: u32,
    busy: bool,
}

/// What is used, as counted last, and whether that is being counted right now. Counting reads for many seconds the
/// first time, so nobody waits for it.
fn counted(home: &Path) -> (f64, bool) {
    let mut now = COUNTED.lock().unwrap_or_else(PoisonError::into_inner);
    if !now.busy && now.at.is_none_or(|at| at.elapsed() > COUNT_AGE) {
        now.busy = true;
        let (home, round) = (home.to_path_buf(), now.round);
        thread::spawn(move || {
            let kind = kinds::claude();
            let count = || used(kind, &Settings::load(&home).account(kind), &home, &claude_home(), now_secs());
            let usd = std::panic::catch_unwind(std::panic::AssertUnwindSafe(count));
            let mut now = COUNTED.lock().unwrap_or_else(PoisonError::into_inner);
            now.busy = false;
            if let Ok(usd) = usd
                && now.round == round
            {
                (now.at, now.usd) = (Some(Instant::now()), usd);
            }
        });
    }
    (now.usd, now.at.is_none())
}

/// The key of the credit and the dollars a session may still spend, or why it cannot.
pub fn open(home: &Path) -> Result<(String, f64), String> {
    let kind = kinds::claude();
    let a = Settings::load(home).account(kind);
    let spent = if a.budget > 0.0 { used(kind, &a, home, &claude_home(), now_secs()) } else { 0.0 };
    rest(read_key(home, kind), &a, spent)
}

fn rest(key: Option<String>, a: &Account, spent: f64) -> Result<(String, f64), String> {
    let key = key.ok_or("There is no API key for the credits yet. Set it on the page of the AI programs.")?;
    if a.budget <= 0.0 {
        return Err("The credits have no monthly limit yet. Set it on the page of the AI programs.".into());
    }
    let left = a.budget - spent - RESERVE;
    if left <= 0.0 {
        return Err(format!("The credits of this month are used up (about ${spent:.2} of ${:.2}).", a.budget));
    }
    Ok((key, left))
}

/// What the window shows: the end of the key, the limit and what is used, in dollars.
pub fn json(home: &Path) -> Value {
    let kind = kinds::claude();
    let a = Settings::load(home).account(kind);
    let key = read_key(home, kind);
    // Without a key or a limit nothing can be spent, so there is nothing to count.
    let (spent, asking) = if key.is_some() && a.budget > 0.0 { counted(home) } else { (0.0, false) };
    json!({
        "key": key.as_deref().map(tail).unwrap_or_default(), "budget": a.budget,
        "used": (spent * 100.0).round() / 100.0, "ready": rest(key, &a, spent).is_ok(), "reset": next_month(now_secs()),
        "asking": asking,
    })
}

/// Sets the monthly limit, what the Console says is used, or takes the key out of the clipboard.
pub fn set(home: &Path, budget: Option<&str>, spent: Option<&str>, clipboard: bool) -> Result<(), String> {
    let claude = |n: &str| vec!["claude".to_string(), n.to_string()];
    if clipboard {
        cli::key_from_clipboard(home)?;
    }
    if let Some(n) = budget {
        cli::budget(home, &claude(n))?;
    }
    if let Some(n) = spent {
        cli::spent(home, &claude(n))?;
    }
    let mut now = COUNTED.lock().unwrap_or_else(PoisonError::into_inner);
    (now.at, now.round) = (None, now.round.wrapping_add(1));
    Ok(())
}

fn next_month(at: i64) -> i64 {
    let month = |t: i64| iso(t)[..7].to_string();
    let (now, mut day) = (month(at), at.div_euclid(DAY_S) * DAY_S);
    while month(day) == now {
        day += DAY_S;
    }
    day
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_session_only_starts_with_a_key_a_limit_and_something_left() {
        let with = |budget: f64| Account { budget, ..Account::default() };
        let key = || Some("k".to_string());
        assert!(rest(None, &with(200.0), 0.0).unwrap_err().contains("no API key"));
        assert!(rest(key(), &with(0.0), 0.0).unwrap_err().contains("no monthly limit"));
        assert!(rest(key(), &with(200.0), 199.5).unwrap_err().contains("used up"));
        assert_eq!(rest(key(), &with(200.0), 50.0).unwrap(), ("k".to_string(), 149.0));
    }

    #[test]
    fn without_a_key_or_a_limit_nothing_is_counted() {
        let home = std::env::temp_dir().join(format!("wisply-purse-{}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let v = json(&home);
        assert_eq!((&v["ready"], &v["asking"], &v["used"]), (&json!(false), &json!(false), &json!(0.0)));
        assert!(!COUNTED.lock().unwrap().busy);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn the_credit_starts_anew_on_the_first() {
        // 2026-12-27 12:00 and 2027-01-01
        assert_eq!(iso(next_month(1_798_372_800)), "2027-01-01T00:00:00");
        assert_eq!(iso(next_month(1_798_761_600)), "2027-02-01T00:00:00");
    }
}
