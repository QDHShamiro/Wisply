//! What a call about a video says: as little text as the pictures leave open.

use image::DynamicImage;
use serde_json::Value;

use super::super::web::sheet_for;
use super::find::Spot;
use super::listen::Heard;
use super::scenes::{How, Seen};
use super::tools::{clock, fine_clock, noise};
use super::watch::{Done, Job, source};

/// A transcript this short is shown whole.
const WHOLE_CHARS: usize = 1200;
const SKIM_CHARS: usize = 2400;
const PART_CHARS: usize = 6000;
const FULL_CHARS: usize = 12000;
const TEXT_CHARS: usize = 1200;
const TEXT_FULL_CHARS: usize = 8000;
const CLOSE_S: f64 = 12.0;
const PARAGRAPH_S: f64 = 30.0;
const SKIM_LEAST: usize = 60;
const SKIM_ROW: usize = 150;
const SKIM_CUT: usize = 140;
const OVERLAP_WORDS: usize = 12;
/// How long before a picture its sentence may have begun, and how far it is read on.
const BEGUN_S: f64 = 8.0;
const GOES_ON_S: f64 = 15.0;
/// What is said around a single frame, and around a motion.
const AROUND_S: f64 = 15.0;
const AROUND_SLOW_S: f64 = 5.0;
const CHAPTERS: usize = 15;
const PART_S: f64 = 60.0;

/// All that was read for one call.
pub struct Story<'a> {
    pub job: &'a Job,
    pub meta: &'a Value,
    pub seen: Option<Seen>,
    pub text: Vec<String>,
    pub heard: Option<Heard>,
    /// Where the question is spoken of.
    pub spots: Vec<Spot>,
    pub lo: f64,
    pub hi: Option<f64>,
    pub notes: Vec<String>,
}

fn merge(words: &mut Vec<String>, new: Vec<String>) {
    let most = words.len().min(new.len()).min(OVERLAP_WORDS);
    let n = (1..=most).rev().find(|&n| words[words.len() - n..] == new[..n]).unwrap_or(0);
    words.extend(new.into_iter().skip(n));
}

pub fn paragraphs(segs: &[(f64, String)], lo: f64, hi: Option<f64>, window: f64) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    let (mut cur, mut start): (Vec<String>, Option<f64>) = (Vec::new(), None);
    for (t, text) in segs {
        if *t < lo - 1.0 || hi.is_some_and(|hi| *t > hi) {
            continue;
        }
        let words: Vec<String> = text.split_whitespace().map(String::from).collect();
        if words.is_empty() || noise(&words.join(" ")) {
            continue;
        }
        if start.is_none_or(|s| t - s >= window) {
            if let Some(s) = start.filter(|_| !cur.is_empty()) {
                out.push((s, cur.join(" ")));
            }
            (cur, start) = (Vec::new(), Some(*t));
        }
        merge(&mut cur, words);
    }
    if let Some(s) = start.filter(|_| !cur.is_empty()) {
        out.push((s, cur.join(" ")));
    }
    out
}

/// The start of a paragraph: whole sentences when one ends in time, else whole words.
fn opening(p: &str) -> String {
    if p.chars().count() <= SKIM_CUT {
        return p.to_string();
    }
    let head: String = p.chars().take(SKIM_CUT).collect();
    let ends = head.char_indices().zip(head.chars().skip(1));
    let end = ends.filter(|((_, c), next)| matches!(c, '.' | '!' | '?') && next.is_whitespace()).last();
    match end.map(|((i, _), _)| i + 1).filter(|end| *end >= SKIM_LEAST) {
        Some(end) => head[..end].to_string(),
        None => format!("{} ...", head.rsplit_once(' ').map_or(head.as_str(), |(a, _)| a)),
    }
}

fn rows(paras: &[(f64, String)]) -> String {
    paras.iter().map(|(t, p)| format!("{} {p}", clock(*t))).collect::<Vec<_>>().join("\n")
}

