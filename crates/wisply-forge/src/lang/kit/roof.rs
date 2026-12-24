//! `roof`: slopes as exact prisms that only touch, gable walls under them.

use super::RoomSpec;
use crate::math::{V3, v3};
use crate::mesh::Raw;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum RoofKind {
    Gable,
    Hip,
    Flat,
    Shed,
}

#[derive(Clone, Debug)]
pub(super) struct Roof {
    pub kind: RoofKind,
    pub pitch: f32,
    pub over: f32,
    pub mat: String,
    /// ridge along x, else along z; None = the longer side
    pub ridge_x: Option<bool>,
}

/// A solid between the flat polygon `top` and the same polygon moved by `by`.
fn prism(top: &[V3], by: V3) -> Raw {
    let mut p: Vec<V3> = top.to_vec();
    // the first face looks away from the second one
    let n = (p[1] - p[0]).cross(p[2] - p[0]);
    if n.dot(by) > 0.0 {
        p.reverse();
    }
    let k = p.len() as u32;
    let mut pos = p.clone();
    pos.extend(p.iter().map(|q| *q + by));
    let mut tri = Vec::new();
    for i in 1..k - 1 {
        tri.push([0, i, i + 1]);
        tri.push([k, k + i + 1, k + i]);
    }
    for i in 0..k {
        let j = (i + 1) % k;
        tri.push([i, k + i, k + j]);
        tri.push([i, k + j, j]);
    }
    Raw { pos, tri }
}

impl RoomSpec {
    /// Height of the roof's underside over a point of the plan.
    pub(super) fn roof_height(&self) -> impl Fn(f32, f32) -> f32 + '_ {
        let (hw, hd) = (self.w / 2.0 + self.t, self.d / 2.0 + self.t);
        move |x: f32, z: f32| {
            let Some(r) = &self.house.roof else { return self.h };
            let tan = r.pitch.to_radians().tan();
            let ridge_x = r.ridge_x.unwrap_or(hw >= hd);
            let rise = match r.kind {
                RoofKind::Flat => 0.2,
                RoofKind::Shed => (hd - z) * tan,
                RoofKind::Gable => (if ridge_x { hd - z.abs() } else { hw - x.abs() }) * tan,
                RoofKind::Hip => (hd - z.abs()).min(hw - x.abs()) * tan,
            };
            self.h + rise.max(0.0)
        }
    }

    /// The roof as solids: (part suffix, material, mesh).
    pub(super) fn roof_solids(&self) -> Vec<(String, String, Raw)> {
        let Some(r) = &self.house.roof else { return Vec::new() };
        let (hw, hd, t, h, o) = (self.w / 2.0 + self.t, self.d / 2.0 + self.t, self.t, self.h, r.over);
        let (a, b) = (hw + o, hd + o);
        let mut out = Vec::new();
        let mut slab = |name: &str, pts: &[V3], thick: f32| {
            out.push((format!("roof_{name}"), r.mat.clone(), prism(pts, v3(0.0, thick, 0.0))));
        };
        if r.kind == RoofKind::Flat {
            slab("flat", &[v3(-a, h, -b), v3(a, h, -b), v3(a, h, b), v3(-a, h, b)], 0.2);
            return out;
        }
        let tan = r.pitch.to_radians().tan();
        let tv = 0.14 / r.pitch.to_radians().cos();
        let ridge_x = r.ridge_x.unwrap_or(hw >= hd);
        // worked out with the ridge along x, turned by a quarter for a ridge along z
        let (a, b, hw, hd) = if ridge_x || r.kind == RoofKind::Shed { (a, b, hw, hd) } else { (b, a, hd, hw) };
        let turn = |p: V3| if ridge_x || r.kind == RoofKind::Shed { p } else { v3(p.z, p.y, -p.x) };
        let e = h - o * tan;
        let ridge = h + hd * tan;
        let at = |x: f32, y: f32, z: f32| turn(v3(x, y, z));
        match r.kind {
            RoofKind::Gable => {
                for (name, z) in [("n", -b), ("s", b)] {
                    slab(name, &[at(-a, e, z), at(a, e, z), at(a, ridge, 0.0), at(-a, ridge, 0.0)], tv);
                }
            }
            RoofKind::Hip => {
                // all four slopes rise at the same pitch from the same eaves
                let rx = (hw - hd).max(0.0);
                let top = ridge - if hw < hd { (hd - hw) * tan } else { 0.0 };
                for (name, s) in [("n", -1.0), ("s", 1.0)] {
                    let mut p = vec![at(-a, e, s * b), at(a, e, s * b), at(rx, top, 0.0)];
                    if rx > 1e-3 {
                        p.push(at(-rx, top, 0.0));
                    }
                    slab(name, &p, tv);
                }
                for (name, s) in [("w", -1.0), ("e", 1.0)] {
                    slab(name, &[at(s * a, e, -b), at(s * a, e, b), at(s * rx, top, 0.0)], tv);
                }
            }
            RoofKind::Shed => {
                let high = h + (2.0 * hd + o) * tan;
                slab("slope", &[at(-a, e, b), at(a, e, b), at(a, high, -b), at(-a, high, -b)], tv);
            }
            RoofKind::Flat => {}
        }
        // wall pieces that close the gable ends
        let mut end = |name: &str, pts: &[V3], by: V3| {
            out.push((format!("gable_{name}"), self.wall_mat.clone(), prism(pts, by)));
        };
        match r.kind {
            RoofKind::Gable => {
                for (name, s) in [("w", -1.0), ("e", 1.0)] {
                    let x = s * hw;
                    end(name, &[at(x, h, -hd), at(x, h, hd), at(x, ridge, 0.0)], turn(v3(-s * t, 0.0, 0.0)));
                }
            }
            RoofKind::Shed => {
                for (name, s) in [("w", -1.0), ("e", 1.0)] {
                    let x = s * hw;
                    let top = h + 2.0 * hd * tan;
                    end(name, &[at(x, h, -hd), at(x, h, hd), at(x, top, -hd)], v3(-s * t, 0.0, 0.0));
                }
                let x = -self.w / 2.0;
                let back = [
                    v3(x, h, -hd),
                    v3(x, h, -hd + t),
                    v3(x, h + (2.0 * hd - t) * tan, -hd + t),
                    v3(x, h + 2.0 * hd * tan, -hd),
                ];
                end("n", &back, v3(self.w, 0.0, 0.0));
            }
            _ => {}
        }
        out
    }
}
