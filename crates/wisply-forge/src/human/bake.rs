//! Texture baking in the UV space of a person's meshes. Colour, roughness and relief are plain
//! functions of the 3D position, so a seam or a crease runs on across the borders of the UV islands
//! and needs no painting by hand.

use crate::math::{V3, clamp01, v3};
use crate::mesh::Mesh;
use crate::tex::{Px, Tex};
use rayon::prelude::*;
use std::cell::Cell;

/// What one point of a surface looks like.
#[derive(Clone, Copy)]
pub struct Look {
    /// sRGB 0..1
    pub color: [f32; 3],
    pub rough: f32,
    /// 1 = open, smaller = shadowed (creases, gaps)
    pub ao: f32,
}

/// A surface described by functions of the position and the surface normal there.
pub trait Paint: Sync {
    /// Height over the mesh in metres; its slope becomes the normal map.
    fn height(&self, p: V3, n: V3) -> f32;
    fn look(&self, p: V3, n: V3) -> Look;
    /// Both at once, for surfaces that share most of the work.
    fn both(&self, p: V3, n: V3) -> (f32, Look) {
        (self.height(p, n), self.look(p, n))
    }
}

struct Frame {
    ids: [u32; 3],
    t: V3,
    b: V3,
    /// texels to the one about [`E`] away along u and along v; 0 = too far to be read
    step: [u8; 2],
}

const NONE: u32 = u32::MAX;
/// texels by which the islands grow, so that mip levels do not pull in the background
const PAD: usize = 6;
/// one texel of relief is finer than the eye sees; 1.5 mm also smooths the noise
const E: f32 = 0.0015;
/// the farthest a texel reads its height from, in texels
const REACH: usize = 8;
/// rows whose normals are made before more rows are painted
const BAND: usize = 128;
/// covered texel: place, normal, height, colour, occlusion and roughness
#[derive(Clone, Copy, Default)]
struct Dot {
    p: V3,
    n: V3,
    h: f32,
    col: [u8; 3],
    ar: [u8; 2],
}

/// Directions of growing u and v over a triangle (v up in the image).
fn frame(m: &Mesh, ids: [u32; 3], size: usize) -> Frame {
    let p = ids.map(|i| m.pos[i as usize]);
    let t = ids.map(|i| m.uv[i as usize]);
    let (e1, e2) = (p[1] - p[0], p[2] - p[0]);
    let (du1, dv1, du2, dv2) = (t[1][0] - t[0][0], t[1][1] - t[0][1], t[2][0] - t[0][0], t[2][1] - t[0][1]);
    let det = du1 * dv2 - du2 * dv1;
    let k = if det.abs() < 1e-12 { 0.0 } else { 1.0 / det };
    let (t, b) = ((e1 * dv2 - e2 * dv1) * k, (e2 * du1 - e1 * du2) * k);
    let step = [t, b].map(|dir| {
        let k = (E * size as f32 / dir.len().max(1e-6)).round().max(1.0);
        if k > REACH as f32 { 0 } else { k as u8 }
    });
    Frame { ids, t, b, step }
}