fn transcript(segs: &[(f64, String)], lo: f64, hi: Option<f64>, budget: usize) -> (String, Option<f64>) {
    let paras = paragraphs(segs, lo, hi, PARAGRAPH_S);
    let text = rows(&paras);
    if text.len() <= budget || paras.is_empty() {
        return (text, None);
    }
    let span = (paras[paras.len() - 1].0 - paras[0].0).max(1.0);
    let window = (span / (budget / SKIM_ROW).max(4) as f64).max(PARAGRAPH_S);
    let short: Vec<(f64, String)> =
        paragraphs(segs, lo, hi, window).into_iter().map(|(t, p)| (t, opening(&p))).collect();
    (rows(&short), Some(window))
}

/// What is said while each picture is shown, one sentence for each.
fn beside(segs: &[(f64, String)], times: &[f64]) -> Vec<(f64, String)> {
    let mut out = Vec::new();
    for (i, at) in times.iter().enumerate() {
        let next = times.get(i + 1).copied().unwrap_or(f64::MAX);
        let from = segs.iter().map(|s| s.0).take_while(|t| t <= at).last().filter(|t| at - t <= BEGUN_S);
        let until = (at + GOES_ON_S).min(next - 0.01);
        let said = paragraphs(segs, from.unwrap_or(*at) + 0.99, Some(until), f64::MAX);
        if let Some((_, text)) = said.into_iter().next() {
            out.push((*at, opening(&text)));
        }
    }
    out
}

/// What is said around these times, spots that lie close together as one.
fn around(segs: &[(f64, String)], times: &[f64], wide: f64) -> Vec<(f64, String)> {
    let mut times = times.to_vec();
    times.sort_by(f64::total_cmp);
    let mut parts: Vec<(f64, f64)> = Vec::new();
    for at in times {
        match parts.last_mut().filter(|p| p.1 >= at - wide) {
            Some(part) => part.1 = at + wide,
            None => parts.push(((at - wide).max(0.0), at + wide)),
        }
    }
    parts.iter().flat_map(|(lo, hi)| paragraphs(segs, *lo, Some(*hi), PARAGRAPH_S)).collect()
}

fn chapters(meta: &Value) -> Option<String> {
    let all = meta["chapters"].as_array().filter(|all| !all.is_empty())?;
    let one = |c: &Value| {
        let title: String = c["title"].as_str().unwrap_or("").chars().take(40).collect();
        format!("{} {title}", clock(c["start_time"].as_f64().unwrap_or(0.0)))
    };
    let shown: Vec<String> = all.iter().take(CHAPTERS).map(one).collect();
    let more = if all.len() > CHAPTERS { format!(" | +{} more", all.len() - CHAPTERS) } else { String::new() };
    Some(format!("chapters: {}{more}", shown.join(" | ")))
}

fn screen_text(text: &[String], limit: usize) -> String {
    let all = text.join("\n");
    if all.len() <= limit {
        return all;
    }
    let cut = all.char_indices().take_while(|(i, _)| *i < limit).last().map_or(0, |(i, _)| i);
    let kept = all[..cut].rsplit_once('\n').map_or(&all[..cut], |(a, _)| a);
    let left = all.lines().count() - kept.lines().count();
    format!("{kept}\n... (+{left} more lines of text on screen; all of it: --full or --from/--to)")
}

