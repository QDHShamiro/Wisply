//! The rules an AI starts with. The main session gets them from `wisply hook start`. Nothing of that reaches a
//! helper it starts (a subagent), and helpers make two of five requests, so the SubagentStart hook tells them the
//! two rules that save requests. Built into both binaries, so it reads its switches from config.json itself.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

/// In English like the names in code: the same 28 questions found their place 25 to 27 times, in German 23 to 26.
pub const SCOUT: &str = "Where or how is something done in code: wisply scout \"<question in English>\" before any \
                         grep or read; it returns checked file:line places. Grep or read directly only for an \
                         exact name or a file you know.";
/// How to write a script is left to `wisply help codemode`: this line costs tokens in every request. The brackets
/// name the two forms Claude Code cannot check beforehand, so it refuses them or asks the user. A big model that was
/// only told to put everything in one call ran into that in 8 of 15 bench runs and had to call again, with the
/// brackets in 3 of 15.
pub const CODEMODE: &str = "Several steps go in one call: independent commands in ONE Bash call joined by ; (no cd \
                            into the folder you are in, file names instead of a for loop), steps that look, \
                            decide or loop as ONE wisply codemode script (first wisply routines -f <word>; how: \
                            wisply help codemode).";

/// What a helper hears before its task. Its answer goes to the AI that sent it, so no word about answers.
pub fn helper(root: &Path, event: &Value) -> Option<String> {
    if event["hook_event_name"].as_str() != Some("SubagentStart") {
        return None;
    }
    let cfg = fs::read(root.join("config.json")).ok().and_then(|raw| serde_json::from_slice::<Value>(&raw).ok());
    let on = |switch: &str| cfg.as_ref().is_none_or(|cfg| cfg[switch] != json!(false));
    let rules: Vec<&str> = [("codemode", CODEMODE), ("scout_hint", SCOUT)]
        .into_iter()
        .filter(|(switch, _)| on(switch))
        .map(|(_, rule)| rule)
        .collect();
    (!rules.is_empty()).then(|| {
        json!({"hookSpecificOutput": {"hookEventName": "SubagentStart", "additionalContext": rules.join("\n")}})
            .to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_hears_the_rules_that_are_on() {
        let home = std::env::temp_dir().join(format!("wisply-startrules-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let start = json!({"hook_event_name": "SubagentStart", "agent_id": "a1", "agent_type": "Explore"});
        let told = helper(&home, &start).expect("rules");
        let told: Value = serde_json::from_str(&told).unwrap();
        assert_eq!(told["hookSpecificOutput"]["hookEventName"], "SubagentStart");
        assert_eq!(told["hookSpecificOutput"]["additionalContext"], format!("{CODEMODE}\n{SCOUT}"));

        fs::write(home.join("config.json"), r#"{"scout_hint": false}"#).unwrap();
        let told = helper(&home, &start).expect("one rule");
        assert!(told.contains("Several steps go in one call") && !told.contains("wisply scout"), "{told}");

        fs::write(home.join("config.json"), r#"{"scout_hint": false, "codemode": false}"#).unwrap();
        assert_eq!(helper(&home, &start), None);
        assert_eq!(helper(&home, &json!({"hook_event_name": "SubagentStop"})), None);
        fs::remove_dir_all(&home).unwrap();
    }
}
