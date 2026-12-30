//! Small vector and affine-transform math. f32 for geometry, f64 where precision matters.

use std::ops::{Add, AddAssign, Div, Index, Mul, Neg, Sub};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct V3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

pub const fn v3(x: f32, y: f32, z: f32) -> V3 {
    V3 { x, y, z }
}

impl V3 {
    pub const ZERO: V3 = v3(0.0, 0.0, 0.0);
    pub fn splat(s: f32) -> V3 {
        v3(s, s, s)
    }
    pub fn dot(self, o: V3) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }
    pub fn cross(self, o: V3) -> V3 {
        v3(self.y * o.z - self.z * o.y, self.z * o.x - self.x * o.z, self.x * o.y - self.y * o.x)
    }
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }
    pub fn norm(self) -> V3 {
        let l = self.len();
        if l > 1e-20 { self / l } else { v3(0.0, 1.0, 0.0) }
    }
    pub fn min(self, o: V3) -> V3 {
        v3(self.x.min(o.x), self.y.min(o.y), self.z.min(o.z))
    }
    pub fn max(self, o: V3) -> V3 {
        v3(self.x.max(o.x), self.y.max(o.y), self.z.max(o.z))
    }
    pub fn abs(self) -> V3 {
        v3(self.x.abs(), self.y.abs(), self.z.abs())
    }
    pub fn mul(self, o: V3) -> V3 {
        v3(self.x * o.x, self.y * o.y, self.z * o.z)
    }
    pub fn max_elem(self) -> f32 {
        self.x.max(self.y).max(self.z)
    }
    pub fn min_elem(self) -> f32 {
        self.x.min(self.y).min(self.z)
    }
    pub fn arr(self) -> [f32; 3] {
        [self.x, self.y, self.z]
    }
    pub fn from(a: [f32; 3]) -> V3 {
        v3(a[0], a[1], a[2])
    }
    pub fn lerp(self, o: V3, t: f32) -> V3 {
        self + (o - self) * t
    }
}

impl Index<usize> for V3 {
    type Output = f32;
    fn index(&self, i: usize) -> &f32 {
        match i {
            0 => &self.x,
            1 => &self.y,
            _ => &self.z,
        }
    }
}

