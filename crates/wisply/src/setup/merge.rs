use serde_json::{Map, Value};

/// Takes setup's own change out of a text that was edited after it: setup turned `before` into `after`, `now` is what
/// stands there today. None when the two changes cannot be told apart.
pub fn without(before: &str, after: &str, now: &str) -> Option<String> {
    match [before, after, now].map(object) {
        [Some(old), Some(ours), Some(today)] => {
            let kept = value(Some(&old), Some(&ours), Some(&today)).unwrap_or_else(|| Value::Object(Map::new()));
            let empty = kept.as_object().is_some_and(Map::is_empty) && before.trim().is_empty();
            if empty { Some(String::new()) } else { serde_json::to_string_pretty(&kept).ok().map(|t| t + "\n") }
        }
        _ => lines(before, after, now),
    }
}

fn object(text: &str) -> Option<Value> {
    if text.trim().is_empty() {
        return Some(Value::Object(Map::new()));
    }
    serde_json::from_str::<Value>(text).ok().filter(Value::is_object)
}

fn value(before: Option<&Value>, after: Option<&Value>, now: Option<&Value>) -> Option<Value> {
    if before == after {
        return now.cloned();
    }
    if now == after {
        return before.cloned();
    }
    let (Some(ours), Some(today)) = (after, now) else { return now.cloned() };
    let none = Map::new();
    let kept = match (before, ours, today) {
        (Some(Value::Object(_)) | None, Value::Object(ours), Value::Object(today)) => {
            Value::Object(objects(before.and_then(Value::as_object).unwrap_or(&none), ours, today))
        }
        (Some(Value::Array(_)) | None, Value::Array(ours), Value::Array(today)) => {
            let old = before.and_then(Value::as_array).map_or(&[][..], Vec::as_slice);
            let gone = old.iter().filter(|v| !ours.contains(v) && !today.contains(v));
            let stay = today.iter().filter(|v| old.contains(v) || !ours.contains(v));
            Value::Array(stay.chain(gone).cloned().collect())
        }
        _ => return Some(today.clone()),
    };
    let empty = kept.as_object().is_some_and(Map::is_empty) || kept.as_array().is_some_and(Vec::is_empty);
    (before.is_some() || !empty).then_some(kept)
}

fn objects(old: &Map<String, Value>, ours: &Map<String, Value>, today: &Map<String, Value>) -> Map<String, Value> {
    let gone = old.keys().filter(|key| !today.contains_key(*key));
    let every = today.keys().chain(gone);
    every.filter_map(|key| Some((key.clone(), value(old.get(key), ours.get(key), today.get(key))?))).collect()
}

/// The one block of lines setup wrote is looked for in today's text and put back to what stood there.
fn lines(before: &str, after: &str, now: &str) -> Option<String> {
    let (old, ours): (Vec<&str>, Vec<&str>) =
        (before.split_inclusive('\n').collect(), after.split_inclusive('\n').collect());
    let same = |pairs: &mut dyn Iterator<Item = (&&str, &&str)>| pairs.take_while(|(a, b)| a == b).count();
    let top = same(&mut old.iter().zip(&ours));
    let end = same(&mut old[top..].iter().rev().zip(ours[top..].iter().rev()));
    let block = ours[top..ours.len() - end].concat();
    let was = old[top..old.len() - end].concat();
    if block.trim().is_empty() || now.matches(&block).count() != 1 {
        return None;
    }
    Some(now.replacen(&block, &was, 1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(before: &str, after: &str, now: &str) -> Value {
        serde_json::from_str(&without(before, after, now).unwrap()).unwrap()
    }

    #[test]
    fn later_changes_of_the_user_stay_in_a_settings_file() {
        let before = r#"{"model":"opus","permissions":{"allow":["Bash(git *)"]},"old":1}"#;
        let after = r#"{"model":"opus","permissions":{"allow":["Bash(git *)","Bash(wisply *)"],"deny":["LSP"]},"env":{"WISPLY_BIN":"x"},"statusLine":{"command":"a"}}"#;
        let now = r#"{"model":"sonnet","permissions":{"allow":["Bash(git *)","Bash(wisply *)","Bash(npm *)"],"deny":["LSP"]},"env":{"WISPLY_BIN":"x","MINE":"1"},"statusLine":{"command":"mine"}}"#;
        let want = r#"{"model":"sonnet","permissions":{"allow":["Bash(git *)","Bash(npm *)"]},"env":{"MINE":"1"},"statusLine":{"command":"mine"},"old":1}"#;
        assert_eq!(json(before, after, now), serde_json::from_str::<Value>(want).unwrap());
    }

    #[test]
    fn a_key_the_user_took_away_since_stays_away() {
        assert_eq!(json(r#"{"a":1,"b":1}"#, r#"{"a":2,"b":1}"#, r#"{"b":1}"#), serde_json::json!({"b": 1}));
        assert_eq!(json(r#"{"a":1,"b":1}"#, r#"{"a":1,"b":2}"#, r#"{"b":2}"#), serde_json::json!({"b": 1}));
        assert_eq!(json(r#"{"a":1,"b":1}"#, r#"{"b":1}"#, r#"{"a":3,"b":1}"#), serde_json::json!({"a": 3, "b": 1}));
    }

    #[test]
    fn a_file_setup_made_is_empty_again_or_keeps_only_what_was_added() {
        let after = r#"{"env":{"WISPLY_BIN":"x"}}"#;
        assert_eq!(
            without("", after, r#"{"env":{"WISPLY_BIN":"x"},"model":"opus"}"#).unwrap(),
            "{\n  \"model\": \"opus\"\n}\n"
        );
        assert_eq!(without("", "## Wisply\n- rule\n", "## Wisply\n- rule\n").unwrap(), "");
    }

    #[test]
    fn the_block_in_a_text_goes_and_the_lines_around_it_stay() {
        let (before, after) = ("# Me\n- a\n", "# Me\n- a\n\n## Wisply\n- rule\n");
        let now = "# Me\n- a\n- new\n\n## Wisply\n- rule\n\n## Later\n- b\n";
        assert_eq!(without(before, after, now).unwrap(), "# Me\n- a\n- new\n\n## Later\n- b\n");
        assert_eq!(without(before, after, "# Me\n\n## Wisply\n- my rule\n"), None, "the block itself was edited");
        assert_eq!(without("a\nb\n", "a\n", "a\nc\n"), None, "nothing to look for");
    }
}
