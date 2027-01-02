//! Takes projects over from other editors: CapCut (its project folder),
//! DaVinci Resolve, Final Cut and Premiere (their exchange files) and After
//! Effects (asked through the installed program).

mod after_effects;
mod capcut;
mod exchange;

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use motion_core::{Clip, Project, Track, TrackKind};
use schemars::JsonSchema;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::store::{base_of, media_ref};

/// Most bytes read from a project of another program.
const MOST: u64 = 300_000_000;

/// Open a project of another editor as a Wisply project. Without a source it
/// lists the CapCut projects on this PC. Source: the name or folder of a
/// CapCut project, `davinci` (the timeline that is open in Resolve), an
/// `.fcpxml` or `.xml` file (Resolve, Final Cut, Premiere), or an `.aep` file
/// (needs After Effects on this PC). The original is only read.
#[derive(Debug, Args, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ImportArgs {
    /// What to take over.
    pub source: Option<String>,
    /// Project file to write (`x.motion.json`).
    #[arg(short, long)]
    pub out: Option<PathBuf>,
    /// Replace an existing project.
    #[arg(long)]
    #[serde(default)]
    pub force: bool,
}

/// A project on its way in, with what could not be taken over.
pub(crate) struct Taken {
    pub project: Project,
    pub name: String,
    lost: Vec<String>,
}

impl Taken {
    fn new(name: &str, w: f64, h: f64, fps: f64) -> Taken {
        let side =
            |v: f64, d: u32| if (16.0..=8192.0).contains(&v) { (v.round() as u32).next_multiple_of(2) } else { d };
        let fps = if (1.0..=240.0).contains(&fps) { fps } else { 30.0 };
        let mut project = Project::with_size(side(w, 1920), side(h, 1080), fps);
        project.tracks.clear();
        Taken { project, name: name.into(), lost: Vec::new() }
    }

    fn lose(&mut self, what: impl Into<String>) {
        let what = what.into();
        if !self.lost.contains(&what) {
            self.lost.push(what);
        }
    }

    fn track(&mut self, kind: TrackKind, clips: Vec<Clip>) {
        lay(&mut self.project.tracks, kind, clips);
    }
}

/// Puts `clips` on as many tracks as they need so that none overlap.
fn lay(tracks: &mut Vec<Track>, kind: TrackKind, mut clips: Vec<Clip>) {
    clips.retain(|c| c.duration > 1e-3 && c.start.is_finite() && c.duration.is_finite());
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    let from = tracks.len();
    for mut c in clips {
        c.start = c.start.max(0.0);
        let free = tracks[from..].iter().position(|t| t.clips.last().is_none_or(|l| l.end() <= c.start + 1e-4));
        let at = free.map_or(tracks.len(), |i| from + i);
        if at == tracks.len() {
            let n = tracks.iter().filter(|t| t.kind == kind).count() + 1;
            let letter = if kind == TrackKind::Audio { 'a' } else { 'v' };
            tracks.push(Track {
                id: format!("{letter}{n}"),
                kind,
                name: None,
                muted: false,
                hidden: false,
                clips: Vec::new(),
            });
        }
        if let Some(l) = tracks[at].clips.last_mut() {
            l.duration = l.duration.min(c.start - l.start);
        }
        tracks[at].clips.push(c);
    }
}

/// Gives every clip its own short id.
fn number(tracks: &mut [Track], next: &mut usize) {
    for c in tracks.iter_mut().flat_map(|t| &mut t.clips) {
        *next += 1;
        c.id = format!("c{next}");
        number(&mut c.scene, next);
    }
}

/// Paths next to the new project, and a note for every missing file.
fn place_files(tracks: &mut [Track], base: &Path, gone: &mut Vec<String>) {
    for c in tracks.iter_mut().flat_map(|t| &mut t.clips) {
        if let Some(src) = &c.src {
            let p = PathBuf::from(src);
            if !p.is_file() {
                gone.push(src.clone());
            }
            c.src = Some(media_ref(base, &p));
        }
        place_files(&mut c.scene, base, gone);
    }
}

