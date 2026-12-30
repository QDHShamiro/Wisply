mod cache;
mod check;
mod helpers;
mod memory;
mod model;
mod plan;
mod report;
mod scan;
mod spent;
mod state;
mod tools;
mod tune;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;

use serde_json::{Map, Value};

pub(crate) use self::check::too_long;
pub(crate) use self::memory::MEMORY;
use self::plan::{Facts, Group};
use self::scan::{DAY, Session, WINDOW_DAYS};
use self::state::{Change, State};
use crate::daemon::ctx;
use crate::daemon::doctor::ai::Env;
use crate::setup::claude_env;

const LEAN: &str = "lean";
const TEXTS: &str = "texts";
const ALL: &str = "all";
const SETTINGS: [&str; 8] =
    [plan::SKILLS, plan::CONNECTORS, tools::TOOLS, helpers::HELPERS, MEMORY, tune::EFFORT, tune::COMPACT, tune::CACHE];
const IDLE: [&str; 5] = [plan::SKILLS, plan::CONNECTORS, tools::TOOLS, helpers::HELPERS, MEMORY];
pub(crate) const IDLE_ALL: &str = "idle";
pub(crate) const TUNED: [&str; 3] = [tune::EFFORT, tune::COMPACT, tune::CACHE];
const WEEK: u64 = 7 * DAY;
const MAX_NAMES: usize = 12;
const USAGE: &str = "usage: wisply lean [status] | apply <skills|connectors|tools|helpers|memory|effort|compact|cache|texts|all>... | undo [group...|all] | spent [days] | report | check | measure";
const BACK: &str =
    "undo all: wisply lean undo   undo one group: wisply lean undo <group>   after a week: wisply lean report";

type Done = Result<(Vec<String>, bool), String>;

pub fn short(n: u64) -> String {
    if n < 1_000 {
        return n.to_string();
    }
    if n < 9_950 {
        return format!("{:.1}k", n as f64 / 1_000.0);
    }
    if n < 999_500 {
        return format!("{:.0}k", n as f64 / 1_000.0);
    }
    format!("{:.1}M", n as f64 / 1_000_000.0)
}

pub fn pct(x: f64) -> String {
    if x.abs() < 9.95 { format!("{x:.1} %") } else { format!("{x:.0} %") }
}

pub fn names(list: &[&str]) -> String {
    let shown = list.iter().take(MAX_NAMES).copied().collect::<Vec<_>>().join(", ");
    if list.len() > MAX_NAMES { format!("{shown}, ... ({} more)", list.len() - MAX_NAMES) } else { shown }
}

/// How often each skill and slash command ran in Claude Code in the last `days` days.
pub(crate) fn skill_uses(home: &Path, days: u64) -> BTreeMap<String, u64> {
    let claude = Env::detect().claude;
    let cache = home.join("skills").join(".usage");
    let mut uses = BTreeMap::new();
    for session in scan::scan_days(&claude, Some(&cache), ctx::now() as u64, days) {
        for (name, n) in session.skills_used {
            *uses.entry(name).or_default() += n;
        }
    }
    uses
}

struct Seen {
    env: Env,
    file: PathBuf,
    settings: Map<String, Value>,
    sessions: Vec<Session>,
    now: u64,
    spare_memory: bool,
}

impl Seen {
    fn look(home: &Path) -> Result<Self, String> {
        Seen::of(Env::detect(), home)
    }

    fn of(env: Env, home: &Path) -> Result<Self, String> {
        let file = env.claude.join("settings.json");
        let settings = claude_env::load(&file)?;
        let now = ctx::now() as u64;
        let sessions = scan::scan(&env.claude, Some(&state::dir(home)), now);
        let spare_memory = memory::spare(&env, home);
        Ok(Seen { env, file, settings, sessions, now, spare_memory })
    }

    fn facts(&self) -> Facts<'_> {
        Facts {
            sessions: &self.sessions,
            settings: &self.settings,
            now: self.now,
            total: model::measured(&self.sessions),
            enough: plan::enough(&self.sessions, self.now),
            spare_memory: self.spare_memory,
        }
    }
}

