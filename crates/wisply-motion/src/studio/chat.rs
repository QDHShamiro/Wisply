//! The chat of the editor: hands a wish to an AI program that is installed
//! here (Claude Code or Codex). It gets the motion tools and nothing else.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use motion_core::Project;
use serde_json::{Value, json};

use super::{lock, stamp};

const AIS: [(&str, &str, &str); 5] = [
    ("claude", "", "Claude"),
    ("claude", "opus", "Claude Opus"),
    ("claude", "sonnet", "Claude Sonnet"),
    ("claude", "haiku", "Claude Haiku"),
    ("codex", "", "Codex"),
];
const RULES: &str = "You edit one video project in Wisply Motion for the person in front of it. Use only the motion \
tools. Call `info` first, then change what was asked for and nothing else; prefer one `apply` with several ops. Keep \
edits the person made by hand. Answer in the language of the person, in one or two short sentences: what changed.";
const KEPT: usize = 60;

#[derive(Default)]
struct Talk {
    lines: Vec<Value>,
    child: Option<Child>,
    busy: bool,
    /// Goes up with every wish, so an old answer cannot end a new one.
    turn: u64,
    /// The running conversation of Claude Code.
    session: Option<String>,
    /// The project and its time before the last wish.
    before: Option<(Project, String)>,
}

#[derive(Default)]
pub struct Chat {
    talk: Arc<Mutex<Talk>>,
}

fn find(name: &str) -> Option<PathBuf> {
    let ends: &[&str] = if cfg!(windows) { &[".exe", ".cmd"] } else { &[""] };
    let dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    ends.iter().flat_map(|e| dirs.iter().map(move |d| d.join(format!("{name}{e}")))).find(|p| p.is_file())
}

pub fn installed() -> Vec<Value> {
    let here: Vec<&str> = ["claude", "codex"].into_iter().filter(|n| find(n).is_some()).collect();
    let list = AIS.iter().filter(|a| here.contains(&a.0));
    list.map(|(p, m, name)| json!({ "id": format!("{p}:{m}"), "name": name })).collect()
}

fn command(ai: &str, model: &str, session: Option<&str>) -> Result<Command> {
    let program = find(ai).with_context(|| format!("{ai} is not installed"))?;
    let me = std::env::current_exe()?;
    let mut c = motion_media::proc::command(program);
    if ai == "claude" {
        let servers = json!({ "mcpServers": { "motion": { "command": me, "args": ["mcp"] } } });
        c.args(["-p", "--output-format", "stream-json", "--verbose", "--strict-mcp-config", "--mcp-config"]);
        c.arg(servers.to_string()).args(["--tools", "", "--allowedTools", "mcp__motion", "--system-prompt", RULES]);
        if !model.is_empty() {
            c.args(["--model", model]);
        }
        if let Some(s) = session {
            c.args(["--resume", s]);
        }
    } else {
        let path = json!(me).to_string();
        c.args(["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only", "-c"]);
        c.arg(format!("mcp_servers.motion.command={path}")).args(["-c", "mcp_servers.motion.args=[\"mcp\"]"]);
        c.args(["-c", "mcp_servers.motion.default_tools_approval_mode=\"approve\"", "-"]);
    }
    Ok(c)
}

/// What a line of the program's output says: a text, a step or its session.
fn heard(line: &str) -> Vec<(&'static str, String)> {
    let Ok(v) = serde_json::from_str::<Value>(line) else { return Vec::new() };
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    let mut out = Vec::new();
    match v["type"].as_str() {
        Some("system") => out.push(("session", text(&v["session_id"]))),
        Some("assistant") => {
            for part in v["message"]["content"].as_array().into_iter().flatten() {
                match part["type"].as_str() {
                    Some("text") => out.push(("ai", text(&part["text"]))),
                    Some("tool_use") => out.push(("step", text(&part["name"]).replace("mcp__motion__", ""))),
                    _ => {}
                }
            }
        }
        Some("result") if v["is_error"] == true => out.push(("error", text(&v["result"]))),
        Some("item.completed") => match v["item"]["type"].as_str() {
            Some("agent_message") => out.push(("ai", text(&v["item"]["text"]))),
            Some("mcp_tool_call") => out.push(("step", text(&v["item"]["tool"]))),
            _ => {}
        },
        Some("turn.failed") => out.push(("error", text(&v["error"]["message"]))),
        _ => {}
    }
    out.retain(|(_, s)| !s.trim().is_empty());
    out
}