impl Add for V3 {
    type Output = V3;
    fn add(self, o: V3) -> V3 {
        v3(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}
impl AddAssign for V3 {
    fn add_assign(&mut self, o: V3) {
        *self = *self + o;
    }
}
impl Sub for V3 {
    type Output = V3;
    fn sub(self, o: V3) -> V3 {
        v3(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}
impl Mul<f32> for V3 {
    type Output = V3;
    fn mul(self, s: f32) -> V3 {
        v3(self.x * s, self.y * s, self.z * s)
    }
}
impl Div<f32> for V3 {
    type Output = V3;
    fn div(self, s: f32) -> V3 {
        v3(self.x / s, self.y / s, self.z / s)
    }
}
impl Neg for V3 {
    type Output = V3;
    fn neg(self) -> V3 {
        v3(-self.x, -self.y, -self.z)
    }
}

/// Affine transform: p' = m * p + t (m row-major 3x3).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Xf {
    pub m: [[f32; 3]; 3],
    pub t: V3,
}

impl Default for Xf {
    fn default() -> Self {
        Xf::IDENTITY
    }
}

impl Xf {
    pub const IDENTITY: Xf = Xf { m: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t: V3::ZERO };

    pub fn translate(t: V3) -> Xf {
        Xf { t, ..Xf::IDENTITY }
    }
    pub fn scale(s: V3) -> Xf {
        Xf { m: [[s.x, 0.0, 0.0], [0.0, s.y, 0.0], [0.0, 0.0, s.z]], t: V3::ZERO }
    }
    pub fn rot_x(deg: f32) -> Xf {
        let (s, c) = deg.to_radians().sin_cos();
        Xf { m: [[1.0, 0.0, 0.0], [0.0, c, -s], [0.0, s, c]], t: V3::ZERO }
    }
    pub fn rot_y(deg: f32) -> Xf {
        let (s, c) = deg.to_radians().sin_cos();
        Xf { m: [[c, 0.0, s], [0.0, 1.0, 0.0], [-s, 0.0, c]], t: V3::ZERO }
    }
    pub fn rot_z(deg: f32) -> Xf {
        let (s, c) = deg.to_radians().sin_cos();
        Xf { m: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]], t: V3::ZERO }
    }
    /// Rotation X first, then Y, then Z (R = Rz * Ry * Rx).
    pub fn rot_xyz(r: V3) -> Xf {
        let mut x = Xf::IDENTITY;
        if r.x != 0.0 {
            x = Xf::rot_x(r.x);
        }
        if r.y != 0.0 {
            x = Xf::rot_y(r.y).then(&x);
        }
        if r.z != 0.0 {
            x = Xf::rot_z(r.z).then(&x);
        }
        x
    }
    /// Reflection across the given axes (bit 0 = x, 1 = y, 2 = z).
    pub fn mirror(mask: u8) -> Xf {
        let f = |b: u8| if mask & b != 0 { -1.0 } else { 1.0 };
        Xf::scale(v3(f(1), f(2), f(4)))
    }
    /// self * o (apply o first, then self).
    pub fn then(&self, o: &Xf) -> Xf {
        let a = &self.m;
        let b = &o.m;
        let mut m = [[0.0f32; 3]; 3];
        for (i, row) in m.iter_mut().enumerate() {
            for (j, v) in row.iter_mut().enumerate() {
                *v = a[i][0] * b[0][j] + a[i][1] * b[1][j] + a[i][2] * b[2][j];
            }
        }
        Xf { m, t: self.apply(o.t) }
    }
    pub fn apply(&self, p: V3) -> V3 {
        self.dir(p) + self.t
    }
    pub fn dir(&self, p: V3) -> V3 {
        let m = &self.m;
        v3(
            m[0][0] * p.x + m[0][1] * p.y + m[0][2] * p.z,
            m[1][0] * p.x + m[1][1] * p.y + m[1][2] * p.z,
            m[2][0] * p.x + m[2][1] * p.y + m[2][2] * p.z,
        )
    }
    pub fn det(&self) -> f32 {
        let m = &self.m;
        m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
            + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
    }
    pub fn inverse(&self) -> Xf {
        let m = &self.m;
        let d = self.det();
        let id = if d.abs() < 1e-30 { 0.0 } else { 1.0 / d };
        let inv = [
            [
                (m[1][1] * m[2][2] - m[1][2] * m[2][1]) * id,
                (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * id,
                (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * id,
            ],
            [
                (m[1][2] * m[2][0] - m[1][0] * m[2][2]) * id,
                (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * id,
                (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * id,
            ],
            [
                (m[1][0] * m[2][1] - m[1][1] * m[2][0]) * id,
                (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * id,
                (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * id,
            ],
        ];
        let r = Xf { m: inv, t: V3::ZERO };
        Xf { m: inv, t: -r.dir(self.t) }
    }
    /// Normal matrix (inverse transpose) applied to n, normalized.
    pub fn normal(&self, n: V3) -> V3 {
        let i = self.inverse();
        let m = &i.m;
        v3(
            m[0][0] * n.x + m[1][0] * n.y + m[2][0] * n.z,
            m[0][1] * n.x + m[1][1] * n.y + m[2][1] * n.z,
            m[0][2] * n.x + m[1][2] * n.y + m[2][2] * n.z,
        )
        .norm()
    }
    /// Smallest and largest axis scale (column lengths).
    pub fn scale_range(&self) -> (f32, f32) {
        let m = &self.m;
        let c = |j: usize| (m[0][j] * m[0][j] + m[1][j] * m[1][j] + m[2][j] * m[2][j]).sqrt();
        let (a, b, cc) = (c(0), c(1), c(2));
        (a.min(b).min(cc), a.max(b).max(cc))
    }
}

/// Axis-aligned bounding box.
#[derive(Clone, Copy, Debug)]
pub struct Aabb {
    pub min: V3,
    pub max: V3,
}

impl Default for Aabb {
    fn default() -> Self {
        Aabb::EMPTY
    }
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb { min: v3(f32::MAX, f32::MAX, f32::MAX), max: v3(f32::MIN, f32::MIN, f32::MIN) };
    pub fn add(&mut self, p: V3) {
        self.min = self.min.min(p);
        self.max = self.max.max(p);
    }
    pub fn from_points(ps: &[V3]) -> Aabb {
        let mut b = Aabb::EMPTY;
        for &p in ps {
            b.add(p);
        }
        b
    }
    pub fn union(&self, o: &Aabb) -> Aabb {
        Aabb { min: self.min.min(o.min), max: self.max.max(o.max) }
    }
    pub fn is_empty(&self) -> bool {
        self.min.x > self.max.x
    }
    pub fn size(&self) -> V3 {
        if self.is_empty() { V3::ZERO } else { self.max - self.min }
    }
    pub fn center(&self) -> V3 {
        (self.min + self.max) * 0.5
    }
    pub fn grow(&self, d: f32) -> Aabb {
        Aabb { min: self.min - V3::splat(d), max: self.max + V3::splat(d) }
    }
    pub fn transform(&self, x: &Xf) -> Aabb {
        let mut b = Aabb::EMPTY;
        if self.is_empty() {
            return b;
        }
        for i in 0..8 {
            let p = v3(
                if i & 1 == 0 { self.min.x } else { self.max.x },
                if i & 2 == 0 { self.min.y } else { self.max.y },
                if i & 4 == 0 { self.min.z } else { self.max.z },
            );
            b.add(x.apply(p));
        }
        b
    }
    /// Distance from p to the box (0 inside).
    pub fn dist(&self, p: V3) -> f32 {
        let d = (self.min - p).max(p - self.max).max(V3::ZERO);
        d.len()
    }
}

/// Deterministic 32-bit hash (integer avalanche).
pub fn hash32(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    x
}

pub fn hash3(a: u32, b: u32, c: u32) -> u32 {
    hash32(a.wrapping_mul(0x9e37_79b9) ^ hash32(b.wrapping_add(0x632b_e5ab) ^ hash32(c.wrapping_add(0x85eb_ca6b))))
}

pub fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = clamp01((x - e0) / (e1 - e0));
    t * t * (3.0 - 2.0 * t)
}

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// `x.exp()` for bumps that fade out: far away it is 0 at once, the library takes its slow way there.
#[inline]
pub fn exp_neg(x: f32) -> f32 {
    if x < -104.0 { 0.0 } else { x.exp() }
}

/// Times of the steps of one piece of work, printed when FORGE_PROF is set.
pub struct Clock(Option<(std::time::Instant, String)>);
impl Clock {
    pub fn new(what: &str) -> Clock {
        Clock(std::env::var_os("FORGE_PROF").map(|_| (std::time::Instant::now(), what.to_string())))
    }
    /// The step that ends here.
    pub fn mark(&mut self, step: &str) {
        if let Some((t, what)) = &mut self.0 {
            eprintln!("{what} {step} {:?}", t.elapsed());
            *t = std::time::Instant::now();
        }
    }
}

/// FNV-1a 64-bit, for stable keys.
pub fn fnv64(data: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in data {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h
}

/// Fast non-cryptographic hasher for integer keys.
#[derive(Default, Clone, Copy)]
pub struct FastHash(u64);
impl std::hash::Hasher for FastHash {
    fn finish(&self) -> u64 {
        self.0
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 = (self.0.rotate_left(5) ^ *b as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
        }
    }
    fn write_u32(&mut self, i: u32) {
        self.0 = (self.0.rotate_left(5) ^ i as u64).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_u64(&mut self, i: u64) {
        self.0 = (self.0.rotate_left(5) ^ i).wrapping_mul(0x517c_c1b7_2722_0a95);
    }
    fn write_usize(&mut self, i: usize) {
        self.write_u64(i as u64);
    }
    fn write_i64(&mut self, i: i64) {
        self.write_u64(i as u64);
    }
}
pub type FastMap<K, V> = std::collections::HashMap<K, V, std::hash::BuildHasherDefault<FastHash>>;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn inverse_roundtrip() {
        let x = Xf::translate(v3(1.0, 2.0, 3.0))
            .then(&Xf::rot_xyz(v3(10.0, 20.0, 30.0)))
            .then(&Xf::scale(v3(2.0, 1.0, 0.5)));
        let p = v3(0.3, -0.7, 1.1);
        let q = x.inverse().apply(x.apply(p));
        assert!((q - p).len() < 1e-5);
    }
    #[test]
    fn a_far_bump_is_nothing() {
        for i in 0..4000 {
            let x = -80.0 - i as f32 * 0.01;
            assert_eq!(exp_neg(x).to_bits(), x.exp().to_bits(), "{x}");
        }
    }
    #[test]
    fn rot_order() {
        // X first then Y: (0,1,0) -rotX 90-> (0,0,1) -rotY 90-> (1,0,0)
        let r = Xf::rot_xyz(v3(90.0, 90.0, 0.0));
        let p = r.apply(v3(0.0, 1.0, 0.0));
        assert!((p - v3(1.0, 0.0, 0.0)).len() < 1e-5, "{p:?}");
    }
}
