//! Line drawings: a model as clean black lines with hidden lines left out, as in a building guide.

use crate::math::{FastMap, V3, v3};
use crate::pipeline::Model;
use crate::render::Img;

pub struct Tri {
    p: [V3; 3],
    n: [V3; 3],
    pub node: u32,
    /// one connected shell: two boards of one part get a line between them
    shell: u32,
}

/// All triangles of a model in model space.
pub fn tris(model: &Model) -> Vec<Tri> {
    let mut out = Vec::with_capacity(model.tri_count());
    let mut shells = 0;
    for (i, n) in model.nodes.iter().enumerate() {
        let from = out.len();
        for m in model.prims(i).iter().map(|p| &p.mesh) {
            for t in m.idx.chunks_exact(3) {
                let at = |k: usize| m.pos[t[k] as usize] + n.pos;
                let nr = |k: usize| m.nrm[t[k] as usize];
                out.push(Tri { p: [at(0), at(1), at(2)], n: [nr(0), nr(1), nr(2)], node: i as u32, shell: 0 });
            }
        }
        shells = number_shells(&mut out[from..], shells);
    }
    out
}

fn number_shells(tris: &mut [Tri], first: u32) -> u32 {
    fn root(up: &mut [u32], mut i: u32) -> u32 {
        while up[i as usize] != i {
            up[i as usize] = up[up[i as usize] as usize];
            i = up[i as usize];
        }
        i
    }
    let mut ids: FastMap<(i32, i32, i32), u32> = FastMap::default();
    let mut up: Vec<u32> = Vec::new();
    let mut corner = Vec::with_capacity(tris.len());
    for t in tris.iter() {
        let c = t.p.map(|p| {
            let k = |v: f32| (v * 20000.0).round() as i32;
            *ids.entry((k(p.x), k(p.y), k(p.z))).or_insert_with(|| {
                up.push(up.len() as u32);
                up.len() as u32 - 1
            })
        });
        let (a, b, d) = (root(&mut up, c[0]), root(&mut up, c[1]), root(&mut up, c[2]));
        let low = a.min(b).min(d);
        for r in [a, b, d] {
            up[r as usize] = low;
        }
        corner.push(c[0]);
    }
    let mut nr: FastMap<u32, u32> = FastMap::default();
    for (t, c) in tris.iter_mut().zip(corner) {
        let next = first + nr.len() as u32;
        t.shell = *nr.entry(root(&mut up, c)).or_insert(next);
    }
    first + nr.len() as u32
}

/// Where a drawing is taken from (always parallel, so lengths stay true).
#[derive(Clone, Copy)]
pub struct Eye {
    right: V3,
    up: V3,
    fwd: V3,
}

impl Eye {
    /// `to_eye`: from the model towards the reader.
    pub fn from(to_eye: V3) -> Eye {
        let fwd = -to_eye.norm();
        let wup = if fwd.y.abs() > 0.99 { v3(0.0, 0.0, -1.0) } else { v3(0.0, 1.0, 0.0) };
        let right = fwd.cross(wup).norm();
        Eye { right, up: right.cross(fwd), fwd }
    }
    /// Left, bottom, right and top edge of a model in this view, in metres.
    pub fn frame(&self, tris: &[Tri]) -> [f32; 4] {
        let mut f = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        for p in tris.iter().flat_map(|t| t.p) {
            let (u, v) = (p.dot(self.right), p.dot(self.up));
            f = [f[0].min(u), f[1].min(v), f[2].max(u), f[3].max(v)];
        }
        f
    }
}

/// How a node is shown.
#[derive(Clone, Copy, PartialEq)]
pub enum Show {
    No,
    /// already there: grey lines
    Old,
    /// black lines
    Plain,
    /// the new part of a step: filled with colour
    New,
}

const HOT: [f32; 3] = [246.0, 160.0, 118.0];

struct Px {
    z: f32,
    n: V3,
    shell: u32,
    show: Show,
}