impl Talk {
    fn say(&mut self, who: &str, text: &str) {
        self.lines.push(json!({ "who": who, "text": text }));
        let over = self.lines.len().saturating_sub(KEPT);
        self.lines.drain(..over);
    }
}

impl Chat {
    pub fn state(&self, project: &Path) -> Value {
        let t = lock(&self.talk);
        let changed = t.before.as_ref().is_some_and(|(_, s)| *s != stamp(project));
        json!({ "busy": t.busy, "lines": t.lines, "undo": changed && !t.busy })
    }

    /// Brings the project back to how it was before the last wish, as one
    /// edit that can be undone too.
    pub fn undo(&self, project: &Path) -> Result<()> {
        let mut t = lock(&self.talk);
        if t.busy {
            bail!("the AI is still working");
        }
        let (before, _) = t.before.take().context("nothing to undo")?;
        let mut doc = crate::store::Doc::open(project)?;
        let now = std::mem::replace(&mut doc.project, before);
        doc.commit(&now, "undo chat")
    }

    pub fn stop(&self) {
        let mut t = lock(&self.talk);
        if let Some(c) = &mut t.child {
            motion_media::proc::kill(c);
        }
    }

    /// Starts on a wish; `about` says what is selected and where the
    /// playhead is.
    pub fn ask(&self, project: &Path, ai: &str, wish: &str, about: &str) -> Result<()> {
        let Some((program, model, _)) = AIS.iter().find(|a| format!("{}:{}", a.0, a.1) == ai) else {
            bail!("pick an AI first");
        };
        if wish.trim().is_empty() {
            bail!("say what should change");
        }
        let mut t = lock(&self.talk);
        if t.busy {
            bail!("one wish at a time");
        }
        let mut cmd = command(program, model, t.session.as_deref())?;
        cmd.current_dir(crate::store::base_of(project));
        cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let mut child = cmd.spawn().with_context(|| format!("{program} does not start"))?;
        let errors = motion_media::proc::drain_stderr(child.stderr.take());
        let out = child.stdout.take().context("no output")?;
        let mut input = child.stdin.take().context("no input")?;
        let rules = if *program == "codex" { format!("{RULES}\n\n") } else { String::new() };
        let text = format!("{rules}Project: {}\n{about}\n\n{wish}", project.display());
        t.before = Some((Project::load(project)?, stamp(project)));
        t.say("you", wish);
        t.child = Some(child);
        t.busy = true;
        t.turn += 1;
        let (turn, talk) = (t.turn, self.talk.clone());
        drop(t);
        std::thread::spawn(move || {
            let _ = input.write_all(text.as_bytes());
            drop(input);
            let mut answered = false;
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                for (who, text) in heard(&line) {
                    let mut t = lock(&talk);
                    if who == "session" {
                        t.session = Some(text);
                    } else {
                        answered |= who != "step";
                        t.say(who, &text);
                    }
                }
            }
            let child = lock(&talk).child.take();
            let fine = child.and_then(|mut c| c.wait().ok()).is_some_and(|s| s.success());
            let errors = errors.join().unwrap_or_default();
            let mut t = lock(&talk);
            if t.turn != turn {
                return;
            }
            if !fine && !answered {
                let last = errors.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("stopped");
                t.say("error", last);
                t.session = None;
            }
            t.busy = false;
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_of_both_programs_are_understood() {
        let claude = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","name":"mcp__motion__apply"},{"type":"text","text":"Done."}]}}"#;
        assert_eq!(heard(claude), [("step", "apply".into()), ("ai", "Done.".into())]);
        let codex = r#"{"type":"item.completed","item":{"type":"agent_message","text":"Done."}}"#;
        assert_eq!(heard(codex), [("ai", "Done.".into())]);
        assert!(heard("not json").is_empty());
    }

    #[test]
    fn an_unknown_ai_is_refused() {
        let e = Chat::default().ask(Path::new("a.motion.json"), "rm:", "hi", "").unwrap_err();
        assert!(e.to_string().contains("pick an AI"));
    }
}
