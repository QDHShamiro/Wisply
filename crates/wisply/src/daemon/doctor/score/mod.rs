//! `wisply doctor score`: is everything set up right? 100 points when it is. What is safe Wisply repairs by itself once a
//! day; what deletes, costs or changes how an AI works waits for a yes.

mod act;
mod board;
mod check;
mod own_hooks;
mod points;
mod space;
mod store;

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

use serde_json::{Value, json};

use super::super::memory::smart::epoch;
use super::Ask;
pub(in crate::daemon) use board::{board, start};
use points::{AREAS, Act, Area, Item};

pub const WORD: &str = "score";
const ALL: &str = "all";
const USAGE: &str = "usage: wisply doctor score [--fix | yes <key|all> | no <key> | ask <key> | undo <key>]";

/// The apps this look has seen. A new one that Wisply still wants to join is not among them, or it would ask next time.
fn seen(items: &[Item]) -> impl Iterator<Item = String> {
    items.iter().filter(|i| i.area == Area::Apps && i.act != Act::Safe).map(|i| i.key.clone())
}

/// Looks at everything and keeps the result.
fn look(home: &Path, ask: Ask) -> Result<Vec<Item>, String> {
    let kept = store::load(home);
    let items = check::all(home, ask, (kept.at > 0).then_some(&kept.known));
    store::change(home, |k| {
        k.at = epoch();
        k.known.extend(seen(&items));
        k.result = points::result(&items, &k.no);
    })?;
    Ok(items)
}

/// Repairs what is asked for and says what worked; the second list is what did not.
fn repair(home: &Path, keys: &[String]) -> (Vec<String>, Vec<String>) {
    let (mut good, mut bad) = (Vec::new(), Vec::new());
    for key in keys {
        let kept = act::run(home, key).and_then(|did| {
            store::change(home, |k| {
                k.no.remove(key);
                k.done.push(json!({"at": epoch(), "key": key, "say": did.say, "back": did.back}));
            })?;
            Ok(did.say)
        });
        match kept {
            Ok(say) => good.push(say),
            Err(why) => bad.push(format!("{key}: {why}")),
        }
    }
    (good, bad)
}

/// What Wisply may do without a yes. A second Wisply, for a test or another folder, keeps its hands off the AI apps of
/// this user: only what goes into its own folder is left.
fn alone(home: &Path, items: &[Item], no: &BTreeSet<String>) -> Vec<String> {
    let own = wisply_proto::is_default_home(home);
    open_keys(items, no, &[Act::Safe]).into_iter().filter(|key| own || key.starts_with(check::TOOL)).collect()
}

fn open_keys(items: &[Item], no: &BTreeSet<String>, acts: &[Act]) -> Vec<String> {
    items.iter().filter(|i| i.open(no) && acts.contains(&i.act)).map(|i| i.key.clone()).collect()
}

/// Leaves a thing as it is, or asks for it again. Nothing has to be looked at anew for that.
fn leave(home: &Path, key: &str, stays: bool) -> Result<(), String> {
    let items = points::items(&store::load(home).result);
    if !items.iter().any(|i| i.key == key) {
        return Err(format!("'{key}' is not in the last check -> wisply doctor score"));
    }
    store::change(home, |k| {
        if stays {
            k.no.insert(key.to_string())
        } else {
            k.no.remove(key)
        };
        k.result = points::result(&items, &k.no);
    })
    .map(|_| ())
}

/// Takes the last repair of `key` back. It stays that way then: nobody wants to undo it every day.
fn undo(home: &Path, key: &str) -> Result<String, String> {
    let kept = store::load(home);
    let last = kept.done.iter().rposition(|d| d["key"] == key && d["back"].is_string());
    let last = last.ok_or_else(|| format!("there is nothing to take back for '{key}'"))?;
    let say = act::undo(home, kept.done[last]["back"].as_str().unwrap_or(""))?;
    let entry = kept.done[last].clone();
    store::change(home, |k| {
        k.no.insert(key.to_string());
        k.done.retain(|d| *d != entry);
    })?;
    Ok(say)
}

fn lines(items: &[Item], no: &BTreeSet<String>) -> Vec<String> {
    let result = points::result(items, no);
    let parts: Vec<String> = AREAS
        .iter()
        .zip(result["areas"].as_array().into_iter().flatten())
        .filter_map(|((_, name, of), area)| Some(format!("{name} {}/{of}", area["points"].as_f64()?)))
        .collect();
    let mut out = vec![format!("setup: {} of 100 | {}", points::total(items, no), parts.join(", "))];
    for i in items.iter().filter(|i| i.open(no)) {
        out.push(format!("{} [{}] {}", if i.act == Act::Hand { "by hand" } else { "open" }, i.key, i.say));
        out.push(if i.act == Act::Hand {
            format!("  -> {}", i.fix)
        } else {
            format!("  -> wisply doctor score yes {}   {}", i.key, i.fix)
        });
    }
    if items.iter().any(|i| i.open(no)) {
        out.push("wanted as it is, then it counts as right: wisply doctor score no <key>".to_string());
    }
    if items.iter().any(|i| i.open(no) && i.act != Act::Hand) {
        out.push("all of them: wisply doctor score yes all".to_string());
    }
    out
}

