//! Exchange files of other editors: FCPXML (Resolve, Final Cut) and the older
//! XML of Final Cut 7 (Premiere, Resolve).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use motion_core::{Anim, Clip, TextStyle, TrackKind, TransitionRef};
use motion_media::proc;
use roxmltree::{Document, Node, ParsingOptions};

use super::{Taken, cut_like, read};

pub fn take(path: &Path) -> Result<Taken> {
    let text = read(path)?;
    let o = ParsingOptions { allow_dtd: true, ..ParsingOptions::default() };
    let doc = Document::parse_with_options(&text, o).context("this XML is damaged")?;
    let name = path.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    match doc.root_element().tag_name().name() {
        "fcpxml" => fcpxml(&doc, &name),
        "xmeml" => xmeml(&doc, &name),
        other => bail!("<{other}> is no timeline | export .fcpxml or Final Cut Pro 7 XML"),
    }
}

/// Lets the running Resolve export the timeline that is open in it.
pub fn ask_resolve() -> Result<Taken> {
    const BY_HAND: &str = "in Resolve: File, Export, Timeline, type FCPXML; then `import file.fcpxml`";
    let env = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let places = [
        env("ProgramFiles").map(|p| p.join("Blackmagic Design/DaVinci Resolve/fuscript.exe")),
        Some("/Applications/DaVinci Resolve/DaVinci Resolve.app/Contents/Libraries/Fusion/fuscript".into()),
        Some("/opt/resolve/libs/Fusion/fuscript".into()),
    ];
    let exe = places.into_iter().flatten().find(|p| p.is_file()).context("DaVinci Resolve is not on this PC")?;
    let dir = tempfile::tempdir()?;
    let (script, out) = (dir.path().join("export.lua"), dir.path().join("timeline.fcpxml"));
    let target = out.display().to_string().replace('\\', "/");
    let code = format!(
        "local r = Resolve()\nlocal t = r:GetProjectManager():GetCurrentProject():GetCurrentTimeline()\n\
         t:Export([==[{target}]==], r.EXPORT_FCPXML_1_10, r.EXPORT_NONE)\nprint(t:GetName())\n"
    );
    std::fs::write(&script, code)?;
    let ran = proc::command(exe).args(["-l", "lua"]).arg(&script).output()?;
    if !out.is_file() {
        bail!("Resolve did not hand the timeline over (it must run, and the free version may refuse) | {BY_HAND}");
    }
    let mut t = take(&out)?;
    let said = String::from_utf8_lossy(&ran.stdout);
    t.name = said.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("davinci").trim().into();
    Ok(t)
}

/// `1001/30000s`, `5s` or `0`.
fn secs(v: Option<&str>) -> f64 {
    let v = v.unwrap_or("0").trim_end_matches('s');
    let n = |s: &str| s.trim().parse::<f64>().unwrap_or(0.0);
    let t = match v.split_once('/') {
        Some((a, b)) => n(a) / n(b),
        None => n(v),
    };
    if t.is_finite() { t } else { 0.0 }
}

/// The path in a `file://` address.
fn file_of(url: &str) -> String {
    let p = url.strip_prefix("file://").map_or(url, |p| p.strip_prefix("localhost").unwrap_or(p));
    let bytes = p.as_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < bytes.len() {
        let code =
            (bytes[i] == b'%').then(|| p.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok())).flatten();
        out.push(code.unwrap_or(bytes[i]));
        i += if code.is_some() { 3 } else { 1 };
    }
    let p = String::from_utf8_lossy(&out).into_owned();
    let drive = p.as_bytes().get(2) == Some(&b':') && p.starts_with('/');
    if drive { p[1..].into() } else { p }
}

fn child<'a>(n: Node<'a, 'a>, name: &str) -> Option<Node<'a, 'a>> {
    n.children().find(|c| c.has_tag_name(name))
}

struct Asset {
    file: String,
    start: f64,
    sound_only: bool,
}