/// Bake `paint` over the UVs of `meshes` into a `size` x `size` texture set. Texels that no
/// triangle covers get `base`.
pub fn bake(meshes: &[&Mesh], size: usize, base: [f32; 3], paint: &dyn Paint) -> Tex {
    let n = size;
    let t0 = std::time::Instant::now();
    let mut tris: Vec<(usize, Frame)> = Vec::new();
    let mut at = vec![(NONE, [0.0f32; 2]); n * n];
    for (mi, m) in meshes.iter().enumerate() {
        if m.uv.len() != m.pos.len() || m.nrm.len() != m.pos.len() {
            continue;
        }
        for c in m.idx.chunks_exact(3) {
            let ids = [c[0], c[1], c[2]];
            let uv = ids.map(|i| {
                let t = m.uv[i as usize];
                (t[0] * n as f32, (1.0 - t[1]) * n as f32)
            });
            let k = tris.len() as u32;
            let area = (uv[1].0 - uv[0].0) * (uv[2].1 - uv[0].1) - (uv[2].0 - uv[0].0) * (uv[1].1 - uv[0].1);
            if area.abs() < 1e-9 || !area.is_finite() {
                continue;
            }
            tris.push((mi, frame(m, ids, n)));
            let clip = |v: f32| (v.max(0.0) as usize).min(n - 1);
            let (x0, x1) = (clip(uv[0].0.min(uv[1].0).min(uv[2].0)), clip(uv[0].0.max(uv[1].0).max(uv[2].0)));
            let (y0, y1) = (clip(uv[0].1.min(uv[1].1).min(uv[2].1)), clip(uv[0].1.max(uv[1].1).max(uv[2].1)));
            for y in y0..=y1 {
                let mut inside = false;
                for x in x0..=x1 {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let edge = |a: (f32, f32), b: (f32, f32)| (b.0 - a.0) * (py - a.1) - (px - a.0) * (b.1 - a.1);
                    let w1 = edge(uv[0], uv[2]) / -area;
                    let w2 = edge(uv[0], uv[1]) / area;
                    if w1 >= -1e-4 && w2 >= -1e-4 && w1 + w2 <= 1.0 + 1e-4 {
                        at[y * n + x] = (k, [w1, w2]);
                        inside = true;
                    } else if inside {
                        break; // a triangle covers one run of texels per row
                    }
                }
            }
        }
    }
    let flat = |c: [f32; 3]| -> ([u8; 4], [u8; 3], [u8; 3]) {
        let b = c.map(|x| (clamp01(x) * 255.0 + 0.5) as u8);
        ([b[0], b[1], b[2], 255], [255, 215, 0], [128, 128, 255])
    };
    let (empty_base, empty_orm, empty_nrm) = flat(base);
    // position and normal at a covered texel
    let spot = |i: usize| -> Option<(V3, V3)> {
        let (k, [w1, w2]) = at[i];
        let (mi, f) = tris.get(k as usize)?;
        let m = meshes[*mi];
        let [a, b, c] = f.ids.map(|i| i as usize);
        let w0 = 1.0 - w1 - w2;
        let p = m.pos[a] * w0 + m.pos[b] * w1 + m.pos[c] * w2;
        Some((p, (m.nrm[a] * w0 + m.nrm[b] * w1 + m.nrm[c] * w2).norm()))
    };
    let to8 = |x: f32| (clamp01(x) * 255.0 + 0.5) as u8;
    let mut out = Px { base: vec![0; n * n * 4], orm: vec![0; n * n * 3], nrm: vec![0; n * n * 3], emit: None };
    // every texel is painted once and kept until the rows that read it have their normals: row
    // `y` of the image is in row `y % rows` of the ring
    let rows = BAND + 2 * REACH;
    let mut ring = vec![Dot::default(); rows * n];
    let slot = |i: usize| (i / n % rows) * n + i % n;
    let mut painted = 0;
    for y0 in (0..n).step_by(BAND) {
        let y1 = (y0 + BAND).min(n);
        let upto = (y1 + REACH).min(n);
        ring.par_chunks_mut(n).enumerate().for_each(|(r, row)| {
            let y = painted + (r + rows - painted % rows) % rows;
            if y >= upto {
                return;
            }
            for (x, d) in row.iter_mut().enumerate() {
                if let Some((p, nn)) = spot(y * n + x) {
                    let (h, l) = paint.both(p, nn);
                    *d = Dot { p, n: nn, h, col: l.color.map(to8), ar: [to8(l.ao), to8(l.rough)] };
                }
            }
        });
        painted = upto;
        // the height about E further along the image, read from the texel that lies there
        let step = |i: usize, p: V3, nn: V3, h: f32, k: u8, right: bool| -> Option<(V3, f32)> {
            if k == 0 {
                return None;
            }
            let (k, place) = (k as usize, if right { i % n } else { i / n });
            let by = if right { k } else { k * n };
            [(place + k < n).then(|| i + by), (place >= k).then(|| i - by)].into_iter().flatten().find_map(|j| {
                if at[j].0 == NONE {
                    return None;
                }
                let q = &ring[slot(j)];
                let d = q.p - p;
                ((E * 0.5..E * 2.0).contains(&d.len()) && q.n.dot(nn) > 0.8).then_some((d, q.h - h))
            })
        };
        let base = out.base[y0 * n * 4..y1 * n * 4].par_chunks_mut(n * 4);
        let orm = out.orm[y0 * n * 3..y1 * n * 3].par_chunks_mut(n * 3);
        let nrm = out.nrm[y0 * n * 3..y1 * n * 3].par_chunks_mut(n * 3);
        base.zip(orm).zip(nrm).enumerate().for_each(|(r, ((base, orm), nrm))| {
            for x in 0..n {
                let i = (y0 + r) * n + x;
                let (c, o, nm) = match tris.get(at[i].0 as usize) {
                    None => (empty_base, empty_orm, empty_nrm),
                    Some((_, f)) => {
                        let Dot { p, n: nn, h, col, ar: [ao, rough] } = ring[slot(i)];
                        let t = (f.t - nn * nn.dot(f.t)).norm();
                        let up = f.b - nn * nn.dot(f.b);
                        let bt = (up - t * t.dot(up)).norm();
                        // the slope from two neighbours that span the surface, else measured on the spot
                        let read = || {
                            let (d, dh) = step(i, p, nn, h, f.step[0], true)?;
                            let (e, eh) = step(i, p, nn, h, f.step[1], false)?;
                            let (dx, dy, ex, ey) = (d.dot(t), d.dot(bt), e.dot(t), e.dot(bt));
                            let det = dx * ey - dy * ex;
                            (det.abs() > 0.4 * d.len() * e.len())
                                .then_some(((dh * ey - eh * dy) / det, (eh * dx - dh * ex) / det))
                        };
                        let (ds, dt) = read().unwrap_or_else(|| {
                            ((paint.height(p + t * E, nn) - h) / E, (paint.height(p + bt * E, nn) - h) / E)
                        });
                        let tn = v3(-ds.clamp(-1.6, 1.6), -dt.clamp(-1.6, 1.6), 1.0).norm();
                        let enc = |x: f32| to8(x * 0.5 + 0.5);
                        ([col[0], col[1], col[2], 255], [ao, rough, 0], [enc(tn.x), enc(tn.y), enc(tn.z)])
                    }
                };
                base[x * 4..x * 4 + 4].copy_from_slice(&c);
                orm[x * 3..x * 3 + 3].copy_from_slice(&o);
                nrm[x * 3..x * 3 + 3].copy_from_slice(&nm);
            }
        });
    }
    drop(ring);
    dilate(&at, n, |i, j| {
        out.base.copy_within(j * 4..j * 4 + 4, i * 4);
        out.orm.copy_within(j * 3..j * 3 + 3, i * 3);
        out.nrm.copy_within(j * 3..j * 3 + 3, i * 3);
    });
    if std::env::var_os("FORGE_PROF").is_some() {
        eprintln!("painted {n}x{n} {:?}", t0.elapsed());
    }
    Tex::new(n, false, out)
}

