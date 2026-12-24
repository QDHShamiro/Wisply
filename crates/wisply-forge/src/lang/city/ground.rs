//! Terrain: a height field from seeded noise or a grey picture, made level under roads and pads.
//! Heights are computed from the description, so `on terrain` and the mesh always agree.

use crate::math::v3;
use crate::mesh::Raw;
use std::sync::Arc;

/// Level ground lies this far under a floor or a road, so their faces never share a plane.
const SINK: f32 = 0.005;
/// Cells per side; 400 x 400 is 320 000 triangles.
pub(super) const MAX_CELLS: usize = 400;

#[derive(Clone)]
pub(super) struct Heights {
    pub w: usize,
    pub h: usize,
    /// grey values 0..1, row by row from -z to +z
    pub px: Arc<Vec<f32>>,
}

#[derive(Clone)]
pub(super) struct Terrain {
    pub w: f32,
    pub d: f32,
    pub h: f32,
    pub seed: u32,
    pub cells: (usize, usize),
    /// size of one hill in metres
    pub hill: f32,
    pub map: Option<Heights>,
    pub mat: String,
}

/// Ground that has to be level: a rectangle or a strip along a line.
#[derive(Clone)]
pub(super) enum Flat {
    Pad { x: f32, z: f32, w: f32, d: f32, y: f32 },
    Strip { a: [f32; 2], b: [f32; 2], half: f32 },
}

impl Flat {
    /// Distance from the level area and the height it wants.
    fn reach(&self, x: f32, z: f32) -> (f32, f32) {
        match *self {
            Flat::Pad { x: cx, z: cz, w, d, y } => {
                let dx = ((x - cx).abs() - w / 2.0).max(0.0);
                let dz = ((z - cz).abs() - d / 2.0).max(0.0);
                (dx.hypot(dz), y - SINK)
            }
            Flat::Strip { a, b, half } => {
                let (ux, uz) = (b[0] - a[0], b[1] - a[1]);
                let t = (((x - a[0]) * ux + (z - a[1]) * uz) / (ux * ux + uz * uz).max(1e-9)).clamp(0.0, 1.0);
                (((x - a[0] - ux * t).hypot(z - a[1] - uz * t) - half).max(0.0), -SINK)
            }
        }
    }
}

fn hash(x: i32, z: i32, seed: u32) -> f32 {
    let mut h =
        (x as u32).wrapping_mul(0x8da6_b343) ^ (z as u32).wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) & 0xffff) as f32 / 65535.0
}

fn smooth(t: f32) -> f32 {
    t * t * (3.0 - 2.0 * t)
}

fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let (tx, tz) = (smooth(x - ix as f32), smooth(z - iz as f32));
    let row = |dz: i32| {
        let (a, b) = (hash(ix, iz + dz, seed), hash(ix + 1, iz + dz, seed));
        a + (b - a) * tx
    };
    let (a, b) = (row(0), row(1));
    a + (b - a) * tz
}

impl Terrain {
    fn step(&self) -> (f32, f32) {
        (self.w / self.cells.0 as f32, self.d / self.cells.1 as f32)
    }

    /// Height of grid point (i, j) with the level areas pressed in.
    fn at(&self, i: usize, j: usize, flats: &[Flat]) -> f32 {
        let (sx, sz) = self.step();
        let (x, z) = (-self.w / 2.0 + i as f32 * sx, -self.d / 2.0 + j as f32 * sz);
        let mut y = match &self.map {
            Some(m) => {
                let u = i as f32 / self.cells.0 as f32 * (m.w - 1) as f32;
                let v = j as f32 / self.cells.1 as f32 * (m.h - 1) as f32;
                let (a, b) = (u as usize, v as usize);
                let (c, e) = ((a + 1).min(m.w - 1), (b + 1).min(m.h - 1));
                let (tx, tz) = (u - a as f32, v - b as f32);
                let p = |x: usize, y: usize| m.px[y * m.w + x];
                let top = p(a, b) + (p(c, b) - p(a, b)) * tx;
                let low = p(a, e) + (p(c, e) - p(a, e)) * tx;
                self.h * (top + (low - top) * tz)
            }
            None => {
                // three layers, each half as high and twice as fine
                let (mut sum, mut amp, mut f) = (0.0, 1.0, 1.0 / self.hill);
                for o in 0..3 {
                    sum += amp * noise(x * f, z * f, self.seed.wrapping_add(o * 101));
                    amp *= 0.4;
                    f *= 2.0;
                }
                self.h * sum / 1.56
            }
        };
        // cells that touch a level area must be level as a whole
        let margin = 1.5 * sx.max(sz);
        let blend = (self.h * 2.0).max(3.0);
        for flat in flats {
            let (dist, level) = flat.reach(x, z);
            let t = ((dist - margin) / blend).clamp(0.0, 1.0);
            y = level + (y - level) * smooth(t);
        }
        // the slope up to a pad must not lift the ground through a road
        for flat in flats.iter().filter(|f| matches!(f, Flat::Strip { .. })) {
            let (dist, level) = flat.reach(x, z);
            if dist <= margin {
                y = level;
            }
        }
        y
    }

