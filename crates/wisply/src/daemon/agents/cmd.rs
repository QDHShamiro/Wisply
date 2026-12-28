use std::collections::BTreeMap;
use std::path::Path;
use std::time::Instant;

use serde_json::{Value, json};
use wisply_core::{Call, Fail, ago, local_parts};

use super::board::{now, safe_id, snapshot, sure_rows, tail, trouble};
use super::book;
use super::events::{KINDS, emit};
use super::extra;
use super::jobs;
use super::live;
use super::model::{Row, Status};
use super::qr;
use super::server;
use crate::daemon::config;

pub const MOBILE_USAGE: &str =
    "mobile pair [--name handy] [--web] | list | revoke <name> | status | on | off | relay <https://host> | relay off";
const REMOTE_USAGE: &str = "remote [session] [--json]";
pub const NOTIFY_USAGE: &str = "notify event <done|waiting|ci_red|ci_green|limit|resumed|disk|bug> <title> [text]";
const SHOWN: usize = 20;
const NAME_SHOWN: usize = 28;
const OLD_WAIT_S: i64 = 86_400;
const NO_FOLDER: &str = "no folder";
const KEPT: &str = "a stopped session keeps its talk: claude attach <id> brings it back. After 7 quiet days one ends by itself, an agent a day after its answer, unless it is pinned (wisply config agents_end_days, 0 = never)";
const TIDY_ASK: &str = "Nothing stopped. Do not run these lines yourself: ask the user once per folder whether the whole group stops or stays (up to 4 folders in one question), then run only the line they chose";

fn short_count(n: i64) -> String {
    match n {
        1_000_000.. => format!("{:.1}M", n as f64 / 1_000_000.0),
        1_000.. => format!("{:.1}k", n as f64 / 1_000.0),
        _ => n.to_string(),
    }
}

fn clock(at: i64) -> String {
    let [_, _, _, h, m, _] = local_parts(at as f64);
    format!("{h:02}:{m:02}")
}

pub fn summary(rows: &[Row]) -> String {
    let count = |s: Status| rows.iter().filter(|r| r.status == s).count();
    let mut bits: Vec<String> = [Status::Running, Status::Waiting, Status::Limit, Status::Error]
        .into_iter()
        .filter(|s| count(*s) > 0)
        .map(|s| format!("{} {}", count(s), s.word()))
        .collect();
    if let Some(at) = rows.iter().filter(|r| r.status == Status::Limit).filter_map(|r| r.reset_at).max() {
        bits.push(format!("back after {}", clock(at)));
    }
    bits.push(format!("{} done", count(Status::Done)));
    format!("agents: {}", bits.join(", "))
}

pub fn line(r: &Row, at: i64) -> String {
    let name: String = if r.name.is_empty() { r.dir_short.clone() } else { r.name.clone() };
    let name: String = name.chars().take(NAME_SHOWN).collect();
    let age = ago(u64::try_from((at - r.since).max(0)).unwrap_or(0));
    let said = if r.last_line.is_empty() { String::new() } else { format!(" | {}", r.last_line) };
    format!(
        "{} {} {age} {name} [{}] {} ${:.2}{said}",
        r.id,
        r.status.word(),
        r.dir_short,
        short_count(r.tokens),
        r.cost
    )
}

fn find(rows: &[Row], id: Option<&str>) -> Result<Row, Fail> {
    let id = id.ok_or_else(|| Fail::hint("agent id needed", "wisply agents"))?;
    rows.iter().find(|r| r.id == id).cloned().ok_or_else(|| Fail::hint(format!("no agent '{id}'"), "wisply agents"))
}

