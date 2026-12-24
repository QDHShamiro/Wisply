//! Plain solids for the building generator, collected per part name: boxes, eight-corner
//! blocks, cylinders. Every solid is closed, so parts stay watertight without any CSG.

use crate::math::{V3, hash3, v3};
use crate::mesh::Raw;

#[derive(Default)]
pub(in crate::lang) struct Kit {
    /// (part name, material, triangles) in the order first used
    pub parts: Vec<(&'static str, String, Raw)>,
    pub seed: u32,
}

/// Box corners: the bottom ring then the top ring, in the same order.
const FACES: [[usize; 4]; 6] = [[0, 1, 2, 3], [4, 7, 6, 5], [0, 4, 5, 1], [1, 5, 6, 2], [2, 6, 7, 3], [3, 7, 4, 0]];

impl Kit {
    pub fn raw(&mut self, part: &'static str, mat: &str) -> &mut Raw {
        let i = match self.parts.iter().position(|p| p.0 == part) {
            Some(i) => i,
            None => {
                self.parts.push((part, mat.to_string(), Raw::default()));
                self.parts.len() - 1
            }
        };
        &mut self.parts[i].2
    }

    /// 0..1, the same for the same seed and keys.
    pub fn rand(&self, a: u32, b: u32) -> f32 {
        (hash3(a, b, self.seed) & 0xffff) as f32 / 65535.0
    }

    /// Any block with eight corners; the winding is fixed here, so callers may mirror freely.
    pub fn block(&mut self, part: &'static str, mat: &str, c: [V3; 8]) {
        let mid = c.iter().fold(V3::ZERO, |a, p| a + *p) * 0.125;
        let mut six = 0.0;
        for f in FACES {
            let q = f.map(|i| c[i] - mid);
            six += q[0].dot(q[1].cross(q[2])) + q[0].dot(q[2].cross(q[3]));
        }
        if six.abs() < 1e-9 {
            return;
        }
        let r = self.raw(part, mat);
        let n = r.pos.len() as u32;
        r.pos.extend(c);
        for f in FACES {
            let q = f.map(|i| n + i as u32);
            let (a, b) = if six > 0.0 {
                ([q[0], q[1], q[2]], [q[0], q[2], q[3]])
            } else {
                ([q[0], q[2], q[1]], [q[0], q[3], q[2]])
            };
            r.tri.extend([a, b]);
        }
    }

    /// Axis box between two corners given in any order.
    pub fn cube(&mut self, part: &'static str, mat: &str, a: V3, b: V3) {
        let (l, h) = (a.min(b), a.max(b));
        if (h - l).min_elem() < 1e-5 {
            return;
        }
        let q = |y: f32| [v3(l.x, y, l.z), v3(h.x, y, l.z), v3(h.x, y, h.z), v3(l.x, y, h.z)];
        let (d, u) = (q(l.y), q(h.y));
        self.block(part, mat, [d[0], d[1], d[2], d[3], u[0], u[1], u[2], u[3]]);
    }

    /// A round bar from `a` to `b`.
    pub fn rod(&mut self, part: &'static str, mat: &str, a: V3, b: V3, r: f32, sides: u32) {
        self.cone(part, mat, a, b, r, r, sides);
    }

    /// A round bar whose radius goes from `ra` at `a` to `rb` at `b`.
    #[allow(clippy::too_many_arguments)]
    pub fn cone(&mut self, part: &'static str, mat: &str, a: V3, b: V3, ra: f32, rb: f32, sides: u32) {
        let axis = b - a;
        if axis.len() < 1e-5 {
            return;
        }
        let k = axis.norm();
        let side = if k.y.abs() < 0.9 { v3(0.0, 1.0, 0.0) } else { v3(1.0, 0.0, 0.0) };
        let x = side.cross(k).norm();
        let y = k.cross(x);
        let out = self.raw(part, mat);
        let n = out.pos.len() as u32;
        for i in 0..sides {
            let t = i as f32 / sides as f32 * std::f32::consts::TAU;
            let dir = x * t.cos() + y * t.sin();
            out.pos.extend([a + dir * ra, b + dir * rb]);
        }
        let (ca, cb) = (n + 2 * sides, n + 2 * sides + 1);
        out.pos.extend([a, b]);
        for i in 0..sides {
            let j = (i + 1) % sides;
            let (p, q, s, t) = (n + 2 * i, n + 2 * j, n + 2 * i + 1, n + 2 * j + 1);
            out.tri.extend([[p, q, t], [p, t, s], [ca, q, p], [cb, s, t]]);
        }
    }

