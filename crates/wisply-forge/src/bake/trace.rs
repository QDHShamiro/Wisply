//! Ambient occlusion of the lightmap texels. Three things keep it cheap: a texel with nothing in
//! front of it needs no ray, a few triangles are tested without the tree, and a coarse grid is
//! traced first, so that an even area is filled in between its corners.

use super::bvh::{Bvh, Tri};
use crate::math::{V3, hash3};

/// surface point, shading normal, face normal and scene of a texel
pub(super) type Texel = Option<(V3, V3, V3, u16)>;

/// scene of a surface that always lies open
pub(super) const OPEN: u16 = u16::MAX;

/// texels between the first samples
const COARSE: usize = 4;
/// more triangles than this around a texel go through the tree
const FEW: usize = 24;

pub(super) struct Light<'a> {
    pub texel: &'a [Texel],
    pub res: usize,
    pub bvhs: &'a [Bvh],
    /// half the diagonal of the model
    pub radius: f32,
    /// size of a texel on the surface
    pub cell: f32,
    pub rays: usize,
}

impl Light<'_> {
    /// 0 = no surface, 1 = closed in, 255 = open
    pub(super) fn trace(&self) -> Vec<u8> {
        let dirs: Vec<[f32; 3]> = (0..self.rays)
            .map(|i| {
                let r = ((i as f32 + 0.5) / self.rays as f32).sqrt();
                let a = i as f32 * 2.399_963;
                [r * a.cos(), r * a.sin(), (1.0 - r * r).max(0.0).sqrt()]
            })
            .collect();
        let mut ao = vec![0u8; self.res * self.res];
        let mut step = COARSE;
        while step > 0 {
            // a pass reads only what the passes before it left, so the threads do not matter
            let todo: Vec<u32> = (0..self.res)
                .step_by(step)
                .flat_map(|y| (0..self.res).step_by(step).map(move |x| y * self.res + x))
                .filter(|&i| ao[i] == 0 && self.texel[i].is_some())
                .map(|i| i as u32)
                .collect();
            let threads = crate::load::threads().clamp(1, 32);
            // many small pieces: some charts cost far more than others
            let next = std::sync::atomic::AtomicUsize::new(0);
            const PIECE: usize = 512;
            let done: Vec<(usize, Vec<u8>)> = std::thread::scope(|sc| {
                let hs: Vec<_> = (0..threads)
                    .map(|_| {
                        let (next, todo, ao, dirs) = (&next, &todo, &ao, &dirs);
                        sc.spawn(move || {
                            let mut mine = Vec::new();
                            let mut near = Vec::new();
                            loop {
                                let a = next.fetch_add(PIECE, std::sync::atomic::Ordering::Relaxed);
                                if a >= todo.len() {
                                    return mine;
                                }
                                let part = &todo[a..(a + PIECE).min(todo.len())];
                                let v = part
                                    .iter()
                                    .map(|&i| {
                                        let even =
                                            if step < COARSE { self.between(ao, i as usize, step * 2) } else { None };
                                        even.unwrap_or_else(|| self.rays(i as usize, dirs, &mut near))
                                    })
                                    .collect();
                                mine.push((a, v));
                            }
                        })
                    })
                    .collect();
                hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
            });
            for (a, v) in done {
                for (k, v) in v.into_iter().enumerate() {
                    ao[todo[a + k] as usize] = v;
                }
            }
            step /= 2;
        }
        ao
    }

    /// The value between the four corners of the `size` cell around a texel, when all of them lie on
    /// the same even piece of surface and see about the same light.
    fn between(&self, ao: &[u8], i: usize, size: usize) -> Option<u8> {
        let (x, y) = (i % self.res, i / self.res);
        let (x0, y0) = (x / size * size, y / size * size);
        if x0 + size >= self.res || y0 + size >= self.res {
            return None;
        }
        let (p, n, _, scene) = self.texel[i]?;
        let far = size as f32 * self.cell * 2.0;
        let (mut lo, mut hi, mut sum) = (255u8, 0u8, 0.0);
        for (cx, cy) in [(x0, y0), (x0 + size, y0), (x0, y0 + size), (x0 + size, y0 + size)] {
            let c = cy * self.res + cx;
            let (cp, cn, _, cs) = self.texel[c]?;
            if cs != scene || cn.dot(n) < 0.95 || (cp - p).len() > far {
                return None;
            }
            (lo, hi) = (lo.min(ao[c]), hi.max(ao[c]));
            let wx = 1.0 - (cx as f32 - x as f32).abs() / size as f32;
            let wy = 1.0 - (cy as f32 - y as f32).abs() / size as f32;
            sum += wx * wy * ao[c] as f32;
        }
        // two texels apart a real edge is a big step, a small one is only the noise of the rays
        let even = if size > 2 { 16 } else { 40 };
        (lo > 0 && hi - lo <= even).then_some((sum.round() as u8).max(1))
    }

    fn rays(&self, ti: usize, dirs: &[[f32; 3]], near: &mut Vec<Tri>) -> u8 {
        let Some((p, n, ng, scene)) = self.texel[ti] else { return 0 };
        if scene == OPEN {
            return 255;
        }
        let bvh = &self.bvhs[scene as usize];
        let dist = self.radius * 0.25;
        let eps = self.radius * 2e-4;
        let o = p + ng * eps;
        let few = bvh.near(o, ng, dist, FEW, near);
        if few && near.is_empty() {
            return 255;
        }
        let rot = hash3(ti as u32, 7, 13) as f32 / u32::MAX as f32 * std::f32::consts::TAU;
        let (sr, cr) = rot.sin_cos();
        let tg = if n.x.abs() < 0.9 { V3 { x: 1.0, y: 0.0, z: 0.0 } } else { V3 { x: 0.0, y: 1.0, z: 0.0 } };
        let tg = (tg - n * n.dot(tg)).norm();
        let bt = n.cross(tg);
        let mut hits = 0;
        for d in dirs {
            let (x, y) = (d[0] * cr - d[1] * sr, d[0] * sr + d[1] * cr);
            let mut r = tg * x + bt * y + n * d[2];
            let below = r.dot(ng);
            if below < 0.01 {
                r = (r - ng * (below * 2.0 - 0.02)).norm();
            }
            let hit = if few {
                near.iter().any(|t| t.hit(o, r, eps, dist, ng, dist * 0.03))
            } else {
                bvh.occluded(o, r, eps, dist, ng, dist * 0.03)
            };
            hits += hit as usize;
        }
        1 + ((1.0 - hits as f32 / dirs.len() as f32) * 254.0).round() as u8
    }
}