/// The transition here that comes closest to the name it had there.
fn cut_like(name: &str) -> &'static str {
    const WORDS: &[(&str, &[&str])] = &[
        ("whip", &["whip", "swish", "pan", "schwenk"]),
        ("glitch_cut", &["glitch", "störung", "stör"]),
        ("flash", &["flash", "blitz", "white", "weiß"]),
        ("zoom", &["zoom", "pull", "scale"]),
        ("spin", &["spin", "rotate", "dreh"]),
        ("cube", &["cube", "würfel"]),
        ("flip", &["flip", "umdreh"]),
        ("slide", &["slide", "push", "schieb"]),
        ("wipe", &["wipe", "wisch"]),
        ("circle", &["circle", "iris", "kreis"]),
        ("clock", &["clock", "uhr"]),
        ("blur_cut", &["blur", "unschärf"]),
        ("dip", &["dip", "black", "schwarz"]),
        ("burn", &["burn", "fire", "brenn"]),
        ("ink", &["ink", "tinte"]),
        ("light_leak", &["leak", "light", "licht"]),
        ("pixelate", &["pixel", "mosaic"]),
    ];
    let name = name.to_lowercase();
    WORDS.iter().find(|(_, all)| all.iter().any(|w| name.contains(w))).map_or("fade", |w| w.0)
}

fn read(path: &Path) -> Result<String> {
    let size = std::fs::metadata(path).with_context(|| format!("cannot read {}", path.display()))?.len();
    if size > MOST {
        bail!("{} is too large for a project", path.display());
    }
    let bytes = std::fs::read(path)?;
    let text = match bytes.as_slice() {
        [0xff, 0xfe, rest @ ..] => String::from_utf16_lossy(
            &rest.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).collect::<Vec<_>>(),
        ),
        _ => String::from_utf8_lossy(&bytes).into_owned(),
    };
    Ok(text.trim_start_matches('\u{feff}').to_string())
}

pub fn import(a: ImportArgs) -> Result<Value> {
    let Some(source) = a.source.as_deref().map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(Value::String(capcut::list()));
    };
    let path = PathBuf::from(source);
    let end = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mut taken = match end.as_str() {
        "fcpxmld" => exchange::take(&path.join("Info.fcpxml"))?,
        "fcpxml" | "xml" => exchange::take(&path)?,
        "aep" | "aepx" => after_effects::take(&path)?,
        "drp" | "prproj" | "drt" => bail!(
            "{source} is a closed format | export the timeline there as .fcpxml (Resolve, Final Cut) or .xml (Premiere)"
        ),
        _ if source.eq_ignore_ascii_case("davinci") => exchange::ask_resolve()?,
        _ => capcut::take(source)?,
    };
    let out = a.out.unwrap_or_else(|| {
        let name: String = taken.name.chars().map(|c| if c.is_alphanumeric() || c == '-' { c } else { '-' }).collect();
        PathBuf::from(format!("{}.motion.json", if name.trim_matches('-').is_empty() { "imported" } else { &name }))
    });
    if !out.to_string_lossy().ends_with(".motion.json") {
        bail!("{} must end with .motion.json", out.display());
    }
    if out.exists() && !a.force {
        bail!("{} is already there | --force or -o another.motion.json", out.display());
    }
    if let Some(dir) = out.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let base = base_of(&out);
    let (mut next, mut gone) = (0, Vec::new());
    number(&mut taken.project.tracks, &mut next);
    place_files(&mut taken.project.tracks, &base, &mut gone);
    gone.sort();
    gone.dedup();
    if next == 0 {
        bail!("there is nothing on the timeline of {}", taken.name);
    }
    if let Some(i) = motion_core::validate(&taken.project).iter().find(|i| i.level == motion_core::Level::Error) {
        bail!("this project cannot be taken over: {i:?}");
    }
    taken.project.save(&out)?;
    let p = &taken.project;
    Ok(json!({
        "project": out.display().to_string(),
        "clips": next,
        "duration": motion_ai::round(p.duration()),
        "size": format!("{}x{}@{}", p.settings.width, p.settings.height, p.settings.fps),
        "not_taken": taken.lost,
        "missing_files": gone,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn overlaps_get_their_own_track() {
        let mut t = Vec::new();
        lay(&mut t, TrackKind::Video, vec![Clip::new(2.0, 2.0), Clip::new(0.0, 2.0), Clip::new(1.0, 2.0)]);
        assert_eq!(t.iter().map(|t| t.clips.len()).collect::<Vec<_>>(), [2, 1]);
        assert_eq!((t[0].id.as_str(), t[1].id.as_str()), ("v1", "v2"));
    }

    #[test]
    fn cuts_by_name() {
        assert_eq!(cut_like("Whip Pan II"), "whip");
        assert_eq!(cut_like("Cross Dissolve"), "fade");
        let all = motion_plugins::Registry::builtin();
        for n in ["glitch", "blur", "cube", "dip", "burn", "leak", "pixel", "iris"] {
            assert!(all.get(cut_like(n)).is_some(), "{n}");
        }
    }
}
