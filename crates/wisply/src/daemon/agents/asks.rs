//! What an AI asks a session on the direct way: leave for a tool, a question of its own, or a yes to its plan.

use serde_json::{Value, json};
use wisply_core::Fail;

use super::chat;

/// Goes to Claude in front of a reason, and tells the talk where the words of the user start.
pub const NO_AND: &str = "The user said no, and: ";
const PLAN: &str = "ExitPlanMode";
const QUESTIONS: &str = "AskUserQuestion";
const NO: &str = "The user does not want this. Stop here and wait for what they say.";
/// The modes a plan can go on in, in the order of the choices.
const AFTER_PLAN: &[(&str, &str)] = &[
    ("auto", "Yes, and go on in auto mode"),
    ("acceptEdits", "Yes, and edit files without asking"),
    ("default", "Yes, but ask before every edit"),
];

pub struct Ask {
    pub id: String,
    tool: String,
    input: Value,
    /// What Claude Code offers to allow from now on.
    offers: Vec<Value>,
    /// The answers another AI gives to choose from, each with its id.
    choices: Vec<(String, String)>,
    /// The questions answered so far, each with its answer.
    given: Vec<(String, String)>,
}

/// One rule Claude Code offers to keep, in words.
fn offer(o: &Value) -> Option<String> {
    let span = match o["destination"].as_str()? {
        "session" => "in this session",
        "userSettings" => "in all projects",
        _ => "in this project",
    };
    match o["type"].as_str()? {
        "addRules" if o["behavior"] == "allow" => {
            let rules = o["rules"].as_array()?.iter().map(|r| {
                let tool = r["toolName"].as_str().unwrap_or("this");
                r["ruleContent"].as_str().map_or_else(|| tool.to_string(), |c| format!("{tool}({c})"))
            });
            Some(format!("always allow {} {span}", rules.collect::<Vec<_>>().join(", ")))
        }
        "setMode" if o["mode"] == "acceptEdits" => Some(format!("allow every edit {span}")),
        "setMode" => Some(format!("change to {} mode", o["mode"].as_str()?)),
        "addDirectories" => {
            let dirs = o["directories"].as_array()?.iter().filter_map(Value::as_str).collect::<Vec<_>>();
            Some(format!("allow work in {} {span}", dirs.join(", ")))
        }
        _ => None,
    }
}

fn allow(input: &Value, more: &[Value]) -> Value {
    let mut v = json!({"behavior": "allow", "updatedInput": input});
    if !more.is_empty() {
        v["updatedPermissions"] = json!(more);
    }
    v
}

impl Ask {
    pub fn new(id: &str, request: &Value) -> Ask {
        let suggested = request["permission_suggestions"].as_array().into_iter().flatten();
        let choices = request["options"].as_array().into_iter().flatten();
        let choice = |o: &Value| Some((o["optionId"].as_str()?.to_string(), o["name"].as_str()?.to_string()));
        Ask {
            id: id.to_string(),
            tool: request["tool_name"].as_str().unwrap_or("a tool").to_string(),
            input: request["input"].clone(),
            // One without words is never taken along with a yes to the others.
            offers: suggested.filter(|o| offer(o).is_some()).cloned().collect(),
            choices: choices.filter_map(choice).collect(),
            given: Vec::new(),
        }
    }

    /// Names one question, so that an answer never lands on the next one.
    pub fn key(&self) -> String {
        format!("{}:{}", self.id, self.given.len())
    }

