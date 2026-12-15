//! `wisply ember`: Ember, the model on this PC. Setup finds the PC and loads llama.cpp and the model that fits; the
//! daemon starts it on the first request and ends it when it idles or a game starts.

mod catalog;
mod fetch;
mod pc;
mod setup;

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use serde_json::Value;
use wisply_core::Fail;

use crate::daemon::config;

const HELP: &str = "wisply ember [status] (is Ember on, does it run, which model; says when a better one fits)
wisply ember setup [--yes] [--model <id|file>] [--server <llama-server>] [--dir <folder>] [--gpu cuda|vulkan|metal|cpu]
  finds RAM and graphics card, picks the model that fits, loads llama.cpp and the model (checked by sha256, goes on
  after a break, waits while a game runs) and turns Ember on; without --yes it only shows the plan.
  --model and --server with a path take files that are already there. --no-test skips the speed test at the end
wisply ember test (how fast it reads and writes and whether it calls tools, held against the goals)
wisply ember on | off (Ember in /model and as the stand-in when the Claude limit is full)
wisply ember stop (ends the model now; the next request starts it again)
wisply ember rm [--yes] (deletes what setup loaded; files that were there before stay)";

pub fn run(home: &Path, args: &[String]) -> ExitCode {
    match dispatch(home, args) {
        Ok(out) => {
            if !out.is_empty() {
                println!("{out}");
            }
            ExitCode::SUCCESS
        }
        Err(fail) => {
            println!("{}", fail.text());
            ExitCode::from(1)
        }
    }
}

fn dispatch(home: &Path, args: &[String]) -> Result<String, Fail> {
    let (verb, rest) = args.split_first().map_or(("status", &[][..]), |(v, r)| (v.as_str(), r));
    match verb {
        "status" => Ok(status(home)),
        "setup" => setup::run(home, rest),
        "test" => daemon(home, "ember-test"),
        "stop" => daemon(home, "stop-ember"),
        "on" | "off" => switch(home, verb == "on"),
        "rm" => remove(home, rest.iter().any(|a| a == "--yes")),
        "help" | "-h" | "--help" => Ok(HELP.into()),
        _ => Err(Fail::hint(format!("ember has no {verb}"), "wisply ember help")),
    }
}

/// Asks the daemon, which runs the model.
fn daemon(home: &Path, verb: &str) -> Result<String, Fail> {
    match crate::client::ask(home, &["fallback", verb]) {
        Ok((0, text)) => Ok(text),
        Ok((_, text)) => Err(Fail::said(text)),
        Err(e) => Err(Fail::hint(format!("the Wisply daemon does not answer ({e})"), "wisply status")),
    }
}

/// A config key through the daemon, for keys whose change starts something there (the Weiche for `auto`).
pub(crate) fn daemon_config(home: &Path, key: &str, value: &str) -> Result<(), Fail> {
    match crate::client::ask(home, &["config", key, value]) {
        Ok((0, _)) => Ok(()),
        Ok((_, text)) => Err(Fail::said(text)),
        Err(e) => Err(Fail::hint(format!("the Wisply daemon does not answer ({e})"), "wisply status")),
    }
}

/// Ember lives behind the Weiche, so turning it on turns Wisply Auto on first.
fn switch(home: &Path, on: bool) -> Result<String, Fail> {
    let word = if on { "on" } else { "off" };
    if on && !config::on(&config::load(home), "auto") {
        daemon_config(home, "auto", "on")?;
    }
    let (text, _) = config::command(home, &["ember".to_string(), word.to_string()])?;
    let cfg = config::load(home);
    let missing = on && config::text(&cfg, "ember_model").trim().is_empty();
    Ok(if missing { format!("{text}\nno model is set up yet -> wisply ember setup") } else { text })
}

/// What `setup` did, so `status` can hint at a better model and `rm` deletes only what it loaded.
#[derive(Default)]
pub(crate) struct Record {
    pub pick: String,
    pub tag: String,
    pub dir: PathBuf,
    pub model: PathBuf,
    pub server: PathBuf,
    /// Files and folders setup loaded itself; files that were there before are not in it.
    pub loaded: Vec<PathBuf>,
}

