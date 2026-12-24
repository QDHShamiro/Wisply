use std::fs;
use std::path::{Path, PathBuf};

use serde_json::json;

use super::plan::{Facts, Group, THIN, share};
use super::short;
use super::state::Change;
use crate::daemon::config;
use crate::daemon::doctor::ai::Env;
use crate::setup::claude_env;

pub const MEMORY: &str = "memory";
const SWITCH: &str = "autoMemoryEnabled";
const PLACE: &str = "autoMemoryDirectory";
const HELPER_NOTES: &str = "agent-memory";
const LOAD_TOKENS: u64 = 890;

fn folders(dir: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(dir).into_iter().flatten().flatten().map(|entry| entry.path())
}

fn written(claude: &Path) -> bool {
    let own = folders(&claude.join("projects")).map(|project| project.join(MEMORY));
    own.chain(folders(&claude.join(HELPER_NOTES))).any(|dir| folders(&dir).next().is_some())
}

pub fn spare(env: &Env, home: &Path) -> bool {
    let moved = |file| claude_env::load(file).is_ok_and(|settings| settings.contains_key(PLACE));
    env.auto_memory()
        && config::on(&config::load(home), MEMORY)
        && !env.settings().iter().any(|file| moved(file))
        && !written(&env.claude)
}

pub fn memory(f: &Facts) -> Group {
    let group = Group::new(MEMORY);
    if !f.spare_memory {
        return group.say("Claude Code's own memory is off or in use");
    }
    if !f.enough {
        return group.say(THIN);
    }
    let mut group = group.say("Claude Code's own memory holds no note, Wisply's memory keeps them").say(format!(
        "off saves about {} tokens per request ({} of the cost)",
        short(LOAD_TOKENS),
        share(f, LOAD_TOKENS)
    ));
    group.changes.push(Change {
        group: MEMORY,
        path: vec![SWITCH.to_string()],
        after: json!(false),
        why: "no note in it, Wisply's memory stays on".to_string(),
    });
    group
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::super::check::tests::scratch;
    use super::super::plan::tests::{busy, facts};
    use super::*;

    #[test]
    fn only_a_memory_without_notes_is_spare() {
        let (root, env) = scratch("spare");
        let home = root.join("home");
        fs::create_dir_all(&home).unwrap();
        assert!(spare(&env, &home));
        fs::write(home.join("config.json"), r#"{"memory":false}"#).unwrap();
        assert!(!spare(&env, &home), "without Wisply's memory nothing would keep notes");
        fs::remove_file(home.join("config.json")).unwrap();
        let settings = env.claude.join("settings.json");
        fs::write(&settings, r#"{"autoMemoryDirectory":"D:/notes"}"#).unwrap();
        assert!(!spare(&env, &home), "its notes are in another folder");
        fs::write(&settings, r#"{"autoMemoryEnabled":false}"#).unwrap();
        assert!(!spare(&env, &home), "it is off already");
        fs::write(&settings, "{}").unwrap();
        let notes = env.claude.join("projects").join("C--work").join(MEMORY);
        fs::create_dir_all(&notes).unwrap();
        assert!(spare(&env, &home), "an empty folder holds no note");
        fs::write(notes.join("MEMORY.md"), "- one").unwrap();
        assert!(!spare(&env, &home));
        fs::remove_file(notes.join("MEMORY.md")).unwrap();
        let helper = env.claude.join(HELPER_NOTES).join("reviewer");
        fs::create_dir_all(&helper).unwrap();
        fs::write(helper.join("MEMORY.md"), "- two").unwrap();
        assert!(!spare(&env, &home), "a helper keeps notes there");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn a_spare_memory_is_switched_off_once_there_is_a_history() {
        let sessions = busy("git-flow", "iris");
        let settings = Map::new();
        let used = facts(&sessions, &settings);
        assert_eq!(memory(&used).lines, ["Claude Code's own memory is off or in use"]);
        let group = memory(&Facts { spare_memory: true, ..facts(&sessions, &settings) });
        assert!(group.lines[1].starts_with("off saves about 890 tokens per request ("), "{}", group.lines[1]);
        assert_eq!((group.changes[0].path.join("."), &group.changes[0].after), (SWITCH.to_string(), &json!(false)));
        let young = memory(&Facts { spare_memory: true, ..facts(&sessions[8..], &settings) });
        assert!(young.changes.is_empty() && young.lines == [THIN], "{:?}", young.lines);
    }
}