/// Waiting sessions older than a day, by folder, biggest group first; each group gets one stop line.
pub fn tidy(rows: &[Row], at: i64) -> String {
    let old: Vec<&Row> = rows.iter().filter(|r| r.status == Status::Waiting && at - r.since >= OLD_WAIT_S).collect();
    if old.is_empty() {
        let waiting = rows.iter().filter(|r| r.status == Status::Waiting).count();
        return format!("no session has waited longer than a day ({waiting} waiting)");
    }
    let mut groups: BTreeMap<&str, Vec<&Row>> = BTreeMap::new();
    for r in &old {
        groups.entry(if r.dir_short.is_empty() { NO_FOLDER } else { r.dir_short.as_str() }).or_default().push(r);
    }
    let mut order: Vec<(&str, Vec<&Row>)> = groups.into_iter().collect();
    order.sort_by(|a, b| b.1.len().cmp(&a.1.len()).then_with(|| a.0.cmp(b.0)));
    let folders = if order.len() == 1 { "1 folder".to_string() } else { format!("{} folders", order.len()) };
    let mut out = vec![format!("{} sessions waited longer than a day, in {folders}. {TIDY_ASK}:", old.len())];
    for (folder, group) in order {
        out.push(format!("{folder} ({}):", group.len()));
        out.extend(group.iter().map(|r| format!("  {}", line(r, at))));
        let ids: Vec<&str> = group.iter().filter(|r| r.background).map(|r| r.id.as_str()).collect();
        if !ids.is_empty() {
            out.push(format!("  stop: wisply agents stop {}", ids.join(",")));
        }
        let open = group.len() - ids.len();
        if open > 0 {
            out.push(format!("  {open} of them run in a terminal window: close that window to end them"));
        }
    }
    out.push(KEPT.into());
    out.join("\n")
}

/// Claude sessions from the board plus `wisply job` runs; the jobs still show when the board can't be read.
fn with_jobs(home: &Path, rows: Result<Vec<Row>, Fail>) -> Result<Vec<Row>, Fail> {
    let jobs = jobs::rows(home);
    match rows {
        Ok(mut rows) => {
            rows.extend(jobs);
            Ok(rows)
        }
        Err(_) if !jobs.is_empty() => Ok(jobs),
        Err(e) => Err(e),
    }
}

fn stop_row(home: &Path, row: &Row) -> Result<(), Fail> {
    if jobs::is_job(row) { jobs::stop(home, &row.id) } else { live::end(&row.id) }
}

pub fn stop_ids(home: &Path, ids: &[String]) -> Result<String, Fail> {
    stop_all(home, &with_jobs(home, snapshot(true))?, ids)
}

fn stop_all(home: &Path, rows: &[Row], ids: &[String]) -> Result<String, Fail> {
    let found: Vec<Row> = ids.iter().map(|id| find(rows, Some(id.as_str()))).collect::<Result<_, _>>()?;
    match found.as_slice() {
        [] => Err(Fail::hint("agent id needed", "wisply agents")),
        [one] => stop_row(home, one).map(|()| "stopped".into()),
        many => {
            let (mut done, mut failed) = (Vec::new(), Vec::new());
            for row in many {
                match stop_row(home, row) {
                    Ok(()) => done.push(row.id.as_str()),
                    Err(e) => failed.push(format!("{} ({})", row.id, e.text())),
                }
            }
            let out = format!("stopped {} of {}: {}", done.len(), many.len(), done.join(", "));
            Ok(if failed.is_empty() { out } else { format!("{out}; not stopped: {}", failed.join(", ")) })
        }
    }
}

fn act(home: &Path, c: &Call) -> Result<String, Fail> {
    if c.pos[0] == "status" {
        return Ok(server::shared(home).backend.status().to_string());
    }
    let rows = with_jobs(home, snapshot(false))?;
    let row = find(&rows, c.pos.get(1).map(String::as_str))?;
    match c.pos[0].as_str() {
        "show" if jobs::is_job(&row) => {
            let mut v = row.json();
            v["tail"] = serde_json::json!(jobs::tail(home, &row.id));
            Ok(v.to_string())
        }
        "show" => {
            let mut v = row.json();
            extra::flag(&mut v, home, &row);
            v["tail"] = serde_json::json!(tail(&row));
            extra::attach(&mut v, home, &row);
            Ok(v.to_string())
        }
        _ => Err(Fail::hint(format!("unknown agents command '{}'", c.pos[0]), "wisply agents")),
    }
}

fn old_news() -> Option<String> {
    trouble().map(|why| format!("(the sessions of Claude Code are not up to date: {why})"))
}