fn raster(tris: &[Tri], show: &[Show], eye: Eye, f: [f32; 4], ppm: f32, w: usize, h: usize) -> Vec<Px> {
    let mut px: Vec<Px> =
        (0..w * h).map(|_| Px { z: f32::MAX, n: V3::ZERO, shell: u32::MAX, show: Show::No }).collect();
    for t in tris {
        let s = show[t.node as usize];
        if s == Show::No {
            continue;
        }
        let q = t.p.map(|p| ((p.dot(eye.right) - f[0]) * ppm, (f[3] - p.dot(eye.up)) * ppm, p.dot(eye.fwd)));
        let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
        if area.abs() < 1e-9 {
            continue;
        }
        let lo = |k: fn(&(f32, f32, f32)) -> f32| q.iter().map(k).fold(f32::MAX, f32::min).floor().max(0.0) as usize;
        let hi = |k: fn(&(f32, f32, f32)) -> f32, m: usize| {
            (q.iter().map(k).fold(f32::MIN, f32::max).ceil().max(0.0) as usize).min(m)
        };
        for y in lo(|v| v.1)..hi(|v| v.1, h) {
            for x in lo(|v| v.0)..hi(|v| v.0, w) {
                let (cx, cy) = (x as f32 + 0.5, y as f32 + 0.5);
                let e =
                    |a: usize, b: usize| ((q[b].0 - q[a].0) * (cy - q[a].1) - (q[b].1 - q[a].1) * (cx - q[a].0)) / area;
                let (c, a) = (e(0, 1), e(1, 2));
                let b = 1.0 - a - c;
                if a < 0.0 || b < 0.0 || c < 0.0 {
                    continue;
                }
                let z = a * q[0].2 + b * q[1].2 + c * q[2].2;
                let d = &mut px[y * w + x];
                if z < d.z {
                    *d = Px { z, n: (t.n[0] * a + t.n[1] * b + t.n[2] * c).norm(), shell: t.shell, show: s };
                }
            }
        }
    }
    px
}

/// Which share of the new nodes is in sight from `eye` (0..1).
pub fn seen(tris: &[Tri], show: &[Show], eye: Eye, f: [f32; 4]) -> f32 {
    let ppm = 160.0 / (f[2] - f[0]).max(f[3] - f[1]).max(1e-6);
    let (w, h) = (((f[2] - f[0]) * ppm) as usize + 1, ((f[3] - f[1]) * ppm) as usize + 1);
    let hot = |v: &[Px]| v.iter().filter(|p| p.show == Show::New).count() as f32;
    let only: Vec<Show> = show.iter().map(|s| if *s == Show::New { Show::New } else { Show::No }).collect();
    let all = hot(&raster(tris, &only, eye, f, ppm, w, h));
    if all < 1.0 { 0.0 } else { hot(&raster(tris, show, eye, f, ppm, w, h)) / all }
}

/// Draw the frame `f` (metres) with `ppm` pixels per metre and a rim of `rim` pixels.
pub fn draw(tris: &[Tri], show: &[Show], eye: Eye, f: [f32; 4], ppm: f32, rim: usize) -> Img {
    const S: usize = 2;
    let pad = rim as f32 / ppm;
    let f = [f[0] - pad, f[1] - pad, f[2] + pad, f[3] + pad];
    let w = ((f[2] - f[0]) * ppm).round().max(1.0) as usize;
    let h = ((f[3] - f[1]) * ppm).round().max(1.0) as usize;
    let (bw, bh) = (w * S, h * S);
    let fine = ppm * S as f32;
    let px = raster(tris, show, eye, f, fine, bw, bh);
    let step = 1.0 / fine;
    // a line lies on the pixel that is nearer to the eye
    let mut line = vec![0u8; bw * bh];
    let mut mark = |i: usize, j: usize| {
        let (a, b) = (&px[i], &px[j]);
        if a.shell == u32::MAX && b.shell == u32::MAX {
            return;
        }
        let near = if a.z <= b.z { (i, a) } else { (j, b) };
        let edge = a.shell != b.shell || a.n.dot(b.n) < 0.88 || {
            let slope = |p: &Px| (1.0 / p.n.dot(eye.fwd).abs().max(0.05)).min(20.0);
            (a.z - b.z).abs() > step * 3.0 * slope(a).max(slope(b)) + 1e-4
        };
        if edge {
            line[near.0] = if near.1.show == Show::Old { 1 } else { 2 };
        }
    };
    for y in 0..bh {
        for x in 0..bw {
            let i = y * bw + x;
            if x + 1 < bw {
                mark(i, i + 1);
            }
            if y + 1 < bh {
                mark(i, i + bw);
            }
        }
    }
    let l = v3(-0.35, 0.8, 0.5).norm();
    let mut rgb = vec![255u8; w * h * 3];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            for (sy, sx) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                let (cx, cy) = (x * S + sx, y * S + sy);
                let p = &px[cy * bw + cx];
                let shade = 0.86 + 0.14 * p.n.dot(l).max(0.0);
                let mut c = match p.show {
                    Show::No => [255.0; 3],
                    Show::New => HOT.map(|v| v * shade.max(0.9)),
                    _ => [255.0 * (0.5 + 0.5 * shade); 3],
                };
                // lines are three fine pixels wide
                let mut k = 0;
                for ny in cy.saturating_sub(1)..(cy + 2).min(bh) {
                    for nx in cx.saturating_sub(1)..(cx + 2).min(bw) {
                        k = k.max(line[ny * bw + nx]);
                    }
                }
                match k {
                    2 => c = [26.0; 3],
                    1 => c = [138.0; 3],
                    _ => {}
                }
                for a in 0..3 {
                    sum[a] += c[a];
                }
            }
            for a in 0..3 {
                rgb[(y * w + x) * 3 + a] = (sum[a] / 4.0 + 0.5) as u8;
            }
        }
    }
    Img { w, h, rgb }
}
