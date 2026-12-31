//! Looks at everything that belongs to a right setup and says in plain words what is not.

use std::collections::BTreeSet;
use std::path::Path;
use std::time::SystemTime;

use super::super::super::lean::{self, Open};
use super::super::super::local::fill;
use super::super::super::memory::{Search, search_mode};

use super::super::{Ask, Level, Row, ai, daemon_rows, data_rows, mb, tool_rows};
use super::points::{Act, Area, Item};
use super::{own_hooks, space};
use crate::setup::agents::{self, Link};
use crate::setup::{claude_env, doubles};

pub const RECALL: &str = "recall";
pub const PLUGIN: &str = "plugin";
pub const HEADS: &str = "skill-heads";
pub const HOOKS: &str = "hooks";
pub const IDLE: &str = "idle";
pub const SPACE: &str = "space";
/// `app:cursor`, `double:playwright`, `lean:effort`, `tool:ffmpeg`.
pub const APP: &str = "app:";
pub const DOUBLE: &str = "double:";
pub const LEAN: &str = "lean:";
pub const TOOL: &str = "tool:";
const SHOWN: usize = 3;

fn worst(rows: &[&Row]) -> Level {
    let has = |level| rows.iter().any(|r| r.level == level);
    if has(Level::Fail) { Level::Fail } else { Level::Warn }
}

/// Findings of one kind become one question: the first ones by name, the rest as a number.
fn joined(rows: &[&Row]) -> (String, String) {
    let mut say: Vec<&str> = rows.iter().take(SHOWN).map(|r| r.text.as_str()).collect();
    let more = format!("and {} more", rows.len().saturating_sub(SHOWN));
    if rows.len() > SHOWN {
        say.push(&more);
    }
    let fixes: BTreeSet<&str> = rows.iter().map(|r| r.fix.as_str()).filter(|f| !f.is_empty()).collect();
    (say.join("; "), fixes.into_iter().collect::<Vec<_>>().join("; "))
}

/// The open ones of these rows as one thing only the user can put right; fine when there is none.
fn by_hand(key: &str, area: Area, rows: &[&Row], fine: &str) -> Item {
    let bad: Vec<&Row> = rows.iter().copied().filter(|r| r.level != Level::Ok).collect();
    if bad.is_empty() {
        return Item::fine(key, area, fine);
    }
    let (say, fix) = joined(&bad);
    let item = Item::warn(key, area, say, Act::Hand, fix);
    if worst(&bad) == Level::Fail { item.fail() } else { item }
}

fn recall(home: &Path) -> Option<Item> {
    let why = match search_mode(home) {
        // During a game the model rests on purpose.
        Search::Meaning(_) | Search::Paused(_) => {
            return Some(Item::fine(RECALL, Area::Works, "Notes are found by meaning"));
        }
        Search::Words(why) => why,
    };
    if let Some(why) = fill::stuck(home) {
        let say = format!("The search by meaning cannot be loaded, it {why}");
        return Some(Item::warn(
            RECALL,
            Area::Works,
            say,
            Act::Hand,
            "look: wisply local, stop trying: wisply local rm",
        ));
    }
    if fill::wanted(home) {
        return Some(Item::fine(RECALL, Area::Works, "The search by meaning is being loaded"));
    }
    // A computer that cannot run it is not set up wrong.
    fill::unfit(home).is_none().then(|| {
        let fix = format!("loads Wisply's own small search model, {} MB, free", fill::missing_mb(home));
        Item::warn(RECALL, Area::Works, format!("Notes are found by shared words only: {why}"), Act::Ask, fix)
    })
}