fn groups(f: &Facts) -> Vec<Group> {
    vec![
        plan::skills(f),
        plan::connectors(f),
        tools::tools(f),
        helpers::helpers(f),
        memory::memory(f),
        tune::effort(f),
        tune::compact(f),
        tune::cache(f),
    ]
}

fn header(f: &Facts) -> String {
    let reqs: usize = f.sessions.iter().map(|s| s.reqs.len()).sum();
    let mut line = format!("lean: {WINDOW_DAYS} days, {} sessions, {reqs} requests", f.sessions.len());
    let usd = model::usd(&f.total);
    if usd >= 1.0 {
        line.push_str(&format!(", about ${usd:.0} at API list prices"));
    }
    if model::unpriced(&f.total) {
        line.push_str(" (models without a list price are not in the dollars)");
    }
    line
}

fn block(out: &mut Vec<String>, name: &str, lines: &[String], hint: Option<String>) {
    out.push(String::new());
    out.push(name.to_string());
    out.extend(lines.iter().map(|l| format!("  {l}")));
    out.extend(hint.map(|h| format!("  -> {h}")));
}

fn applied(state: &State) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for one in &state.applied {
        *counts.entry(one.group.as_str()).or_default() += 1;
    }
    if state.texts.is_some() {
        counts.insert(TEXTS, 1);
    }
    let list: Vec<String> = counts.iter().map(|(group, n)| format!("{group} {n}")).collect();
    (!list.is_empty()).then(|| format!("applied by lean: {}", list.join(", ")))
}

fn status(seen: &Seen, state: &State) -> Vec<String> {
    if seen.sessions.is_empty() {
        let place = seen.env.claude.join("projects");
        return vec![format!("lean: no Claude Code session in the last {WINDOW_DAYS} days under {}", place.display())];
    }
    let f = seen.facts();
    let (mut out, mut open) = (vec![header(&f)], Vec::new());
    for group in groups(&f) {
        let count = group.changes.len();
        let hint = (count > 0).then(|| format!("wisply lean apply {}   (settings to change: {count})", group.name));
        open.extend(hint.is_some().then_some(group.name));
        block(&mut out, group.name, &group.lines, hint);
    }
    let long = check::failing(&check::findings(&seen.env, &seen.sessions, &seen.settings));
    let texts = if long == 0 {
        "CLAUDE.md, MEMORY.md and your own skills are short enough".to_string()
    } else {
        format!("texts that are too long: {long}")
    };
    block(&mut out, TEXTS, &[texts], (long > 0).then(|| "wisply lean check".to_string()));
    out.push(String::new());
    out.push(if open.is_empty() {
        "groups with a setting to change: none".to_string()
    } else {
        format!("groups with a setting to change: {}", open.join(", "))
    });
    out.extend(applied(state));
    out.push(BACK.to_string());
    out
}

/// What was measured about one group, and the command that changes it when there is something to gain.
pub(crate) struct Advice {
    pub about: &'static str,
    pub text: String,
    pub fix: String,
}

/// One group of `wisply lean` as the setup check reads it.
pub(crate) struct Open {
    pub group: &'static str,
    pub lines: Vec<String>,
    /// How many settings it would change.
    pub changes: usize,
    /// Why the first of them is worth it.
    pub why: Option<String>,
    /// It only takes out what nobody used, so nobody has to be asked.
    pub idle: bool,
    /// Nobody chose this setting, so Wisply may set it by itself. It can be taken back.
    pub free: bool,
}

/// All groups, and the texts that are too long. With too few Claude Code sessions there are no texts, and the only group
/// is the window for long chats while nothing sets it.
pub(crate) fn open(home: &Path) -> Result<(Vec<Open>, Option<Vec<String>>), String> {
    let seen = Seen::look(home)?;
    // Without Claude Code there is nothing to set, and no folder may appear for it.
    Ok(if seen.env.claude.is_dir() { opened(home, &seen) } else { (Vec::new(), None) })
}

