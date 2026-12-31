//! A tool of a server as one line: what it takes and what it does. The full schema stays out of the chat.

use serde_json::Value;

use super::find::loose;

const LINE: usize = 110;
const ABOUT: usize = 400;
const DEEP: usize = 3;
const KEYS: usize = 12;
const CHOICES: usize = 10;
const LISTED: usize = 40;

pub fn first(text: &str, max: usize) -> String {
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let end = flat.match_indices(". ").map(|(at, _)| at + 1).find(|at| *at > 12).unwrap_or(flat.len());
    clip(&flat[..end], max)
}

fn clip(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let cut: String = text.chars().take(max).collect();
    format!("{}...", cut.rsplit_once(' ').map_or(cut.as_str(), |(head, _)| head).trim_end())
}

fn followed<'a>(schema: &'a Value, root: &'a Value) -> &'a Value {
    let mut at = schema;
    for _ in 0..DEEP {
        let Some(path) = at["$ref"].as_str().and_then(|r| r.strip_prefix('#')) else { break };
        let Some(next) = root.pointer(path) else { break };
        at = next;
    }
    at
}

fn joined(mut kinds: Vec<String>) -> String {
    kinds.retain(|k| k != "null");
    let mut out: Vec<String> = Vec::new();
    for kind in kinds {
        if !out.contains(&kind) {
            out.push(kind);
        }
    }
    if out.is_empty() { "any".into() } else { out.join("|") }
}

fn quoted(key: &str) -> String {
    let word = key.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if word && !key.starts_with(|c: char| c.is_ascii_digit()) { key.into() } else { format!("\"{key}\"") }
}

fn fields(schema: &Value, root: &Value, deep: usize) -> Vec<String> {
    let needed = |key: &str| schema["required"].as_array().is_some_and(|r| r.iter().any(|v| v == key));
    let mut all: Vec<(&String, &Value)> = schema["properties"].as_object().into_iter().flatten().collect();
    // Values by position fill the needed ones first.
    all.sort_by_key(|(key, _)| !needed(key));
    all.into_iter()
        .map(|(key, v)| format!("{}{}: {}", quoted(key), if needed(key) { "" } else { "?" }, kind(v, root, deep)))
        .collect()
}

fn kind(schema: &Value, root: &Value, deep: usize) -> String {
    let schema = followed(schema, root);
    if let Some(one) = schema.get("const") {
        return one.to_string();
    }
    if let Some(all) = schema["enum"].as_array() {
        let mut shown: Vec<String> = all.iter().take(CHOICES).map(Value::to_string).collect();
        if all.len() > CHOICES {
            shown.push("...".into());
        }
        return joined(shown);
    }
    for key in ["anyOf", "oneOf"] {
        if let Some(all) = schema[key].as_array() {
            return joined(all.iter().map(|one| kind(one, root, deep)).collect());
        }
    }
    if let Some([one]) = schema["allOf"].as_array().map(Vec::as_slice) {
        return kind(one, root, deep);
    }
    if let Some(many) = schema["type"].as_array() {
        let one = |t: &Value| {
            let mut single = schema.clone();
            single["type"] = t.clone();
            kind(&single, root, deep)
        };
        return joined(many.iter().map(one).collect());
    }
    match schema["type"].as_str() {
        Some("integer") => "number".into(),
        Some("array") => {
            let of = kind(&schema["items"], root, deep.saturating_sub(1));
            if of.contains('|') { format!("({of})[]") } else { format!("{of}[]") }
        }
        Some("object") | None if schema["properties"].is_object() => {
            let all = if deep == 0 { Vec::new() } else { fields(schema, root, deep - 1) };
            if all.is_empty() || all.len() > KEYS { "object".into() } else { format!("{{{}}}", all.join(", ")) }
        }
        Some(other) => other.into(),
        None => "any".into(),
    }
}

pub fn name(tool: &Value) -> &str {
    tool["name"].as_str().unwrap_or("")
}

pub fn signature(tool: &Value) -> String {
    let schema = &tool["inputSchema"];
    let inner = fields(schema, schema, DEEP - 1).join(", ");
    let call = quoted(name(tool));
    if inner.is_empty() { format!("{call}()") } else { format!("{call}({{{inner}}})") }
}

fn told(tool: &Value) -> &str {
    tool["description"].as_str().or_else(|| tool["title"].as_str()).unwrap_or("")
}

pub fn line(tool: &Value) -> String {
    format!("{}  {}", signature(tool), first(told(tool), LINE)).trim_end().to_string()
}

pub fn list(title: &str, about: &str, tools: &[&Value]) -> String {
    let mut out = vec![title.to_string()];
    if !about.is_empty() {
        out.push(clip(&about.split_whitespace().collect::<Vec<_>>().join(" "), ABOUT));
    }
    out.extend(tools.iter().take(LISTED).map(|t| line(t)));
    if tools.len() > LISTED {
        let rest: Vec<&str> = tools[LISTED..].iter().map(|t| name(t)).collect();
        out.push(format!("and {}: {}", rest.len(), rest.join(", ")));
    }
    out.join("\n")
}

