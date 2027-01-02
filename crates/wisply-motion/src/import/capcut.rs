//! CapCut keeps a project as `draft_content.json`: times in microseconds,
//! places in halves of the canvas with y upwards.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use motion_core::{Anim, Clip, Key, TextStyle, TrackKind, TransitionRef};
use serde_json::Value;

use super::{Taken, cut_like, lay, read};

const MAIN: &str = "draft_content.json";
const OLD: &str = "draft_info.json";

fn homes() -> Vec<PathBuf> {
    let get = |k: &str| std::env::var_os(k).map(PathBuf::from);
    let mut out = Vec::new();
    for app in ["CapCut", "JianyingPro"] {
        if let Some(d) = get("LOCALAPPDATA") {
            out.push(d.join(app).join("User Data/Projects/com.lveditor.draft"));
        }
        if let Some(d) = get("HOME") {
            out.push(d.join("Movies").join(app).join("User Data/Projects/com.lveditor.draft"));
        }
    }
    out
}

fn file_in(dir: &Path) -> Option<PathBuf> {
    [MAIN, OLD].iter().map(|f| dir.join(f)).find(|f| f.is_file())
}

fn projects() -> Vec<(String, PathBuf)> {
    let dirs = homes().into_iter().filter_map(|h| std::fs::read_dir(h).ok()).flatten().flatten();
    let mut all: Vec<_> = dirs
        .filter_map(|e| {
            let f = file_in(&e.path())?;
            let when = f.metadata().and_then(|m| m.modified()).ok();
            Some((when, e.file_name().to_string_lossy().into_owned(), e.path()))
        })
        .collect();
    all.sort_by_key(|p| std::cmp::Reverse(p.0));
    all.into_iter().map(|(_, n, p)| (n, p)).collect()
}

pub fn list() -> String {
    let all: Vec<String> = projects().into_iter().take(40).map(|p| format!("capcut {}", p.0)).collect();
    let rest = "other sources: davinci | file.fcpxml | file.xml | file.aep";
    if all.is_empty() {
        format!("no CapCut projects on this PC\n{rest}")
    } else {
        format!("{}\n{rest}", all.join("\n"))
    }
}

pub fn take(source: &str) -> Result<Taken> {
    let path = Path::new(source);
    let dir = if path.is_dir() {
        path.to_path_buf()
    } else if path.is_file() {
        path.parent().unwrap_or(Path::new(".")).to_path_buf()
    } else {
        let name = source.strip_prefix("capcut ").unwrap_or(source);
        let found = projects().into_iter().find(|p| p.0.eq_ignore_ascii_case(name));
        found.with_context(|| format!("no project '{source}' | `import` lists them"))?.1
    };
    let file = file_in(&dir).with_context(|| format!("{} is no CapCut project", dir.display()))?;
    let text = read(&file)?;
    let Ok(v) = serde_json::from_str::<Value>(&text) else {
        bail!(
            "this version locks its project files | export the video there, or open the project in CapCut's web editor"
        );
    };
    let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
    from_json(&v, &name, &dir)
}

fn secs(v: &Value) -> f64 {
    v.as_f64().unwrap_or(0.0) / 1e6
}

fn from_json(v: &Value, name: &str, dir: &Path) -> Result<Taken> {
    let canvas = &v["canvas_config"];
    let side = |k: &str| canvas[k].as_f64().unwrap_or(0.0);
    let mut t = Taken::new(name, side("width"), side("height"), v["fps"].as_f64().unwrap_or(30.0));
    let mut tracks = Vec::new();
    timeline(v, dir, &mut t, &mut tracks, 0);
    t.project.tracks = tracks;
    Ok(t)
}