fn opened(home: &Path, seen: &Seen) -> (Vec<Open>, Option<Vec<String>>) {
    let facts = seen.facts();
    let state = State::load(home);
    // What the user took back with `lean undo` is wanted that way.
    let left = |g: &Group| if state.declined.iter().any(|d| d == g.name) { 0 } else { g.changes.len() };
    let free = !tune::window_is_theirs(&facts, &state.applied);
    let of = |g: Group| Open {
        group: g.name,
        idle: IDLE.contains(&g.name),
        free: g.name == tune::COMPACT && free,
        changes: left(&g),
        why: g.changes.into_iter().next().map(|c| c.why),
        lines: g.lines,
    };
    if !facts.enough {
        return (Some(of(tune::compact(&facts))).filter(|g| g.changes > 0).into_iter().collect(), None);
    }
    let long = check::findings(&seen.env, &seen.sessions, &seen.settings).into_iter().filter(|f| !f.ok);
    (groups(&facts).into_iter().map(of).collect(), Some(long.map(|f| f.text).collect()))
}

/// The findings of `wisply lean` for `wisply doctor ai`, so both name the same numbers.
pub(crate) fn advice(env: Env, home: &Path) -> Vec<Advice> {
    let seen = match Seen::of(env, home) {
        Ok(seen) if !seen.sessions.is_empty() => seen,
        Ok(_) => {
            let text = format!("no Claude Code session in the last {WINDOW_DAYS} days to measure");
            return vec![Advice { about: LEAN, text, fix: String::new() }];
        }
        Err(e) => return vec![Advice { about: LEAN, text: e, fix: "repair ~/.claude/settings.json".to_string() }],
    };
    let of_group = |g: Group| {
        let fix = format!("wisply lean apply {0} (back: wisply lean undo {0})", g.name);
        let fix = if g.changes.is_empty() { String::new() } else { fix };
        Advice { about: g.name, text: g.lines.join("; "), fix }
    };
    let found = check::findings(&seen.env, &seen.sessions, &seen.settings);
    let mut long: Vec<&str> =
        found.iter().filter(|one| !one.ok).filter_map(|one| one.text.split(": ").next()).collect();
    // A skill has two texts, its page and its description.
    long.sort_unstable();
    long.dedup();
    let texts = (!long.is_empty()).then(|| Advice {
        about: TEXTS,
        text: format!("{} texts are longer than they need to be: {}", long.len(), names(&long)),
        fix: "wisply lean check says what each one costs".to_string(),
    });
    groups(&seen.facts()).into_iter().map(of_group).chain(texts).collect()
}

fn unknown(command: &str, wanted: &[String]) -> Option<String> {
    let fits = |w: &str| SETTINGS.contains(&w) || w == TEXTS || w == ALL;
    let bad = wanted.iter().find(|w| !fits(w));
    bad.map(|w| format!("lean: no group {w}\n{USAGE}"))
        .or_else(|| (command == "apply" && wanted.is_empty()).then(|| format!("lean: apply needs a group\n{USAGE}")))
}

fn save_texts(home: &Path, seen: &Seen, state: &mut State) -> Result<Vec<String>, String> {
    let found = check::findings(&seen.env, &seen.sessions, &seen.settings);
    if check::failing(&found) == 0 {
        return Ok(vec!["no text is too long, nothing to rewrite".to_string()]);
    }
    let (dir, count) = check::snapshot(home, &found, seen.now)?;
    let mut out = vec![format!("saved before the rewrite: {count} in {}", dir.display())];
    if let Some((_, earlier)) = state.texts.replace((seen.now, dir.to_string_lossy().into_owned())) {
        out.push(format!("the earlier copies stay in {earlier}"));
    }
    out.push("shorten them now, then: wisply lean check   back: wisply lean undo texts".to_string());
    Ok(out)
}

