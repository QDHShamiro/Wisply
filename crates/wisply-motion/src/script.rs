//! The short language of Wisply Motion: one line per layer, built into a
//! project. `reference/language.md` explains it for people and agents.

pub(crate) mod build;
mod merge;
mod value;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_core::{Level, Project};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::Value;

use crate::store::Doc;

pub use build::{Built, build};

pub const LANGUAGE: &str = include_str!("../reference/language.md");

/// Build a video project from a short .motion script (one line per layer).
/// Run it again after changing the script: edits made by hand in between
/// stay. `wisply motion language` prints the language.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct MakeArgs {
    /// Script file `x.motion`; `-` reads the script from stdin.
    pub script: PathBuf,
    /// Project to write (default: `<script>.json`, so `x.motion.json`).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// The script itself instead of a file; it is saved to `script` first.
    #[arg(long)]
    pub code: Option<String>,
    /// Also write one picture that shows the whole video.
    #[arg(long)]
    pub sheet: Option<PathBuf>,
    /// Also render the video to this file.
    #[arg(long)]
    pub render: Option<PathBuf>,
    /// Throw away edits made by hand since the last build.
    #[arg(long)]
    #[serde(default)]
    pub fresh: bool,
}

/// Print the short script language of Wisply Motion. Read it once before
/// writing a .motion script.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct LanguageArgs {}

pub fn language(_: LanguageArgs) -> Result<Value> {
    Ok(Value::String(LANGUAGE.trim_end().into()))
}

pub fn make(a: MakeArgs) -> Result<Value> {
    let stdin = a.script.as_os_str() == "-";
    let text = match &a.code {
        Some(code) => {
            std::fs::write(&a.script, code)?;
            code.clone()
        }
        None if stdin => std::io::read_to_string(std::io::stdin())?,
        None => std::fs::read_to_string(&a.script).with_context(|| format!("cannot read {}", a.script.display()))?,
    };
    let out = match &a.out {
        Some(o) => o.clone(),
        None if stdin => bail!("give the project to write with -o x.motion.json"),
        None => PathBuf::from(format!("{}.json", a.script.display())),
    };
    if !out.to_string_lossy().ends_with(".motion.json") {
        bail!("{} must end with .motion.json", out.display());
    }
    let base = crate::store::base_of(&out);
    std::fs::create_dir_all(&base)?;
    let built = build(&text, &base)?;
    let kept = save(&out, &built.project, a.fresh)?;
    crate::recent::note(&out);
    let doc = Doc::open(&out)?;
    let p = &doc.project;
    let mut lines = vec![format!(
        "ok {:.2}s {}x{}@{} {} scenes {} layers -> {}",
        p.duration(),
        p.settings.width,
        p.settings.height,
        p.settings.fps,
        built.scenes,
        p.all_clips().len(),
        out.display()
    )];
    if kept > 0 {
        lines.push(format!("kept {kept} edits made by hand (--fresh drops them)"));
    }
    let mut broken = false;
    for i in motion_core::validate(p) {
        broken |= i.level == Level::Error;
        let level = if i.level == Level::Error { "error" } else { "warn" };
        lines.push(format!("{level}: {}", i.message));
    }
    lines.extend(built.warnings.iter().map(|w| format!("warn: {w}")));
    if broken {
        bail!("{}", lines.join("\n"));
    }
    lines.extend(crate::check::look(&doc)?.into_iter().map(|w| format!("warn: {w}")));
    if let Some(png) = a.sheet {
        let v = crate::media::sheet(crate::media::SheetArgs::of(&out, &png))?;
        lines.push(format!("sheet {} ({})", png.display(), v["grid"].as_str().unwrap_or("")));
        for w in v["warnings"].as_array().into_iter().flatten() {
            lines.push(format!("warn: {}", w.as_str().unwrap_or("")));
        }
    }
    if let Some(video) = a.render {
        let v = crate::render::render(crate::render::RenderArgs {
            project: out.clone(),
            out: Some(video),
            ..Default::default()
        })?;
        lines.push(crate::render::short(&v));
    }
    Ok(Value::String(lines.join("\n")))
}

/// Saves the built project over the one at `out`, keeping what was edited
/// there since the last build. Returns how many edits were kept.
fn save(out: &Path, built: &Project, fresh: bool) -> Result<usize> {
    let mut made = Doc { path: out.to_path_buf(), base: crate::store::base_of(out), project: built.clone() };
    let last = made.state().join("made.json");
    let mut kept = 0;
    if out.exists() {
        let now = Project::load(out)?;
        if !fresh && let Ok(base) = Project::load(&last) {
            let (p, n) = merge::merge(&base, &now, built)?;
            (made.project, kept) = (p, n);
        }
        made.commit(&now, "make")?;
    } else {
        made.project.save(out)?;
    }
    std::fs::create_dir_all(made.state())?;
    built.save(&last)?;
    Ok(kept)
}