    pub fn waits(&self) -> &'static str {
        match self.tool.as_str() {
            QUESTIONS => "your answer",
            PLAN => "your yes to the plan",
            _ => "your leave",
        }
    }

    fn question(&self) -> &Value {
        &self.input["questions"][self.given.len()]
    }

    /// All offers together are one choice, like on the screen of Claude Code.
    fn always(&self) -> Option<String> {
        let parts: Vec<String> = self.offers.iter().filter_map(offer).collect();
        (!parts.is_empty()).then(|| format!("Yes, and {}", parts.join(", ")))
    }

    /// The choices, each with what it means.
    fn options(&self) -> Vec<(String, String)> {
        let plain = |text: &str| (text.to_string(), String::new());
        if !self.choices.is_empty() {
            return self.choices.iter().map(|(_, name)| plain(name)).collect();
        }
        match self.tool.as_str() {
            QUESTIONS => {
                let text = |v: &Value| v.as_str().unwrap_or("").to_string();
                let options = self.question()["options"].as_array().into_iter().flatten();
                options.map(|o| (text(&o["label"]), text(&o["description"]))).collect()
            }
            PLAN => AFTER_PLAN.iter().map(|(_, label)| plain(label)).chain([plain("No, keep planning")]).collect(),
            _ => {
                let always = self.always().map(|a| plain(&a));
                [plain("Yes, this time")].into_iter().chain(always).chain([plain("No")]).collect()
            }
        }
    }

    pub fn json(&self) -> Value {
        let (labels, hints): (Vec<String>, Vec<String>) = self.options().into_iter().unzip();
        let mut v = json!({
            "key": self.key(), "options": labels, "hints": hints, "own": self.choices.is_empty() || self.no().is_some(), "many": false, "on": [],
            "waits": self.waits(), "needs": "",
        });
        match self.tool.as_str() {
            QUESTIONS => {
                let (q, all) = (self.question(), self.input["questions"].as_array().map_or(1, Vec::len));
                v["kind"] = json!("question");
                v["title"] = q["header"].clone();
                v["text"] = json!(q["question"].as_str().unwrap_or(""));
                v["many"] = json!(q["multiSelect"] == true);
                if all > 1 {
                    v["step"] = json!([self.given.len() + 1, all]);
                }
            }
            PLAN => {
                v["kind"] = json!("plan");
                v["text"] = json!(self.input["plan"].as_str().unwrap_or(""));
            }
            _ => {
                v["kind"] = json!("tool");
                v["title"] = json!(self.tool);
                v["text"] = json!(chat::what(&self.input));
                v["item"] = chat::tool(&json!({"id": self.id, "name": self.tool, "input": self.input}));
            }
        }
        v
    }

    /// The choice of another AI that says no: own words go to it as a message after that.
    pub fn no(&self) -> Option<usize> {
        const NO: [&str; 6] = ["reject", "deny", "decline", "cancel", "abort", "no"];
        let word = |t: &str| {
            t.split(|c: char| !c.is_alphabetic()).next().is_some_and(|w| NO.contains(&w.to_lowercase().as_str()))
        };
        self.choices.iter().position(|(id, name)| word(id) || word(name)).map(|i| i + 1)
    }

    /// Takes a choice or words of the user's own: the answer for Claude, or nothing while more questions follow.
    pub fn take(&mut self, picked: &[usize], own: &str) -> Result<Option<Value>, Fail> {
        let options = self.options();
        let own = own.trim();
        if own.is_empty() && (picked.is_empty() || picked.iter().any(|n| *n == 0 || *n > options.len())) {
            return Err(Fail::new("there is no such choice"));
        }
        if !self.choices.is_empty() {
            let [one] = picked else { return Err(Fail::new("this question takes one choice")) };
            return Ok(Some(json!({"optionId": self.choices[one - 1].0})));
        }
        if self.tool == QUESTIONS {
            if own.is_empty() && picked.len() > 1 && self.question()["multiSelect"] != true {
                return Err(Fail::new("this question takes one choice"));
            }
            let mut said: Vec<&str> = picked.iter().map(|n| options[n - 1].0.as_str()).collect();
            if !own.is_empty() {
                said.push(own);
            }
            let (said, asked) = (said.join(", "), self.question()["question"].as_str().unwrap_or("").to_string());
            self.given.push((asked, said));
            if self.given.len() < self.input["questions"].as_array().map_or(0, Vec::len) {
                return Ok(None);
            }
            let mut input = self.input.clone();
            input["answers"] =
                self.given.iter().map(|(q, a)| (q.clone(), json!(a))).collect::<serde_json::Map<_, _>>().into();
            return Ok(Some(allow(&input, &[])));
        }
        let last = options.len();
        if !own.is_empty() || picked[0] == last {
            // Without a word on what to do instead, the turn ends here.
            let why = if own.is_empty() { NO.to_string() } else { format!("{NO_AND}{own}") };
            return Ok(Some(json!({"behavior": "deny", "message": why, "interrupt": own.is_empty()})));
        }
        if self.tool == PLAN {
            let mode = json!({"type": "setMode", "mode": AFTER_PLAN[picked[0] - 1].0, "destination": "session"});
            return Ok(Some(allow(&self.input, &[mode])));
        }
        Ok(Some(allow(&self.input, if picked[0] == 1 { &[] } else { &self.offers })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bash() -> Ask {
        let rule = json!({"type": "addRules", "rules": [{"toolName": "Bash", "ruleContent": "npm test:*"}],
            "behavior": "allow", "destination": "localSettings"});
        Ask::new(
            "r1",
            &json!({"tool_name": "Bash", "input": {"command": "npm test"}, "permission_suggestions": [rule]}),
        )
    }

    #[test]
    fn a_tool_is_allowed_once_always_or_not() {
        let v = bash().json();
        assert_eq!(v["options"][1], "Yes, and always allow Bash(npm test:*) in this project");
        assert_eq!((v["options"].as_array().unwrap().len(), v["item"]["more"].as_str()), (3, Some("npm test")));
        let once = bash().take(&[1], "").unwrap().unwrap();
        assert_eq!(once, json!({"behavior": "allow", "updatedInput": {"command": "npm test"}}));
        let always = bash().take(&[2], "").unwrap().unwrap();
        assert_eq!(always["updatedPermissions"][0]["type"], "addRules");
        let no = bash().take(&[3], "").unwrap().unwrap();
        assert!(no["behavior"] == "deny" && no["interrupt"] == true);
        let told = bash().take(&[], "use yarn").unwrap().unwrap();
        assert!(told["interrupt"] == false && told["message"].as_str().unwrap().ends_with("use yarn"));
        assert!(bash().take(&[4], "").is_err() && bash().take(&[], " ").is_err());
    }

    #[test]
    fn another_ai_brings_its_own_choices() {
        let options =
            json!([{"optionId": "a", "name": "Accept", "kind": "allow_once"}, {"optionId": "r", "name": "Reject"}]);
        let ask = || Ask::new("7", &json!({"tool_name": "Bash", "input": {"command": "ls"}, "options": options}));
        let v = ask().json();
        assert_eq!(
            (&v["options"], &v["own"], &v["kind"]),
            (&json!(["Accept", "Reject"]), &json!(true), &json!("tool"))
        );
        assert_eq!((ask().no(), ask().take(&[2], "").unwrap()), (Some(2), Some(json!({"optionId": "r"}))));
        assert!(ask().take(&[1, 2], "").is_err() && ask().take(&[3], "").is_err() && ask().take(&[], "no").is_err());
    }

    #[test]
    fn a_yes_allows_no_more_than_it_says() {
        let rule = |to: &str, kind: &str| json!({"type": kind, "rules": [{"toolName": "Read"}], "behavior": "allow", "destination": to});
        let offers = json!([rule("userSettings", "addRules"), rule("session", "replaceRules")]);
        let ask = || Ask::new("r3", &json!({"tool_name": "Read", "input": {}, "permission_suggestions": offers}));
        assert_eq!(ask().json()["options"][1], "Yes, and always allow Read in all projects");
        let sent = ask().take(&[2], "").unwrap().unwrap();
        assert_eq!(sent["updatedPermissions"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn questions_are_answered_one_after_another() {
        let q = |text: &str, many: bool| {
            json!({"question": text, "header": "H", "multiSelect": many,
                "options": [{"label": "Red", "description": "warm"}, {"label": "Blue", "description": ""}]})
        };
        let input = json!({"questions": [q("Which?", false), q("More?", true)]});
        let mut a = Ask::new("r2", &json!({"tool_name": "AskUserQuestion", "input": input}));
        assert_eq!(
            (a.key(), a.json()["step"].clone(), a.json()["hints"][0].clone()),
            ("r2:0".into(), json!([1, 2]), json!("warm"))
        );
        assert!(a.take(&[1, 2], "").is_err());
        assert_eq!(a.take(&[2], "").unwrap(), None);
        assert!(a.key() == "r2:1" && a.json()["many"] == true);
        let done = a.take(&[1, 2], "Green").unwrap().unwrap();
        assert_eq!(done["updatedInput"]["answers"], json!({"Which?": "Blue", "More?": "Red, Blue, Green"}));
    }

    #[test]
    fn a_plan_goes_on_in_the_chosen_mode() {
        let plan = || Ask::new("r3", &json!({"tool_name": "ExitPlanMode", "input": {"plan": "1. do it"}}));
        assert_eq!(plan().json()["text"], "1. do it");
        assert_eq!(plan().take(&[2], "").unwrap().unwrap()["updatedPermissions"][0]["mode"], "acceptEdits");
        assert_eq!(plan().take(&[4], "").unwrap().unwrap()["behavior"], "deny");
    }
}
