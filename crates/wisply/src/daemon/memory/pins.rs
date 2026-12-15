use wisply_core::{Call, Fail};
use wisply_memory::{Note, PIN_MAX, Store, oneline};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::{LINE, ident, project, with_store};

const PINS_HELP: &str = "wisply pins | pins add <id> | pins drop <id> | pins --suggest";
const SUGGESTED: usize = 5;
const START_CHARS: usize = 1500;

/// The "Pinned:" block of the start info, at most `START_CHARS` long; their ids go to `ids`.
pub(super) fn block(s: &Store, here: &str, ids: &mut Vec<i64>) -> Vec<String> {
    let mut out = Vec::new();
    let mut used = 0;
    for n in s.pinned(here, PIN_MAX).unwrap_or_default() {
        let row = format!("  #{} {}", n.id, oneline(&n.title, LINE));
        used += row.chars().count();
        if used > START_CHARS {
            break;
        }
        ids.push(n.id);
        out.push(row);
    }
    if !out.is_empty() {
        out.insert(0, "Pinned:".into());
    }
    out
}

fn row(n: &Note) -> String {
    format!("#{} {} {}", n.id, n.kind, oneline(&n.title, LINE))
}

pub(super) fn pins(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let here = project(ctx, c);
    let sub = c.pos.first().map(|s| s.to_lowercase()).unwrap_or_default();
    match sub.as_str() {
        "add" | "drop" => {
            let Some(which) = c.pos.get(1) else { return Err(Fail::hint("which note?", PINS_HELP)) };
            let id = ident(which)?;
            let on = sub == "add";
            match with_store(d, |s| s.pin(id, on))? {
                Ok(n) => {
                    Ok(format!("#{} {}: {}", n.id, if on { "pinned" } else { "unpinned" }, oneline(&n.title, LINE)))
                }
                Err(why) => Err(Fail::hint(why, PINS_HELP)),
            }
        }
        "" if c.on("suggest") => {
            let found = with_store(d, |s| s.pin_suggestions(&here, SUGGESTED))?;
            if found.is_empty() {
                return Ok("nothing used often enough to suggest yet".into());
            }
            let rows: Vec<String> = found.iter().map(row).collect();
            Ok(format!("most used, not pinned:\n{}\n(wisply pins add <id>)", rows.join("\n")))
        }
        "" => {
            let found = with_store(d, |s| s.pinned(&here, PIN_MAX * 2))?;
            if found.is_empty() {
                return Ok("no pins (wisply remember \"rule\" --kind rule --pin | wisply pins add <id>)".into());
            }
            let own = found.iter().filter(|n| n.project == here).count();
            let rows: Vec<String> = found.iter().map(row).collect();
            let place = if here.is_empty() { "global" } else { &here };
            Ok(format!("pins in {place}: {own}/{PIN_MAX}\n{}", rows.join("\n")))
        }
        other => Err(Fail::hint(format!("unknown pins command '{other}'"), PINS_HELP)),
    }
}
