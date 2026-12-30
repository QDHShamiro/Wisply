//! Short words for films: `camera orbit secs=6` finds its own places around the model, `explode` pulls all parts
//! of a model away from each other. Both become ordinary camera places and joints.

use std::sync::Arc;

use crate::cine::Shot;
use crate::math::{Aabb, V3, v3};
use crate::motion::{CamKey, Drive, Joint, Motion, part_box};
use crate::scene::Scene;

/// What one `camera WORD` line does to the camera from where the line before it left it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CamMove {
    /// degrees around the model, to the right
    pub turn: f32,
    /// degrees up over the model
    pub up: f32,
    /// how much bigger the model is at the end
    pub zoom: f32,
    pub look: Option<V3>,
    /// where the camera starts: degrees from the front to the right side
    pub from: Option<f32>,
    pub fov: Option<f32>,
    pub secs: f32,
}

pub const WORDS: &[&str] = &["orbit", "push", "pull", "rise", "sink", "pan", "hold"];

/// The usual size of a move: turn, up, zoom.
pub fn usual(word: &str) -> Option<[f32; 3]> {
    Some(match word {
        "orbit" => [360.0, 0.0, 1.0],
        "push" => [0.0, 0.0, 1.8],
        "pull" => [0.0, 0.0, 0.55],
        "rise" => [0.0, 40.0, 1.0],
        "sink" => [0.0, -10.0, 1.0],
        "pan" => [40.0, 0.0, 1.0],
        "hold" => [0.0, 0.0, 1.0],
        _ => return None,
    })
}

/// The camera places of all moves around a model with this box.
pub fn keys(moves: &[CamMove], room: Aabb) -> Vec<CamKey> {
    let secs: f32 = moves.iter().map(|m| m.secs).sum();
    let Some(first) = moves.first().filter(|_| secs > 0.0 && !room.is_empty()) else { return Vec::new() };
    let half = room.size() * 0.5;
    let wide = (half.x * half.x + half.z * half.z).sqrt();
    // far enough that all of it is in a 16:9 picture from every side
    let far = |fov: f32| {
        let t = (fov.to_radians() / 2.0).tan();
        ((half.y * 1.08).max(wide * 0.62) / t + wide * 0.75).max(1e-4)
    };
    let (mut az, mut el, mut zoom) = (first.from.unwrap_or(30.0), 14.0f32, 1.0f32);
    let mut look = first.look.unwrap_or(room.center());
    let mut fov = first.fov.unwrap_or(32.0);
    let place = |az: f32, el: f32, zoom: f32, look: V3, fov: f32, t: f32| {
        let (a, e) = (az.to_radians(), el.clamp(-5.0, 85.0).to_radians());
        let dir = v3(a.sin() * e.cos(), e.sin(), a.cos() * e.cos());
        CamKey { t: Some(t.clamp(0.0, 1.0)), eye: look + dir * (far(fov) / zoom), look, fov }
    };
    let mut out = vec![place(az, el, zoom, look, fov, 0.0)];
    let mut at = 0.0;
    for m in moves {
        let to = m.look.unwrap_or(look);
        let end = m.fov.unwrap_or(fov);
        let n = ((m.turn.abs().max(m.up.abs()) / 15.0).ceil() as usize).clamp(4, 200);
        for i in 1..=n {
            let u = i as f32 / n as f32;
            // zoom by equal factors: the model grows evenly
            let z = zoom * m.zoom.max(1e-3).powf(u);
            let t = (at + m.secs * u) / secs;
            out.push(place(az + m.turn * u, el + m.up * u, z, look + (to - look) * u, fov + (end - fov) * u, t));
        }
        (az, el, zoom) = (az + m.turn, (el + m.up).clamp(-5.0, 85.0), zoom * m.zoom.max(1e-3));
        (look, fov, at) = (to, end, at + m.secs);
    }
    out
}

/// Turns the moves of a film into places; `room` is the box of the model as it was written.
/// A film with shots has its own moves (or places) in each of them.
pub fn settle(m: &mut Motion, shots: &mut [Shot], room: Aabb) {
    if m.moves.is_empty() {
        return;
    }
    let room = m.reach.map_or(room, |r| r.union(&room));
    if !shots.is_empty() {
        let from: Vec<(usize, usize)> = shots.iter().map(|s| (s.cam_from, s.move_from)).collect();
        // lines above the first shot belong to no shot
        let mut cams = m.cams[..from[0].0].to_vec();
        for (i, s) in shots.iter_mut().enumerate() {
            let (c, k) = from.get(i + 1).copied().unwrap_or((m.cams.len(), m.moves.len()));
            let moves = &m.moves[from[i].1..k];
            s.cam_from = cams.len();
            if moves.is_empty() {
                cams.extend_from_slice(&m.cams[from[i].0..c]);
            } else {
                cams.extend(keys(moves, room));
                if s.open {
                    s.secs = moves.iter().map(|k| k.secs).sum::<f32>().min(120.0);
                }
            }
        }
        m.cams = cams;
        return;
    }
    m.cams = keys(&m.moves, room);
    m.cam_secs = m.cam_secs.or(Some(m.moves.iter().map(|k| k.secs).sum()));
}

