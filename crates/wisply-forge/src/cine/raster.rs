//! Tiled triangle rasterizer of the film renderer. Tiles are filled in parallel and every tile
//! takes its triangles in their order, so the picture is the same with any number of threads.

use crate::math::{V3, v3};
use rayon::prelude::*;

/// Side of a tile in samples.
pub const TILE: usize = 64;
/// Nothing in this sample.
pub const NONE: u32 = u32::MAX;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cam {
    pub eye: V3,
    pub fwd: V3,
    pub right: V3,
    pub up: V3,
    /// tan of half the vertical angle
    pub th: f32,
    pub aspect: f32,
    pub near: f32,
}

impl Cam {
    pub fn look(eye: V3, at: V3, fov_deg: f32, aspect: f32) -> Cam {
        let d = at - eye;
        let fwd = if d.len() > 1e-6 { d.norm() } else { v3(0.0, 0.0, -1.0) };
        let wup = if fwd.y.abs() > 0.999 { v3(0.0, 0.0, -1.0) } else { v3(0.0, 1.0, 0.0) };
        let right = fwd.cross(wup).norm();
        let up = right.cross(fwd);
        let th = (fov_deg.clamp(1.0, 170.0).to_radians() / 2.0).tan();
        Cam { eye, fwd, right, up, th, aspect, near: 0.05 }
    }
    /// World to view space (right, up, forward).
    pub fn view(&self, p: V3) -> V3 {
        let d = p - self.eye;
        v3(d.dot(self.right), d.dot(self.up), d.dot(self.fwd))
    }
    /// View space to pixels of a `w` x `h` picture (`z` must be in front).
    pub fn screen(&self, q: V3, w: f32, h: f32) -> (f32, f32) {
        let z = q.z.max(1e-4);
        ((q.x / (z * self.th * self.aspect) * 0.5 + 0.5) * w, (0.5 - q.y / (z * self.th) * 0.5) * h)
    }
    /// Direction through pixel position (`x`, `y`), length 1.
    pub fn ray(&self, x: f32, y: f32, w: f32, h: f32) -> V3 {
        let nx = x / w * 2.0 - 1.0;
        let ny = 1.0 - y / h * 2.0;
        (self.fwd + self.right * (nx * self.th * self.aspect) + self.up * (ny * self.th)).norm()
    }
}

/// A triangle on the screen. `iz` is what the depth test keeps the largest of (1/distance for a
/// camera, height towards the light for a shadow map).
#[derive(Clone, Copy)]
pub struct Tri2 {
    pub x: [f32; 3],
    pub y: [f32; 3],
    pub iz: [f32; 3],
    /// triangle of the scene
    pub src: u32,
    /// weights of the scene triangle's second and third corner at each corner here
    pub bc: [[f32; 2]; 3],
}

impl Tri2 {
    /// Screen weights of a point, `None` for a triangle without area.
    pub fn weights(&self, px: f32, py: f32) -> Option<[f32; 3]> {
        let (x, y) = (&self.x, &self.y);
        let area = (x[1] - x[0]) * (y[2] - y[0]) - (y[1] - y[0]) * (x[2] - x[0]);
        if area.abs() < 1e-9 {
            return None;
        }
        let inv = 1.0 / area;
        let w0 = ((x[1] - px) * (y[2] - py) - (y[1] - py) * (x[2] - px)) * inv;
        let w1 = ((x[2] - px) * (y[0] - py) - (y[2] - py) * (x[0] - px)) * inv;
        Some([w0, w1, 1.0 - w0 - w1])
    }
    /// Weights of the three corners of the scene triangle at a screen point, corrected for
    /// perspective.
    pub fn source(&self, px: f32, py: f32) -> [f32; 3] {
        let w = self.weights(px, py).unwrap_or([1.0, 0.0, 0.0]);
        let mut p = [w[0] * self.iz[0], w[1] * self.iz[1], w[2] * self.iz[2]];
        let s = p[0] + p[1] + p[2];
        if s.abs() > 1e-12 {
            p.iter_mut().for_each(|v| *v /= s);
        }
        let b1 = p[0] * self.bc[0][0] + p[1] * self.bc[1][0] + p[2] * self.bc[2][0];
        let b2 = p[0] * self.bc[0][1] + p[1] * self.bc[1][1] + p[2] * self.bc[2][1];
        [1.0 - b1 - b2, b1, b2]
    }
}