impl Story<'_> {
    fn zoomed(&self) -> bool {
        self.job.lo.is_some() || self.job.hi.is_some()
    }

    fn overview(&self) -> bool {
        !self.zoomed() && self.job.at.is_empty() && self.spots.is_empty()
    }

    /// The words that belong to the pictures: a heading and its lines. The flag says that each picture has its own.
    fn said(&self) -> Option<(String, String, bool)> {
        let h = self.heard.as_ref()?;
        let by = format!("{}, {}", h.lang, h.engine);
        let (budget, all) = if self.job.full { (FULL_CHARS, "") } else { (PART_CHARS, ", all: --full") };
        let whole = |(text, window): (String, Option<f64>)| {
            let skim = window.map(|w| format!("; skim: start of every {}{all}", clock(w))).unwrap_or_default();
            (format!("transcript ({by}{skim}):"), text, false)
        };
        let (head, text, each) = if !self.spots.is_empty() {
            let spots: Vec<(f64, String)> = self.spots.iter().map(|s| (s.lo, s.text.clone())).collect();
            (format!("said about it ({by}):"), rows(&spots), false)
        } else if !self.job.at.is_empty() {
            let wide = if self.job.slow { AROUND_SLOW_S } else { AROUND_S };
            (format!("said around it ({by}):"), rows(&around(&h.segs, &self.job.at, wide)), false)
        } else if self.zoomed() || self.job.full {
            whole(transcript(&h.segs, self.lo, self.hi, budget))
        } else {
            let paras = paragraphs(&h.segs, self.lo, self.hi, CLOSE_S);
            let times: Vec<f64> =
                self.seen.iter().filter(|s| s.how != How::Live).flat_map(|s| s.tiles.iter().map(|t| t.0)).collect();
            if rows(&paras).len() <= WHOLE_CHARS {
                (format!("transcript ({by}):"), rows(&paras), false)
            } else if times.is_empty() {
                whole(transcript(&h.segs, self.lo, self.hi, SKIM_CHARS))
            } else {
                (format!("said at each picture ({by}; all: --full):"), rows(&beside(&h.segs, &times)), true)
            }
        };
        let text = if text.is_empty() { "(no speech: only music or silence)".to_string() } else { text };
        Some((head, text, each))
    }

    pub fn told(self) -> Done {
        let job = self.job;
        let meta = self.meta;
        let title: String = meta["title"].as_str().unwrap_or("video").chars().take(90).collect();
        let by = meta["uploader"].as_str().map(|u| format!(" - {}", u.chars().take(40).collect::<String>()));
        let link = if job.is_link() { format!(" - {}", source(job)) } else { String::new() };
        let dur = meta["duration"].as_f64().unwrap_or(0.0);
        let mut lines = vec![format!("[watch] {title}{} - {}{link}", by.unwrap_or_default(), clock(dur))];
        if self.overview() {
            lines.extend(chapters(meta));
        }
        let (at, said) = (lines.len(), self.said());
        let named = said.as_ref().is_some_and(|(_, _, each)| *each);
        if let Some(beat) = self.seen.as_ref().and_then(|s| s.beat.clone()) {
            lines.push(beat);
        }
        if !self.text.is_empty() {
            let limit = if job.full || !self.overview() { TEXT_FULL_CHARS } else { TEXT_CHARS };
            lines.extend(["text on screen:".to_string(), screen_text(&self.text, limit)]);
        }
        if let Some((head, text, _)) = said {
            lines.extend([head, text]);
        }
        lines.extend(self.notes.iter().map(|n| format!("! {n}")));
        lines.extend(closer(&self, dur));
        let sheet = self.seen.filter(|s| !s.tiles.is_empty()).map(|seen| {
            let desc = described(&seen, named);
            let imgs: Vec<DynamicImage> = seen.tiles.into_iter().map(|(_, img)| DynamicImage::ImageRgb8(img)).collect();
            (DynamicImage::ImageRgb8(sheet_for(&imgs, &seen.stamps, seen.tokens)), desc, at)
        });
        Done { lines, sheet, steps: Vec::new() }
    }
}

/// What the sheet shows. The times are written on it, here they are only named when no line of text has them.
fn described(seen: &Seen, named: bool) -> String {
    let n = seen.tiles.len();
    let plural = if n == 1 { "" } else { "s" };
    let times = || seen.stamps.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>();
    let what = match seen.how {
        How::Scenes => format!("{n} scene{plural}"),
        How::Previews => format!("{n} scene{plural} from small preview images"),
        How::At => return format!("{n} frame{plural} at the asked time{plural}"),
        How::Live => return "the live stream just now".into(),
        How::Slow => {
            let times = times();
            let ends = [times.first(), times.last()].into_iter().flatten().cloned().collect::<Vec<_>>().join(" to ");
            let way = if seen.trail { ", the last one: the whole way of what moves" } else { "" };
            return format!("{n} frame{plural} {ends}{way}");
        }
    };
    if named { what } else { format!("{what} at {}", times().join(" ")) }
}