/// All about one tool, with what its author wrote about every value.
pub fn full(tool: &Value) -> String {
    let schema = &tool["inputSchema"];
    let mut out = vec![signature(tool), told(tool).trim().to_string()];
    for (key, v) in schema["properties"].as_object().into_iter().flatten() {
        let v = followed(v, schema);
        let mut about = v["description"].as_str().unwrap_or("").split_whitespace().collect::<Vec<_>>().join(" ");
        if let Some(usual) = v.get("default").filter(|d| !d.is_null()) {
            about.push_str(&format!(" (default {usual})"));
        }
        if !about.trim().is_empty() {
            out.push(format!("  {key}: {}", about.trim()));
        }
    }
    if tool["outputSchema"].is_object() {
        out.push(format!("gives {}", kind(&tool["outputSchema"], &tool["outputSchema"], DEEP)));
    }
    out.retain(|l| !l.is_empty());
    out.join("\n")
}

/// The given values as the object the tool wants: one object as it is, others by their place.
pub fn arguments(tool: &Value, given: &[Value]) -> Result<Value, String> {
    let schema = &tool["inputSchema"];
    let none = serde_json::Map::new();
    let known = schema["properties"].as_object().unwrap_or(&none);
    let needed: Vec<&str> = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let mut args = serde_json::Map::new();
    if let [Value::Object(one)] = given {
        for (key, v) in one {
            // `filePath` for `file_path`: the meaning is clear, so it is not worth another round.
            let near = || known.keys().find(|k| loose(k) == loose(key) && !one.contains_key(*k));
            let key = if known.contains_key(key) { key } else { near().unwrap_or(key) };
            args.insert(key.clone(), v.clone());
        }
    } else {
        let rest = known.keys().map(String::as_str).filter(|k| !needed.contains(k));
        let mut places = needed.iter().copied().chain(rest);
        for v in given {
            let Some(place) = places.next() else {
                return Err(format!("{} takes no {} values", name(tool), given.len()));
            };
            if !v.is_null() {
                args.insert(place.to_string(), v.clone());
            }
        }
    }
    let missing: Vec<&str> = needed.into_iter().filter(|k| !args.contains_key(*k)).collect();
    if missing.is_empty() { Ok(Value::Object(args)) } else { Err(format!("{} is missing", missing.join(", "))) }
}

/// How well a tool fits the words: its name counts most, then its server, then what is said about it.
pub fn score(server: &str, tool: &Value, words: &[String]) -> usize {
    let (server, own) = (server.to_lowercase(), name(tool).to_lowercase());
    let told = told(tool).to_lowercase();
    let mut hit = 0;
    let mut sum = 0;
    for word in words {
        let points = if own.contains(word.as_str()) {
            6
        } else if server.contains(word.as_str()) {
            4
        } else if told.contains(word.as_str()) {
            if first(&told, usize::MAX).contains(word.as_str()) { 3 } else { 1 }
        } else {
            0
        };
        hit += usize::from(points > 0);
        sum += points;
    }
    sum * hit
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn tool() -> Value {
        json!({"name": "render", "description": "Draws a model. Slow for big ones.", "inputSchema": {
        "$defs": {"View": {"enum": ["front", "top"]}},
        "type": "object", "required": ["script"], "properties": {
            "size": {"type": "integer", "default": 512, "description": "Edge in pixels"},
            "script": {"type": "string"},
            "views": {"type": "array", "items": {"$ref": "#/$defs/View"}},
            "file_path": {"anyOf": [{"type": "string"}, {"type": "null"}]},
            "box": {"type": "object", "required": ["x"], "properties": {"x": {"type": "number"}, "y": {"type": ["number", "null"]}}}
        }}})
    }

    #[test]
    fn a_tool_becomes_one_line() {
        let want = "render({script: string, size?: number, views?: (\"front\"|\"top\")[], file_path?: string, \
                    box?: {x: number, y?: number}})  Draws a model.";
        assert_eq!(line(&tool()), want);
        assert_eq!(line(&json!({"name": "get-all"})), "\"get-all\"()");
        assert!(full(&tool()).contains("Slow for big ones.\n  size: Edge in pixels (default 512)"));
    }

    #[test]
    fn values_find_their_place() {
        let t = tool();
        assert_eq!(arguments(&t, &[json!("cube")]), Ok(json!({"script": "cube"})));
        assert_eq!(arguments(&t, &[json!("cube"), json!(64)]), Ok(json!({"script": "cube", "size": 64})));
        let given = [json!({"script": "a", "filePath": "x.png"})];
        assert_eq!(arguments(&t, &given), Ok(json!({"script": "a", "file_path": "x.png"})));
        assert_eq!(arguments(&t, &[json!({"size": 3})]), Err("script is missing".into()));
        assert_eq!(arguments(&t, &[]), Err("script is missing".into()));
    }

    #[test]
    fn the_name_counts_more_than_the_text() {
        let words = ["draws".to_string(), "model".to_string()];
        let other = json!({"name": "model_list", "description": "All of them"});
        assert!(score("cad", &tool(), &words) > score("cad", &other, &words));
        assert_eq!(score("cad", &other, &["price".to_string()]), 0);
    }
}
