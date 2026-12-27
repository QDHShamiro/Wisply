//! The Claude credit for the sessions of the window: `claude -p` with an API key is paid from the monthly API credit,
//! Claude Code in a terminal and with `--bg` is not. The user picks it for a session, so it does not need the switch
//! `wisply credits on`, only a key and a monthly limit.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{Account, DAY_S, RESERVE, Settings, claude_home, cli, iso, kinds, now_secs, read_key, tail, used};

/// Counting looks at every talk of the month.
const COUNT_AGE: Duration = Duration::from_secs(20);
static COUNTED: Mutex<Option<(Instant, f64)>> = Mutex::new(None);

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
    let mut counted = COUNTED.lock().unwrap_or_else(PoisonError::into_inner);
    let spent = match *counted {
        Some((at, usd)) if at.elapsed() < COUNT_AGE => usd,
        _ => {
            let usd = used(kind, &a, home, &claude_home(), now_secs());
            *counted = Some((Instant::now(), usd));
            usd
        }
    };
    let key = read_key(home, kind);
    json!({
        "key": key.as_deref().map(tail).unwrap_or_default(), "budget": a.budget,
        "used": (spent * 100.0).round() / 100.0, "ready": rest(key, &a, spent).is_ok(), "reset": next_month(now_secs()),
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
    *COUNTED.lock().unwrap_or_else(PoisonError::into_inner) = None;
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
    fn the_credit_starts_anew_on_the_first() {
        // 2026-12-27 12:00 and 2027-01-01
        assert_eq!(iso(next_month(1_798_372_800)), "2027-01-01T00:00:00");
        assert_eq!(iso(next_month(1_798_761_600)), "2027-02-01T00:00:00");
    }
}