/// Clip a triangle in view space at the near plane and put it on the screen.
pub fn project(cam: &Cam, q: [V3; 3], w: f32, h: f32, src: u32, out: &mut Vec<Tri2>) {
    let bc = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
    let mut poly: [(V3, [f32; 2]); 4] = [(V3::ZERO, [0.0; 2]); 4];
    let mut n = 0;
    for i in 0..3 {
        let (a, b) = (i, (i + 1) % 3);
        let (ina, inb) = (q[a].z >= cam.near, q[b].z >= cam.near);
        if ina && n < 4 {
            poly[n] = (q[a], bc[a]);
            n += 1;
        }
        if ina != inb && n < 4 {
            let t = (cam.near - q[a].z) / (q[b].z - q[a].z);
            let c = [bc[a][0] + (bc[b][0] - bc[a][0]) * t, bc[a][1] + (bc[b][1] - bc[a][1]) * t];
            poly[n] = (q[a].lerp(q[b], t), c);
            n += 1;
        }
    }
    if n < 3 {
        return;
    }
    let scr: [(f32, f32, f32); 4] = std::array::from_fn(|i| {
        let (x, y) = cam.screen(poly[i].0, w, h);
        (x, y, 1.0 / poly[i].0.z.max(cam.near))
    });
    for k in 1..n - 1 {
        let ids = [0, k, k + 1];
        let t = Tri2 {
            x: ids.map(|i| scr[i].0),
            y: ids.map(|i| scr[i].1),
            iz: ids.map(|i| scr[i].2),
            src,
            bc: ids.map(|i| poly[i].1),
        };
        if on_screen(&t, w, h) {
            out.push(t);
        }
    }
}

pub fn on_screen(t: &Tri2, w: f32, h: f32) -> bool {
    let lo = |v: &[f32; 3]| v[0].min(v[1]).min(v[2]);
    let hi = |v: &[f32; 3]| v[0].max(v[1]).max(v[2]);
    hi(&t.x) >= 0.0 && lo(&t.x) <= w && hi(&t.y) >= 0.0 && lo(&t.y) <= h
}

/// Depth test result of all samples, stored tile after tile.
pub struct Buffer {
    pub w: usize,
    pub h: usize,
    tw: usize,
    /// (iz, index of the screen triangle)
    s: Vec<(f32, u32)>,
}

impl Buffer {
    pub fn get(&self, x: usize, y: usize) -> (f32, u32) {
        self.s[(y / TILE * self.tw + x / TILE) * TILE * TILE + (y % TILE) * TILE + x % TILE]
    }

    /// Rasterize all triangles into a `w` x `h` sample grid.
    pub fn fill(tris: &[Tri2], w: usize, h: usize) -> Buffer {
        Buffer::fill_cut(tris, w, h, |_, _, _| true)
    }

    /// The same, leaving out the samples where `there(triangle, x, y)` says a hole is.
    pub fn fill_cut(tris: &[Tri2], w: usize, h: usize, there: impl Fn(&Tri2, f32, f32) -> bool + Sync) -> Buffer {
        let tw = w.div_ceil(TILE).max(1);
        let th = h.div_ceil(TILE).max(1);
        let mut bins: Vec<Vec<u32>> = vec![Vec::new(); tw * th];
        for (i, t) in tris.iter().enumerate() {
            let cell = |v: f32, n: usize| (v.max(0.0) as usize / TILE).min(n - 1);
            let (x0, x1) = (t.x[0].min(t.x[1]).min(t.x[2]), t.x[0].max(t.x[1]).max(t.x[2]));
            let (y0, y1) = (t.y[0].min(t.y[1]).min(t.y[2]), t.y[0].max(t.y[1]).max(t.y[2]));
            if !(x1 >= 0.0 && y1 >= 0.0 && x0 <= w as f32 && y0 <= h as f32) {
                continue;
            }
            for by in cell(y0, th)..=cell(y1, th) {
                for bx in cell(x0, tw)..=cell(x1, tw) {
                    bins[by * tw + bx].push(i as u32);
                }
            }
        }
        let mut s = vec![(f32::MIN, NONE); tw * th * TILE * TILE];
        s.par_chunks_mut(TILE * TILE).zip(&bins).enumerate().for_each(|(k, (tile, bin))| {
            let (ox, oy) = (k % tw * TILE, k / tw * TILE);
            for &i in bin {
                fill_one(&tris[i as usize], i, tile, ox, oy, w.min(ox + TILE), h.min(oy + TILE), &there);
            }
        });
        Buffer { w, h, tw, s }
    }
}

