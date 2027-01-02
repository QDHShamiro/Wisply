//! Social-media style captions: a few words at a time, big and bold,
//! popping in on the beat of the speech.

use motion_core::{Anim, Clip, Ease, Key, Op, Project, TextAnim, TextMotion, TextShadow, TextStyle, TrackKind};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

use crate::transcript::Word;

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct CaptionStyle {
    /// Most words shown at once.
    #[serde(default = "max_words")]
    pub max_words: usize,
    /// Start a new caption when the line gets longer than this.
    #[serde(default = "max_chars")]
    pub max_chars: usize,
    #[serde(default = "font")]
    pub font: String,
    /// Text height in pixels; 0 = 5.5% of the canvas height (6.5% for 9:16).
    #[serde(default)]
    pub size: f64,
    #[serde(default = "white")]
    pub color: String,
    #[serde(default = "black")]
    pub outline: String,
    #[serde(default = "yes")]
    pub uppercase: bool,
    /// Pop-in animation per caption.
    #[serde(default = "yes")]
    pub pop: bool,
    /// Offset from the canvas centre, in canvas pixels (+ = down).
    /// `None` = a third of the way down from the centre (above TikTok's UI).
    #[serde(default)]
    pub y: Option<f64>,
    /// Background box colour (e.g. `#000000aa`); none by default.
    #[serde(default)]
    pub background: Option<String>,
    /// Word timing animation synced to speech: karaoke (spoken word lights
    /// up), highlight, pop, words, rise, typewriter, blur_in, reveal, wave,
    /// glitch or bounce. None by default.
    #[serde(default)]
    pub words: Option<TextMotion>,
    /// Colour of the spoken word (karaoke, highlight).
    #[serde(default)]
    pub highlight: Option<String>,
    /// Soft shadow instead of an outline.
    #[serde(default)]
    pub soft: bool,
}

/// The finished looks, by name.
pub const LOOKS: &[&str] = &["clean", "bold", "karaoke", "box", "single", "film", "type"];

impl CaptionStyle {
    /// A finished look. `clean` is the default: plain words, the spoken one
    /// bright, the rest slightly darker.
    pub fn look(name: &str) -> Option<CaptionStyle> {
        let d = CaptionStyle::default();
        let plain = CaptionStyle {
            max_words: 4,
            max_chars: 24,
            font: "Poppins Bold".into(),
            uppercase: false,
            pop: false,
            soft: true,
            ..d.clone()
        };
        Some(match name {
            "clean" => CaptionStyle {
                color: "#ffffffa6".into(),
                words: Some(TextMotion::Highlight),
                highlight: Some("#ffffff".into()),
                ..plain
            },
            "bold" => CaptionStyle { words: Some(TextMotion::Pop), pop: false, ..d },
            "karaoke" => CaptionStyle { words: Some(TextMotion::Karaoke), ..d },
            "box" => CaptionStyle { background: Some("#101216d9".into()), ..plain },
            "single" => CaptionStyle { max_words: 1, font: "Archivo Black".into(), y: Some(0.0), ..d },
            "film" => CaptionStyle { max_words: 8, max_chars: 42, font: "Poppins".into(), ..plain },
            "type" => CaptionStyle { words: Some(TextMotion::Typewriter), ..plain },
            _ => return None,
        })
    }
}

fn max_words() -> usize {
    3
}
fn max_chars() -> usize {
    18
}
fn font() -> String {
    "Anton".into()
}
fn white() -> String {
    "#ffffff".into()
}
fn black() -> String {
    "#000000".into()
}
fn yes() -> bool {
    true
}

impl Default for CaptionStyle {
    fn default() -> Self {
        serde_json::from_str("{}").unwrap_or_else(|_| unreachable!())
    }
}

/// Dark letters stand on a light picture, where a shadow only looks dirty.
fn dark(color: &str) -> bool {
    motion_core::parse_color(color).is_some_and(|[r, g, b, _]| r.max(g).max(b) < 0.4)
}

/// Groups words into captions: (first word, last word) index pairs.
pub fn group(words: &[Word], max_words: usize, max_chars: usize) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for i in 0..words.len() {
        let n = i - start + 1;
        let chars: usize = words[start..=i].iter().map(|w| w.text.chars().count() + 1).sum();
        let next = words.get(i + 1);
        let pause = next.is_some_and(|w| w.start - words[i].end > 0.35);
        let punct = words[i].text.ends_with(['.', ',', '?', '!', ':', ';']);
        let next_too_long = next.is_some_and(|w| chars + w.text.chars().count() > max_chars);
        if next.is_none() || n >= max_words.max(1) || pause || punct || next_too_long {
            out.push((start, i));
            start = i + 1;
        }
    }
    out
}