fn timeline(v: &Value, dir: &Path, t: &mut Taken, out: &mut Vec<motion_core::Track>, depth: usize) {
    let mut things: HashMap<&str, (&str, &Value)> = HashMap::new();
    for (kind, list) in v["materials"].as_object().into_iter().flatten() {
        for m in list.as_array().into_iter().flatten() {
            if let Some(id) = m["id"].as_str() {
                things.insert(id, (kind, m));
            }
        }
    }
    for track in v["tracks"].as_array().into_iter().flatten() {
        let (mut seen, mut heard) = (Vec::new(), Vec::new());
        let mut cut: Option<TransitionRef> = None;
        for s in track["segments"].as_array().into_iter().flatten() {
            let Some((kind, m)) = s["material_id"].as_str().and_then(|i| things.get(i)).copied() else { continue };
            let extra: Vec<_> = s["extra_material_refs"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|r| things.get(r.as_str()?).copied())
                .collect();
            let time = &s["target_timerange"];
            let mut c = Clip::new(secs(&time["start"]), secs(&time["duration"]));
            let nested = extra.iter().find(|e| e.0 == "drafts").map(|e| &e.1["draft"]);
            match kind {
                "videos" | "audios" => {
                    c.in_point = secs(&s["source_timerange"]["start"]);
                    if let Some(inner) = nested.filter(|d| d.is_object() && depth < 6) {
                        timeline(inner, dir, t, &mut c.scene, depth + 1);
                    } else {
                        match m["path"].as_str().filter(|p| !p.is_empty()) {
                            Some(p) => c.src = Some(real(p, dir)),
                            None => {
                                t.lose(format!(
                                    "a clip without a file: {}",
                                    m["material_name"].as_str().unwrap_or("?")
                                ));
                                continue;
                            }
                        }
                    }
                    c.name = ["material_name", "name"].iter().find_map(|k| m[*k].as_str()).map(String::from);
                }
                "texts" => c.text = Some(text(m, t)),
                "video_effects" | "effects" | "filters" => {
                    t.lose(format!("effect {}", m["name"].as_str().unwrap_or("?")));
                    continue;
                }
                "stickers" => {
                    t.lose("stickers");
                    continue;
                }
                other => {
                    t.lose(other);
                    continue;
                }
            }
            look(s, &mut c, t);
            c.transition = cut.take();
            for (kind, e) in extra {
                match kind {
                    "transitions" => {
                        let name = e["name"].as_str().unwrap_or("");
                        let duration = secs(&e["duration"]).clamp(0.05, 3.0);
                        cut =
                            Some(TransitionRef { plugin: cut_like(name).into(), duration, params: Default::default() });
                    }
                    "audio_fades" => {
                        c.fade_in = secs(&e["fade_in_duration"]);
                        c.fade_out = secs(&e["fade_out_duration"]);
                    }
                    "material_animations" if e["animations"].as_array().is_some_and(|a| !a.is_empty()) => {
                        t.lose("CapCut's ready-made animations");
                    }
                    "masks" | "common_mask" => t.lose("masks"),
                    _ => {}
                }
            }
            if kind == "audios" { heard.push(c) } else { seen.push(c) }
        }
        lay(out, TrackKind::Video, seen);
        lay(out, TrackKind::Audio, heard);
    }
}

/// Files inside the project folder are written with a placeholder in front.
fn real(path: &str, dir: &Path) -> String {
    let inside = path.strip_prefix("##_draftpath_placeholder_").and_then(|p| p.split_once("_##"));
    match inside {
        Some((_, rest)) => dir.join(rest.trim_start_matches(['/', '\\'])).display().to_string(),
        None => path.into(),
    }
}

fn look(s: &Value, c: &mut Clip, t: &mut Taken) {
    let (w, h) = (f64::from(t.project.settings.width), f64::from(t.project.settings.height));
    let (place, tr) = (&s["clip"], &mut c.transform);
    let num = |v: &Value, d: f64| v.as_f64().filter(|v| v.is_finite()).unwrap_or(d);
    tr.x = Anim::Const(num(&place["transform"]["x"], 0.0) * w / 2.0);
    tr.y = Anim::Const(-num(&place["transform"]["y"], 0.0) * h / 2.0);
    tr.scale = Anim::Const(num(&place["scale"]["x"], 1.0));
    tr.rotation = Anim::Const(num(&place["rotation"], 0.0));
    tr.opacity = Anim::Const(num(&place["alpha"], 1.0).clamp(0.0, 1.0));
    c.volume = Anim::Const(num(&s["volume"], 1.0).clamp(0.0, 10.0));
    c.speed = Anim::Const(num(&s["speed"], 1.0).clamp(0.05, 100.0));
    for side in ["horizontal", "vertical"] {
        if place["flip"][side] == true {
            t.lose("mirrored clips");
        }
    }
    if s["reverse"] == true {
        t.lose("backwards clips");
    }
    for k in s["common_keyframes"].as_array().into_iter().flatten() {
        let kind = k["property_type"].as_str().unwrap_or("");
        let (target, by) = match kind {
            "KFTypePositionX" => (&mut tr.x, w / 2.0),
            "KFTypePositionY" => (&mut tr.y, -h / 2.0),
            "KFTypeScaleX" | "UNIFORM_SCALE" => (&mut tr.scale, 1.0),
            "KFTypeRotation" => (&mut tr.rotation, 1.0),
            "KFTypeAlpha" => (&mut tr.opacity, 1.0),
            "KFTypeVolume" => (&mut c.volume, 1.0),
            _ => continue,
        };
        let mut keys: Vec<Key> = k["keyframe_list"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|f| {
                let v = f["values"].as_array()?.first()?.as_f64()? * by;
                Some(Key { t: secs(&f["time_offset"]).max(0.0), v, ease: Default::default() })
            })
            .collect();
        keys.sort_by(|a, b| a.t.total_cmp(&b.t));
        keys.dedup_by(|a, b| (a.t - b.t).abs() < 1e-4);
        if !keys.is_empty() {
            *target = Anim::Keys(keys);
        }
    }
}

