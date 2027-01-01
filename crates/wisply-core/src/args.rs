use std::collections::BTreeMap;

const VALUED: &[&str] = &[
    "f",
    "q",
    "s",
    "d",
    "max",
    "group",
    "match",
    "browser",
    "lang",
    "timeout",
    "width",
    "until",
    "pick",
    "frame",
    "body",
    "method",
    "button",
    "region",
    "delta",
    "file",
    "role",
    "last",
    "on",
    "count",
    "every",
    "from",
    "to",
    "reload",
    "since",
    "seconds",
    "dir",
    "account",
    "name",
    "model",
    "effort",
    "mode",
    "ultracode",
    "threshold",
    "runs",
    "kind",
    "replace",
    "list",
    "project",
    "base",
    "glob",
    "context",
    "include",
    "exclude",
    "exclude-dir",
    "max-count",
    "out",
    "ask",
    "at",
    "fps",
    "title",
    "mtime",
    "task",
    "words",
    "anyway",
    "cmd",
    "ext",
    "goal",
    "grade",
    "input",
    "proof",
    "round",
    "run",
    "size",
    "status",
    "tag",
    "top",
    "why",
    "site",
    "with",
    "prio",
    "server",
    "check",
    "guide",
    "before",
    "tokens",
    "as",
    "skip",
    "fail-on",
    "ai",
    "exe",
    "args",
];
/// Flags one command reads in its own way: with a value, or as a plain switch.
const OWN: &[(&str, &str, bool)] = &[("refactor", "also", true), ("refactor", "before", false), ("test", "env", true)];
const MULTI: &[&str] = &["glob", "include", "exclude", "exclude-dir", "group", "also"];
const ALIAS: &[(&str, &str)] = &[
    ("-f", "f"),
    ("-q", "q"),
    ("-s", "s"),
    ("-d", "d"),
    ("-n", "new"),
    ("-a", "all"),
    ("-y", "yes"),
    ("-e", "errors"),
    ("-g", "gone"),
    ("-m", "media"),
    ("-o", "out"),
];
pub(crate) const SAME: &[(&str, &str)] = &[("batch", "do"), ("video", "watch"), ("sound", "listen")];
/// Words agents type to see how full the plan is: they run `tokens limits`.
pub(crate) const PLAN: &[&str] = &["usage", "limits", "limit", "quota", "plan-usage", "plan_usage", "budget"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Flag {
    On,
    Val(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Call {
    pub name: String,
    pub pos: Vec<String>,
    pub flags: BTreeMap<String, Flag>,
}

impl Call {
    pub fn on(&self, key: &str) -> bool {
        match self.flags.get(key) {
            Some(Flag::On) => true,
            Some(Flag::Val(v)) => !v.is_empty(),
            None => false,
        }
    }

    pub fn val(&self, key: &str) -> Option<&str> {
        match self.flags.get(key) {
            Some(Flag::Val(v)) => Some(v),
            _ => None,
        }
    }

    fn put(&mut self, key: &str, val: &str) {
        match self.flags.get_mut(key) {
            Some(Flag::Val(old)) if MULTI.contains(&key) => {
                old.push(',');
                old.push_str(val);
            }
            _ => {
                self.flags.insert(key.to_string(), Flag::Val(val.to_string()));
            }
        }
    }
}

fn takes_value(command: &str, key: &str) -> bool {
    OWN.iter().find(|(c, k, _)| *c == command && *k == key).map_or_else(|| VALUED.contains(&key), |own| own.2)
}

pub fn parse(argv: &[String]) -> Call {
    let raw = argv.first().map(|a| a.to_lowercase()).unwrap_or_default();
    let name = SAME.iter().find(|(from, _)| *from == raw).map_or(raw, |(_, to)| (*to).to_string());
    let mut call = Call { name, ..Call::default() };
    if PLAN.contains(&call.name.as_str()) {
        call.name = "tokens".into();
        call.pos.push("limits".into());
    }
    let mut i = 1;
    while i < argv.len() {
        let a = argv[i].as_str();
        let mut key = None;
        if let Some(rest) = a.strip_prefix("--").filter(|r| !r.is_empty()) {
            if let Some((k, v)) = rest.split_once('=') {
                call.put(k, v);
                i += 1;
                continue;
            }
            key = Some(rest);
        } else if call.name != "grep" {
            key = ALIAS.iter().find(|(short, _)| *short == a).map(|(_, long)| *long);
        }
        match key {
            None => call.pos.push(a.to_string()),
            Some(k) if takes_value(&call.name, k) && i + 1 < argv.len() && !argv[i + 1].starts_with("--") => {
                let val = argv[i + 1].clone();
                call.put(k, &val);
                i += 1;
            }
            Some(k) => {
                call.flags.insert(k.to_string(), Flag::On);
            }
        }
        i += 1;
    }
    // `click "text=Save"`, as other browser tools write it.
    if ["click", "hover"].contains(&call.name.as_str())
        && let Some(label) = call.pos.first_mut()
        && let Some(own) = label.strip_prefix("text=").map(|t| t.trim_matches(['"', '\'']).to_string())
        && !own.is_empty()
    {
        *label = own;
    }
    if call.name == "find" && !call.pos.is_empty() && !call.flags.contains_key("f") {
        let words = std::mem::take(&mut call.pos).join(" ");
        call.name = "snap".into();
        call.flags.insert("f".into(), Flag::Val(words));
    }
    call
}

pub fn wants_help(argv: &[String]) -> Option<String> {
    let first = argv.first().map(String::as_str)?;
    if ["help", "-h", "--help"].contains(&first) {
        return Some(argv.get(1).cloned().unwrap_or_default());
    }
    let rest = &argv[1..];
    let own = rest.iter().position(|a| a == "--").map_or(rest, |end| &rest[..end]);
    (own.iter().any(|a| a == "--help") || own == ["-h"]).then(|| first.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn argv(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| (*w).to_string()).collect()
    }

    fn val(v: &str) -> Flag {
        Flag::Val(v.to_string())
    }

    #[test]
    fn parses_like_the_2x_daemon() {
        let call = parse(&argv(&["Snap", "-f", "save|draft", "--max", "5", "e3", "--new", "-n"]));
        assert_eq!(call.name, "snap");
        assert_eq!(call.pos, ["e3"]);
        assert_eq!(call.flags.get("f"), Some(&val("save|draft")));
        assert_eq!(call.flags.get("max"), Some(&val("5")));
        assert_eq!(call.flags.get("new"), Some(&Flag::On));
        let call = parse(&argv(&["grep", "-f", "x", "--glob", "*.rs", "--glob=*.py", "--max", "--all"]));
        assert_eq!(call.pos, ["-f", "x"]);
        assert_eq!(call.flags.get("glob"), Some(&val("*.rs,*.py")));
        assert_eq!(call.flags.get("max"), Some(&Flag::On));
        assert!(call.on("all") && !call.on("none"));
        assert_eq!(parse(&argv(&["video", "--", "--x=1"])).name, "watch");
        for word in ["usage", "Limits", "quota", "plan-usage", "budget"] {
            let call = parse(&argv(&[word, "--json"]));
            assert_eq!((call.name.as_str(), call.pos[0].as_str()), ("tokens", "limits"), "{word}");
            assert!(crate::names::is_command(&word.to_lowercase()), "{word}");
        }
        let found = parse(&argv(&["find", "Save", "draft"]));
        assert_eq!((found.name.as_str(), found.pos.len(), found.flags.get("f")), ("snap", 0, Some(&val("Save draft"))));
        assert_eq!(parse(&argv(&["find"])).name, "find");
        assert_eq!(parse(&argv(&["click", "text=Save all"])).pos, ["Save all"]);
        assert_eq!(parse(&argv(&["click", "text=\"Save\"", "--yes"])).pos, ["Save"]);
        assert_eq!(parse(&argv(&["fill", "text=Save"])).pos, ["text=Save"]);
        let call = parse(&argv(&["log", "--", "--=v", "-f"]));
        assert_eq!(call.pos, ["--"]);
        assert_eq!(call.flags.get(""), Some(&val("v")));
        assert_eq!(call.flags.get("f"), Some(&Flag::On));
        let call = parse(&argv(&["board", "save", "a.md", "--mtime", "17", "--title", "x y", "--task", "z"]));
        assert_eq!(call.pos, ["save", "a.md"]);
        assert_eq!([call.val("mtime"), call.val("title"), call.val("task")], [Some("17"), Some("x y"), Some("z")]);
        assert_eq!(parse(&[]), Call::default());
    }

    #[test]
    fn a_command_can_read_a_flag_in_its_own_way() {
        let call = parse(&argv(&["refactor", "rename", "a", "b", "--also", "x.rs:1", "--also", "y.rs"]));
        assert_eq!((call.pos.len(), call.val("also")), (3, Some("x.rs:1,y.rs")));
        let call = parse(&argv(&["refactor", "insert", "a", "--before", "fn b() {}"]));
        assert_eq!((call.pos.last().map(String::as_str), call.on("before")), (Some("fn b() {}"), true));
        let call = parse(&argv(&["remember", "--also", "a fact"]));
        assert_eq!((call.pos.as_slice(), call.val("also")), (["a fact".to_string()].as_slice(), None));
        assert_eq!(parse(&argv(&["log", "--before", "9"])).val("before"), Some("9"));
    }

    #[test]
    fn help_is_wanted_like_in_2x() {
        assert_eq!(wants_help(&argv(&["help", "snap"])).as_deref(), Some("snap"));
        assert_eq!(wants_help(&argv(&["--help"])).as_deref(), Some(""));
        assert_eq!(wants_help(&argv(&["snap", "--help"])).as_deref(), Some("snap"));
        assert_eq!(wants_help(&argv(&["snap", "-h"])).as_deref(), Some("snap"));
        assert_eq!(wants_help(&argv(&["snap", "-h", "x"])), None);
        assert_eq!(wants_help(&argv(&["js", "--", "--help"])), None);
        assert_eq!(wants_help(&[]), None);
    }
}
