//! Finds the landmarks of a built body (eyes, lips, nose, ears, lid margins, nails) from its own
//! vertices, so they follow every morph, age and build.

use super::skinpaint::Marks;
use super::{Asset, G_BODY, G_EYE_L, G_EYE_R};
use crate::math::{V3, v3};
use crate::mesh::Mesh;

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// The body after shaping, posing the arms and scaling.
pub(super) struct Built<'a> {
    pub a: &'a Asset,
    pub pos: &'a [V3],
    pub head: &'a [V3],
    pub tail: &'a [V3],
    pub fwd: V3,
    pub side: V3,
    /// back of the left and right hand
    pub dorsal: [V3; 2],
}

impl Built<'_> {
    fn bone(&self, name: &str) -> Option<usize> {
        self.a.bones.iter().position(|b| b.name == name)
    }
    fn joint(&self, name: &str) -> V3 {
        self.bone(name).map(|b| self.head[b]).unwrap_or(V3::ZERO)
    }
    /// The vertices a named morph target moves, with how far it moves each.
    fn moved(&self, name: &str) -> Vec<(V3, f32)> {
        let Some(m) = self.a.named(name) else { return Vec::new() };
        m.idx
            .iter()
            .zip(&m.d)
            .map(|(&i, d)| {
                let w = d.iter().map(|&x| (x as f32).powi(2)).sum::<f32>().sqrt();
                (self.pos[i as usize], w)
            })
            .collect()
    }
    fn centre(&self, name: &str) -> V3 {
        let (mut s, mut w) = (V3::ZERO, 0.0);
        for (p, k) in self.moved(name) {
            s += p * k;
            w += k;
        }
        s / f32::max(w, 1e-6)
    }

    fn eye(&self, group: u8) -> (V3, f32) {
        let mut vs: Vec<u16> = self
            .a
            .faces
            .iter()
            .filter(|f| f.0 == group)
            .flat_map(|f| f.1.iter().filter(|x| x.0 != 0xFFFF).map(|x| x.0))
            .collect();
        vs.sort_unstable();
        vs.dedup();
        let c = vs.iter().fold(V3::ZERO, |s, &v| s + self.pos[v as usize]) / vs.len().max(1) as f32;
        let r = vs.iter().map(|&v| (self.pos[v as usize] - c).len()).sum::<f32>() / vs.len().max(1) as f32;
        (c, r.max(0.005))
    }

    /// Middle of the lip line, and half width, upper and lower height of the lips.
    fn lips(&self) -> (V3, (f32, f32, f32)) {
        let up = self.moved("mouth-upperlip-volume-incr");
        let low = self.moved("mouth-lowerlip-volume-incr");
        if up.is_empty() || low.is_empty() {
            let eyes = (self.eye(G_EYE_L).0 + self.eye(G_EYE_R).0) * 0.5;
            return (eyes - UP * 0.072, (0.024, 0.008, 0.01));
        }
        let top = up.iter().map(|x| x.0.y).fold(f32::MIN, f32::max);
        let seam_up = up.iter().map(|x| x.0.y).fold(f32::MAX, f32::min);
        let seam_low = low.iter().map(|x| x.0.y).fold(f32::MIN, f32::max);
        let bottom = low.iter().map(|x| x.0.y).fold(f32::MAX, f32::min);
        let y = (seam_up + seam_low) * 0.5;
        let all = up.iter().chain(&low);
        let mid = all.clone().fold(V3::ZERO, |s, x| s + x.0) / (up.len() + low.len()) as f32;
        let w = all.clone().map(|x| (x.0 - mid).dot(self.side).abs()).fold(0.0, f32::max);
        let front = all.map(|x| x.0.dot(self.fwd)).fold(f32::MIN, f32::max);
        let c = v3(mid.x, y, mid.z) + self.fwd * (front - mid.dot(self.fwd));
        (c, (w, (top - y) * 0.68, (y - bottom) * 0.68))
    }

    fn nose(&self, mouth_y: f32, eye_y: f32, mid: V3) -> V3 {
        let used = self.a.faces.iter().filter(|f| f.0 == G_BODY).flat_map(|f| f.1.iter());
        let mut best = v3(mid.x, (mouth_y + eye_y) * 0.5, mid.z);
        let mut far = f32::MIN;
        for x in used.filter(|x| x.0 != 0xFFFF) {
            let p = self.pos[x.0 as usize];
            let d = p - mid;
            if d.dot(self.side).abs() < 0.006 && p.y > mouth_y + 0.008 && p.y < eye_y - 0.012 && d.dot(self.fwd) > far {
                far = d.dot(self.fwd);
                best = p;
            }
        }
        best
    }

    /// Where the eyelids leave the eyeball visible: for every slice across the eye, the lowest
    /// and highest point a ray from the front reaches the eyeball at.
    fn lids(&self, eye: V3, r: f32, lr: usize) -> [Vec<V3>; 2] {
        // triangles around the eye, flattened to (side, up, depth)
        let flat = |p: V3| {
            let d = p - eye;
            [d.dot(self.side), d.y, d.dot(self.fwd)]
        };
        let mut tris: Vec<[[f32; 3]; 3]> = Vec::new();
        for f in self.a.faces.iter().filter(|f| f.0 == G_BODY) {
            let c: Vec<[f32; 3]> = f.1.iter().filter(|x| x.0 != 0xFFFF).map(|x| flat(self.pos[x.0 as usize])).collect();
            if c.iter().all(|q| q[0].abs() < 2.5 * r && q[1].abs() < 2.5 * r && q[2] > 0.0 && q[2] < 2.5 * r) {
                for k in 1..c.len() - 1 {
                    tris.push([c[0], c[k], c[k + 1]]);
                }
            }
        }
        let depth = |x: f32, y: f32| {
            tris.iter().fold(f32::MIN, |best, t| {
                let [a, b, c] = *t;
                let det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                if det.abs() < 1e-12 {
                    return best;
                }
                let u = ((x - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (y - a[1])) / det;
                let v = ((b[0] - a[0]) * (y - a[1]) - (x - a[0]) * (b[1] - a[1])) / det;
                if u < -1e-4 || v < -1e-4 || u + v > 1.0001 {
                    return best;
                }
                best.max(a[2] + u * (b[2] - a[2]) + v * (c[2] - a[2]))
            })
        };
        let out = if lr == 0 { 1.0 } else { -1.0 };
        let mut lids: [Vec<V3>; 2] = [Vec::new(), Vec::new()];
        for k in 0..=12 {
            let x = out * r * (-0.95 + 1.9 * k as f32 / 12.0);
            // the longest visible run of this slice
            let (mut best, mut start) = ((0.0f32, 0.0f32), None);
            for j in 0..=60 {
                let y = r * (-0.9 + 1.8 * j as f32 / 60.0);
                let z2 = r * r - x * x - y * y;
                let seen = z2 > 0.0 && depth(x, y) < z2.sqrt();
                match (seen, start) {
                    (true, None) => start = Some(y),
                    (false, Some(a)) => {
                        if y - a > best.1 - best.0 {
                            best = (a, y);
                        }
                        start = None;
                    }
                    _ => {}
                }
            }
            if best.1 - best.0 < 0.0008 {
                continue;
            }
            for (i, y) in [(0usize, best.1), (1, best.0)] {
                let z = (r * r - x * x - y * y).max(0.0).sqrt();
                lids[i].push(eye + self.side * x + UP * y + self.fwd * (z + 0.0005));
            }
        }
        lids
    }

    pub fn marks(&self) -> Marks {
        let (l, rl) = self.eye(G_EYE_L);
        let (r, rr) = self.eye(G_EYE_R);
        let eye = if (l - r).dot(self.side) >= 0.0 { [l, r] } else { [r, l] };
        let eye_r = (rl + rr) * 0.5;
        let mid = (l + r) * 0.5;
        let (mouth, lips) = self.lips();
        let pair = |n: &str| [self.joint(&format!("{n}_l")), self.joint(&format!("{n}_r"))];
        let mut nails = Vec::new();
        for (lr, sd) in ["l", "r"].iter().enumerate() {
            for f in ["thumb", "index", "middle", "ring", "pinky"] {
                let Some(b) = self.bone(&format!("{f}_03_{sd}")) else { continue };
                let along = self.tail[b] - self.head[b];
                let up = self.dorsal[lr];
                nails.push((self.head[b] + along * 0.68 + up * 0.0055, up));
            }
        }
        Marks {
            side: self.side,
            fwd: self.fwd,
            eye,
            eye_r,
            mouth,
            lips,
            nose: self.nose(mouth.y, mid.y, mid),
            ears: [self.centre("l-ear-scale-incr"), self.centre("r-ear-scale-incr")],
            hands: pair("hand"),
            knees: pair("calf"),
            elbows: pair("lowerarm"),
            nails,
            dorsal: self.dorsal,
            lids: [self.lids(eye[0], eye_r, 0), self.lids(eye[1], eye_r, 1)],
        }
    }
}