/// Copy the border texels of every island outwards.
fn dilate(at: &[(u32, [f32; 2])], n: usize, mut copy: impl FnMut(usize, usize)) {
    let mut set: Vec<bool> = at.iter().map(|a| a.0 != NONE).collect();
    let near = |i: usize| {
        let (x, y) = (i % n, i / n);
        let all =
            [(x > 0).then(|| i - 1), (x + 1 < n).then(|| i + 1), (y > 0).then(|| i - n), (y + 1 < n).then(|| i + n)];
        all.into_iter().flatten()
    };
    // only texels next to the ones set last can be reached by the next round
    let mut open: Vec<usize> = (0..n * n).filter(|&i| !set[i] && near(i).any(|j| set[j])).collect();
    for _ in 0..PAD {
        let grow: Vec<(usize, usize)> =
            open.iter().filter_map(|&i| near(i).find(|&j| set[j]).map(|j| (i, j))).collect();
        for &(i, j) in &grow {
            copy(i, j);
        }
        for &(i, _) in &grow {
            set[i] = true;
        }
        open = grow.iter().flat_map(|&(i, _)| near(i)).filter(|&j| !set[j]).collect();
        open.sort_unstable();
        open.dedup();
    }
}

/// One round of the hash behind [`noise`].
#[inline]
fn mix(h: u32, k: i32) -> u32 {
    let h = (h ^ k as u32).wrapping_mul(0x85EB_CA6B);
    h ^ (h >> 13)
}