    /// Height of the surface over a point, on the same triangles as the mesh.
    pub fn height(&self, x: f32, z: f32, flats: &[Flat]) -> f32 {
        let (sx, sz) = self.step();
        let u = ((x + self.w / 2.0) / sx).clamp(0.0, self.cells.0 as f32);
        let v = ((z + self.d / 2.0) / sz).clamp(0.0, self.cells.1 as f32);
        let (i, j) = ((u as usize).min(self.cells.0 - 1), (v as usize).min(self.cells.1 - 1));
        let (tx, tz) = (u - i as f32, v - j as f32);
        let (b, c) = (self.at(i + 1, j, flats), self.at(i, j + 1, flats));
        // the two triangles of a cell share the diagonal from (i+1, j) to (i, j+1)
        if tx + tz <= 1.0 {
            let a = self.at(i, j, flats);
            a + (b - a) * tx + (c - a) * tz
        } else {
            let d = self.at(i + 1, j + 1, flats);
            d + (c - d) * (1.0 - tx) + (b - d) * (1.0 - tz)
        }
    }

    /// The closed solid: the surface, a skirt down to a flat underside.
    pub fn mesh(&self, flats: &[Flat]) -> Raw {
        let (nx, nz) = self.cells;
        let (sx, sz) = self.step();
        let xz = |i: usize, j: usize| (-self.w / 2.0 + i as f32 * sx, -self.d / 2.0 + j as f32 * sz);
        let mut pos = Vec::with_capacity((nx + 1) * (nz + 1) + 2 * (nx + nz) + 1);
        for j in 0..=nz {
            for i in 0..=nx {
                let (x, z) = xz(i, j);
                pos.push(v3(x, self.at(i, j, flats), z));
            }
        }
        let base = pos.iter().map(|p| p.y).fold(0.0f32, f32::min) - 0.5;
        let id = |i: usize, j: usize| (j * (nx + 1) + i) as u32;
        let mut tri = Vec::with_capacity(2 * nx * nz + 6 * (nx + nz));
        for j in 0..nz {
            for i in 0..nx {
                tri.push([id(i, j), id(i, j + 1), id(i + 1, j)]);
                tri.push([id(i + 1, j), id(i, j + 1), id(i + 1, j + 1)]);
            }
        }
        // the rim, walked so that the outside is on the right
        let mut rim: Vec<u32> = (0..nx).map(|i| id(i, 0)).collect();
        rim.extend((0..nz).map(|j| id(nx, j)));
        rim.extend((0..nx).map(|i| id(nx - i, nz)));
        rim.extend((0..nz).map(|j| id(0, nz - j)));
        let low = pos.len() as u32;
        for &k in &rim {
            let p = pos[k as usize];
            pos.push(v3(p.x, base, p.z));
        }
        let centre = pos.len() as u32;
        pos.push(v3(0.0, base, 0.0));
        let n = rim.len();
        for k in 0..n {
            let (a, b) = (rim[k], rim[(k + 1) % n]);
            let (c, d) = (low + k as u32, low + ((k + 1) % n) as u32);
            tri.push([a, b, d]);
            tri.push([a, d, c]);
            tri.push([centre, c, d]);
        }
        Raw { pos, tri }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    fn hills() -> Terrain {
        Terrain { w: 40.0, d: 30.0, h: 3.0, seed: 1, cells: (40, 30), hill: 12.0, map: None, mat: "grass".into() }
    }

    #[test]
    fn mesh_is_closed_and_looks_up() {
        let m = hills().mesh(&[]);
        let edges: HashSet<(u32, u32)> =
            m.tri.iter().flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3]))).collect();
        assert_eq!(edges.len(), m.tri.len() * 3, "an edge is walked twice the same way");
        assert!(edges.iter().all(|&(a, b)| edges.contains(&(b, a))), "open edge");
        let p = |i: u32| m.pos[i as usize];
        let t = m.tri[0];
        assert!((p(t[1]) - p(t[0])).cross(p(t[2]) - p(t[0])).y > 0.0);
    }

    #[test]
    fn pads_are_level_and_height_matches_the_mesh() {
        let t = hills();
        let flats = [Flat::Pad { x: 5.0, z: -3.0, w: 8.0, d: 6.0, y: 1.0 }];
        for (x, z) in [(1.0, -6.0), (9.0, 0.0), (5.0, -3.0), (6.3, -1.2)] {
            assert!((t.height(x, z, &flats) - 1.0 + SINK).abs() < 1e-4, "{x} {z}");
        }
        let m = t.mesh(&flats);
        for k in [0usize, 57, 700, 1270] {
            let q = m.pos[k];
            assert!((t.height(q.x, q.z, &flats) - q.y).abs() < 1e-4);
        }
    }
}