pub(crate) fn record_file(home: &Path) -> PathBuf {
    crate::daemon::local::state::dir(home).join("ember-setup.json")
}

impl Record {
    pub fn read(home: &Path) -> Option<Record> {
        let v: Value = serde_json::from_slice(&std::fs::read(record_file(home)).ok()?).ok()?;
        let text = |k: &str| v[k].as_str().unwrap_or("").to_string();
        let loaded = v["loaded"].as_array().map(|a| a.iter().filter_map(Value::as_str).map(PathBuf::from).collect());
        Some(Record {
            pick: text("pick"),
            tag: text("tag"),
            dir: text("dir").into(),
            model: text("model").into(),
            server: text("server").into(),
            loaded: loaded.unwrap_or_default(),
        })
    }

    pub fn write(&self, home: &Path) -> Result<(), String> {
        let path = |p: &Path| p.display().to_string();
        let v = serde_json::json!({
            "pick": self.pick,
            "tag": self.tag,
            "dir": path(&self.dir),
            "model": path(&self.model),
            "server": path(&self.server),
            "loaded": self.loaded.iter().map(|p| path(p)).collect::<Vec<_>>(),
        });
        let file = record_file(home);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("cannot create {} ({e})", dir.display()))?;
        }
        std::fs::write(&file, serde_json::to_vec_pretty(&v).unwrap_or_default())
            .map_err(|e| format!("cannot write {} ({e})", file.display()))
    }
}

/// A line when this PC has room for a better model, or a newer llama.cpp is pinned, than the setup put there.
fn update_hint(rec: &Record, ram_mb: u64) -> Option<String> {
    let best = catalog::pick(ram_mb);
    let better = best.filter(|b| !rec.pick.is_empty() && b.id != rec.pick).filter(|b| {
        let now = catalog::MODELS.iter().position(|m| m.id == rec.pick);
        now.is_none_or(|at| catalog::MODELS.iter().position(|m| m.id == b.id).is_some_and(|best_at| best_at < at))
    });
    if let Some(b) = better {
        return Some(format!(
            "update: {} ({} GB) fits this PC and is better -> wisply ember setup --model {} --yes",
            b.label,
            pc::gb(b.size() >> 20),
            b.id
        ));
    }
    (!rec.tag.is_empty() && rec.tag != catalog::LLAMA_TAG).then(|| {
        format!(
            "update: llama.cpp {} is pinned now (you have {}) -> wisply ember setup --yes",
            catalog::LLAMA_TAG,
            rec.tag
        )
    })
}

fn status(home: &Path) -> String {
    let cfg = config::load(home);
    let on = config::on(&cfg, "ember");
    let model = config::text(&cfg, "ember_model");
    let mut lines = vec![daemon(home, "ember").unwrap_or_else(|f| f.text())];
    lines.push(format!("ember is {} (wisply ember {})", if on { "on" } else { "off" }, if on { "off" } else { "on" }));
    let file = Path::new(model.trim());
    if model.trim().is_empty() {
        lines.push("no model is set up -> wisply ember setup".into());
    } else if !file.is_file() {
        lines.push(format!("the model file is missing: {} -> wisply ember setup", file.display()));
    } else {
        let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let known = catalog::by_file(&name).map(|m| m.label).unwrap_or("own model");
        lines.push(format!("model: {known} ({name})"));
    }
    if let Some(hint) = Record::read(home).and_then(|r| update_hint(&r, crate::daemon::local::sys::total_mb())) {
        lines.push(hint);
    }
    lines.join("\n")
}

