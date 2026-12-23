use wisply_core::{Call, Fail};
use wisply_memory::{Note, PIN_MAX, Store, oneline};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::{LINE, ident, project, with_store};

const PINS_HELP: &str = "wisply pins | pins add <id> | pins drop <id> | pins --suggest";
const SUGGESTED: usize = 5;
const RULE_CHARS: usize = 160;

/// A rule up to `RULE_CHARS` long as it is; a longer one ends with a sentence and names the call for the rest.
fn shown(text: &str, id: i64) -> String {
    let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if text.chars().count() <= RULE_CHARS {
        return text;
    }
    let head: String = text.chars().take(RULE_CHARS + 1).collect();
    // An end very early is more likely an abbreviation than a whole rule.
    let sentence = [". ", "! ", "? "].iter().filter_map(|end| head.rfind(end)).max().filter(|at| *at >= RULE_CHARS / 3);
    let (end, gap) = match sentence {
        Some(at) => (at + 1, ""),
        None => (head.rfind(' ').unwrap_or_else(|| head.char_indices().last().map_or(0, |(at, _)| at)), " …"),
    };
    format!("{}{gap} (rest: wisply recall {id})", &head[..end])
}

/// The "Pinned:" block of the start info: every pinned rule; their ids go to `ids`.
pub(super) fn block(s: &Store, here: &str, ids: &mut Vec<i64>) -> Vec<String> {
    let mut out = Vec::new();
    for n in s.pinned(here, PIN_MAX * 2).unwrap_or_default() {
        ids.push(n.id);
        out.push(format!("  #{} {}", n.id, shown(&super::title_and_body(&n), n.id)));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_rule_ends_with_a_sentence_and_the_call_for_the_rest() {
        assert_eq!(shown("Use pnpm,\n never npm.", 4), "Use pnpm, never npm.");
        let first = "Stock is reserved for fifteen minutes when a checkout starts, and the queue worker frees it.";
        let long = format!("{first} {}", "A sold out product stays visible with a note. ".repeat(4));
        let text = shown(&long, 7);
        assert!(text.starts_with(first) && text.ends_with("note. (rest: wisply recall 7)"), "{text}");
        assert!(text.chars().count() < RULE_CHARS + 30, "{text}");
        let endless = shown(&"wörter ".repeat(40), 9);
        assert!(endless.ends_with("wörter … (rest: wisply recall 9)"), "{endless}");
        assert!(shown(&"ü".repeat(300), 1).ends_with(" … (rest: wisply recall 1)"));
    }
}