#[inline]
fn start(seed: u32) -> u32 {
    seed.wrapping_mul(0x9E37_79B9)
}

#[inline]
fn value(h: u32) -> f32 {
    (h >> 8) as f32 / 8_388_607.5 - 1.0
}

/// The random value of a whole point: what [`noise`] of size 1 is there.
pub fn own(at: [i32; 3], seed: u32) -> f32 {
    value(at.iter().fold(start(seed), |h, &k| mix(h, k)))
}

/// Smooth value noise in -1..1, the same everywhere for the same position.
pub fn noise(p: V3, scale: f32, seed: u32) -> f32 {
    let q = p * (1.0 / scale.max(1e-4));
    // the cell below, without the library call of `floor` (this runs dozens of times per texel)
    let cell = |x: f32| {
        let i = x as i32;
        i - i32::from(x < i as f32)
    };
    let (x, y, z) = (cell(q.x), cell(q.y), cell(q.z));
    let t = q - v3(x as f32, y as f32, z as f32);
    let s = |x: f32| x * x * (3.0 - 2.0 * x);
    let (tx, ty, tz) = (s(t.x), s(t.y), s(t.z));
    let c = KEPT.with(|kept| {
        let kept = &kept[seed as usize % KEEP];
        let cell = Some((seed, x, y, z));
        if kept.cell.get() != cell {
            kept.cell.set(cell);
            kept.corners.set(corners(seed, x, y, z));
        }
        kept.corners.get()
    });
    let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
    let low = lerp(lerp(c[0], c[1], tx), lerp(c[2], c[3], tx), ty);
    let high = lerp(lerp(c[4], c[5], tx), lerp(c[6], c[7], tx), ty);
    lerp(low, high, tz)
}

/// The values at the eight corners of a cell: x first, then y, then z.
fn corners(seed: u32, x: i32, y: i32, z: i32) -> [f32; 8] {
    // they share the rounds of the axes before
    let across = [mix(start(seed), x), mix(start(seed), x + 1)];
    let up = across.map(|h| [mix(h, y), mix(h, y + 1)]);
    std::array::from_fn(|i| value(mix(up[i & 1][(i >> 1) & 1], z + (i >> 2) as i32)))
}

/// Texels next to each other mostly ask for the same cell, so each thread keeps the last one of
/// every seed.
const KEEP: usize = 128;

struct Kept {
    cell: Cell<Option<(u32, i32, i32, i32)>>,
    corners: Cell<[f32; 8]>,
}

