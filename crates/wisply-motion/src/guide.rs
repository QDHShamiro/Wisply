//! Ready plans for kinds of videos, and the user's own styles kept as such a
//! plan. Plain text, so every AI can follow them. `gaming:valorant` is the
//! plan for gaming with what is different for Valorant.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::Args;
use motion_media::fetch;
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

const KINDS: &[(&str, &str)] = &[
    ("gaming", include_str!("../reference/gaming.md")),
    ("gaming:minecraft", include_str!("../reference/gaming/minecraft.md")),
    ("gaming:valorant", include_str!("../reference/gaming/valorant.md")),
    ("gaming:fortnite", include_str!("../reference/gaming/fortnite.md")),
    ("minecraft:ambush", include_str!("../reference/minecraft/ambush.md")),
    ("minecraft:fight", include_str!("../reference/minecraft/fight.md")),
    ("minecraft:trailer", include_str!("../reference/minecraft/trailer.md")),
    ("anime", include_str!("../reference/anime.md")),
    ("product", include_str!("../reference/product.md")),
    ("speaker", include_str!("../reference/speaker.md")),
    ("explainer", include_str!("../reference/explainer.md")),
];
const MOST: u64 = 200_000;
const INDENT: &str = "    ";

/// Plan for a kind of video: questions, rules, script to start from, what to
/// check. `gaming:valorant` is a narrower one. Without a name it lists them
/// and the styles the user had you keep (`save`). `to` writes the script to a
/// file and prints only the rest, `set` fills its values in.
#[derive(Debug, Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GuideArgs {
    /// Kind of video or own style.
    pub name: Option<String>,
    /// Write the script here. A file that is there stays and only gets `set`.
    #[arg(long, value_name = "SCRIPT")]
    pub to: Option<PathBuf>,
    /// A value of the script, like `clip1=a.mp4` (with `to`).
    #[arg(long, value_name = "NAME=VALUE", num_args = 1..)]
    #[serde(default)]
    pub set: Vec<String>,
    /// Keep the look of this .motion script under `name`.
    #[arg(long, value_name = "SCRIPT")]
    pub save: Option<PathBuf>,
    /// What makes the style, in a few lines (with `save`).
    #[arg(long)]
    pub note: Option<String>,
}

fn folder() -> Result<PathBuf> {
    Ok(fetch::home().context("no home folder: set WISPLY_MOTION_HOME")?.join("styles"))
}

fn kinds() -> String {
    KINDS.iter().map(|k| k.0).collect::<Vec<_>>().join(" ")
}

fn own() -> Vec<String> {
    let Ok(list) = folder().and_then(|d| Ok(std::fs::read_dir(d)?)) else { return Vec::new() };
    let mut names: Vec<String> = list
        .flatten()
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".md")).map(|n| n.replace('.', ":")))
        .collect();
    names.sort();
    names
}

/// A file name cannot hold a colon on Windows.
fn file_of(name: &str) -> Result<PathBuf> {
    Ok(folder()?.join(format!("{}.md", name.replace(':', "."))))
}

fn read(name: &str) -> Option<String> {
    match KINDS.iter().find(|k| k.0 == name) {
        Some((_, text)) => Some(text.replace("\r\n", "\n")),
        None => std::fs::read_to_string(file_of(name).ok()?).ok(),
    }
}

fn script_of(page: &str) -> String {
    page.lines().filter_map(|l| l.strip_prefix(INDENT)).map(|l| format!("{l}\n")).collect()
}

fn words_of(page: &str) -> String {
    let mut out = String::new();
    for l in page.lines().filter(|l| !l.starts_with(INDENT)) {
        if !(l.is_empty() && (out.is_empty() || out.ends_with("\n\n"))) {
            out.push_str(l);
            out.push('\n');
        }
    }
    out.trim_end().into()
}