pub fn agents(home: &Path, c: &Call) -> Result<String, Fail> {
    if c.pos.first().is_some_and(|s| ["show", "status"].contains(&s.as_str())) {
        return act(home, c);
    }
    if c.pos.first().is_some_and(|s| s == "tidy") {
        return Ok([Some(tidy(&snapshot(true)?, now())), old_news()]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join("\n"));
    }
    let json = c.on("json");
    let rows = with_jobs(home, if json { sure_rows(true) } else { snapshot(true) })?;
    if json {
        let wired = rows.iter().map(|r| {
            let mut v = r.json();
            if !jobs::is_job(r) {
                extra::flag(&mut v, home, r);
            }
            v
        });
        return Ok(Value::Array(wired.collect()).to_string());
    }
    let at = now();
    let active = |r: &&Row| r.status != Status::Done;
    let mut shown: Vec<&Row> = rows.iter().filter(active).collect();
    let cap = if c.on("all") { usize::MAX } else { SHOWN };
    shown.extend(rows.iter().filter(|r| r.status == Status::Done).take(cap.saturating_sub(shown.len())));
    shown.truncate(cap);
    let hidden = rows.len() - shown.len();
    let mut out = vec![summary(&rows)];
    out.extend(shown.iter().map(|r| line(r, at)));
    if hidden > 0 {
        out.push(format!("(+{hidden} more: wisply agents --all)"));
    }
    out.extend(old_news());
    Ok(out.join("\n"))
}

pub fn notify(d_home: &Path, c: &Call) -> Result<String, Fail> {
    let usage = || Fail::hint("notify needs an event", format!("wisply {NOTIFY_USAGE}"));
    if c.pos.first().map(String::as_str) != Some("event") {
        return Err(usage());
    }
    let (Some(kind), Some(title)) = (c.pos.get(1), c.pos.get(2)) else { return Err(usage()) };
    let kind = kind.to_lowercase();
    if !KINDS.contains(&kind.as_str()) {
        return Err(Fail::hint(format!("unknown event kind '{kind}'"), format!("one of: {}", KINDS.join(", "))));
    }
    let body = c.pos[3..].join(" ");
    let toast = config::on(&config::load(d_home), "agents_notify");
    let e = emit(d_home, &kind, c.val("agent"), title, &body, toast);
    Ok(format!("event {} {} sent", e.seq, e.kind))
}

fn set(home: &Path, key: &str, value: &str) -> Result<(), Fail> {
    config::command(home, &[key.to_string(), value.to_string()]).map(|_| ())
}

pub fn mobile(home: &Path, c: &Call) -> Result<String, Fail> {
    let sub = c.pos.first().map_or("status", String::as_str);
    match sub {
        "pair" => pair(home, c),
        "list" => {
            let list = server::shared(home).auth.list();
            if list.is_empty() {
                return Ok("no phone paired: wisply mobile pair".into());
            }
            Ok(list.iter().map(|d| format!("{} (paired {})", d.name, stamp(d.created))).collect::<Vec<_>>().join("\n"))
        }
        "revoke" => {
            let name = c.pos[1..].join(" ");
            if name.is_empty() {
                return Err(Fail::hint("revoke needs a name", "wisply mobile list"));
            }
            if server::shared(home).auth.revoke(&name) {
                Ok(format!("{name}: token revoked, the phone is out"))
            } else {
                Err(Fail::hint(format!("no phone named '{name}'"), "wisply mobile list"))
            }
        }
        "on" => {
            set(home, "phone_api", "on")?;
            Ok(format!("phone API on: {}", server::ensure(home).map_err(Fail::new)?.join(", ")))
        }
        "off" => {
            set(home, "phone_api", "off")?;
            server::stop();
            Ok("phone API off".into())
        }
        "status" => Ok(server::describe(home)),
        // For setup: whether a phone can be paired here without anything else.
        "reach" => Ok(server::reach(home)),
        "relay" => relay_cmd(home, c),
        _ => Err(Fail::hint(format!("unknown mobile command '{sub}'"), format!("wisply {MOBILE_USAGE}"))),
    }
}

fn relay_cmd(home: &Path, c: &Call) -> Result<String, Fail> {
    let arg = c.pos.get(1).map_or("", String::as_str).trim().trim_end_matches('/');
    if arg.is_empty() {
        return Ok(server::describe(home));
    }
    if arg == "off" {
        set(home, "phone_relay", "")?;
        server::stop();
        server::start(home);
        return Ok("relay off, the phone reaches this PC only directly again".into());
    }
    if !arg.starts_with("https://") {
        return Err(Fail::hint("the relay needs an https:// address", "wisply mobile relay https://relay.example.com"));
    }
    let key = super::relay::ensure_key(home).map_err(Fail::new)?;
    set(home, "phone_relay", arg)?;
    set(home, "phone_api", "on")?;
    server::stop();
    server::ensure(home).map_err(Fail::new)?;
    Ok(format!(
        "relay {arg} on. Put this PC key as one line into /etc/wisply-relay/keys on the relay server, then pair again:
{key}
key file: {}",
        home.join("agents").join("relay.key").display()
    ))
}