fn fcpxml(doc: &Document, name: &str) -> Result<Taken> {
    let mut assets = HashMap::new();
    for a in doc.descendants().filter(|n| n.has_tag_name("asset")) {
        let url = a.attribute("src").or(child(a, "media-rep").and_then(|m| m.attribute("src")));
        if let (Some(id), Some(url)) = (a.attribute("id"), url) {
            let sound_only = a.attribute("hasVideo") != Some("1") && a.attribute("hasAudio") == Some("1");
            assets.insert(id, Asset { file: file_of(url), start: secs(a.attribute("start")), sound_only });
        }
    }
    let seq = doc.descendants().find(|n| n.has_tag_name("sequence")).context("no timeline in this file")?;
    let of = |k: &str| seq.attribute(k);
    let f = doc.descendants().find(|n| n.has_tag_name("format") && n.attribute("id") == of("format"));
    let num = |k: &str| f.and_then(|f| f.attribute(k)).and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let frame = secs(f.and_then(|f| f.attribute("frameDuration")));
    let title = doc.descendants().find(|n| n.has_tag_name("project")).and_then(|p| p.attribute("name"));
    let fps = if frame > 0.0 { (1000.0 / frame).round() / 1000.0 } else { 30.0 };
    let mut t = Taken::new(title.unwrap_or(name), num("width"), num("height"), fps);
    let mut lanes: HashMap<i32, Vec<Clip>> = HashMap::new();
    let spine = child(seq, "spine").context("the timeline is empty")?;
    story(spine, 0.0, secs(of("tcStart")), 0, &assets, &mut t, &mut lanes, 0);
    let mut order: Vec<_> = lanes.into_iter().collect();
    order.sort_by_key(|l| l.0);
    for (_, clips) in order {
        let (heard, seen) = clips.into_iter().partition(|c: &Clip| c.src.is_some() && c.name.as_deref() == Some(SOUND));
        t.track(TrackKind::Video, seen);
        t.track(TrackKind::Audio, heard);
    }
    for c in t.project.tracks.iter_mut().flat_map(|t| &mut t.clips) {
        c.name = c.name.take().filter(|n| n != SOUND);
    }
    Ok(t)
}

const SOUND: &str = "\u{1}sound";

/// Walks the clips of `parent`; `zero` is where its local time `local` lies.
#[expect(clippy::too_many_arguments, reason = "one walk, all of it is state")]
fn story(
    parent: Node,
    zero: f64,
    local: f64,
    lane: i32,
    assets: &HashMap<&str, Asset>,
    t: &mut Taken,
    lanes: &mut HashMap<i32, Vec<Clip>>,
    depth: usize,
) {
    if depth > 12 {
        return;
    }
    let mut cut = None;
    for n in parent.children().filter(Node::is_element) {
        let tag = n.tag_name().name();
        let at = zero + n.attribute("offset").map_or(0.0, |o| secs(Some(o)) - local);
        let long = secs(n.attribute("duration"));
        if tag == "transition" {
            let plugin = cut_like(n.attribute("name").unwrap_or("")).to_string();
            cut = Some(TransitionRef { plugin, duration: long.clamp(0.05, 3.0), params: Default::default() });
            continue;
        }
        if !matches!(
            tag,
            "asset-clip"
                | "clip"
                | "video"
                | "audio"
                | "title"
                | "gap"
                | "sync-clip"
                | "ref-clip"
                | "spine"
                | "mc-clip"
        ) {
            continue;
        }
        let here = n.attribute("lane").and_then(|l| l.parse().ok()).unwrap_or(lane);
        let start = secs(n.attribute("start"));
        if tag == "spine" {
            story(n, at, 0.0, here, assets, t, lanes, depth + 1);
            continue;
        }
        let holder = n.descendants().find(|d| d.attribute("ref").is_some_and(|r| assets.contains_key(r)));
        let asset = holder.and_then(|h| assets.get(h.attribute("ref")?));
        let mut c = Clip::new(at, long);
        if tag == "title" {
            c.text = Some(title(n, t));
        } else if let Some(a) = asset.filter(|_| tag != "gap") {
            c.src = Some(a.file.clone());
            let first = if n.attribute("start").is_some() { start } else { a.start };
            c.in_point = (first - a.start).max(0.0);
            c.name =
                if a.sound_only || tag == "audio" { Some(SOUND.into()) } else { n.attribute("name").map(Into::into) };
        } else if tag == "ref-clip" || tag == "mc-clip" {
            t.lose(format!("nested clip {}", n.attribute("name").unwrap_or("?")));
        }
        if c.src.is_some() || c.text.is_some() {
            adjust(n, &mut c, t);
            c.transition = cut.take();
            lanes.entry(here).or_default().push(c);
        }
        if tag != "clip" && tag != "sync-clip" {
            story(n, at, start, here, assets, t, lanes, depth + 1);
        } else if n.children().any(|k| k.attribute("lane").is_some()) {
            t.lose("clips attached to a combined clip");
        }
    }
}