fn works(home: &Path, ask: Ask) -> Vec<Item> {
    let rows = daemon_rows(home, ask);
    let of = |name: &str| rows.iter().filter(|r| r.name == name).collect::<Vec<_>>();
    let mut items = vec![by_hand("daemon", Area::Works, &of("daemon"), "Wisply is running")];
    if rows.iter().any(|r| r.name == "browser") {
        items.push(by_hand("browser", Area::Works, &of("browser"), "The browser is connected"));
    }
    let data = data_rows(home);
    let data: Vec<&Row> = data.iter().filter(|r| r.name == "data").collect();
    items.push(by_hand("data", Area::Works, &data, "Wisply's settings and notes can be read"));
    items.extend(recall(home));
    for row in tool_rows(home) {
        match row.name {
            "ffmpeg" | "yt-dlp" => {
                let key = format!("{TOOL}{}", row.name);
                let what = if row.name == "ffmpeg" { "Screen videos and sound" } else { "Videos from links" };
                items.push(if row.level == Level::Ok {
                    Item::fine(key, Area::Works, format!("{what} work"))
                } else {
                    let fix = format!("loads {} into Wisply's own folder", row.name);
                    Item::warn(key, Area::Works, format!("{what}: {} {}", row.name, row.text), Act::Safe, fix)
                });
            }
            "git" => items.push(by_hand("git", Area::Works, &[&row], "")),
            _ => {}
        }
    }
    items
}

/// An app without Wisply. New here: Wisply is added. It was here before, or this is the first look: somebody may have
/// taken Wisply out on purpose, so the user is asked.
fn without(key: String, app: &str, known: Option<&BTreeSet<String>>) -> Item {
    let new = known.is_some_and(|k| !k.contains(&key));
    let act = if new { Act::Safe } else { Act::Ask };
    Item::warn(key, Area::Apps, format!("{app} works without Wisply"), act, format!("adds Wisply to {app}")).fail()
}

fn app(name: &str, link: Link, known: Option<&BTreeSet<String>>) -> Item {
    let key = format!("{APP}{name}");
    match link {
        Link::In => Item::fine(key, Area::Apps, format!("{name} has Wisply")),
        Link::Out => without(key, name, known),
        Link::Dead => {
            let say = format!("{name} starts a Wisply that is no longer there");
            Item::warn(key, Area::Apps, say, Act::Safe, format!("sets the right path in {name}")).fail()
        }
        Link::Unread => {
            let file = agents::config_file(name).map_or_else(String::new, |f| f.display().to_string());
            let say = format!("The settings of {name} cannot be read, so Wisply is not in there for sure");
            Item::warn(key, Area::Apps, say, Act::Hand, format!("repair {file}"))
        }
    }
}

fn apps(home: &Path, known: Option<&BTreeSet<String>>) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    // The apps keep one Wisply for every folder, and that is not this one.
    if !wisply_proto::is_default_home(home) {
        return items;
    }
    match crate::update::plugin_missing() {
        Some(true) => items.push(without(PLUGIN.to_string(), "Claude Code", known)),
        Some(false) => items.push(Item::fine(PLUGIN, Area::Apps, "Claude Code has the Wisply plugin")),
        None => {}
    }
    items.extend(agents::found().into_iter().map(|name| app(name, agents::link(name), known)));
    items
}

fn files() -> Vec<Item> {
    let tools = ai::setup_rows();
    if tools.is_empty() {
        return Vec::new();
    }
    let heads = ai::repairable();
    let mut items = vec![if heads.is_empty() {
        Item::fine(HEADS, Area::Files, "Skills and agents can be read")
    } else {
        let names: Vec<String> = heads.iter().take(SHOWN).map(|f| f.display().to_string()).collect();
        let say =
            format!("{} skills or agents are not loaded because of their head: {}", heads.len(), names.join(", "));
        Item::warn(HEADS, Area::Files, say, Act::Safe, "puts the broken line in quotes, a copy is kept").fail()
    }];
    let healed = |row: &Row| heads.iter().any(|f| row.text.starts_with(&f.display().to_string()));
    for (id, rows) in &tools {
        let own: Vec<&Row> = rows.iter().filter(|r| r.name != "mcp" && !healed(r)).collect();
        items.push(by_hand(&format!("files:{id}"), Area::Files, &own, &format!("The settings of {id} are right")));
    }
    items
}