fn stamp(at: i64) -> String {
    let [_, mo, d, h, m, _] = local_parts(at as f64);
    format!("{mo:02}-{d:02} {h:02}:{m:02}")
}

fn pair(home: &Path, c: &Call) -> Result<String, Fail> {
    set(home, "phone_api", "on")?;
    let addrs = server::ensure(home).map_err(Fail::new)?;
    let name = c.val("name").unwrap_or("phone");
    let code = server::shared(home)
        .auth
        .new_code(name, Instant::now())
        .ok_or_else(|| Fail::hint("too many open pairing codes", "wait 10 minutes or use one of them"))?;
    let url = server::phone_url(home, &addrs);
    let (link, web) = (qr::pair_link(&url, &code), format!("{url}/#pair={code}"));
    let (shown, with) = if c.on("web") { (&web, "with the camera of the phone") } else { (&link, "in the Wisply app") };
    let mut out =
        vec![format!("pair \"{}\": scan this {with} (code works once, 10 min)", super::auth::clean_name(name))];
    match qr::terminal(shown) {
        Some(art) => out.push(art),
        None => out.push("(QR picture failed, use the link)".into()),
    }
    if let Some(path) = qr::png(shown, &home.join("agents")) {
        out.push(format!("picture: {}", path.display()));
    }
    out.push(format!("link: {link}"));
    out.push(format!("web: {web}"));
    out.push(format!("listening on {}", addrs.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")));
    Ok(out.join("\n"))
}

/// The session that is named, or the one the command comes from. An empty one means the list.
fn session_of(home: &Path, sid: &str, word: Option<&str>) -> Result<String, Fail> {
    let word = word.unwrap_or("").trim();
    let of_sid = |sid: &str, rows: &[Row]| {
        book::id_of(sid)
            .or_else(|| rows.iter().find(|r| r.sid == sid).map(|r| r.id.clone()))
            .filter(|_| !sid.is_empty())
    };
    if book::has(word) {
        return Ok(word.to_string());
    }
    let rows = with_jobs(home, snapshot(false));
    if word.is_empty() {
        return Ok(of_sid(sid, &rows.unwrap_or_default()).unwrap_or_default());
    }
    let rows = rows?;
    let named = |r: &&Row| r.id == word || r.name.eq_ignore_ascii_case(word);
    of_sid(word, &rows)
        .or_else(|| rows.iter().find(named).map(|r| r.id.clone()))
        .ok_or_else(|| Fail::hint(format!("no session '{word}'"), "wisply agents"))
}

fn remote_link(url: &str, code: &str, id: &str) -> String {
    let session = if safe_id(id) { format!("&s={id}") } else { String::new() };
    format!("{url}/#pair={code}{session}")
}

/// A session on the phone: a link and a QR code that pair the phone the first time and open the session.
pub fn remote(home: &Path, sid: &str, c: &Call) -> Result<String, Fail> {
    if c.pos.len() > 1 {
        return Err(Fail::hint("remote takes one session", format!("wisply {REMOTE_USAGE}")));
    }
    let id = session_of(home, sid, c.pos.first().map(String::as_str))?;
    set(home, "phone_api", "on")?;
    let addrs = server::ensure(home).map_err(Fail::new)?;
    let url = server::far_url(home, &addrs).ok_or_else(|| {
        Fail::hint(
            "a phone cannot reach this PC yet",
            "install Tailscale on both, or wisply mobile relay <https://host>",
        )
    })?;
    let auth = &server::shared(home).auth;
    let code = auth
        .next_code(Instant::now())
        .ok_or_else(|| Fail::hint("too many open pairing codes", "wait 10 minutes or use one of them"))?;
    let link = remote_link(&url, &code, &id);
    if c.on("json") {
        let phones: Vec<String> = auth.list().into_iter().map(|d| d.name).collect();
        return Ok(json!({"link": link, "qr": qr::data_url(&link), "id": id, "phones": phones}).to_string());
    }
    let what = if id.is_empty() { "your sessions".to_string() } else { format!("session {id}") };
    let art = qr::terminal(&link).unwrap_or_else(|| "(QR picture failed, use the link)".into());
    Ok(format!("{what} on the phone: scan this with its camera (pairs one phone, 10 min)\n{art}\nlink: {link}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::daemon::agents::api::fake::row;

    #[test]
    fn the_summary_counts_by_status_and_names_the_comeback_time() {
        let mut limited = row("c", Status::Limit);
        limited.reset_at = Some(1_730_000_000);
        let rows = vec![
            row("a", Status::Running),
            row("b", Status::Waiting),
            limited,
            row("d", Status::Done),
            row("e", Status::Done),
        ];
        let text = summary(&rows);
        assert!(text.starts_with("agents: 1 running, 1 waiting, 1 limit, back after "), "{text}");
        assert!(text.ends_with(", 2 done"), "{text}");
    }

    #[test]
    fn the_remote_link_opens_the_session_and_nothing_else() {
        assert_eq!(remote_link("https://r.example/p", "c0de", "aa-11"), "https://r.example/p/#pair=c0de&s=aa-11");
        assert_eq!(remote_link("https://r.example", "c0de", ""), "https://r.example/#pair=c0de");
        assert_eq!(remote_link("https://r.example", "c0de", "a&b"), "https://r.example/#pair=c0de");
    }

    #[test]
    fn a_line_is_short_and_keeps_the_path_out() {
        let mut r = row("ab12", Status::Running);
        r.tokens = 12_345;
        let text = line(&r, 70);
        assert!(text.starts_with("ab12 running 60s job [place] "), "{text}");
        assert!(text.ends_with("$0.50 | ok"), "{text}");
        assert!(!text.contains("private"));
    }

    #[test]
    fn tidy_groups_day_old_waiting_sessions_by_folder() {
        let day = OLD_WAIT_S;
        let at = 10 + 3 * day;
        let mut rows = Vec::new();
        for (id, folder, status, age, background) in [
            ("a1", "core", Status::Waiting, 2 * day, true),
            ("a2", "core", Status::Waiting, 3 * day, true),
            ("a3", "core", Status::Waiting, 2 * day, false),
            ("b1", "mod", Status::Waiting, day, true),
            ("c1", "mod", Status::Waiting, 60, true),
            ("d1", "arch", Status::Done, 3 * day, true),
        ] {
            let mut r = row(id, status);
            r.dir_short = folder.into();
            r.since = at - age;
            r.background = background;
            rows.push(r);
        }
        let text = tidy(&rows, at);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("4 sessions waited longer than a day, in 2 folders. Nothing stopped."), "{text}");
        assert_eq!(lines[1], "core (3):", "{text}");
        assert!(lines[2].starts_with("  a1 waiting 48h job [core]"), "{text}");
        assert_eq!(lines[5], "  stop: wisply agents stop a1,a2", "{text}");
        assert_eq!(lines[6], "  1 of them run in a terminal window: close that window to end them", "{text}");
        assert_eq!(lines[7], "mod (1):", "{text}");
        assert!(text.contains("  stop: wisply agents stop b1\n"), "{text}");
        assert!(!text.contains("c1") && !text.contains("d1"), "fresh and done sessions stay out: {text}");
        assert_eq!(tidy(&rows[4..], at), "no session has waited longer than a day (1 waiting)");
    }

    #[test]
    fn stop_knows_every_id_before_it_stops_one() {
        let rows = vec![row("a1", Status::Waiting), row("b2", Status::Waiting)];
        let err = stop_all(Path::new("."), &rows, &["a1".into(), "zz9".into()]).unwrap_err().text();
        assert!(err.contains("no agent 'zz9'"), "{err}");
        assert!(stop_all(Path::new("."), &rows, &[]).unwrap_err().text().contains("agent id needed"));
    }

    #[test]
    fn notify_checks_the_kind_and_the_shape() {
        let home = std::env::temp_dir().join(format!("wisply-agents-cmd-{}", std::process::id()));
        let call = |pos: &[&str]| Call {
            name: "notify".into(),
            pos: pos.iter().map(|s| (*s).to_string()).collect(),
            flags: Default::default(),
        };
        assert!(notify(&home, &call(&[])).is_err());
        assert!(notify(&home, &call(&["event", "done"])).is_err());
        assert!(notify(&home, &call(&["event", "nope", "t"])).unwrap_err().text().contains("one of"));
        let _ = std::fs::remove_dir_all(&home);
    }
}