fn apply(home: &Path, seen: &Seen, wanted: &[String]) -> Result<Vec<String>, String> {
    if let Some(bad) = unknown("apply", wanted) {
        return Err(bad);
    }
    let picked = |name: &str| wanted.iter().any(|w| w == name || (w == ALL && name != TEXTS));
    let f = seen.facts();
    let changes: Vec<Change> = groups(&f).into_iter().filter(|g| picked(g.name)).flat_map(|g| g.changes).collect();
    let mut state = State::load(home);
    let fresh = !state.touched();
    state.declined.retain(|g| !picked(g));
    let mut out = state::apply(&seen.file, &changes, &mut state, seen.now)?;
    let wrote = !out.is_empty();
    if !wrote && SETTINGS.iter().any(|g| picked(g)) {
        out.push("nothing to change in the picked groups".to_string());
    }
    if picked(TEXTS) {
        out.extend(save_texts(home, seen, &mut state)?);
    }
    if !state.touched() {
        return Ok(out);
    }
    if fresh {
        state.baseline = report::baseline(&seen.sessions, seen.now);
        state.next_measure_at = seen.now + WEEK;
    }
    state.save(home)?;
    if wrote {
        out.push(format!("new sessions use it   {BACK}"));
    }
    Ok(out)
}

/// How many idle skills, connectors, tools and helpers setup took out of every request, by group. Nothing that was used in the
/// last 14 days is touched; the effort stays the user's choice.
pub(crate) fn save_idle(home: &Path) -> Result<Vec<(&'static str, usize)>, String> {
    save(home, false)
}

/// As `save_idle`, and with `all` also effort, compact size and cache, when the user said so.
pub(crate) fn save(home: &Path, all: bool) -> Result<Vec<(&'static str, usize)>, String> {
    save_groups(home, &Seen::look(home)?, if all { &SETTINGS } else { &IDLE })
}

