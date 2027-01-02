//! After Effects projects are a closed format, so the installed program reads
//! them: a small script writes its compositions down.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use motion_core::{Anim, Clip, Key, TextStyle, Track, TrackKind};
use motion_media::proc;
use serde_json::Value;

use super::{Taken, lay, read};

const SCRIPT: &str = include_str!("after_effects.jsx");

fn program() -> Option<PathBuf> {
    let root = std::env::var_os("ProgramFiles").map(PathBuf::from)?.join("Adobe");
    let mut all: Vec<PathBuf> = std::fs::read_dir(root)
        .ok()?
        .flatten()
        .map(|e| e.path().join("Support Files/AfterFX.exe"))
        .filter(|p| p.is_file())
        .collect();
    all.sort();
    all.pop()
}

pub fn take(path: &Path) -> Result<Taken> {
    let exe = program().context(
        "this needs After Effects on this PC (Windows), only it can read .aep | export the video there and use it as media",
    )?;
    let path = std::path::absolute(path)?;
    if !path.is_file() {
        bail!("cannot read {}", path.display());
    }
    let dir = tempfile::tempdir()?;
    let (script, out) = (dir.path().join("read.jsx"), dir.path().join("comps.json"));
    let plain = |p: &Path| p.display().to_string().replace('\\', "/").replace('"', "");
    std::fs::write(&script, SCRIPT.replace("@OUT@", &plain(&out)).replace("@SRC@", &plain(&path)))?;
    proc::command(exe).arg("-r").arg(&script).stdout(std::process::Stdio::null()).spawn()?;
    let end = Instant::now() + Duration::from_secs(240);
    while !out.is_file() {
        if Instant::now() > end {
            bail!(
                "After Effects did not answer in 4 minutes | allow scripts there: Edit, Preferences, Scripting, Allow Scripts to Write Files"
            );
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    let v: Value = serde_json::from_str(&read(&out)?).context("After Effects sent something broken")?;
    if let Some(e) = v["error"].as_str() {
        bail!("After Effects: {e}");
    }
    from_json(&v, &path.file_stem().unwrap_or_default().to_string_lossy())
}

fn from_json(v: &Value, name: &str) -> Result<Taken> {
    let comps: HashMap<i64, &Value> =
        v["comps"].as_array().into_iter().flatten().filter_map(|c| Some((c["id"].as_i64()?, c))).collect();
    let main = v["main"].as_i64().and_then(|i| comps.get(&i)).context("no composition in this project")?;
    let num = |k: &str| main[k].as_f64().unwrap_or(0.0);
    let mut t = Taken::new(main["name"].as_str().unwrap_or(name), num("w"), num("h"), num("fps"));
    let mut tracks = Vec::new();
    comp(main, &comps, &mut t, &mut tracks, 0);
    t.project.tracks = tracks;
    Ok(t)
}

fn list(v: &Value) -> Vec<f64> {
    match v {
        Value::Array(a) => a.iter().filter_map(Value::as_f64).collect(),
        v => v.as_f64().into_iter().collect(),
    }
}

/// The value at one place of `p`, changed by `f`, as steps from `zero` on.
/// Points that lie on the line between their neighbours are left out.
fn anim(p: &Value, zero: f64, rough: f64, f: impl Fn(&[f64]) -> f64) -> Option<Anim> {
    if !p["v"].is_null() {
        return Some(Anim::Const(f(&list(&p["v"]))));
    }
    let all: Vec<(f64, f64)> =
        p["k"].as_array()?.iter().filter_map(|k| Some((k[0].as_f64()? - zero, f(&list(&k[1]))))).collect();
    let (first, last) = (*all.first()?, *all.last()?);
    if all.iter().all(|k| (k.1 - first.1).abs() <= rough) {
        return Some(Anim::Const(first.1));
    }
    let mut keep = vec![first];
    let mut from = 0;
    for i in 2..all.len() {
        let (a, b) = (all[from], all[i]);
        let straight = all[from + 1..i].iter().all(|m| {
            let on = a.1 + (b.1 - a.1) * (m.0 - a.0) / (b.0 - a.0).max(1e-9);
            (on - m.1).abs() <= rough
        });
        if !straight {
            from = i - 1;
            keep.push(all[from]);
        }
    }
    keep.push(last);
    Some(Anim::Keys(keep.into_iter().map(|(t, v)| Key { t: t.max(0.0), v, ease: Default::default() }).collect()))
}

fn hex(v: &Value) -> String {
    let c = list(v);
    let p = |i: usize| (c.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{:02x}{:02x}{:02x}", p(0), p(1), p(2))
}

fn comp(c: &Value, comps: &HashMap<i64, &Value>, t: &mut Taken, out: &mut Vec<Track>, depth: usize) {
    let (w, h) = (f64::from(t.project.settings.width), f64::from(t.project.settings.height));
    let size = |k: &str, d: f64| c[k].as_f64().filter(|v| *v > 0.0).unwrap_or(d);
    let (cw, ch) = (size("w", w), size("h", h));
    let fit = (w / cw).min(h / ch);
    for l in c["layers"].as_array().into_iter().flatten().filter(|l| l["on"] != false || l["sound"] == true) {
        let num = |k: &str| l[k].as_f64().unwrap_or(0.0);
        let (from, to) = (num("from").max(0.0), num("to").min(size("duration", 1e9)));
        let mut k = Clip::new(from, to - from);
        k.name = l["name"].as_str().map(Into::into);
        let stretch = l["stretch"].as_f64().filter(|s| *s > 0.0).unwrap_or(100.0) / 100.0;
        k.speed = Anim::Const(1.0 / stretch);
        k.in_point = ((from - num("start")) / stretch).max(0.0);
        let (lw, lh) = (l["w"].as_f64().unwrap_or(0.0), l["h"].as_f64().unwrap_or(0.0));
        let mut native = 1.0;
        if let Some(text) = l["text"].as_object() {
            let mut s = TextStyle::new(text["words"].as_str().unwrap_or("").replace('\r', "\n"));
            s.size = (text["size"].as_f64().unwrap_or(60.0) * fit).clamp(4.0, 2000.0);
            s.color = hex(&text["color"]);
            s.font = "Poppins Bold".into();
            k.text = Some(s);
            t.lose("fonts of texts");
        } else if let Some(inner) = l["comp"].as_i64().and_then(|i| comps.get(&i)).filter(|_| depth < 6) {
            comp(inner, comps, t, &mut k.scene, depth + 1);
            native = (lw * fit / w).max(lh * fit / h);
        } else if let Some(f) = l["file"].as_str() {
            k.src = Some(f.into());
            native = (lw * fit / w).max(lh * fit / h);
        } else if !l["solid"].is_null() {
            k.color = Some(hex(&l["solid"]));
            native = (lw * fit / w).max(lh * fit / h);
        } else {
            t.lose(format!("layer {}", l["name"].as_str().unwrap_or("?")));
            continue;
        }
        if l["adjust"] == true {
            k = Clip { adjust: true, color: None, ..k };
        }
        if l["parent"] == true {
            t.lose("links between layers (parents)");
        }
        for f in l["fx"].as_array().into_iter().flatten().filter_map(Value::as_str) {
            t.lose(format!("effect {f}"));
        }
        let at = |v: &[f64], i: usize| v.get(i).copied().unwrap_or(0.0);
        let anchor = list(&l["anchor"]["v"]);
        let first = anchor.first().copied().map(|x| (x, at(&anchor, 1)));
        let off = match first {
            Some((x, y)) if k.text.is_none() && lw > 0.0 => (lw / 2.0 - x, lh / 2.0 - y),
            _ => (0.0, 0.0),
        };
        let own = list(&l["scale"]["v"]);
        let (sx, sy) = (own.first().copied().unwrap_or(100.0) / 100.0, own.get(1).copied().unwrap_or(100.0) / 100.0);
        let tr = &mut k.transform;
        let (x, y) = (
            if l["px"].is_null() { &l["pos"] } else { &l["px"] },
            if l["py"].is_null() { &l["pos"] } else { &l["py"] },
        );
        let split = !l["py"].is_null();
        if let Some(a) = anim(x, from, 0.3, |v| (at(v, 0) - cw / 2.0 + off.0 * sx) * fit) {
            tr.x = a;
        }
        if let Some(a) = anim(y, from, 0.3, |v| (at(v, usize::from(!split)) - ch / 2.0 + off.1 * sy) * fit) {
            tr.y = a;
        }
        if let Some(a) = anim(&l["scale"], from, 0.002, |v| at(v, 0).abs() / 100.0 * native) {
            tr.scale = a;
        }
        if let Some(a) = anim(&l["rot"], from, 0.1, |v| at(v, 0)) {
            tr.rotation = a;
        }
        if let Some(a) = anim(&l["opacity"], from, 0.005, |v| (at(v, 0) / 100.0).clamp(0.0, 1.0)) {
            tr.opacity = a;
        }
        lay(out, if l["sound"] == true { TrackKind::Audio } else { TrackKind::Video }, vec![k]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn reads_compositions() {
        let keys: Vec<Value> =
            (0..=30).map(|i| json!([f64::from(i) / 30.0, [960.0 + f64::from(i) * 10.0, 540.0]])).collect();
        let v = json!({ "main": 1, "comps": [
            { "id": 1, "name": "Main", "w": 1920, "h": 1080, "fps": 30, "duration": 5, "layers": [
                { "name": "pre", "start": 0, "from": 0, "to": 5, "comp": 2, "w": 960, "h": 540,
                  "pos": { "v": [960, 540] }, "anchor": { "v": [480, 270] }, "scale": { "v": [100, 100] } },
                { "name": "t", "start": 0, "from": 0, "to": 1, "text": { "words": "Hi", "size": 80, "color": [1, 0, 0] },
                  "pos": { "k": keys }, "opacity": { "v": 50 }, "fx": ["Glow"] },
            ]},
            { "id": 2, "name": "Pre", "w": 960, "h": 540, "fps": 30, "duration": 5, "layers": [
                { "name": "s", "start": 0, "from": 1, "to": 9, "solid": [0, 0, 1], "w": 960, "h": 540, "pos": { "v": [480, 270] } },
            ]},
        ]});
        let t = from_json(&v, "x").unwrap();
        let p = &t.project;
        assert_eq!((p.tracks.len(), p.duration()), (2, 5.0));
        let pre = &p.tracks[0].clips[0];
        assert_eq!((pre.transform.x.at(0.0), pre.transform.scale.at(0.0)), (0.0, 0.5));
        assert_eq!((pre.scene[0].clips[0].start, pre.scene[0].clips[0].duration), (1.0, 4.0));
        let text = &p.tracks[1].clips[0];
        let Anim::Keys(k) = &text.transform.x else { panic!("it moves") };
        assert_eq!((k.len(), k[1].v), (2, 300.0));
        assert_eq!(text.transform.opacity.at(0.0), 0.5);
        assert!(t.lost.iter().any(|l| l.contains("Glow")));
    }
}
