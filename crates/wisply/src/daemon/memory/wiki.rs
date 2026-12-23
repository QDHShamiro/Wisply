use std::fs;
use std::path::Path;

use wisply_core::{Call, Fail};
use wisply_memory::{
    Doubt, Draft, Sorted, accept_draft, doubt, drafts, drop_draft, names_nothing, rel_path, sort_drafts,
};

use super::super::Daemon;
use super::{index, learner};

const WIKI_HELP: &str =
    "wisply wiki [all] | wiki sort | wiki accept <n> [folder] | wiki drop <n>|empty | wiki show <n>";
const SHOWN: usize = 20;
const NAMED_SHOWN: usize = 8;

fn text_of(path: &Path) -> String {
    fs::read(path).map(|raw| String::from_utf8_lossy(&raw).replace("\r\n", "\n")).unwrap_or_default()
}

/// The drafts that name something first, with why each waits; those that name nothing are one line.
fn listed(found: &[Draft], shown: &str, all: bool) -> String {
    let mut lines =
        vec![format!("{} drafts wait in {shown} (wisply wiki accept <n> | drop <n> | show <n>):", found.len())];
    let texts: Vec<String> = found.iter().map(|draft| text_of(&draft.path)).collect();
    let empty = texts.iter().filter(|text| names_nothing(text)).count();
    let max = if all { found.len() } else { SHOWN };
    let picked = found.iter().zip(&texts).enumerate().filter(|(_, (_, text))| all || !names_nothing(text));
    let mut more = 0;
    for (at, (i, (draft, text))) in picked.enumerate() {
        if at >= max {
            more += 1;
            continue;
        }
        let stem = draft.path.file_stem().map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let why = doubt(text).map_or("not sorted yet: wisply wiki sort", Doubt::why);
        lines.push(format!("  {} {} [{}]: {stem} ({why})", i + 1, draft.kind, draft.project));
    }
    if more > 0 {
        lines.push(format!("  +{more} more: wisply wiki all"));
    }
    if empty > 0 && !all {
        lines.push(format!("{empty} name no file, command or number: wisply wiki drop empty"));
    }
    lines.join("\n")
}

fn told(done: &Sorted) -> String {
    let mut lines = vec![format!(
        "{} filed, {} joined with one that says the same, {} wait for you: wisply wiki",
        done.filed.len(),
        done.joined.len(),
        done.waiting
    )];
    lines.extend(done.filed.iter().take(NAMED_SHOWN).map(|page| format!("  filed {page}")));
    lines.extend(done.joined.iter().take(NAMED_SHOWN).map(|(draft, page)| format!("  joined {draft} -> {page}")));
    if done.filed.len().max(done.joined.len()) > NAMED_SHOWN {
        lines.push("  the joined ones are in the vault's .trash, the filed ones in its INDEX".into());
    }
    lines.join("\n")
}

fn drop_empty(root: &Path, found: &[Draft]) -> String {
    let gone = found
        .iter()
        .filter(|draft| names_nothing(&text_of(&draft.path)) && drop_draft(root, &draft.path).is_ok())
        .count();
    format!("dropped {gone} drafts that named nothing (in the vault's .trash)")
}

pub fn wiki(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let root = index::vault(&d.home);
    let inbox = learner::inbox(&d.home);
    let shown = inbox.display().to_string().replace('\\', "/");
    let found = drafts(&inbox);
    let sub = c.pos.first().map(|s| s.to_lowercase()).unwrap_or_default();
    if ["", "all", "sort"].contains(&sub.as_str()) {
        if found.is_empty() {
            return Ok(format!("no drafts wait in {shown}"));
        }
        if sub == "sort" {
            let done = sort_drafts(&root, &inbox);
            index::nudge();
            return Ok(told(&done));
        }
        return Ok(listed(&found, &shown, sub == "all"));
    }
    if !["accept", "drop", "show"].contains(&sub.as_str()) {
        return Err(Fail::hint(format!("unknown wiki command '{sub}'"), WIKI_HELP));
    }
    if sub == "drop" && c.pos.get(1).is_some_and(|word| word == "empty") {
        let text = drop_empty(&root, &found);
        index::nudge();
        return Ok(text);
    }
    let pick = c.pos.get(1).and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=found.len()).contains(n));
    let Some(n) = pick else {
        let which: String =
            if found.is_empty() { "no drafts wait".into() } else { format!("which draft? 1 to {}", found.len()) };
        return Err(Fail::hint(which, WIKI_HELP));
    };
    let path = &found[n - 1].path;
    let name = path.file_name().map_or(String::new(), |s| s.to_string_lossy().into_owned());
    let done = match sub.as_str() {
        "show" => {
            return fs::read(path)
                .map(|raw| String::from_utf8_lossy(&raw).into_owned())
                .map_err(|e| Fail::new(e.to_string()));
        }
        "drop" => drop_draft(&root, path).map(|_| format!("dropped {name} (in the vault's .trash)")),
        _ => {
            let folder = c.pos[2..].join(" ");
            let folder = Some(folder.trim()).filter(|f| !f.is_empty());
            accept_draft(&root, path, folder)
                .map(|dest| format!("accepted -> {} (registered in its INDEX)", rel_path(&root, &dest)))
        }
    };
    let text = done.map_err(|e| Fail::hint(e, WIKI_HELP))?;
    index::nudge();
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_list_names_the_doubt_and_counts_the_empty_ones() {
        let inbox = std::env::temp_dir().join(format!("lt-wiki-list-{}", std::process::id()));
        let _ = fs::remove_dir_all(&inbox);
        fs::create_dir_all(&inbox).unwrap();
        let page = |project: &str, rule: &str| {
            format!("---\ntype: rule\nproject: {project}\n---\n# T\n\n## Regel\n{rule}\n\n## Warum\n`a.json` is read\n")
        };
        fs::write(inbox.join("1 rule Build.md"), page("-", "run `build.sh` first")).unwrap();
        fs::write(inbox.join("2 rule Care.md"), "---\ntype: rule\nproject: Shop\n---\n# Care\n\n## Regel\ntake care\n")
            .unwrap();
        let found = drafts(&inbox);
        assert_eq!(
            listed(&found, "Inbox", false),
            "2 drafts wait in Inbox (wisply wiki accept <n> | drop <n> | show <n>):\n  1 rule [-]: 1 rule Build (no \
             project)\n1 name no file, command or number: wisply wiki drop empty"
        );
        assert!(listed(&found, "Inbox", true).ends_with("2 rule Care (names no file, command or number)"));
        assert_eq!(drop_empty(&inbox, &found), "dropped 1 drafts that named nothing (in the vault's .trash)");
        assert_eq!(drafts(&inbox).len(), 1);
        let _ = fs::remove_dir_all(&inbox);
    }
}
