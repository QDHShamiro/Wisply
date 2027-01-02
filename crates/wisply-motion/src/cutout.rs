//! `cutout`: takes the background out from behind people.

use std::io::IsTerminal;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_core::{Clip, ClipKind, Cutout, Op, Project};
use motion_vision::cutout::{self, Keep};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::store::{Doc, media_ref};

/// Cut the people (or with `--object` a thing, product or animal) of a video or photo layer out: what was behind them
/// becomes see-through, so text or another picture can sit between. Runs on
/// this PC (model: `setup cutout`, 28 MB once; `--object`: `setup objects`, 240 MB) and is made only once.
/// `--off` brings the background back.
#[derive(Debug, Args, Deserialize, JsonSchema)]
pub struct CutoutArgs {
    /// Project file (`*.motion.json`).
    pub project: PathBuf,
    /// Layer id (default: the only video or photo there is).
    #[arg(long)]
    pub clip: Option<String>,
    /// Keep what stands out, not only people.
    #[arg(long)]
    #[serde(default)]
    pub object: bool,
    /// Bring the background back.
    #[arg(long)]
    #[serde(default)]
    pub off: bool,
    /// Download the model when it is missing.
    #[arg(long)]
    #[serde(default)]
    pub get: bool,
}

pub fn cutout(a: CutoutArgs) -> Result<Value> {
    let mut doc = Doc::open(&a.project)?;
    let old = pick(&doc.project, a.clip.as_deref())?.clone();
    let mut c = old.clone();
    let mut note = "background back".to_string();
    if a.off {
        if c.cutout.is_none() {
            bail!("layer {} is not cut out", c.id);
        }
        restore(&mut c);
    } else {
        if a.get {
            get(a.object)?;
        }
        note = apply(&doc.base, &mut c, a.object)?;
    }
    let set = |path: &str, value: Value| Op::Set { clip: c.id.clone(), path: path.into(), value };
    if c != old {
        doc.edit(
            &[set("src", json!(c.src)), set("in", json!(c.in_point)), set("cutout", serde_json::to_value(&c.cutout)?)],
            "cutout",
        )?;
    }
    Ok(json!({ "ok": true, "clip": c.id, "done": note }))
}

/// Makes the file of a cutout without touching the project, so that an
/// editor stays usable meanwhile.
pub fn prepare(a: &CutoutArgs) -> Result<()> {
    if a.off {
        return Ok(());
    }
    if a.get {
        get(a.object)?;
    }
    let doc = Doc::open(&a.project)?;
    let mut c = pick(&doc.project, a.clip.as_deref())?.clone();
    apply(&doc.base, &mut c, a.object).map(drop)
}

fn get(object: bool) -> Result<()> {
    if object { cutout::install_objects(false) } else { cutout::install(false).map(drop) }
}

fn pick<'a>(p: &'a Project, id: Option<&str>) -> Result<&'a Clip> {
    if let Some(id) = id {
        return p.clip_any(id).with_context(|| format!("no layer '{id}'"));
    }
    let all: Vec<&Clip> = p
        .all_clips()
        .into_iter()
        .filter(|c| {
            let src = c.src.as_deref().map(Path::new);
            c.kind() == ClipKind::Media && src.is_some_and(motion_media::probe::is_picture)
        })
        .collect();
    match all[..] {
        [one] => Ok(one),
        [] => bail!("no video or photo in this project"),
        _ => {
            let ids: Vec<&str> = all.iter().map(|c| c.id.as_str()).collect();
            bail!("which one? --clip {}", ids.join(" | "))
        }
    }
}

fn restore(c: &mut Clip) {
    if let Some(k) = c.cutout.take() {
        c.src = Some(k.source);
        c.in_point += k.offset;
    }
}

/// Points `c` at a copy without background, made now unless it exists.
pub fn apply(base: &Path, c: &mut Clip, object: bool) -> Result<String> {
    restore(c);
    let Some(src) = c.src.clone().filter(|_| c.kind() == ClipKind::Media) else {
        bail!("{} is no video or photo", c.id);
    };
    let path = motion_media::resolve(base, &src);
    let info = motion_media::probe(&path)?;
    if !info.has_video || motion_media::is_html_path(&path) || motion_media::svg::is_svg_path(&path) {
        bail!("{} is no video or photo", c.id);
    }
    let range = match info.still {
        true => (0.0, 0.0),
        false => whole((c.source_time(c.start), c.source_time(c.end())), info.duration),
    };
    let dir = base.join(".wisply-motion").join("cutouts");
    let started = std::time::Instant::now();
    let loud = std::io::stderr().is_terminal();
    let mut shown = 0;
    let made = cutout::cut(&path, &info, if object { Keep::Object } else { Keep::People }, range, &dir, &mut |f| {
        let now = (f * 100.0) as u32;
        if loud && now > shown {
            shown = now;
            eprint!("\rcutting out {now} %");
        }
    })?;
    if loud && shown > 0 {
        eprintln!();
    }
    c.src = Some(media_ref(base, &made.path));
    c.in_point -= range.0;
    c.cutout = Some(Cutout { object, source: src, offset: range.0, length: range.1 - range.0 });
    Ok(if made.reused {
        "cut out (was made before)".into()
    } else {
        format!("cut out {} frames in {:.1} s", made.frames, started.elapsed().as_secs_f64())
    })
}

/// The part to make: wider than what shows and on whole steps, so that a
/// small trim needs no new file.
fn whole((a, b): (f64, f64), duration: f64) -> (f64, f64) {
    const STEP: f64 = 2.0;
    let (lo, hi) = (a.min(b).max(0.0), a.max(b));
    let hi = ((hi - 1e-6) / STEP).ceil() * STEP;
    ((lo / STEP).floor() * STEP, if duration > 0.0 { hi.min(duration) } else { hi })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn makes_a_little_more_than_shows() {
        assert_eq!(whole((3.1, 4.0), 60.0), (2.0, 4.0));
        assert_eq!(whole((5.0, 0.5), 5.3), (0.0, 5.3));
    }

    #[test]
    fn the_background_comes_back_where_it_was() {
        let mut c = Clip::media("x.alpha.mp4", 1.0, 2.0);
        c.in_point = 1.25;
        c.cutout = Some(Cutout { object: false, source: "a.mp4".into(), offset: 4.0, length: 4.0 });
        restore(&mut c);
        assert_eq!((c.src.as_deref(), c.in_point, c.cutout), (Some("a.mp4"), 5.25, None));
    }
}
