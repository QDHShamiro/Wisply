//! A chat that gets too long is summed up, and that summary is then sent again with every request. Claude Code takes what
//! a `PreCompact` hook prints as wishes for the summary, so Wisply asks for a shorter one that keeps what counts.
use std::path::Path;

use serde_json::Value;

const SWITCH: &str = "short_summary";
const ASK: &str = "Write this summary short: about half of what you would usually write, at most 1,200 words.
If the user gave wishes of their own for this summary, those come first.
Keep word for word: every request, rule, limit and decision of the user that still holds, and open questions.
Keep exact: paths, names, commands, ids, numbers and measured results, errors that are still open, what is done, what \
comes next.
Leave out: code that stands in a file (name path and function instead), the story of errors that are solved (one line \
with cause and fix), and anything said twice in different sections.";

pub fn ask(root: &Path, event: &Value) -> Option<String> {
    let wanted = event["hook_event_name"] == "PreCompact"
        && crate::progress::switched(&root.join("config.json"), SWITCH) != Some(false);
    wanted.then(|| ASK.to_string())
}

#[cfg(test)]
mod tests {
    use std::{env, fs};

    use serde_json::json;

    use super::*;

    #[test]
    fn a_summary_is_asked_to_be_short_until_it_is_switched_off() {
        let root = env::temp_dir().join(format!("wisply-brief-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let compact = json!({"hook_event_name": "PreCompact", "trigger": "auto"});
        assert_eq!(ask(&root, &compact).as_deref(), Some(ASK));
        assert_eq!(ask(&root, &json!({"hook_event_name": "PostCompact"})), None);
        fs::write(root.join("config.json"), r#"{"short_summary": false}"#).unwrap();
        assert_eq!(ask(&root, &compact), None);
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn the_wishes_are_plain_text_of_a_few_lines() {
        assert!(ASK.len() < 900 && ASK.lines().count() == 5, "{}", ASK.len());
        assert!(!ASK.starts_with('{') && !ASK.contains("  "), "{ASK}");
    }
}