/// How to look closer, at spots that are worth it.
fn closer(story: &Story, dur: f64) -> Option<String> {
    let job = story.job;
    if !job.at.is_empty() || job.slow || job.fps.is_some() || dur <= 0.0 {
        return None;
    }
    // names and small print are not told by small pictures
    if job.question.is_some() {
        return Some("closer: too small to tell? look at that time large: --at m:ss[,m:ss]".into());
    }
    let busy: Vec<f64> = story.seen.iter().flat_map(|s| s.busy.clone()).collect();
    let peaks: Vec<f64> = if story.zoomed() {
        Vec::new()
    } else {
        story.meta["peaks"].as_array().into_iter().flatten().filter_map(Value::as_f64).collect()
    };
    let names = |all: &[f64], show: fn(f64) -> String| all.iter().map(|t| show(*t)).collect::<Vec<_>>().join(" ");
    let mut parts = Vec::new();
    if !peaks.is_empty() {
        parts.push(format!("watched most: {}", names(&peaks, clock)));
    }
    if !busy.is_empty() {
        parts.push(format!("moves most: {}", names(&busy, fine_clock)));
    }
    let spot = peaks.first().or(busy.first()).copied().unwrap_or(dur * 0.4);
    let whole = clock(spot);
    if !story.zoomed() {
        if dur > 2.0 * PART_S {
            let from = (spot - PART_S / 3.0).max(0.0).floor();
            parts.push(format!("a part: --from {} --to {}", clock(from), clock((from + PART_S).min(dur))));
        }
        parts.push(format!("large: --at {whole}"));
    }
    if !story.zoomed() || !busy.is_empty() {
        parts.push(format!("slow motion: --at {} --slow", busy.first().map_or(whole, |t| fine_clock(*t))));
    }
    (!parts.is_empty()).then(|| format!("closer: {}", parts.join(" | ")))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use image::RgbImage;
    use serde_json::json;

    use super::super::watch::Kind;
    use super::*;

    fn seen(times: &[f64], how: How) -> Seen {
        Seen {
            tiles: times.iter().map(|t| (*t, RgbImage::new(308, 168))).collect(),
            stamps: times.iter().map(|t| clock(*t)).collect(),
            tokens: 66 * times.len() as u32,
            readable: false,
            how,
            trail: false,
            busy: Vec::new(),
            beat: None,
            note: None,
        }
    }

    fn heard(n: usize) -> Heard {
        let segs = (0..n).map(|i| (i as f64 * 5.0, format!("Sentence number {i} is said right here.")));
        Heard { segs: segs.collect(), lang: "en".into(), engine: "captions".into() }
    }

    fn story<'a>(job: &'a Job, meta: &'a Value, seen: Option<Seen>, heard: Option<Heard>) -> Story<'a> {
        let hi = job.hi.or(meta["duration"].as_f64());
        Story {
            job,
            meta,
            seen,
            text: Vec::new(),
            heard,
            spots: Vec::new(),
            lo: job.lo.unwrap_or(0.0),
            hi,
            notes: Vec::new(),
        }
    }

    fn file() -> Job {
        Job::of(Kind::File(PathBuf::from("clip.mp4")), "clip.mp4")
    }

    #[test]
    fn each_picture_of_an_overview_has_its_sentence_and_the_times_come_once() {
        let meta = json!({"title": "T", "duration": 600.0, "peaks": [240.0], "chapters": [{"start_time": 0.0, "title": "Intro"}]});
        let job = file();
        let done = story(&job, &meta, Some(seen(&[10.0, 302.0], How::Previews)), Some(heard(120))).told();
        let text = done.lines.join("\n");
        assert!(text.starts_with("[watch] T - 10:00\nchapters: 0:00 Intro\nsaid at each picture"), "{text}");
        assert!(text.contains("\n0:10 Sentence number 2 is said right here. Sentence number 3"), "{text}");
        assert!(text.contains("\n5:02 Sentence number 60 is"), "{text}");
        assert!(text.contains("watched most: 4:00 | a part: --from 3:40 --to 4:40 | large: --at 4:00"), "{text}");
        let (img, desc, at) = done.sheet.unwrap();
        assert_eq!((desc.as_str(), at), ("2 scenes from small preview images", 2));
        assert_eq!((img.width(), img.height()), (616, 168));
    }

    #[test]
    fn a_short_clip_has_all_its_words_and_one_without_sound_the_times() {
        let meta = json!({"title": "T", "duration": 30.0});
        let job = file();
        let done = story(&job, &meta, Some(seen(&[3.0], How::Scenes)), Some(heard(6))).told();
        assert!(done.lines.iter().any(|l| l.starts_with("transcript (en, captions):")), "{:?}", done.lines);
        assert_eq!(done.sheet.unwrap().1, "1 scene at 0:03");
        let done = story(&job, &meta, Some(seen(&[3.0, 9.0], How::Scenes)), None).told();
        assert_eq!(done.sheet.unwrap().1, "2 scenes at 0:03 0:09");
    }

    #[test]
    fn a_question_brings_its_spots_only() {
        let meta = json!({"title": "T", "duration": 600.0, "chapters": [{"start_time": 0.0, "title": "Intro"}]});
        let job = Job { question: Some("how?".into()), ..file() };
        let mut asked = story(&job, &meta, Some(seen(&[65.0], How::Scenes)), Some(heard(120)));
        asked.spots = vec![Spot { lo: 60.0, hi: 80.0, text: "like this".into() }];
        let lines = asked.told().lines;
        assert_eq!(lines[..3], ["[watch] T - 10:00", "said about it (en, captions):", "1:00 like this"]);
        assert!(lines.len() == 4 && lines[3].starts_with("closer: too small to tell?"), "{lines:?}");
    }

    #[test]
    fn single_frames_bring_what_is_said_around_them() {
        let segs = heard(120).segs;
        let got = around(&segs, &[100.0, 300.0, 110.0], 10.0);
        assert_eq!(got.iter().map(|(t, _)| *t).collect::<Vec<_>>(), vec![90.0, 120.0, 290.0]);
    }

    #[test]
    fn a_skim_ends_with_a_sentence_when_one_ends() {
        let rest = " and more words that go on".repeat(8);
        let first = "This is a first sentence that is long enough to be kept here.";
        assert_eq!(opening(&format!("{first}{rest}")), first);
        assert!(opening(&format!("Short. {rest}")).ends_with(" ..."));
        assert!(opening(&format!("version 2.5{rest}")).ends_with(" ..."));
        assert_eq!(opening("all of it"), "all of it");
    }

    #[test]
    fn transcripts_read_like_2x() {
        let segs: Vec<(f64, String)> =
            vec![(0.0, "a b c".into()), (2.0, "b c d".into()), (40.0, "[Music]".into()), (41.0, "later".into())];
        assert_eq!(paragraphs(&segs, 0.0, None, 30.0), vec![(0.0, "a b c d".into()), (41.0, "later".into())]);
        assert_eq!(transcript(&segs, 0.0, None, 100), ("0:00 a b c d\n0:41 later".into(), None));
        let long: Vec<(f64, String)> = (0..40).map(|i| (f64::from(i) * 30.0, "word ".repeat(40))).collect();
        let (skim, window) = transcript(&long, 0.0, None, 600);
        assert!(window.is_some_and(|w| w > 30.0) && skim.lines().all(|l| l.ends_with(" ...")), "{skim}");
    }
}