fn hex(c: &Value) -> Option<String> {
    let c = c.as_array()?;
    let part = |i: usize| (c.get(i).and_then(Value::as_f64).unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!("#{:02x}{:02x}{:02x}", part(0), part(1), part(2)))
}

fn text(m: &Value, t: &mut Taken) -> TextStyle {
    let raw = m["content"].as_str().unwrap_or("");
    let inner: Value = serde_json::from_str(raw).unwrap_or_default();
    let words = match inner["text"].as_str() {
        Some(s) => s.to_string(),
        None => raw.split('<').filter_map(|p| p.split_once('>').map_or(Some(p), |x| Some(x.1))).collect(),
    };
    let first = &inner["styles"][0];
    let mut s = TextStyle::new(words.trim().to_string());
    let size = first["size"].as_f64().or(m["font_size"].as_f64()).unwrap_or(15.0);
    let small = f64::from(t.project.settings.width.min(t.project.settings.height));
    s.size = (size * small * 0.0075).clamp(4.0, 2000.0).round();
    s.font = "Poppins Bold".into();
    let color = hex(&first["fill"]["content"]["solid"]["color"]);
    if let Some(c) = color.or(m["text_color"].as_str().filter(|c| c.starts_with('#')).map(String::from)) {
        s.color = c;
    }
    t.lose("fonts and exact size of texts");
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_a_draft() {
        let v = json!({
            "fps": 30.0, "canvas_config": { "width": 1080, "height": 1920 },
            "materials": {
                "videos": [{ "id": "a", "path": "C:/x/a.mp4" }, { "id": "b", "path": "##_draftpath_placeholder_1_##/b.png" }],
                "texts": [{ "id": "t", "content": "{\"text\":\"Hi\",\"styles\":[{\"size\":10,\"fill\":{\"content\":{\"solid\":{\"color\":[1,0,0]}}}}]}" }],
                "transitions": [{ "id": "x", "name": "Whip", "duration": 500000 }],
            },
            "tracks": [
                { "type": "video", "segments": [
                    { "material_id": "a", "extra_material_refs": ["x"], "speed": 2.0, "volume": 0.5,
                      "source_timerange": { "start": 1000000, "duration": 4000000 },
                      "target_timerange": { "start": 0, "duration": 2000000 },
                      "clip": { "scale": { "x": 1.5 }, "transform": { "x": 0.5, "y": 0.5 }, "alpha": 1.0 },
                      "common_keyframes": [{ "property_type": "KFTypeRotation", "keyframe_list": [
                          { "time_offset": 0, "values": [0.0] }, { "time_offset": 1000000, "values": [90.0] }] }] },
                    { "material_id": "b", "target_timerange": { "start": 2000000, "duration": 1000000 } },
                ]},
                { "type": "text", "segments": [{ "material_id": "t", "target_timerange": { "start": 0, "duration": 1000000 } }] },
            ],
        });
        let t = from_json(&v, "x", Path::new("C:/draft")).unwrap();
        let p = &t.project;
        assert_eq!((p.settings.width, p.tracks.len(), p.duration()), (1080, 2, 3.0));
        let [a, b] = &p.tracks[0].clips[..] else { panic!() };
        assert_eq!(
            (a.in_point, a.speed.at(0.0), a.transform.x.at(0.0), a.transform.y.at(0.0)),
            (1.0, 2.0, 270.0, -480.0)
        );
        assert_eq!(a.transform.rotation.at(0.5), 45.0);
        assert_eq!(b.transition.as_ref().unwrap().plugin, "whip");
        assert!(b.src.as_ref().unwrap().ends_with("b.png") && !b.src.as_ref().unwrap().contains('#'));
        let s = p.tracks[1].clips[0].text.as_ref().unwrap();
        assert_eq!((s.content.as_str(), s.color.as_str()), ("Hi", "#ff0000"));
    }
}