/// One line for `wisply doctor`, from the last check.
pub fn line(home: &Path) -> Option<String> {
    let kept = store::load(home);
    let points = kept.result["points"].as_u64()?;
    let open = points::items(&kept.result).iter().filter(|i| i.open(&kept.no)).count();
    let more = if open == 0 { String::new() } else { format!(", {open} open: wisply doctor score") };
    Some(format!("{points} of 100 points{more}"))
}

fn work(home: &Path, args: &[String], ask: Ask) -> Result<bool, String> {
    let (word, rest) = args.split_first().map_or(("", args), |(first, rest)| (first.as_str(), rest));
    let one = || rest.first().filter(|_| rest.len() == 1).ok_or_else(|| USAGE.to_string());
    let (good, bad) = match word {
        "" => (Vec::new(), Vec::new()),
        "--fix" if rest.is_empty() => {
            let items = look(home, ask)?;
            repair(home, &alone(home, &items, &store::load(home).no))
        }
        "yes" if rest.first().is_some_and(|w| w == ALL) => {
            let items = look(home, ask)?;
            repair(home, &open_keys(&items, &store::load(home).no, &[Act::Safe, Act::Ask]))
        }
        "yes" if !rest.is_empty() => repair(home, rest),
        "no" | "ask" => {
            leave(home, one()?, word == "no")?;
            (Vec::new(), Vec::new())
        }
        "undo" => (vec![format!("took back: {}", undo(home, one()?)?)], Vec::new()),
        _ => return Err(USAGE.to_string()),
    };
    let quick = matches!(word, "no" | "ask");
    let items = if quick { points::items(&store::load(home).result) } else { look(home, ask)? };
    good.iter().for_each(|say| println!("done {say}"));
    bad.iter().for_each(|why| println!("err: {why}"));
    println!("{}", lines(&items, &store::load(home).no).join("\n"));
    Ok(bad.is_empty())
}

pub fn run(home: &Path, args: &[String], ask: Ask) -> ExitCode {
    match work(home, args, ask) {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(why) => {
            println!("err: {why}");
            ExitCode::from(2)
        }
    }
}

/// What the window shows.
fn shown(home: &Path) -> Value {
    let kept = store::load(home);
    json!({"at": kept.at, "result": kept.result, "done": kept.done})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> std::path::PathBuf {
        let home = std::env::temp_dir().join(format!("wisply-score-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }

    fn some() -> Vec<Item> {
        vec![
            Item::fine("daemon", Area::Works, "Wisply is running"),
            Item::warn("lean:effort", Area::Models, "opus: 100 % xhigh", Act::Ask, "sets low"),
            Item::warn("idle", Area::Tokens, "3 skills", Act::Safe, "takes them out"),
            Item::warn("texts", Area::Tokens, "CLAUDE.md", Act::Hand, "shorten it"),
        ]
    }

    #[test]
    fn a_no_costs_no_points_and_can_be_asked_again() {
        let home = home("no");
        store::change(&home, |k| k.result = points::result(&some(), &k.no)).unwrap();
        let points = || store::load(&home).result["points"].as_u64().unwrap();
        let first = points();
        assert!(first < 100 && line(&home).unwrap().ends_with("3 open: wisply doctor score"));
        for key in ["lean:effort", "idle", "texts"] {
            leave(&home, key, true).unwrap();
        }
        assert_eq!((points(), line(&home).unwrap().as_str()), (100, "100 of 100 points"));
        leave(&home, "idle", false).unwrap();
        assert!(points() < 100 && points() > first);
        assert!(leave(&home, "nope", true).is_err() && undo(&home, "idle").is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_app_the_user_was_asked_about_is_never_joined_without_a_yes() {
        let app = |name: &str, act| Item::warn(name, Area::Apps, "out", act, "adds");
        let look =
            [app("asked", Act::Ask), app("new", Act::Safe), Item::fine("in", Area::Apps, "has it"), some().remove(1)];
        assert_eq!(seen(&look).collect::<Vec<_>>(), ["asked", "in"]);
    }

    #[test]
    fn only_safe_things_are_done_without_a_yes() {
        let (items, no) = (some(), BTreeSet::new());
        assert_eq!(open_keys(&items, &no, &[Act::Safe]), ["idle"]);
        let tool = Item::warn("tool:ffmpeg", Area::Works, "missing", Act::Safe, "loads it");
        let more = [items[2].clone(), tool];
        assert_eq!(alone(Path::new("somewhere else"), &more, &no), ["tool:ffmpeg"]);
        assert_eq!(open_keys(&items, &no, &[Act::Safe, Act::Ask]), ["lean:effort", "idle"]);
        let text = lines(&items, &no).join("\n");
        assert!(
            text.contains("open [lean:effort] opus: 100 % xhigh\n  -> wisply doctor score yes lean:effort   sets low")
        );
        assert!(text.contains("by hand [texts] CLAUDE.md\n  -> shorten it"), "{text}");
        assert_eq!(lines(&items[..1], &no), ["setup: 100 of 100 | works 25/25"]);
    }
}