fn fill_one(
    t: &Tri2,
    id: u32,
    tile: &mut [(f32, u32)],
    ox: usize,
    oy: usize,
    xe: usize,
    ye: usize,
    there: &impl Fn(&Tri2, f32, f32) -> bool,
) {
    let (x, y) = (&t.x, &t.y);
    let area = (x[1] - x[0]) * (y[2] - y[0]) - (y[1] - y[0]) * (x[2] - x[0]);
    if area.abs() < 1e-9 || !area.is_finite() {
        return;
    }
    let inv = 1.0 / area;
    // pixel centres inside the bounding box and the tile
    let minx = (x[0].min(x[1]).min(x[2]) - 0.5).ceil().max(ox as f32) as usize;
    let maxx = ((x[0].max(x[1]).max(x[2]) - 0.5).floor() + 1.0).min(xe as f32).max(0.0) as usize;
    let miny = (y[0].min(y[1]).min(y[2]) - 0.5).ceil().max(oy as f32) as usize;
    let maxy = ((y[0].max(y[1]).max(y[2]) - 0.5).floor() + 1.0).min(ye as f32).max(0.0) as usize;
    if minx >= maxx || miny >= maxy {
        return;
    }
    // steps of the two first weights per pixel in x
    let d0 = (y[1] - y[2]) * inv;
    let d1 = (y[2] - y[0]) * inv;
    for py in miny..maxy {
        let fy = py as f32 + 0.5;
        let fx = minx as f32 + 0.5;
        let mut w0 = ((x[1] - fx) * (y[2] - fy) - (y[1] - fy) * (x[2] - fx)) * inv;
        let mut w1 = ((x[2] - fx) * (y[0] - fy) - (y[2] - fy) * (x[0] - fx)) * inv;
        let row = (py - oy) * TILE;
        for px in minx..maxx {
            let w2 = 1.0 - w0 - w1;
            if w0 >= -1e-5 && w1 >= -1e-5 && w2 >= -1e-5 {
                let z = w0 * t.iz[0] + w1 * t.iz[1] + w2 * t.iz[2];
                let c = &mut tile[row + px - ox];
                if z > c.0 && there(t, px as f32 + 0.5, fy) {
                    *c = (z, id);
                }
            }
            w0 += d0;
            w1 += d1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nearer_triangle_wins_and_weights_are_perspective_correct() {
        let cam = Cam::look(V3::ZERO, v3(0.0, 0.0, -1.0), 90.0, 1.0);
        let mut t = Vec::new();
        let tri = |z: f32| [v3(-10.0, -10.0, z), v3(10.0, -10.0, z), v3(0.0, 10.0, z)];
        project(&cam, tri(2.0), 100.0, 100.0, 0, &mut t);
        project(&cam, tri(4.0), 100.0, 100.0, 1, &mut t);
        let b = Buffer::fill(&t, 100, 100);
        assert_eq!(t[b.get(50, 50).1 as usize].src, 0);
        // a floor seen at a flat angle: the point under a pixel is the point the ray hits
        let q = [v3(-1.0, -1.0, 1.0), v3(1.0, -1.0, 1.0), v3(0.0, -1.0, 9.0)];
        let mut s = Vec::new();
        project(&cam, q, 100.0, 100.0, 0, &mut s);
        let w = s[0].source(50.0, 70.0);
        let p = q[0] * w[0] + q[1] * w[1] + q[2] * w[2];
        // ndc y = -0.4 at depth z: y = -0.4 z = -1
        assert!((p.z - 2.5).abs() < 1e-3, "{}", p.z);
    }

    #[test]
    fn a_triangle_through_the_near_plane_is_cut() {
        let cam = Cam::look(V3::ZERO, v3(0.0, 0.0, -1.0), 90.0, 1.0);
        let mut t = Vec::new();
        project(&cam, [v3(-1.0, -1.0, -5.0), v3(1.0, -1.0, 5.0), v3(0.0, 1.0, 5.0)], 64.0, 64.0, 7, &mut t);
        assert_eq!(t.len(), 2);
        assert!(t.iter().all(|t| t.src == 7 && t.iz.iter().all(|z| *z <= 1.0 / cam.near + 1e-3)));
    }
}