    /// A rough round lump (20 faces): leaves, flowers, pipe joints.
    pub fn blob(&mut self, part: &'static str, mat: &str, c: V3, r: f32) {
        const T: f32 = 0.850_650_8;
        const S: f32 = 0.525_731_1;
        const P: [[f32; 3]; 12] = [
            [-S, T, 0.0],
            [S, T, 0.0],
            [-S, -T, 0.0],
            [S, -T, 0.0],
            [0.0, -S, T],
            [0.0, S, T],
            [0.0, -S, -T],
            [0.0, S, -T],
            [T, 0.0, -S],
            [T, 0.0, S],
            [-T, 0.0, -S],
            [-T, 0.0, S],
        ];
        const F: [[u32; 3]; 20] = [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        let out = self.raw(part, mat);
        let n = out.pos.len() as u32;
        // each turned its own way: equal balls side by side would share face planes and flicker
        let (s, co) = (c.x * 97.0 + c.y * 57.0 + c.z * 31.0).sin_cos();
        out.pos.extend(P.iter().map(|p| c + v3(co * p[0] + s * p[2], p[1], co * p[2] - s * p[0]) * r));
        out.tri.extend(F.iter().map(|f| f.map(|i| i + n)));
    }
}

/// One outer wall seen from outside: `u` runs to the right, `y` up, `v` out of the wall.
#[derive(Clone, Copy)]
pub(super) struct Face {
    pub side: usize,
    /// outer width and depth of the house
    pub w: f32,
    pub d: f32,
}

impl Face {
    pub fn len(&self) -> f32 {
        if self.side < 2 { self.w } else { self.d }
    }

    /// 0 front (+z), 1 back (-z), 2 right (+x), 3 left (-x).
    pub fn p(&self, u: f32, y: f32, v: f32) -> V3 {
        match self.side {
            0 => v3(u, y, self.d / 2.0 + v),
            1 => v3(-u, y, -self.d / 2.0 - v),
            2 => v3(self.w / 2.0 + v, y, -u),
            _ => v3(-self.w / 2.0 - v, y, u),
        }
    }

    pub fn cube(&self, k: &mut Kit, part: &'static str, mat: &str, u: (f32, f32), y: (f32, f32), v: (f32, f32)) {
        if u.1 - u.0 > 1e-5 && y.1 - y.0 > 1e-5 && v.1 - v.0 > 1e-5 {
            k.cube(part, mat, self.p(u.0, y.0, v.0), self.p(u.1, y.1, v.1));
        }
    }

    pub fn rod(&self, k: &mut Kit, part: &'static str, mat: &str, a: [f32; 3], b: [f32; 3], r: f32, sides: u32) {
        k.rod(part, mat, self.p(a[0], a[1], a[2]), self.p(b[0], b[1], b[2]), r, sides);
    }

    /// A block whose cross section in (y, v) is the quad `q`, extruded along u.
    pub fn wedge(&self, k: &mut Kit, part: &'static str, mat: &str, u: (f32, f32), q: [[f32; 2]; 4]) {
        let at = |u: f32, i: usize| self.p(u, q[i][0], q[i][1]);
        let c = [at(u.0, 0), at(u.0, 1), at(u.0, 2), at(u.0, 3), at(u.1, 0), at(u.1, 1), at(u.1, 2), at(u.1, 3)];
        k.block(part, mat, c);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn volume(r: &Raw) -> f32 {
        r.tri.iter().map(|t| r.pos[t[0] as usize].dot(r.pos[t[1] as usize].cross(r.pos[t[2] as usize])) / 6.0).sum()
    }

    #[test]
    fn solids_are_closed_and_face_outwards_on_every_wall() {
        for side in 0..4 {
            let mut k = Kit::default();
            let f = Face { side, w: 4.0, d: 3.0 };
            f.cube(&mut k, "a", "red", (0.0, 1.0), (0.0, 2.0), (0.0, 0.5));
            assert!(k.parts[0].2.is_closed() && (volume(&k.parts[0].2) - 1.0).abs() < 1e-4, "side {side}");
        }
        let mut k = Kit::default();
        k.rod("r", "red", v3(0.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), 1.0, 64);
        k.blob("b", "red", v3(3.0, 0.0, 0.0), 1.0);
        assert!(k.parts.iter().all(|p| p.2.is_closed()));
        assert!((volume(&k.parts[0].2) - std::f32::consts::PI).abs() < 0.01);
        assert!(volume(&k.parts[1].2) > 2.0);
    }
}