/// `explode [by=0.8] [axis=y] [secs=4] [once]`
#[derive(Clone, Debug)]
pub struct Explode {
    pub by: f32,
    pub axis: Option<V3>,
    pub secs: Option<f32>,
    pub once: bool,
    pub line: u32,
    pub file: Arc<str>,
}

pub const EXPLODE_CLIP: &str = "Explode";

/// Every part slides away from the middle of the model (or along an axis, in the order they stand).
pub fn explode(scene: &mut Scene, e: &Explode) {
    let boxes: Vec<Aabb> = scene.parts.iter().map(part_box).collect();
    let all = boxes.iter().filter(|b| !b.is_empty()).fold(Aabb::EMPTY, |a, b| a.union(b));
    if all.is_empty() {
        return;
    }
    let mid = all.center();
    let mut way: Vec<V3> = match e.axis {
        None => boxes.iter().map(|b| if b.is_empty() { V3::ZERO } else { (b.center() - mid) * e.by }).collect(),
        Some(axis) => {
            let axis = axis.norm();
            let along = |b: &Aabb| (b.center() - mid).dot(axis);
            let mut order: Vec<usize> = (0..boxes.len()).filter(|&i| !boxes[i].is_empty()).collect();
            order.sort_by(|&a, &b| along(&boxes[a]).total_cmp(&along(&boxes[b])).then(a.cmp(&b)));
            let gap = all.size().dot(axis.abs()) * e.by / (order.len().max(2) - 1) as f32;
            let half = (order.len() as f32 - 1.0) / 2.0;
            let mut way = vec![V3::ZERO; boxes.len()];
            order.iter().enumerate().for_each(|(k, &i)| way[i] = axis * ((k as f32 - half) * gap));
            way
        }
    };
    // nothing goes into the ground
    let low = boxes.iter().zip(&way).filter(|b| !b.0.is_empty()).map(|(b, w)| b.min.y + w.y).fold(f32::MAX, f32::min);
    let lift = (all.min.y - low).max(0.0);
    way.iter_mut().for_each(|w| w.y += lift);
    let place = |name: &str| scene.parts.iter().position(|p| p.name == name);
    let clip: Arc<str> = EXPLODE_CLIP.into();
    let mut new = Vec::new();
    for (i, p) in scene.parts.iter().enumerate() {
        // a rod or a piston goes where its crank takes it
        let held = |j: &Joint| j.part == p.name && matches!(j.drive, Drive::Link { .. } | Drive::Crank { .. });
        if boxes[i].is_empty() || scene.motion.joints.iter().any(held) {
            continue;
        }
        let with = p.parent.as_deref().and_then(place).map_or(V3::ZERO, |k| way[k]);
        let d = way[i] - with;
        if d.len() < 1e-5 {
            continue;
        }
        new.push(Joint {
            part: p.name.clone(),
            slide: true,
            axis: d.norm(),
            at: boxes[i].center(),
            drive: Drive::To { from: 0.0, to: d.len(), once: e.once },
            gain: 1.0,
            clip: clip.clone(),
            line: e.line,
            file: e.file.clone(),
        });
    }
    if !new.is_empty() {
        let far = boxes.iter().zip(&way).filter(|b| !b.0.is_empty());
        scene.motion.reach =
            Some(far.fold(Aabb::EMPTY, |a, (b, w)| a.union(&Aabb { min: b.min + *w, max: b.max + *w })));
        scene.motion.clips.push((clip, e.secs.unwrap_or(4.0)));
        scene.motion.joints.extend(new);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(src: &str) -> crate::scene::Scene {
        let p = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        p.scene
    }

    const TWO: &str = "part a\n  box 1 0.2 1 at 0 0.1 0\npart b\n  box 0.4 0.2 0.4 at 0 0.3 0\n";

    #[test]
    fn a_turn_goes_all_the_way_round_and_sees_everything() {
        let s = scene(&format!("{TWO}camera orbit secs=6\n"));
        let mut m = s.motion.clone();
        let room = Aabb { min: v3(-0.5, 0.0, -0.5), max: v3(0.5, 0.4, 0.5) };
        settle(&mut m, &mut [], room);
        assert_eq!((m.cam_secs, m.cams.len()), (Some(6.0), 25));
        assert!((m.cams[0].eye - m.cams[24].eye).len() < 1e-4, "it ends where it began");
        for c in &m.cams {
            let far = (c.eye - c.look).len();
            let r = room.size().len() / 2.0;
            // the ball around the model fits into the width of the picture
            assert!((r / far).asin() < ((c.fov.to_radians() / 2.0).tan() * 16.0 / 9.0).atan(), "{c:?}");
            assert_eq!(c.look, room.center());
        }
    }

    #[test]
    fn moves_go_on_from_each_other() {
        let s = scene(&format!("{TWO}camera orbit turn=90 secs=3\ncamera push look=b secs=1 fov=25\n"));
        let mut m = s.motion.clone();
        settle(&mut m, &mut [], Aabb { min: v3(-0.5, 0.0, -0.5), max: v3(0.5, 0.4, 0.5) });
        assert_eq!(m.cam_secs, Some(4.0));
        let ts: Vec<f32> = m.cams.iter().map(|c| c.t.unwrap()).collect();
        assert!(ts.windows(2).all(|w| w[1] > w[0]) && ts[6] == 0.75, "{ts:?}");
        let last = m.cams.last().unwrap();
        assert!((last.look - v3(0.0, 0.3, 0.0)).len() < 1e-5 && last.fov == 25.0, "{last:?}");
        // 90 degrees further than the start at 30
        let d = last.eye - last.look;
        assert!((d.x.atan2(d.z).to_degrees() - 120.0).abs() < 0.1);
    }

    #[test]
    fn every_shot_has_its_own_moves_or_places() {
        let s = scene(&format!(
            "{TWO}shot a\ncamera orbit turn=60 secs=2\ncamera push secs=1\nshot b secs=5\ncamera 0 at 2 1 3 look 0 0 0\n\
             camera 1 at 3 1 2 look 0 0 0\nshot c\nshot d secs=4\ncamera hold from=90 secs=9\n"
        ));
        let (mut m, mut shots) = (s.motion.clone(), s.nature.shots.clone());
        settle(&mut m, &mut shots, Aabb { min: v3(-0.5, 0.0, -0.5), max: v3(0.5, 0.4, 0.5) });
        // without secs= a shot lasts as long as its moves
        assert_eq!(shots.iter().map(|s| s.secs).collect::<Vec<_>>(), [3.0, 5.0, 3.0, 4.0]);
        let from: Vec<usize> = shots.iter().map(|s| s.cam_from).collect();
        assert_eq!(from, [0, 9, 11, 11]);
        // time runs from 0 to 1 in each of them
        for r in [0..9, 9..11, 11..m.cams.len()] {
            assert_eq!((m.cams[r.start].t, m.cams[r.end - 1].t), (Some(0.0), Some(1.0)), "{r:?}");
        }
        assert_eq!(m.cams[9].eye, v3(2.0, 1.0, 3.0));
        let d = m.cams[11].eye - m.cams[11].look;
        assert!((d.x.atan2(d.z).to_degrees() - 90.0).abs() < 0.1, "a new shot starts where from= says");
    }

    #[test]
    fn places_and_moves_do_not_mix_inside_a_shot() {
        for bad in ["camera orbit\ncamera 1 at 2 1 3 look 0 0 0\n", "camera 0 at 2 1 3 look 0 0 0\ncamera orbit\n"] {
            let src = format!("{TWO}shot 1\ncamera hold\nshot 2\n{bad}");
            let p = crate::lang::parse("t.forge", &src, &|_| Err(std::io::Error::other("no")), false);
            assert_eq!(p.diags.len(), 1, "{:?}", p.diags);
        }
    }

    #[test]
    fn explode_pulls_apart_and_stays_above_the_ground() {
        let s = scene(&format!("{TWO}explode by=2\n"));
        assert_eq!(s.motion.joints.len(), 1, "the lowest part stays where it stands");
        assert_eq!(&*s.motion.clips[0].0, EXPLODE_CLIP);
        let to = |n: &str| {
            let j = s.motion.joints.iter().find(|j| j.part == n);
            j.map_or(V3::ZERO, |j| j.axis * if let Drive::To { to, .. } = j.drive { to } else { 0.0 })
        };
        let reach = s.motion.reach.unwrap();
        assert!(reach.min.y > -1e-5 && reach.max.y > 0.79, "the camera sees it all: {reach:?}");
        assert!(to("a").y >= -1e-6 && to("b").y > to("a").y + 0.35, "{:?} {:?}", to("a"), to("b"));
        // a part on another one goes with it: its own slide is only the rest
        let s = scene(
            "part a\n  box 1 0.2 1 at 0 0.1 0\npart b parent=a\n  box 0.4 0.2 0.4 at 0 0.3 0\nexplode axis=x by=1\n",
        );
        let all: f32 = s.motion.joints.iter().map(|j| j.axis.x.abs()).sum();
        assert_eq!(s.motion.joints.len(), 2);
        assert!((all - 2.0).abs() < 1e-5, "both along x");
    }

    #[test]
    fn mistakes_are_told() {
        let bad = |src: &str, want: &str| {
            let p = crate::lang::parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
            assert!(p.diags.iter().any(|d| d.to_string().contains(want)), "{src}: {:?}", p.diags);
        };
        bad(&format!("{TWO}camera orbit\ncamera 1 at 1 1 1\n"), "either");
        bad(&format!("{TWO}camera orbt\n"), "orbit");
        bad(&format!("{TWO}camera orbit look=c\n"), "no part 'c'");
        bad(&format!("{TWO}explode by=0\n"), "by=");
    }
}
