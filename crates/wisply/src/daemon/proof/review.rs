use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use wisply_core::{Call, Fail};

use super::super::Daemon;
use super::super::claude::{claude_exe, clean};
use super::{DIR, lock, short};
use crate::job::helper::HELPER_ENV;

const REVIEW_WAIT: Duration = Duration::from_secs(360);
const REVIEW_LINES: usize = 15;
const TOOLS: &str = "Read,Glob,Grep";
const TICK: Duration = Duration::from_millis(200);
const REVIEW_PROMPT: &str = "You review the proof of a browser test that another AI agent ran. In this folder: steps.md (every step the agent took, its result and a screenshot after it), errors.md (console errors, exceptions and failed requests while it ran) and the screenshots in steps/. Read steps.md and errors.md, then look at the screenshots that matter. Decide whether the test shows that the feature works as the steps claim. Answer in at most 10 lines: the first line is exactly PASS or FAIL, then the reasons, each with the step number or error it rests on, then what to test again. Do not change any file.";

pub(super) fn newest(home: &Path) -> Option<PathBuf> {
    fs::read_dir(home.join(DIR))
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.join("steps.md").is_file())
        .max_by_key(|p| fs::metadata(p.join("steps.md")).and_then(|m| m.modified()).ok())
}

fn command(model: &str) -> Command {
    let mut cmd = Command::new(claude_exe());
    clean(&mut cmd)
        .args(["-p", REVIEW_PROMPT, "--model", model, "--strict-mcp-config"])
        .args(["--tools", TOOLS, "--allowedTools", TOOLS])
        .envs(HELPER_ENV);
    cmd
}

pub(super) fn run_review(dir: &Path, model: &str) -> Result<String, Fail> {
    let mut cmd = command(model);
    cmd.current_dir(dir).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    crate::credits::apply_here(&mut cmd);
    crate::hidden::hide(&mut cmd);
    let mut child = cmd.spawn().map_err(|e| Fail::hint(format!("cannot start claude: {e}"), "install Claude Code"))?;
    let pipe = |r: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut r) = r {
                let _ = r.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).to_string()
        })
    };
    let out = pipe(child.stdout.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let err = pipe(child.stderr.take().map(|p| Box::new(p) as Box<dyn Read + Send>));
    let t0 = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break s,
            Ok(None) if t0.elapsed() > REVIEW_WAIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fail::new(format!("the review took longer than {} min", REVIEW_WAIT.as_secs() / 60)));
            }
            Ok(None) => thread::sleep(TICK),
            Err(e) => return Err(Fail::new(format!("lost the review: {e}"))),
        }
    };
    let text = out.join().unwrap_or_default();
    if !status.success() || text.trim().is_empty() {
        let why = err.join().unwrap_or_default();
        return Err(Fail::new(format!("the review failed: {}", short(why.lines().last().unwrap_or("no answer"), 200))));
    }
    Ok(text.trim().to_string())
}

pub fn review(d: &Daemon, c: &Call) -> Result<String, Fail> {
    if lock().is_some() {
        return Err(Fail::hint("still proving", "wisply proof stop, then wisply proof review"));
    }
    let dir = match c.pos.get(1) {
        Some(p) => PathBuf::from(p),
        None => {
            newest(&d.home).ok_or_else(|| Fail::hint("no proof yet", "wisply proof start, test, wisply proof stop"))?
        }
    };
    if !dir.join("steps.md").is_file() {
        return Err(Fail::hint(format!("{} holds no proof", dir.display()), "wisply proof review <proof folder>"));
    }
    let model = c.val("model").filter(|m| !m.is_empty()).unwrap_or("opus");
    let text = run_review(&dir, model)?;
    fs::write(dir.join("review.md"), format!("# Review ({model})\n\n{text}\n"))
        .map_err(|e| Fail::new(format!("cannot write review.md: {e}")))?;
    let lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).take(REVIEW_LINES).collect();
    Ok(format!("review by {model}:\n{}\nsaved {}", lines.join("\n"), dir.join("review.md").display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_review_loads_only_its_three_tools() {
        let cmd = command("haiku");
        let args: Vec<String> = cmd.get_args().map(|a| a.to_string_lossy().into_owned()).collect();
        assert!(args.windows(2).any(|a| a[0] == "--tools" && a[1] == TOOLS), "{args:?}");
        assert!(args.iter().any(|a| a == "--strict-mcp-config"));
        for (name, value) in HELPER_ENV {
            assert!(cmd.get_envs().any(|(n, v)| n == name && v == Some(value.as_ref())), "{name}");
        }
    }
}