/// The words of a plan after those of the wider ones, and its script.
fn plan(name: &str) -> Result<(String, String)> {
    let last = read(name).ok_or_else(|| anyhow!("no style '{name}' | {} {}", kinds(), own().join(" ")))?;
    let mut words = String::new();
    let mut script = script_of(&last);
    for (at, _) in name.rmatch_indices(':') {
        let Some(wider) = read(&name[..at]) else { continue };
        words = match words.is_empty() {
            true => words_of(&wider),
            false => format!("{}\n\n{words}", words_of(&wider)),
        };
        if script.is_empty() {
            script = script_of(&wider);
        }
    }
    if !words.is_empty() {
        words.push_str("\n\nWhere it differs, this counts:\n");
    }
    Ok((words + &words_of(&last), script))
}

/// Puts values into the `let` lines. Also names the files that are missing.
fn put(script: &str, set: &[String], base: &Path) -> Result<(String, Vec<String>)> {
    let mut lines: Vec<String> = script.lines().map(String::from).collect();
    let name_of = |l: &str| l.strip_prefix("let ").and_then(|l| l.split_once('=')).map(|(k, _)| k.trim().to_string());
    for pair in set {
        let (k, v) = pair.split_once('=').ok_or_else(|| anyhow!("'{pair}' | use name=value"))?;
        let (k, v) = (k.trim(), v.trim());
        if v.is_empty() || v.contains(['\n', '\r']) {
            bail!("'{k}' needs a value on one line");
        }
        let Some(line) = lines.iter_mut().find(|l| name_of(l).as_deref() == Some(k)) else {
            let all: Vec<String> = lines.iter().filter_map(|l| name_of(l)).collect();
            bail!("the script has no value '{k}' | {}", all.join(" "));
        };
        *line = format!("let {k} = {v}");
    }
    let missing = lines
        .iter()
        .filter_map(|l| l.strip_prefix("let ")?.split_once('='))
        .map(|(k, v)| (k.trim(), v.trim()))
        .filter(|(_, v)| [".mp4", ".mp3", ".png"].iter().any(|e| v.ends_with(e)) && !base.join(v).is_file())
        .map(|(k, v)| format!("{k}={v}"))
        .collect();
    Ok((lines.join("\n") + "\n", missing))
}

fn write(name: &str, to: &Path, set: &[String]) -> Result<String> {
    let (words, script) = plan(name)?;
    let there = to.exists();
    let text = if there { std::fs::read_to_string(to)? } else { script };
    if text.is_empty() {
        bail!("{name} has no script");
    }
    let base = to.parent().unwrap_or(Path::new(""));
    let (text, missing) = put(&text, set, base)?;
    std::fs::create_dir_all(base)?;
    std::fs::write(to, &text)?;
    let mut out = if there { String::new() } else { format!("{words}\n\n") };
    out.push_str(&format!("ok {}", to.display()));
    if !there {
        for l in text.lines().filter_map(|l| l.strip_prefix("let ")).filter(|l| !l.contains('{')) {
            out.push_str(&format!(" | {}", l.replacen(" = ", "=", 1)));
        }
    }
    if !missing.is_empty() {
        out.push_str(&format!("\nno file yet: {}", missing.join(" ")));
    }
    Ok(out)
}

