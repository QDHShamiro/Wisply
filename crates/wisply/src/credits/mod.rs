//! `wisply credits`: spend the free or prepaid API credit of a provider first, with the plan as the fallback.
//!
//! Claude Code uses `ANTHROPIC_API_KEY` instead of the subscription when it is set. Every Claude run that Wisply
//! starts (`wisply claude`, `--bg`, the proof review, `secure fix`) goes through `apply`: while credits are on, a key
//! is stored and the month's estimated spend is under the limit, the key goes into that one process; otherwise the
//! process runs on the subscription as before. Codex reads no key from the environment, so it gets a Codex home of its
//! own that holds the key (`codex.rs`). Wisply's own AI jobs (Gemini, Groq, OpenRouter) take the credit key the same
//! way and count each answer (`jobs.rs`). Sessions the user starts by hand are never touched. A provider without a
//! monthly limit of its own never runs on a key, so nothing is billed that the user did not allow.

mod codex;
mod jobs;
mod kinds;
mod plan;
mod spend;

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use kinds::{KINDS, Kind};
use serde::{Deserialize, Serialize};
use wisply_proto::home;

const FILE: &str = "credits.json";
const LINE_CACHE: &str = "credits-line.json";
const LINE_CACHE_S: i64 = 90;
const AUTH_TOKEN: &str = "ANTHROPIC_AUTH_TOKEN";
/// What one weekly plan limit is worth in API dollars (Max 20x, measured 25.11.2026: $565 was 44 % of a week).
const DEFAULT_WEEK: f64 = 1300.0;
const MILLION: f64 = 1_000_000.0;
/// below this much credit left the key is not used any more
const RESERVE: f64 = 1.0;
const DAY_S: i64 = 86_400;

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
#[serde(default)]
struct Account {
    on: bool,
    /// the monthly credit in dollars; 0 means none was set
    budget: f64,
    /// dollars used this month at `base_at`, as the provider's console showed them
    base: f64,
    /// UTC `YYYY-MM-DDTHH:MM:SS` of the last `wisply credits spent`
    base_at: String,
    /// dollars per million tokens, 0 means the provider's default
    price_in: f64,
    price_out: f64,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(default)]
struct Settings {
    /// dollars of API value in one weekly plan limit
    week: f64,
    accounts: BTreeMap<String, Account>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { week: DEFAULT_WEEK, accounts: BTreeMap::new() }
    }
}

impl Settings {
    fn load(home: &Path) -> Settings {
        fs::read_to_string(home.join(FILE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
    }

    fn save(&self, home: &Path) -> Result<(), String> {
        let _ = fs::create_dir_all(home);
        let _ = fs::remove_file(home.join(LINE_CACHE));
        let tmp = home.join(format!("{FILE}.tmp"));
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        fs::write(&tmp, text)
            .and_then(|()| fs::rename(&tmp, home.join(FILE)))
            .map_err(|e| format!("could not save {FILE}: {e}"))
    }

    fn account(&self, kind: &Kind) -> Account {
        self.accounts.get(kind.id).cloned().unwrap_or_default()
    }

    fn edit(&mut self, kind: &Kind) -> &mut Account {
        self.accounts.entry(kind.id.to_string()).or_default()
    }
}

fn prices(kind: &Kind, a: &Account) -> (f64, f64) {
    if a.price_in > 0.0 || a.price_out > 0.0 { (a.price_in, a.price_out) } else { kind.price }
}

#[derive(Debug, PartialEq, Clone, Copy)]
pub enum Route {
    /// credits are off: the process keeps whatever environment it had
    Off,
    /// on, but no key is stored: the plan
    NoKey,
    /// on, but the monthly credit is used up (or has no limit): the plan
    Spent,
    /// the key goes into the process
    Api,
}

fn now_secs() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Year, month, day of a day count since 1970-01-01.
fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

fn iso(secs: i64) -> String {
    let (y, m, d) = civil(secs.div_euclid(DAY_S));
    let rest = secs.rem_euclid(DAY_S);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rest / 3600, rest / 60 % 60, rest % 60)
}

fn month_start(secs: i64) -> String {
    format!("{}-01T00:00:00", &iso(secs)[..7])
}

fn claude_home() -> PathBuf {
    env::var_os("CLAUDE_CONFIG_DIR")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| env::home_dir().map(|h| h.join(".claude")))
        .unwrap_or_default()
}