fn adjust(n: Node, c: &mut Clip, t: &mut Taken) {
    let pair = |v: &str| {
        let mut p = v.split_whitespace().filter_map(|x| x.parse::<f64>().ok());
        Some((p.next()?, p.next()?))
    };
    if let Some(a) = child(n, "adjust-transform") {
        let percent = f64::from(t.project.settings.height) / 100.0;
        if let Some((x, y)) = a.attribute("position").and_then(pair) {
            (c.transform.x, c.transform.y) = (Anim::Const(x * percent), Anim::Const(-y * percent));
        }
        if let Some((x, _)) = a.attribute("scale").and_then(pair) {
            c.transform.scale = Anim::Const(x.abs());
        }
        if let Some(r) = a.attribute("rotation").and_then(|r| r.parse::<f64>().ok()) {
            c.transform.rotation = Anim::Const(-r);
        }
        if a.children().any(|p| p.has_tag_name("param")) {
            t.lose("keyframes of position and size");
        }
    }
    let amount = |tag: &str| child(n, tag).and_then(|a| a.attribute("amount"));
    if let Some(o) = amount("adjust-blend").and_then(|a| a.parse::<f64>().ok()) {
        c.transform.opacity = Anim::Const(o.clamp(0.0, 1.0));
    }
    if let Some(db) = amount("adjust-volume").and_then(|a| a.trim_end_matches("dB").parse::<f64>().ok()) {
        c.volume = Anim::Const(if db <= -96.0 { 0.0 } else { 10f64.powf(db / 20.0).min(10.0) });
    }
    if let Some(map) = child(n, "timeMap") {
        let p: Vec<_> = map.children().filter(|p| p.has_tag_name("timept")).collect();
        if let [a, .., b] = p[..] {
            let time = secs(b.attribute("time")) - secs(a.attribute("time"));
            let speed = (secs(b.attribute("value")) - secs(a.attribute("value"))) / time;
            if speed.is_finite() && speed > 0.0 {
                c.speed = Anim::Const(speed.clamp(0.05, 100.0));
                c.in_point *= speed;
            }
            if p.len() > 2 {
                t.lose("speed ramps (the average speed is kept)");
            }
        }
    }
    for k in n.children().filter(|k| k.tag_name().name().starts_with("filter-")) {
        t.lose(format!("effect {}", k.attribute("name").unwrap_or("?")));
    }
}

fn title(n: Node, t: &mut Taken) -> TextStyle {
    let words: String = n
        .children()
        .filter(|k| k.has_tag_name("text"))
        .flat_map(|k| k.descendants())
        .filter_map(|d| d.is_text().then(|| d.text()).flatten())
        .collect();
    let mut s = TextStyle::new(words.trim().to_string());
    let style = n.descendants().filter(|d| d.has_tag_name("text-style")).find(|d| d.attribute("fontSize").is_some());
    let size = style.and_then(|d| d.attribute("fontSize")).and_then(|v| v.parse::<f64>().ok()).unwrap_or(60.0);
    s.size = (size * f64::from(t.project.settings.height) / 1080.0).clamp(4.0, 2000.0);
    s.font = "Poppins Bold".into();
    if let Some(c) = style.and_then(|d| d.attribute("fontColor")) {
        let p: Vec<u8> = c
            .split_whitespace()
            .filter_map(|v| v.parse::<f64>().ok())
            .map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8)
            .collect();
        if let [r, g, b, ..] = p[..] {
            s.color = format!("#{r:02x}{g:02x}{b:02x}");
        }
    }
    t.lose("fonts of titles");
    s
}

fn said<'a>(n: Node<'a, 'a>, name: &str) -> Option<&'a str> {
    child(n, name)?.text().map(str::trim)
}