fn remove(home: &Path, yes: bool) -> Result<String, Fail> {
    let Some(rec) = Record::read(home) else {
        return Ok("ember: setup loaded nothing, so there is nothing to delete".into());
    };
    let there: Vec<&PathBuf> = rec.loaded.iter().filter(|p| p.exists()).collect();
    let mb: u64 = there.iter().map(|p| size_mb(p)).sum();
    if !yes {
        let list: Vec<String> = there.iter().map(|p| format!("  {}", p.display())).collect();
        return Ok(format!(
            "ember rm deletes {} GB:\n{}\nfiles that were there before stay -> wisply ember rm --yes",
            pc::gb(mb),
            list.join("\n")
        ));
    }
    let _ = daemon(home, "stop-ember");
    std::thread::sleep(std::time::Duration::from_millis(500));
    let mut failed = Vec::new();
    for path in &there {
        let gone = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        let _ = std::fs::remove_file(fetch::mark_of(path));
        if let Err(e) = gone {
            failed.push(format!("{} ({e})", path.display()));
        }
    }
    let cfg = config::load(home);
    let gone = |key: &str| {
        let value = config::text(&cfg, key);
        !value.trim().is_empty() && !Path::new(value.trim()).exists()
    };
    if gone("ember_model") || gone("ember_server") {
        for (key, value) in [("ember", "off"), ("ember_model", ""), ("ember_server", "")] {
            config::command(home, &[key.to_string(), value.to_string()])?;
        }
    }
    if !failed.is_empty() {
        return Err(Fail::new(format!("could not delete: {}", failed.join(", "))));
    }
    let _ = std::fs::remove_file(record_file(home));
    Ok(format!("ember: deleted {} GB, Ember is off", pc::gb(mb)))
}

fn size_mb(path: &Path) -> u64 {
    let Ok(meta) = std::fs::metadata(path) else { return 0 };
    if meta.is_file() {
        return meta.len() >> 20;
    }
    let Ok(entries) = std::fs::read_dir(path) else { return 0 };
    let mut bytes = 0u64;
    let mut stack: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    while let Some(p) = stack.pop() {
        match std::fs::symlink_metadata(&p) {
            Ok(m) if m.is_dir() => {
                stack.extend(std::fs::read_dir(&p).into_iter().flatten().flatten().map(|e| e.path()))
            }
            Ok(m) => bytes += m.len(),
            Err(_) => {}
        }
    }
    bytes >> 20
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(pick: &str, tag: &str) -> Record {
        Record { pick: pick.into(), tag: tag.into(), ..Record::default() }
    }

    #[test]
    fn the_hint_names_a_better_model_only_when_it_fits() {
        let hint = update_hint(&rec("qwen35-9b", catalog::LLAMA_TAG), 32_768).unwrap();
        assert!(hint.contains("--model qwen36-35b"), "{hint}");
        assert_eq!(update_hint(&rec("qwen36-35b", catalog::LLAMA_TAG), 32_768), None, "the best for 32 GB");
        assert_eq!(update_hint(&rec("qwen4-35b", catalog::LLAMA_TAG), 32_768), None, "never a smaller one");
        assert_eq!(update_hint(&rec("", catalog::LLAMA_TAG), 65_536), None, "an own model gets no model hint");
    }

    #[test]
    fn the_hint_names_a_newer_llama_cpp() {
        let hint = update_hint(&rec("qwen36-35b", "b9000"), 32_768).unwrap();
        assert!(hint.contains("llama.cpp b13171") && hint.contains("you have b9000"), "{hint}");
    }

    #[test]
    fn the_record_comes_back_as_written() {
        let home = std::env::temp_dir().join(format!("ember-record-{}", std::process::id()));
        let written = Record {
            pick: "qwen36-35b".into(),
            tag: "b13171".into(),
            dir: home.join("ember"),
            model: home.join("ember/models/m.gguf"),
            server: home.join("ember/llama.cpp/llama-server.exe"),
            loaded: vec![home.join("ember/models"), home.join("ember/llama.cpp")],
        };
        written.write(&home).unwrap();
        let read = Record::read(&home).unwrap();
        let _ = std::fs::remove_dir_all(&home);
        assert_eq!((read.pick.as_str(), read.tag.as_str()), ("qwen36-35b", "b13171"));
        assert_eq!((read.model, read.server, read.loaded), (written.model, written.server, written.loaded));
    }
}