fn read_key(home: &Path, kind: &Kind) -> Option<String> {
    let key = fs::read_to_string(home.join(kind.key_file())).ok()?.trim().to_string();
    kind.valid(&key).is_ok().then_some(key)
}

fn tail(key: &str) -> String {
    let n = key.chars().count();
    key.chars().skip(n.saturating_sub(4)).collect()
}

/// Dollars of the monthly credit used so far: the last figure the user took from the console plus what Wisply counted
/// since, or everything counted this month.
fn used(kind: &Kind, a: &Account, home: &Path, claude: &Path, at: i64) -> f64 {
    let month = month_start(at);
    let synced = !a.base_at.is_empty() && a.base_at.as_str() >= month.as_str();
    let (from, base) = if synced { (a.base_at.clone(), a.base) } else { (month, 0.0) };
    let (price_in, price_out) = prices(kind, a);
    let tools = match kind.id {
        "claude" => spend::since(home, claude, &from).usd,
        "openai" => codex::since(home, &from, price_in, price_out),
        _ => 0.0,
    };
    base + tools + jobs::since(home, kind.id, &from)
}

fn route_for(kind: &Kind, home: &Path, claude: &Path) -> Route {
    let a = Settings::load(home).account(kind);
    if !a.on {
        return Route::Off;
    }
    if read_key(home, kind).is_none() {
        return Route::NoKey;
    }
    if a.budget - used(kind, &a, home, claude, now_secs()) <= RESERVE { Route::Spent } else { Route::Api }
}

/// What a Claude in a terminal of its own runs on.
#[cfg(windows)]
pub fn route(home: &Path) -> Route {
    route_for(kinds::claude(), home, &claude_home())
}

/// Puts the key into `cmd` when credits are on and left; with credits on but unusable, an `ANTHROPIC_API_KEY` that
/// happens to be in the environment is dropped so nothing bills the Console by accident.
pub fn apply(cmd: &mut Command, home: &Path) -> Route {
    apply_in(cmd, home, &claude_home())
}

fn apply_in(cmd: &mut Command, home: &Path, claude: &Path) -> Route {
    let kind = kinds::claude();
    let route = route_for(kind, home, claude);
    match (route, read_key(home, kind)) {
        (Route::Api, Some(key)) => {
            cmd.env(kind.env, key).env_remove(AUTH_TOKEN);
        }
        (Route::NoKey | Route::Spent, _) => {
            cmd.env_remove(kind.env);
        }
        _ => {}
    }
    route
}

/// The same for a Codex run: the Codex home of Wisply holds the key, so `CODEX_HOME` points there while the credit
/// lasts. The ChatGPT login in `~/.codex` stays as it is and takes over otherwise.
pub fn apply_codex(cmd: &mut Command, home: &Path) -> Route {
    let kind = kinds::openai();
    let mut route = route_for(kind, home, Path::new(""));
    if route == Route::Api && !codex::ready(home) {
        let stored = read_key(home, kind).map(|key| codex::login(home, &key).is_ok());
        if stored != Some(true) {
            route = Route::NoKey;
        }
    }
    if route == Route::Api {
        cmd.env("CODEX_HOME", codex::dir(home));
    }
    route
}

/// Dollars left of a credit that is in use right now, none when it is off, has no key or is used up.
fn left(kind: &Kind, home: &Path, claude: &Path, at: i64) -> Option<f64> {
    let a = Settings::load(home).account(kind);
    if !a.on || read_key(home, kind).is_none() {
        return None;
    }
    let rest = a.budget - used(kind, &a, home, claude, at);
    (rest > RESERVE).then_some(rest)
}

/// The credit that is left, for the status line: `credit Claude $187 Codex $18`. Nothing while no credit is in use.
/// It answers at once with the last figures; older than a minute and a half, they are counted again beside it when
/// `inside` the daemon. Every change of the settings drops them.
pub fn summary(home: &Path, german: bool, inside: bool) -> Option<String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    let (text, fresh) = kept(home, now_secs());
    if !fresh && inside && !BUSY.swap(true, Ordering::AcqRel) {
        let home = home.to_path_buf();
        let started = thread::Builder::new().name("credits".into()).spawn(move || {
            count(&home, &claude_home(), now_secs());
            BUSY.store(false, Ordering::Release);
        });
        if started.is_err() {
            BUSY.store(false, Ordering::Release);
        }
    }
    said(&text, german)
}