fn xmeml(doc: &Document, name: &str) -> Result<Taken> {
    let seq = doc.descendants().find(|n| n.has_tag_name("sequence")).context("no timeline in this file")?;
    let num = |n: Option<Node>, k: &str| n.and_then(|n| said(n, k)).and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.0);
    let rate = child(seq, "rate");
    let ntsc = rate.and_then(|r| said(r, "ntsc")).is_some_and(|v| v.eq_ignore_ascii_case("true"));
    let base = num(rate, "timebase").max(1.0);
    let fps = if ntsc { (base * 1_000_000.0 / 1001.0).round() / 1000.0 } else { base };
    let media = child(seq, "media").context("the timeline is empty")?;
    let video = child(media, "video");
    let shape = video.and_then(|v| v.descendants().find(|n| n.has_tag_name("samplecharacteristics")));
    let mut t = Taken::new(said(seq, "name").unwrap_or(name), num(shape, "width"), num(shape, "height"), fps);
    let mut files = HashMap::new();
    for f in doc.descendants().filter(|n| n.has_tag_name("file")) {
        if let (Some(id), Some(url)) = (f.attribute("id"), said(f, "pathurl")) {
            files.insert(id, file_of(url));
        }
    }
    let mut pictured: Vec<(String, i64)> = Vec::new();
    for (kind, part) in [(TrackKind::Video, video), (TrackKind::Audio, child(media, "audio"))] {
        for track in part.into_iter().flat_map(|p| p.children()).filter(|n| n.has_tag_name("track")) {
            let (mut clips, mut cut): (Vec<Clip>, Option<(f64, TransitionRef)>) = (Vec::new(), None);
            for n in track.children().filter(Node::is_element) {
                let (from, to) = (num(Some(n), "start"), num(Some(n), "end"));
                if n.has_tag_name("transitionitem") {
                    let name = child(n, "effect").and_then(|e| said(e, "name")).unwrap_or("");
                    let duration = ((to - from) / fps).clamp(0.05, 3.0);
                    let middle = (from + to) / 2.0;
                    if let Some(l) = clips.last_mut().filter(|l| l.duration < 0.0) {
                        l.duration = middle / fps - l.start;
                    }
                    cut = Some((
                        middle,
                        TransitionRef { plugin: cut_like(name).into(), duration, params: Default::default() },
                    ));
                    continue;
                }
                if !n.has_tag_name("clipitem") || said(n, "enabled").is_some_and(|e| e.eq_ignore_ascii_case("false")) {
                    continue;
                }
                let Some(file) = child(n, "file").and_then(|f| files.get(f.attribute("id")?)) else {
                    t.lose(format!("a clip without a file: {}", said(n, "name").unwrap_or("?")));
                    continue;
                };
                let (a, z) = (num(Some(n), "in"), num(Some(n), "out"));
                let joined = cut.take();
                let start = if from < 0.0 { joined.as_ref().map_or(0.0, |c| c.0) } else { from };
                let skip = if from < 0.0 { joined.as_ref().map_or(0.0, |c| c.1.duration * fps / 2.0) } else { 0.0 };
                let end = if to < 0.0 { start - 1.0 } else { to };
                let mut c = Clip::media(file.clone(), start / fps, (end - start) / fps);
                c.in_point = (a + skip) / fps;
                let speed = (z - a) / (to - from);
                if from >= 0.0 && to > from && speed.is_finite() && speed > 0.0 && (speed - 1.0).abs() > 0.02 {
                    c.speed = Anim::Const(speed.clamp(0.05, 100.0));
                }
                c.transition = joined.map(|c| c.1).filter(|_| kind == TrackKind::Video);
                c.name = said(n, "name").map(Into::into);
                if n.descendants().any(|d| d.has_tag_name("effect")) {
                    t.lose("effects, size and position");
                }
                clips.push(c);
            }
            clips.retain(|c| c.duration > 0.0);
            if kind == TrackKind::Video {
                pictured.extend(clips.iter().map(|c| (c.src.clone().unwrap_or_default(), (c.start * 100.0) as i64)));
                for c in &mut clips {
                    c.muted = true;
                }
            } else {
                let mut seen = Vec::new();
                clips.retain(|c| {
                    let key = (c.src.clone().unwrap_or_default(), (c.start * 100.0) as i64);
                    let new = !seen.contains(&key);
                    seen.push(key);
                    new
                });
            }
            t.track(kind, clips);
        }
    }
    let mut once: Vec<(String, i64)> = Vec::new();
    for track in t.project.tracks.iter_mut().filter(|t| t.kind == TrackKind::Audio) {
        track.clips.retain(|c| {
            let key = (c.src.clone().unwrap_or_default(), (c.start * 100.0) as i64);
            let second = once.contains(&key) && pictured.contains(&key);
            once.push(key);
            !second
        });
    }
    t.project.tracks.retain(|t| !t.clips.is_empty());
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Taken {
        let f = tempfile::NamedTempFile::with_suffix(".xml").unwrap();
        std::fs::write(f.path(), text).unwrap();
        take(f.path()).unwrap()
    }

    #[test]
    fn times_and_paths() {
        assert!((secs(Some("1001/30000s")) - 0.033_366).abs() < 1e-5);
        assert_eq!(secs(Some("1/0s")), 0.0);
        assert_eq!(file_of("file:///C:/a%20b/c%C3%A4.mp4"), "C:/a b/cä.mp4");
        assert_eq!(file_of("file://localhost/Users/x.mov"), "/Users/x.mov");
    }

    #[test]
    fn reads_fcpxml() {
        let t = parse(
            r#"<?xml version="1.0"?><!DOCTYPE fcpxml><fcpxml version="1.10"><resources>
            <format id="r1" frameDuration="1/25s" width="1920" height="1080"/>
            <asset id="a1" start="3600s" hasVideo="1" hasAudio="1"><media-rep src="file:///C:/a.mp4"/></asset>
            <asset id="a2" start="0s" hasAudio="1" src="file:///C:/m.wav"/></resources>
            <library><event><project name="Cut"><sequence format="r1" tcStart="3600s"><spine>
            <asset-clip ref="a1" offset="3600s" start="3602s" duration="4s" name="one"><adjust-transform position="10 20" scale="2 2"/>
              <title lane="1" offset="3603s" duration="2s"><text><text-style ref="s">Hi</text-style></text></title>
              <asset-clip ref="a2" lane="-1" offset="3602s" duration="4s"/></asset-clip>
            <transition name="Cross Dissolve" offset="3603.5s" duration="1s"/>
            <asset-clip ref="a1" offset="3604s" start="3610s" duration="2s"/>
            </spine></sequence></project></event></library></fcpxml>"#,
        );
        let p = &t.project;
        assert_eq!((t.name.as_str(), p.settings.fps, p.duration()), ("Cut", 25.0, 6.0));
        let text = p.tracks.iter().flat_map(|t| &t.clips).find(|c| c.text.is_some()).unwrap();
        assert_eq!((text.start, text.duration), (1.0, 2.0));
        let main = p.tracks.iter().find(|t| t.clips.len() == 2).unwrap();
        assert_eq!((main.clips[0].in_point, main.clips[0].transform.x.at(0.0)), (2.0, 108.0));
        assert_eq!(main.clips[1].transition.as_ref().unwrap().plugin, "fade");
        assert_eq!(p.tracks.iter().filter(|t| t.kind == TrackKind::Audio).count(), 1);
    }

    #[test]
    fn reads_premiere() {
        let t = parse(
            r#"<?xml version="1.0"?><!DOCTYPE xmeml><xmeml version="4"><sequence><name>S</name>
            <rate><timebase>30</timebase><ntsc>FALSE</ntsc></rate><media><video><format><samplecharacteristics>
            <width>1280</width><height>720</height></samplecharacteristics></format><track>
            <clipitem><name>a</name><start>0</start><end>-1</end><in>30</in><out>105</out><file id="f"><pathurl>file://localhost/C%3a/a.mp4</pathurl></file></clipitem>
            <transitionitem><start>45</start><end>75</end><effect><name>Zoom</name></effect></transitionitem>
            <clipitem><name>b</name><start>-1</start><end>120</end><in>0</in><out>75</out><file id="f"/></clipitem>
            </track></video><audio><track><clipitem><start>0</start><end>60</end><in>30</in><out>90</out><file id="f"/></clipitem></track></audio></media></sequence></xmeml>"#,
        );
        let v = &t.project.tracks[0].clips;
        assert_eq!((v[0].start, v[0].duration, v[0].in_point), (0.0, 2.0, 1.0));
        assert_eq!((v[1].start, v[1].duration, v[1].in_point), (2.0, 2.0, 0.5));
        assert_eq!(v[1].transition.as_ref().unwrap().plugin, "zoom");
        assert_eq!(v[0].src.as_deref(), Some("C:/a.mp4"));
    }
}