fn hooks() -> Option<Item> {
    let version = ai::claude_version()?;
    let count = own_hooks::count(&claude_env::settings_file(), &version);
    Some(if count == 0 {
        Item::fine(HOOKS, Area::Hooks, "No hook starts slower than it has to")
    } else {
        let (hooks, start) = if count == 1 { ("hook", "starts") } else { ("hooks", "start") };
        let say = format!("{count} {hooks} of your own {start} a shell first, which about doubles the time");
        let fix = format!("starts {count} {hooks} of your own without the shell, a copy is kept");
        Item::warn(HOOKS, Area::Hooks, say, Act::Ask, fix)
    })
}

/// What one group of `wisply lean` asks; the first line only says how it is.
fn group(one: &Open) -> Item {
    let area = if one.group == "effort" { Area::Models } else { Area::Tokens };
    let key = format!("{LEAN}{}", one.group);
    let text = match (one.group, &one.why) {
        ("compact", Some(why)) => format!("Another limit for long chats fits you better: {why}"),
        _ => one.lines.join("; "),
    };
    if one.changes == 0 {
        let good = match one.group {
            "effort" => "The effort for new sessions fits your work",
            "compact" => "Long sessions are summed up when it is cheapest",
            "cache" => "The cache is kept as long as it pays",
            other => return Item::fine(key, area, format!("{other}: {text}")),
        };
        return Item::fine(key, area, format!("{good} (numbers: wisply lean)"));
    }
    let what = match one.group {
        "effort" => "sets the effort that fits your work",
        "compact" => "sets when a long session is summed up",
        "cache" => "sets how long the cache is kept",
        other => return Item::warn(key, area, text, Act::Ask, format!("sets {other} for new sessions, can be undone")),
    };
    let act = if one.free { Act::Safe } else { Act::Ask };
    Item::warn(key, area, text, act, format!("{what}, for new sessions, can be undone"))
}

/// "1 skill", "3 connectors"; the memory of Claude Code is one thing and gets its name.
pub fn unused(group: &str, count: usize) -> String {
    match (group, count) {
        ("memory", _) => "Claude Code's own memory, which is empty".to_string(),
        (_, 1) => format!("1 {}", group.trim_end_matches('s')),
        _ => format!("{count} {group}"),
    }
}

fn tokens(home: &Path) -> Vec<Item> {
    let mut items: Vec<Item> = doubles::found()
        .into_iter()
        .map(|d| {
            let say = format!("{} does the same as Wisply and costs tokens in every request", d.shown());
            let fix = format!("switches {} off in Claude Code", d.shown());
            Item::warn(format!("{DOUBLE}{}", d.name), Area::Tokens, say, Act::Ask, fix)
        })
        .collect();
    let Ok((groups, long)) = lean::open(home) else { return items };
    let settings = groups.iter().filter(|g| !g.idle).map(group);
    let Some(long) = long else {
        items.extend(settings);
        return items;
    };
    let idle: Vec<&Open> = groups.iter().filter(|g| g.idle && g.changes > 0).collect();
    items.push(if idle.is_empty() {
        Item::fine(IDLE, Area::Tokens, "Nothing unused is sent along with every request")
    } else {
        let list: Vec<String> = idle.iter().map(|g| unused(g.group, g.changes)).collect();
        let list = list.join(", ");
        let say = format!("Not used for 14 days, but sent along with every request: {list}");
        let fix = format!("takes out of every request what nobody used: {list}; you can still call it");
        Item::warn(IDLE, Area::Tokens, say, Act::Safe, fix)
    });
    items.push(if long.is_empty() {
        Item::fine("texts", Area::Tokens, "Your instructions and skills are short enough")
    } else {
        let more = if long.len() > SHOWN { format!("; and {} more", long.len() - SHOWN) } else { String::new() };
        let say = format!("Too long: {}{more}", long.iter().take(SHOWN).cloned().collect::<Vec<_>>().join("; "));
        Item::warn("texts", Area::Tokens, say, Act::Hand, "tell your AI: run `wisply lean check` and shorten them")
    });
    items.extend(settings);
    items
}