thread_local! {
    static KEPT: [Kept; KEEP] = const {
        [const { Kept { cell: Cell::new(None), corners: Cell::new([0.0; 8]) } }; KEEP]
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Ramp;
    impl Paint for Ramp {
        fn height(&self, p: V3, _: V3) -> f32 {
            p.x * 0.5
        }
        fn look(&self, p: V3, _: V3) -> Look {
            Look { color: [p.x, p.y, 0.0], rough: 0.5, ao: 1.0 }
        }
    }

    #[test]
    fn a_quad_gets_its_positions_and_slope() {
        // a 1 m square in the xy plane, u along x and v along y
        let m = Mesh {
            pos: vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 1.0, 0.0), v3(0.0, 1.0, 0.0)],
            nrm: vec![v3(0.0, 0.0, 1.0); 4],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            idx: vec![0, 1, 2, 0, 2, 3],
        };
        let t = bake(&[&m], 32, [0.0; 3], &Ramp);
        let px = t.px();
        // top left texel: x near 0, y near 1 (the image's top row is v = 1)
        assert!(px.base[0] < 8 && px.base[1] > 246, "{:?}", &px.base[..4]);
        // a slope of 0.5 along +u tilts the normal towards -x
        let want = (-0.5f32 / 1.25f32.sqrt() * 0.5 + 0.5) * 255.0;
        assert!((px.nrm[3 * (32 * 16 + 16)] as f32 - want).abs() <= 1.5);
        assert_eq!(px.nrm[3 * (32 * 16 + 16) + 1], 128);
    }

    #[test]
    fn neighbours_give_the_same_slope() {
        // 1.5 mm a texel and a skewed image: the slope is read from the texels beside it
        let w = 0.048;
        let m = Mesh {
            pos: vec![v3(0.0, 0.0, 0.0), v3(w, 0.0, 0.0), v3(w * 1.3, w, 0.0), v3(w * 0.3, w, 0.0)],
            nrm: vec![v3(0.0, 0.0, 1.0); 4],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            idx: vec![0, 1, 2, 0, 2, 3],
        };
        let t = bake(&[&m], 32, [0.0; 3], &Ramp);
        let want = (-0.5f32 / 1.25f32.sqrt() * 0.5 + 0.5) * 255.0;
        for at in [0, 31, 32 * 16 + 16, 32 * 31, 32 * 32 - 1] {
            let n = &t.px().nrm[3 * at..];
            assert!((n[0] as f32 - want).abs() <= 1.5 && n[1].abs_diff(128) <= 1, "{at}: {:?}", &n[..3]);
        }
    }

    #[test]
    fn rows_of_all_bands_read_their_neighbours() {
        struct Bend;
        impl Paint for Bend {
            fn height(&self, p: V3, _: V3) -> f32 {
                p.y * p.y
            }
            fn look(&self, _: V3, _: V3) -> Look {
                Look { color: [0.5; 3], rough: 0.5, ao: 1.0 }
            }
        }
        // 1.5 mm a texel, three bands of rows high
        let (side, w) = (2 * BAND + 40, (2 * BAND + 40) as f32 * E);
        let m = Mesh {
            pos: vec![v3(0.0, 0.0, 0.0), v3(w, 0.0, 0.0), v3(w, w, 0.0), v3(0.0, w, 0.0)],
            nrm: vec![v3(0.0, 0.0, 1.0); 4],
            uv: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            idx: vec![0, 1, 2, 0, 2, 3],
        };
        let t = bake(&[&m], side, [0.0; 3], &Bend);
        for row in 0..side {
            // the slope 2y between this row and the one below it (above, in the bottom row)
            let y = w - (row as f32 + 0.5) * E;
            let slope = 2.0 * y + if row == side - 1 { E } else { -E };
            let want = (-slope / (1.0 + slope * slope).sqrt() * 0.5 + 0.5) * 255.0;
            let got = t.px().nrm[3 * (side * row + side / 2) + 1];
            assert!((got as f32 - want).abs() <= 1.5, "row {row}: {got} for {want}");
        }
    }

    #[test]
    fn noise_is_bounded_and_repeatable() {
        for k in 0..200 {
            let p = v3(k as f32 * 0.013, -(k as f32) * 0.007, 0.3);
            let a = noise(p, 0.02, 7);
            assert!((-1.0..=1.0).contains(&a));
            assert_eq!(a, noise(p, 0.02, 7));
            assert_eq!(own([k, -3, 5], 7), noise(v3(k as f32, -3.0, 5.0), 1.0, 7));
            // another seed in the same place of the store, and back
            noise(p, 0.02, 7 + KEEP as u32);
            assert_eq!(a, noise(p, 0.02, 7));
        }
    }
}