/// Lashes: small dark blades standing off the lid margins.
pub(super) fn lashes(m: &Marks, male: f32) -> Mesh {
    let mut out = Mesh::default();
    for lids in &m.lids {
        // the upper lid only: short dark lashes under the eye read as a row of white teeth
        for lid in lids.iter().take(1) {
            let (len, per) = (0.0062 - 0.0027 * male, 2);
            let dir = (m.fwd * 0.75 + UP * 0.5).norm();
            for w in lid.windows(2) {
                for k in 0..per {
                    let at = |t: f32| w[0].lerp(w[1], t);
                    let (a, b) = (at(k as f32 / per as f32), at((k as f32 + 0.85) / per as f32));
                    let tip = (a + b) * 0.5 + dir * len;
                    let n = (b - a).cross(tip - a).norm();
                    let n = if n.dot(m.fwd) < 0.0 { n * -1.0 } else { n };
                    let base = out.pos.len() as u32;
                    for p in [a, b, tip] {
                        out.pos.push(p);
                        out.nrm.push(n);
                        out.uv.push([0.0, 0.0]);
                    }
                    out.idx.extend_from_slice(&[base, base + 1, base + 2]);
                }
            }
        }
    }
    out
}

/// UVs for the two eyeballs side by side, seen from the front; only the front half is kept.
pub(super) fn eye_uvs(m: &Mesh, marks: &Marks) -> Mesh {
    let mut out = Mesh::default();
    let which = |p: V3| usize::from((p - marks.eye[1]).len() < (p - marks.eye[0]).len());
    for t in m.idx.chunks_exact(3) {
        let p = [0, 1, 2].map(|k| m.pos[t[k] as usize]);
        let lr = which(p[0]);
        let mid = (p[0] + p[1] + p[2]) / 3.0 - marks.eye[lr];
        if mid.dot(marks.fwd) < 0.0 {
            continue;
        }
        let base = out.pos.len() as u32;
        for (k, q) in p.into_iter().enumerate() {
            let d = q - marks.eye[lr];
            let s = 0.45 / marks.eye_r.max(0.005);
            let u = 0.25 + 0.5 * lr as f32 + 0.5 * (d.dot(marks.side) * s).clamp(-0.49, 0.49);
            let v = 0.5 + (d.y * s).clamp(-0.49, 0.49);
            out.pos.push(q);
            out.nrm.push(m.nrm[t[k] as usize]);
            out.uv.push([u, v]);
        }
        out.idx.extend_from_slice(&[base, base + 1, base + 2]);
    }
    out
}