fn room(home: &Path) -> Vec<Item> {
    let old = space::old(&home.join("out"), SystemTime::now());
    let mut items = vec![if old.files.is_empty() {
        Item::fine(SPACE, Area::Space, format!("Old outputs take {}", mb(old.all)))
    } else {
        let fix =
            format!("deletes Wisply's {} oldest outputs, {}; the last 3 days stay", old.files.len(), mb(old.bytes));
        Item::warn(SPACE, Area::Space, format!("Old outputs take {}", mb(old.all)), Act::Ask, fix)
    }];
    if let Some(why) = crate::archive::warning(home) {
        let fix = "move the archive: wisply archive move <folder>";
        items.push(Item::warn("archive", Area::Space, why.trim_start_matches("! "), Act::Hand, fix));
    }
    items
}

/// Everything there is to say. `known` holds the apps of earlier looks; None: this is the first look.
pub fn all(home: &Path, ask: Ask, known: Option<&BTreeSet<String>>) -> Vec<Item> {
    let mut items = works(home, ask);
    items.extend(apps(home, known));
    items.extend(files());
    items.extend(hooks());
    items.extend(tokens(home));
    items.extend(room(home));
    items
}

#[cfg(test)]
mod tests {
    use super::super::super::row;
    use super::*;

    #[test]
    fn a_new_app_gets_wisply_by_itself_and_for_an_old_one_the_user_is_asked() {
        let known: BTreeSet<String> = ["app:cursor".to_string()].into();
        assert_eq!(app("zed", Link::Out, Some(&known)).act, Act::Safe);
        assert_eq!(app("cursor", Link::Out, Some(&known)).act, Act::Ask);
        assert_eq!(app("zed", Link::Out, None).act, Act::Ask, "the first look cannot know");
        assert_eq!(app("cursor", Link::Dead, Some(&known)).act, Act::Safe);
        assert_eq!((app("cursor", Link::In, None).level, app("zed", Link::Unread, None).act), (Level::Ok, Act::Hand));
    }

    #[test]
    fn many_findings_are_one_question_with_the_worst_level() {
        let rows: Vec<Row> = (0..5).map(|n| row(Level::Warn, "x", format!("file {n}"), "shorten it")).collect();
        let bad = row(Level::Fail, "x", "broken", "repair it");
        let all: Vec<&Row> = rows.iter().chain([&bad]).collect();
        let item = by_hand("files:codex", Area::Files, &all, "fine");
        assert_eq!(item.say, "file 0; file 1; file 2; and 3 more");
        assert_eq!((item.fix.as_str(), item.level, item.act), ("repair it; shorten it", Level::Fail, Act::Hand));
        let good = row(Level::Ok, "x", "nice", "");
        assert_eq!(by_hand("k", Area::Files, &[&good], "fine"), Item::fine("k", Area::Files, "fine"));
    }

    #[test]
    fn effort_counts_for_the_models_and_the_rest_for_the_tokens() {
        let of = |group, changes| Open {
            group,
            lines: vec!["a".into(), "b".into()],
            changes,
            why: None,
            idle: false,
            free: false,
        };
        let effort = group(&of("effort", 1));
        assert_eq!((effort.area, effort.act, effort.key.as_str()), (Area::Models, Act::Ask, "lean:effort"));
        assert_eq!((effort.say.as_str(), group(&of("cache", 0)).level), ("a; b", Level::Ok));
        assert_eq!(group(&of("cache", 2)).area, Area::Tokens);
        let window = |free| group(&Open { free, why: Some("250k".into()), ..of("compact", 1) }).act;
        assert_eq!(
            (window(true), window(false)),
            (Act::Safe, Act::Ask),
            "a window the user chose is never changed alone"
        );
    }
}
