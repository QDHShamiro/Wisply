//! Looks over a finished project without rendering it: words that leave the
//! picture or go by too fast, and moments with nothing to see.

use anyhow::Result;
use motion_core::{Clip, Project, TrackKind};
use motion_render::text::{Fonts, text_size};

use crate::store::Doc;

/// Words a second people can still read.
const WORDS: f64 = 5.0;

pub fn look(doc: &Doc) -> Result<Vec<String>> {
    let p = &doc.project;
    let mut out = Vec::new();
    let mut fonts = Fonts::default();
    let canvas = (f64::from(p.settings.width), f64::from(p.settings.height));
    for c in p.all_clips() {
        let Some(style) = &c.text else { continue };
        let t = c.duration * 0.5;
        let now = style.at(t);
        let (font, _) = fonts.get(&now.font, &doc.base);
        let max = if now.max_width > 0.0 { now.max_width } else { canvas.0 * 0.88 };
        let (w, h) = text_size(&now, &font, max as f32);
        let k = c.transform.scale.at(t);
        let (x, y) = (c.transform.x.at(t).abs(), c.transform.y.at(t).abs());
        let over = (x + f64::from(w) * k / 2.0 - canvas.0 / 2.0).max(y + f64::from(h) * k / 2.0 - canvas.1 / 2.0);
        if over > 1.0 && c.transform.rotation.at(t) == 0.0 {
            out.push(format!("{}: the text leaves the picture by {over:.0} px", c.id));
        }
        let words = now.content.split_whitespace().count() as f64;
        // Captions are as quick as the voice they write down.
        if words > 2.0 && words / c.duration > WORDS && !c.id.starts_with("caption") {
            out.push(format!("{}: {words} words in {:.2} s are hard to read", c.id, c.duration));
        }
    }
    out.extend(gaps(p).into_iter().map(|(a, b)| format!("nothing to see from {a:.2} to {b:.2} s")));
    Ok(out)
}

fn gaps(p: &Project) -> Vec<(f64, f64)> {
    let shown = p.tracks.iter().filter(|t| t.kind == TrackKind::Video && !t.hidden);
    let mut clips: Vec<&Clip> = shown.flat_map(|t| &t.clips).filter(|c| !c.adjust).collect();
    clips.sort_by(|a, b| a.start.total_cmp(&b.start));
    let (mut out, mut at) = (Vec::new(), 0.0);
    for c in clips {
        if c.start > at + 0.05 {
            out.push((at, c.start));
        }
        at = c.end().max(at);
    }
    if p.duration() > at + 0.05 {
        out.push((at, p.duration()));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faults_are_named() {
        let s = "scene 2\n  text \"way out here\" x=900\n  text \"one two three four five six\" for=0.5\n";
        let built = crate::script::build(s, std::path::Path::new(".")).unwrap();
        let mut doc = Doc { path: "x.motion.json".into(), base: ".".into(), project: built.project };
        let found = look(&doc).unwrap();
        assert_eq!(found.len(), 2, "{found:?}");
        doc.project.tracks[0].clips[0].start = 1.0;
        assert!(look(&doc).unwrap().iter().any(|w| w.contains("0.00 to 1.00")));
    }
}
