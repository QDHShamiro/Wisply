//! Refuses Playwright, Puppeteer and Selenium when the user wants every browser task done by Wisply
//! (`wisply config no_playwright on`). Wisply's own check runs before each command and file change anyway, so this costs
//! no second program start, unlike a hook of the user's own.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::{Value, json};

pub const SWITCH: &str = "no_playwright";
const TOOLS: [&str; 5] = ["Bash", "Write", "Edit", "MultiEdit", "NotebookEdit"];
const TEXTS: [&str; 4] = ["command", "content", "new_string", "new_source"];
/// Nearly every call has none of these, and then no pattern is looked at.
const NAMES: [&str; 6] = ["playwright", "puppeteer", "selenium", "chromedriver", "webdriver", ".launch"];
const SAY: &str = "Playwright, Puppeteer and Selenium are switched off here (wisply config no_playwright): the user wants \
Wisply for every browser task, tests and screenshots too. Use wisply open <url>, snap, click, fill, expect \"text\", shot, \
console, net or js; without a window: wisply headless start; a test with proof: wisply proof start|stop|review; several \
steps: one wisply codemode script. Only the user may switch this off.";

static USE: LazyLock<Regex> = LazyLock::new(|| {
    let parts = [
        r"npx\s+(-y\s+)?(@playwright/\S+|playwright|puppeteer)",
        r"playwright\s+(test|install|codegen|show-report)",
        r"\b(npm|pnpm|yarn|bun)\s+(i|install|add)\b[^\n]*\b(playwright|puppeteer|selenium)",
        r"pip3?\s+install[^\n]*\b(playwright|selenium|pyppeteer)",
        r#"from\s+['"]@?(playwright|puppeteer)"#,
        r#"(require|import)\s*\(\s*['"]@?(playwright|puppeteer|selenium)"#,
        r"\b(from|import)\s+(playwright|selenium|pyppeteer)\b",
        r"(chromium|firefox|webkit|puppeteer)\.launch",
        r"webdriver\.(Chrome|Firefox|Edge)|chromedriver",
    ];
    Regex::new(&format!("(?i){}", parts.join("|"))).expect("rivals")
});
/// Looking at it or taking it out again is fine.
static ASIDE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\s*(grep|rg|ls|cat|head|tail|find|git|gh|rm|wisply (recall|forget|remember))\b|\b(remove|uninstall)\b",
    )
    .expect("aside")
});

/// A text for people may name them.
const NOTES: [&str; 3] = [".md", ".txt", ".rst"];

/// The commands of a line, each by itself: behind a harmless one stands another. A text in quotes stays whole.
fn commands(line: &str) -> Vec<&str> {
    let (mut all, mut from, mut open, mut escaped) = (Vec::new(), 0, None, false);
    for (at, c) in line.char_indices() {
        match open {
            _ if escaped => escaped = false,
            _ if c == '\\' && open != Some('\'') => escaped = true,
            Some(quote) if c == quote => open = None,
            Some(_) => {}
            None if matches!(c, '"' | '\'') => open = Some(c),
            None if matches!(c, ';' | '&' | '|' | '\n') => {
                all.push(&line[from..at]);
                from = at + 1;
            }
            None => {}
        }
    }
    all.push(&line[from..]);
    all
}

/// Whether a command, a script or the text of a file uses one of them.
pub fn used(text: &str) -> bool {
    let low = text.to_ascii_lowercase();
    NAMES.iter().any(|n| low.contains(n)) && USE.is_match(text)
}

/// Why this text is refused; None when it is fine or nobody switched the lock on.
pub fn refusal(home: &Path, text: &str) -> Option<&'static str> {
    let locked = || crate::progress::switched(&home.join("config.json"), SWITCH) == Some(true);
    (used(text) && locked()).then_some(SAY)
}