/// Notes what Claude Code told the status line about the weekly plan limit.
pub fn note_plan(home: &Path, input: &serde_json::Value) {
    plan::note(home, input);
}

fn said(text: &str, german: bool) -> Option<String> {
    (!text.is_empty()).then(|| format!("{} {text}", if german { "Guthaben" } else { "credit" }))
}

/// The last figures and whether they are still fresh.
fn kept(home: &Path, at: i64) -> (String, bool) {
    let Some(v) =
        fs::read_to_string(home.join(LINE_CACHE)).ok().and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
    else {
        return (String::new(), false);
    };
    let fresh = v["t"].as_i64().is_some_and(|t| (0..=LINE_CACHE_S).contains(&(at - t)));
    (v["text"].as_str().unwrap_or("").to_string(), fresh)
}

fn count(home: &Path, claude: &Path, at: i64) {
    let text = KINDS
        .iter()
        .filter_map(|k| left(k, home, claude, at).map(|rest| format!("{} ${rest:.0}", k.label)))
        .collect::<Vec<_>>()
        .join(" ");
    let _ = fs::write(home.join(LINE_CACHE), serde_json::json!({"t": at, "text": text}).to_string());
}

/// `apply` for `claude --bg`. Claude Code runs a background session on the login of its own service and ignores a key in
/// the environment or in `--settings` (measured 2026-12-13: `credential` is `login`), so no key goes in and the answer
/// says where it really runs: the key of the environment is still dropped, nothing may bill the Console by accident.
pub fn apply_background(cmd: &mut Command, home: &Path) -> Route {
    apply_background_in(cmd, home, &claude_home())
}

fn apply_background_in(cmd: &mut Command, home: &Path, claude: &Path) -> Route {
    let route = route_for(kinds::claude(), home, claude);
    if route != Route::Off {
        cmd.env_remove(kinds::claude().env);
    }
    route
}

/// What a started `claude --bg` says about where it runs.
pub fn note_background(route: Route) -> &'static str {
    match route {
        Route::Off => "",
        Route::Api => {
            ", on your plan (Claude runs background sessions on the login, the API credit is for runs without --bg)"
        }
        other => note(other),
    }
}

/// What a started run says about where it runs, for the line `wisply claude` prints.
pub fn note(route: Route) -> &'static str {
    match route {
        Route::Off => "",
        Route::NoKey => ", credits are on but no key is stored: it runs on your plan",
        Route::Spent => ", the API credit is used up or has no budget: it runs on your plan",
        Route::Api => ", on the API credit",
    }
}

/// `apply` for the places that have no daemon home at hand.
pub fn apply_here(cmd: &mut Command) -> Route {
    apply(cmd, &home())
}

pub fn apply_codex_here(cmd: &mut Command) -> Route {
    apply_codex(cmd, &home())
}

/// The key of a provider's credit for one of Wisply's own AI jobs, or none when credits are off, used up or not set up
/// for it. `env` is the name the job looks for, such as `GEMINI_API_KEY`.
pub fn job_key(env: &str) -> Option<String> {
    job_key_in(&home(), env)
}

fn job_key_in(home: &Path, env: &str) -> Option<String> {
    let kind = kinds::by_env(env).filter(|k| k.id != "claude")?;
    if route_for(kind, home, Path::new("")) == Route::Api { read_key(home, kind) } else { None }
}

/// Counts one answer of an AI job against the credit, when the credit's key was the one that paid for it.
pub fn meter(key: Option<&str>, url: &str, input: u64, output: u64) {
    meter_in(&home(), key, url, input, output);
}

fn meter_in(home: &Path, key: Option<&str>, url: &str, input: u64, output: u64) {
    let (Some(key), Some(kind)) = (key, kinds::by_url(url).filter(|k| k.id != "claude")) else { return };
    if read_key(home, kind).as_deref() != Some(key) {
        return;
    }
    let a = Settings::load(home).account(kind);
    if !a.on {
        return;
    }
    let (price_in, price_out) = prices(kind, &a);
    let usd = (input as f64 * price_in + output as f64 * price_out) / MILLION;
    jobs::record(home, &iso(now_secs()), kind.id, usd);
}

mod cli;
#[cfg(test)]
mod tests;

pub use cli::run;