fn save_groups(home: &Path, seen: &Seen, groups: &[&'static str]) -> Result<Vec<(&'static str, usize)>, String> {
    if seen.sessions.is_empty() {
        return Ok(Vec::new());
    }
    let count = |state: &State, group: &str| state.applied.iter().filter(|a| a.group == group).count();
    let before = State::load(home);
    let wanted: Vec<String> =
        groups.iter().filter(|g| !before.declined.iter().any(|d| d == *g)).map(|g| (*g).to_string()).collect();
    if wanted.is_empty() {
        return Ok(Vec::new());
    }
    apply(home, seen, &wanted)?;
    let after = State::load(home);
    Ok(groups
        .iter()
        .map(|&group| (group, count(&after, group).saturating_sub(count(&before, group))))
        .filter(|(_, n)| *n > 0)
        .collect())
}

/// Applies one group after the user's yes; without a gain left it says so.
pub(crate) fn apply_group(home: &Path, group: &str) -> Result<Vec<String>, String> {
    apply(home, &Seen::look(home)?, &[group.to_string()])
}

/// Takes one group back, or with `idle` everything `save_idle` took out.
pub(crate) fn undo_group(home: &Path, group: &str) -> Result<Vec<String>, String> {
    let one = [group.to_string()];
    let groups = if group == IDLE_ALL { IDLE.map(str::to_string).to_vec() } else { one.to_vec() };
    undo(home, &groups)
}

/// What lean remembers for its undo; setup copies it with the settings it belongs to.
pub(crate) fn state_file(home: &Path) -> PathBuf {
    state::file(home)
}

fn undo(home: &Path, wanted: &[String]) -> Result<Vec<String>, String> {
    if let Some(bad) = unknown("undo", wanted) {
        return Err(bad);
    }
    let mut state = State::load(home);
    let everything = wanted.is_empty() || wanted.iter().any(|w| w == ALL);
    let settings: Vec<String> = wanted.iter().filter(|w| !everything && *w != TEXTS).cloned().collect();
    let mut out = Vec::new();
    if everything || !settings.is_empty() {
        let back: Vec<String> = state.applied.iter().map(|a| a.group.clone()).collect();
        let back = back.into_iter().filter(|g| everything || settings.contains(g));
        for group in back.collect::<BTreeSet<_>>() {
            if !state.declined.contains(&group) {
                state.declined.push(group);
            }
        }
        out.extend(state::undo(&mut state, &settings)?);
        state.save(home)?;
    }
    let texts = if everything || wanted.iter().any(|w| w == TEXTS) { state.texts.take() } else { None };
    if let Some((_, dir)) = texts {
        out.extend(check::restore(Path::new(&dir))?);
    }
    if out.is_empty() {
        return Ok(vec!["nothing to undo".to_string()]);
    }
    if state.applied.is_empty() && state.texts.is_none() {
        state = State { declined: state.declined, ..State::default() };
    }
    state.save(home)?;
    Ok(out)
}

fn checked(seen: &Seen) -> (Vec<String>, bool) {
    let found = check::findings(&seen.env, &seen.sessions, &seen.settings);
    let long = check::failing(&found);
    let mut out: Vec<String> =
        found.iter().map(|f| format!("{} {}", if f.ok { "ok  " } else { "FAIL" }, f.text)).collect();
    out.push(if long == 0 {
        "lean check: pass".to_string()
    } else {
        format!("lean check: {long} too long -> wisply lean apply texts saves them, then shorten them and check again")
    });
    (out, long == 0)
}

fn measure(home: &Path, seen: &Seen) -> Result<String, String> {
    let found: usize = groups(&seen.facts()).iter().map(|g| g.changes.len()).sum();
    let mut state = State::load(home);
    let mut parts = Vec::new();
    if found > 0 {
        parts.push(format!("new savings found ({found}), run `wisply lean`"));
    }
    parts.extend(report::headline(&seen.sessions, &state.baseline));
    state.line = if parts.is_empty() { String::new() } else { format!("Wisply lean: {}", parts.join("; ")) };
    state.line_shown = false;
    state.next_measure_at = seen.now + WEEK;
    state.save(home)?;
    Ok(if state.line.is_empty() { "lean measure: nothing new".to_string() } else { state.line })
}

fn due(home: &Path, now: u64) -> (bool, Option<String>) {
    let mut state = State::load(home);
    if !state.touched() {
        return (false, None);
    }
    let again = now >= state.next_measure_at;
    let line = (!state.line.is_empty() && !state.line_shown).then(|| state.line.clone());
    if !again && line.is_none() {
        return (false, None);
    }
    if again {
        state.next_measure_at = now + WEEK;
    }
    state.line_shown |= line.is_some();
    if state.save(home).is_err() {
        return (false, None);
    }
    (again, line)
}

pub fn start_line(home: &Path) -> Option<String> {
    let (again, line) = due(home, ctx::now() as u64);
    if again {
        let home = home.to_path_buf();
        let _ = thread::Builder::new().name("lean".to_string()).spawn(move || {
            let _ = Seen::look(&home).and_then(|seen| measure(&home, &seen));
        });
    }
    line
}

fn with(home: &Path, command: &str, rest: &[String]) -> Done {
    let seen = Seen::look(home)?;
    Ok(match command {
        "apply" => (apply(home, &seen, rest)?, true),
        "report" => (report::lines(&seen.sessions, &State::load(home).baseline, seen.now), true),
        "check" => checked(&seen),
        "spent" => {
            let days = spent::days(rest.first()).ok_or_else(|| format!("lean: spent takes 1 to 14 days\n{USAGE}"))?;
            let whole = crate::daemon::memory::insight::left_whole(home);
            (spent::lines(&seen.sessions, days, seen.now, &whole), true)
        }
        "measure" => (vec![measure(home, &seen)?], true),
        _ => (status(&seen, &State::load(home)), true),
    })
}

fn route(home: &Path, args: &[String]) -> Done {
    let command = args.first().map_or("status", String::as_str);
    let rest = args.get(1..).unwrap_or_default();
    if let Some(bad) = unknown(command, rest).filter(|_| matches!(command, "apply" | "undo")) {
        return Err(bad);
    }
    match command {
        "undo" => undo(home, rest).map(|lines| (lines, true)),
        "status" | "apply" | "spent" | "report" | "check" | "measure" => with(home, command, rest),
        _ => Err(format!("lean: no command {command}\n{USAGE}")),
    }
}

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    match route(home, args) {
        Ok((lines, pass)) => {
            println!("{}", lines.join("\n"));
            if pass { ExitCode::SUCCESS } else { ExitCode::FAILURE }
        }
        Err(why) => {
            eprintln!("{why}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::check::tests::scratch;
    use super::plan::tests::{NOW, busy};
    use super::*;

    fn seen(tag: &str, settings: &str) -> (PathBuf, Seen) {
        let (root, env) = scratch(tag);
        let file = env.claude.join("settings.json");
        fs::write(&file, settings).unwrap();
        let settings = claude_env::load(&file).unwrap();
        let sessions = busy("git-flow", "plugin_wisply_wisply");
        (root, Seen { env, file, settings, sessions, now: NOW, spare_memory: false })
    }

    fn reread(seen: Seen) -> Seen {
        Seen { settings: claude_env::load(&seen.file).unwrap(), ..seen }
    }

    fn words(list: &[&str]) -> Vec<String> {
        list.iter().map(|w| (*w).to_string()).collect()
    }

    #[test]
    fn numbers_and_lists_stay_short() {
        let sizes = [889, 4_614, 9_960, 28_300, 999_700, 1_240_000].map(short);
        assert_eq!(sizes, ["889", "4.6k", "10k", "28k", "1.0M", "1.2M"]);
        assert_eq!([pct(0.42), pct(9.96), pct(12.4)], ["0.4 %", "10 %", "12 %"]);
        let many: Vec<String> = (0..14).map(|i| format!("s{i}")).collect();
        let list: Vec<&str> = many.iter().map(String::as_str).collect();
        assert!(names(&list).ends_with("s11, ... (2 more)"), "{}", names(&list));
        assert_eq!(names(&list[..2]), "s0, s1");
    }

    #[test]
    fn apply_takes_only_the_picked_group_and_undo_restores_the_file() {
        let original = "{\n  \"env\": {\n    \"KEEP\": \"1\"\n  }\n}\n";
        let (root, seen) = seen("apply", original);
        let home = root.join("home");
        let shown = status(&seen, &State::default());
        assert!(shown[0].starts_with("lean: 14 days, 12 sessions, 24 requests, about $"), "{}", shown[0]);
        assert!(shown.contains(&"  -> wisply lean apply skills   (settings to change: 2)".to_string()), "{shown:?}");
        assert!(route(&home, &words(&["apply"])).unwrap_err().starts_with("lean: apply needs a group"));
        assert!(route(&home, &words(&["apply", "everything"])).unwrap_err().starts_with("lean: no group everything"));
        assert!(route(&home, &words(&["undo", "most"])).unwrap_err().starts_with("lean: no group most"));
        assert!(route(&home, &words(&["shrink"])).unwrap_err().starts_with("lean: no command shrink"));
        let out = apply(&home, &seen, &words(&["skills"])).unwrap();
        assert_eq!(out[0], "set skillOverrides.old = \"name-only\" (idle for 14 days, stays callable)");
        assert_eq!(out.len(), 3);
        let state = State::load(&home);
        assert_eq!((state.applied.len(), state.next_measure_at, state.baseline.is_null()), (2, NOW + WEEK, false));
        let seen = reread(seen);
        assert_eq!(apply(&home, &seen, &words(&["skills"])).unwrap(), ["nothing to change in the picked groups"]);
        let all = apply(&home, &seen, &words(&["all"])).unwrap();
        assert_eq!(all[0], "set disableClaudeAiConnectors = true (no claude.ai connector used for 14 days)");
        let seen = reread(seen);
        let shown = status(&seen, &State::load(&home));
        assert!(shown.contains(&"applied by lean: cache 1, connectors 1, skills 2".to_string()), "{shown:?}");
        assert_eq!(undo(&home, &words(&["connectors"])).unwrap(), ["removed disableClaudeAiConnectors"]);
        assert!(State::load(&home).touched());
        assert_eq!(undo(&home, &words(&["all"])).unwrap().len(), 3);
        assert_eq!(fs::read_to_string(root.join("claude").join("settings.json")).unwrap(), original);
        let left = State::load(&home);
        assert!(!left.touched());
        assert_eq!(left.declined, ["connectors", "cache", "skills"], "what was taken back is not done again by itself");
        assert_eq!(undo(&home, &[]).unwrap(), ["nothing to undo"]);
        assert!(save_groups(&home, &reread(seen), &IDLE).unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn setup_takes_out_what_is_idle_and_counts_it_once() {
        let (root, seen) = seen("idle", "{}");
        let home = root.join("home");
        assert_eq!(save_groups(&home, &seen, &IDLE).unwrap(), [(plan::SKILLS, 2), (plan::CONNECTORS, 1)]);
        let seen = reread(seen);
        assert!(seen.settings.get("effortLevel").is_none() && seen.settings.get("env").is_none());
        assert!(save_groups(&home, &seen, &IDLE).unwrap().is_empty());
        let empty = Seen { sessions: Vec::new(), ..seen };
        assert!(save_groups(&home, &empty, &IDLE).unwrap().is_empty());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_user_gets_a_window_by_itself_and_what_they_take_back_stays_away() {
        let (root, seen) = seen("start", "{}");
        let (home, seen) = (root.join("home"), Seen { sessions: Vec::new(), ..seen });
        let (open, texts) = opened(&home, &seen);
        assert_eq!((open.len(), open[0].group, open[0].changes, open[0].free), (1, tune::COMPACT, 1, true));
        assert!(texts.is_none(), "too few chats to judge the texts");
        apply(&home, &seen, &words(&["compact"])).unwrap();
        let seen = reread(seen);
        assert_eq!(seen.settings["autoCompactWindow"], 250_000);
        assert!(opened(&home, &seen).0.is_empty());
        assert_eq!(undo(&home, &words(&["compact"])).unwrap(), ["removed autoCompactWindow"]);
        assert!(opened(&home, &reread(seen)).0.is_empty(), "taken back, so it is wanted that way");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn long_texts_are_saved_before_a_rewrite_and_come_back_on_undo() {
        let (root, seen) = seen("flow", "{}");
        let home = root.join("home");
        assert_eq!(apply(&home, &seen, &words(&["texts"])).unwrap(), ["no text is too long, nothing to rewrite"]);
        assert!(!State::load(&home).touched());
        let file = seen.env.claude.join("CLAUDE.md");
        fs::write(&file, "x".repeat(9_200)).unwrap();
        let (lines, pass) = checked(&seen);
        assert!(!pass && lines[0].starts_with("FAIL CLAUDE.md (user): 2.3k tokens"), "{lines:?}");
        assert!(status(&seen, &State::default()).contains(&"  texts that are too long: 1".to_string()));
        let out = apply(&home, &seen, &words(&["texts"])).unwrap();
        assert!(out[0].starts_with("saved before the rewrite: 1 in "), "{out:?}");
        fs::write(&file, "short").unwrap();
        assert_eq!(checked(&seen).0.last().unwrap(), "lean check: pass");
        assert!(undo(&home, &words(&["texts"])).unwrap()[0].starts_with("put back "));
        assert_eq!(fs::read_to_string(&file).unwrap().len(), 9_200);
        assert_eq!(State::load(&home), State::default());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn the_weekly_line_needs_an_apply_and_shows_once() {
        let (root, seen) = seen("weekly", "{}");
        let home = root.join("home");
        assert_eq!(due(&home, NOW + WEEK), (false, None));
        apply(&home, &seen, &words(&["skills"])).unwrap();
        assert_eq!(due(&home, NOW + DAY), (false, None));
        assert_eq!(due(&home, NOW + WEEK), (true, None));
        assert_eq!(due(&home, NOW + WEEK + 1), (false, None));
        let seen = Seen { now: NOW + WEEK + 1, ..reread(seen) };
        let line = measure(&home, &seen).unwrap();
        assert_eq!(line, "Wisply lean: new savings found (2), run `wisply lean`");
        assert_eq!(due(&home, NOW + WEEK + 2), (false, Some(line)));
        assert_eq!(due(&home, NOW + WEEK + 3), (false, None));
        assert_eq!(State::load(&home).next_measure_at, NOW + 2 * WEEK + 1);
        let _ = fs::remove_dir_all(root);
    }
}