/// The answer to a call that would write or run one of them.
pub fn hook(home: &Path, event: &Value) -> Option<String> {
    if event["hook_event_name"] != "PreToolUse" || !TOOLS.iter().any(|t| event["tool_name"] == *t) {
        return None;
    }
    let input = &event["tool_input"];
    if input["file_path"].as_str().is_some_and(|path| NOTES.iter().any(|end| path.ends_with(end))) {
        return None;
    }
    // A command only looks when each of its parts that names one of them does.
    if let Some(line) = input["command"].as_str().filter(|line| used(line)) {
        let mut named = commands(line).into_iter().filter(|part| used(part)).peekable();
        if named.peek().is_some() && named.all(|part| ASIDE.is_match(part)) {
            return None;
        }
    }
    let edits = input["edits"].as_array().into_iter().flatten().map(|e| &e["new_string"]);
    let texts = TEXTS.iter().map(|key| &input[*key]).chain(edits).filter_map(Value::as_str);
    let why = texts.into_iter().find_map(|text| refusal(home, text))?;
    Some(
        json!({"hookSpecificOutput": {
            "hookEventName": "PreToolUse", "permissionDecision": "deny", "permissionDecisionReason": why}})
        .to_string(),
    )
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn call(tool: &str, input: Value) -> Value {
        json!({"hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": input})
    }

    #[test]
    fn using_one_is_seen_and_talking_about_it_is_not() {
        for text in [
            "npx playwright test",
            "npx -y @playwright/mcp@latest",
            "npm install -D @playwright/test",
            "pip install selenium",
            "import { test } from '@playwright/test'",
            "const p = require(\"puppeteer\")",
            "await import('playwright')",
            "from selenium import webdriver",
            "browser = await chromium.launch()",
            "driver = webdriver.Chrome()",
        ] {
            assert!(used(text), "{text}");
        }
        for text in
            ["cargo test", "we do not use Playwright here", "app.launch()", "npm install react", "# selenium: a metal"]
        {
            assert!(!used(text), "{text}");
        }
    }

    #[test]
    fn it_refuses_only_when_switched_on_and_never_to_look_or_to_remove() {
        let home = std::env::temp_dir().join(format!("wisply-rivals-{}", std::process::id()));
        fs::create_dir_all(&home).unwrap();
        let run = call("Bash", json!({"command": "npx playwright test"}));
        assert_eq!(hook(&home, &run), None, "nobody switched it on");
        fs::write(home.join("config.json"), r#"{"no_playwright": true}"#).unwrap();
        let out: Value = serde_json::from_str(&hook(&home, &run).unwrap()).unwrap();
        assert_eq!(out["hookSpecificOutput"]["permissionDecision"], "deny");
        let edit = json!({"edits": [{"new_string": "a"}, {"new_string": "import playwright"}]});
        assert!(hook(&home, &call("MultiEdit", edit)).is_some());
        assert!(hook(&home, &call("Write", json!({"content": "import selenium"}))).is_some());
        for fine in [
            "grep -rn 'npx playwright' .",
            r#"cd app && grep -rnE "npx playwright|npx puppeteer; x" . | head"#,
            "npm uninstall playwright",
            "wisply recall npx playwright",
            "git commit -m 'Drop npx playwright test'",
            "ls",
        ] {
            assert_eq!(hook(&home, &call("Bash", json!({"command": fine}))), None, "{fine}");
        }
        for hidden in [
            "rm -rf out; npx playwright test",
            "cat package.json && npm install puppeteer",
            "git pull\nnpx playwright test | tail -5",
            "python - <<'EOF'\nfrom selenium import webdriver\nEOF",
            "node -e \"require('puppeteer')\"",
        ] {
            assert!(hook(&home, &call("Bash", json!({"command": hidden}))).is_some(), "{hidden}");
        }
        let note = json!({"file_path": "docs/tests.md", "content": "Before: `npx playwright test`"});
        assert_eq!(hook(&home, &call("Write", note)), None, "a text for people");
        assert_eq!(hook(&home, &call("Read", json!({"content": "import playwright"}))), None);
        let _ = fs::remove_dir_all(home);
    }
}