/// Ops that add a caption track with one text clip per group.
pub fn caption_ops(project: &Project, words: &[Word], style: &CaptionStyle) -> Vec<Op> {
    let (w, h) = (project.settings.width as f64, project.settings.height as f64);
    let vertical = h > w;
    let share = match (style.font.starts_with("Poppins"), vertical) {
        (false, true) => 0.065,
        (false, false) => 0.055,
        (true, true) => 0.036,
        (true, false) => 0.046,
    };
    let size = if style.size > 0.0 { style.size } else { h * share };
    let y = style.y.unwrap_or(h * if vertical { 0.17 } else { 0.32 });
    let track = project.next_track_id(TrackKind::Video);
    let mut ops = vec![Op::AddTrack { kind: TrackKind::Video, id: Some(track.clone()), index: None }];
    let groups = group(words, style.max_words, style.max_chars);
    let content_end = project.duration();
    let mut prev_end = 0.0_f64;
    for (gi, &(a, b)) in groups.iter().enumerate() {
        // Whisper word times can overlap; captions never do.
        let start = words[a].start.max(prev_end);
        let next = groups.get(gi + 1).map(|g| words[g.0].start);
        let natural = words[b].end + 0.25;
        let end = match next {
            Some(n) if n - words[b].end < 0.6 => n,
            Some(n) => natural.min(n),
            None => natural,
        };
        let content = words[a..=b].iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
        let content = content.trim_end_matches([',', '.', ';', ':']).to_string();
        // Never past the end of the video under the captions.
        let end = if content_end > start + 0.1 { end.min(content_end) } else { end };
        let end = end.max(start + 0.1);
        prev_end = end;
        let mut clip = Clip::new(crate::round(start), crate::round(end - start));
        clip.text = Some(TextStyle {
            font: style.font.clone(),
            size,
            color: style.color.clone(),
            outline: (!style.soft).then(|| style.outline.clone()),
            shadow: (style.soft && style.background.is_none() && !dark(&style.color)).then(|| TextShadow {
                color: "#000000c8".into(),
                x: 0.0,
                y: (size * 0.05).round(),
                blur: (size * 0.3).round(),
            }),
            outline_width: (size * 0.09).round(),
            background: style.background.clone(),
            max_width: w * 0.86,
            uppercase: style.uppercase,
            anim: style.words.map(|s| TextAnim {
                style: s,
                per: 0.0,
                times: words[a..=b].iter().map(|w| crate::round((w.start - start).max(0.0))).collect(),
                highlight: Some(style.highlight.clone().unwrap_or_else(|| "#ffd400".into())),
            }),
            ..TextStyle::new(content)
        });
        clip.transform.y = Anim::Const(y.round());
        if style.pop {
            clip.transform.scale = Anim::Keys(vec![
                Key { t: 0.0, v: 0.72, ease: Ease::Back },
                Key { t: 0.14, v: 1.0, ease: Ease::Linear },
            ]);
        }
        clip.name = Some("caption".into());
        ops.push(Op::AddClip { track: track.clone(), clip });
    }
    ops
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(s: &str) -> Vec<Word> {
        s.split(' ')
            .enumerate()
            .map(|(i, t)| Word { text: t.into(), start: i as f64 * 0.3, end: i as f64 * 0.3 + 0.25 })
            .collect()
    }

    #[test]
    fn every_look_exists() {
        assert!(LOOKS.iter().all(|l| CaptionStyle::look(l).is_some()) && CaptionStyle::look("x").is_none());
        let p = Project::with_size(1920, 1080, 30.0);
        for l in LOOKS {
            let ops = caption_ops(&p, &words("one two three four five six"), &CaptionStyle::look(l).unwrap());
            let mut ed = motion_core::Editor::new(p.clone());
            ed.edit(&ops).unwrap();
        }
    }

    #[test]
    fn groups_by_count_and_punctuation() {
        let w = words("this is how. we edit videos really fast now");
        assert_eq!(group(&w, 3, 18), vec![(0, 2), (3, 5), (6, 8)]);
        let g = group(&words("supercalifragilistic word"), 3, 18);
        assert_eq!(g, vec![(0, 0), (1, 1)]);
    }

    #[test]
    fn ops_cover_speech_without_gaps() {
        let p = Project::with_size(1080, 1920, 30.0);
        let ops = caption_ops(&p, &words("one two three four five six"), &CaptionStyle::default());
        assert_eq!(ops.len(), 3);
        let clips: Vec<&Clip> = ops
            .iter()
            .filter_map(|o| match o {
                Op::AddClip { clip, .. } => Some(clip),
                _ => None,
            })
            .collect();
        assert!((clips[0].end() - clips[1].start).abs() < 1e-6);
        assert_eq!(clips[0].text.as_ref().unwrap().content, "one two three");
        let mut ed = motion_core::Editor::new(p);
        ed.edit(&ops).unwrap();
        assert!(motion_core::validate(ed.project()).iter().all(|i| i.level != motion_core::Level::Error));
    }

    #[test]
    fn karaoke_words_follow_the_speech() {
        let p = Project::with_size(1080, 1920, 30.0);
        let style = CaptionStyle { words: Some(TextMotion::Karaoke), ..CaptionStyle::default() };
        let ops = caption_ops(&p, &words("one two three four"), &style);
        let times: Vec<Vec<f64>> = ops
            .iter()
            .filter_map(|o| match o {
                Op::AddClip { clip, .. } => Some(clip.text.as_ref()?.anim.as_ref()?.times.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(times, vec![vec![0.0, 0.3, 0.6], vec![0.0]]);
    }
}