pub fn guide(a: GuideArgs) -> Result<Value> {
    let Some(name) = a.name.map(|n| n.trim().to_lowercase()) else {
        if a.save.is_some() || a.to.is_some() {
            bail!("the style needs a name");
        }
        let own = own();
        let mine = if own.is_empty() { "none yet".into() } else { own.join(" ") };
        return Ok(Value::String(format!("{}\nown styles: {mine}", kinds())));
    };
    let simple = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    if name.chars().count() > 60 || !name.split(':').all(|p| !p.is_empty() && p.chars().all(simple)) {
        bail!("'{name}' | letters, digits and -, parts with : between");
    }
    if let Some(script) = a.save {
        if KINDS.iter().any(|k| k.0 == name) {
            bail!("{name} is built in, take another name, like {name}:mine");
        }
        if std::fs::metadata(&script).with_context(|| format!("cannot read {}", script.display()))?.len() > MOST {
            bail!("{} is too long for a style", script.display());
        }
        let text = std::fs::read_to_string(&script)?;
        std::fs::create_dir_all(folder()?)?;
        let note = a.note.unwrap_or_default();
        let page = format!(
            "# Style {name}\n\n{}\n\nKeep fonts, colours, tempo, cuts and sounds of this script; replace words, pictures and lengths.\n\n{}\n",
            note.trim(),
            text.trim_end().lines().map(|l| format!("{INDENT}{l}")).collect::<Vec<_>>().join("\n")
        );
        std::fs::write(file_of(&name)?, page)?;
        return Ok(Value::String(format!("kept: guide {name}")));
    }
    if let Some(to) = a.to {
        return Ok(Value::String(write(&name, &to, &a.set)?));
    }
    if !a.set.is_empty() {
        bail!("--set needs --to x.motion");
    }
    let (words, script) = plan(&name)?;
    let script: String = script.lines().map(|l| format!("{INDENT}{l}\n")).collect();
    Ok(Value::String(format!("{words}\n\n{}", script.trim_end())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_plan_builds() {
        for (name, text) in KINDS {
            let script = script_of(text);
            assert!(script.lines().any(|l| l.starts_with("video ")), "{name}");
            let quiet: String = script
                .lines()
                .filter(|l| !["music ", "say ", "captions"].iter().any(|w| l.trim().starts_with(w)))
                .map(|l| match (l.trim_start().split(' ').next(), l.len() - l.trim_start().len()) {
                    (Some("media"), n) => format!("{}rect 100\n", " ".repeat(n)),
                    (Some("talk"), _) => "scene 4\n".into(),
                    _ => format!("{}\n", l.replace("scene auto", "scene 4")),
                })
                .collect();
            let dir = tempfile::tempdir().unwrap();
            match crate::script::build::build(&quiet, dir.path()) {
                Err(e) if format!("{e:#}").contains("no Minecraft found") => println!("{name}: skipped, {e:#}"),
                Err(e) => panic!("{name}: {e:#}\n{quiet}"),
                Ok(_) => {}
            }
        }
    }

    #[test]
    fn names_stay_in_the_folder() {
        for bad in ["../x", "a b", "", "a::b", ":a", "a:../x"] {
            assert!(
                guide(GuideArgs { name: Some(bad.into()), to: None, set: vec![], save: None, note: None }).is_err()
            );
        }
    }

    #[test]
    fn narrow_plans_take_the_rules_but_not_the_script_of_the_wider_one() {
        let (words, script) = plan("gaming:valorant").unwrap();
        assert!(words.starts_with("# Gaming edit") && words.contains("# Valorant"));
        assert!(script.contains("let title = ACE") && !script.contains("ONE LIFE"));
        assert!(words.len() + script.len() < 3500, "a plan has to stay short: {}", words.len() + script.len());
        assert!(plan("gaming:chess").unwrap_err().to_string().contains("gaming:fortnite"));
    }

    #[test]
    fn values_go_into_the_script_and_a_script_that_is_there_stays() {
        let dir = tempfile::tempdir().unwrap();
        let to = dir.path().join("x.motion");
        let out = write("gaming:valorant", &to, &["kill1=12.5".into()]).unwrap();
        assert!(out.contains("kill1=12.5") && out.contains("no file yet: clip1=clip1.mp4"), "{out}");
        let mine = std::fs::read_to_string(&to).unwrap() + "text \"mine\" for=1\n";
        std::fs::write(&to, mine).unwrap();
        write("gaming:valorant", &to, &["title=CLUTCH".into()]).unwrap();
        let text = std::fs::read_to_string(&to).unwrap();
        assert!(text.contains("let kill1 = 12.5") && text.contains("let title = CLUTCH") && text.contains("\"mine\""));
        let e = write("gaming:valorant", &to, &["kil=3".into()]).unwrap_err().to_string();
        assert!(e.contains("kill1"), "{e}");
    }
}
