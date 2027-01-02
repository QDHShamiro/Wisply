//! The little bit of 3D maths that is needed here.

pub type V3 = [f32; 3];

pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub fn mul(a: V3, k: f32) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

pub fn len(a: V3) -> f32 {
    dot(a, a).sqrt()
}

pub fn norm(a: V3) -> V3 {
    mul(a, 1.0 / len(a).max(1e-6))
}

pub fn lerp(a: f32, b: f32, k: f32) -> f32 {
    a + (b - a) * k
}

pub fn mix(a: V3, b: V3, k: f32) -> V3 {
    [lerp(a[0], b[0], k), lerp(a[1], b[1], k), lerp(a[2], b[2], k)]
}

/// Soft from 0 to 1 after `from`. What starts with the scene is there in its first picture.
pub fn rise(t: f32, from: f32, soft: f32) -> f32 {
    if from <= 0.0 { 1.0 } else { smooth((t - from) / soft) }
}

pub fn smooth(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

/// Turn and place of something: three axes and a point.
#[derive(Debug, Clone, Copy)]
pub struct Frame {
    pub x: V3,
    pub y: V3,
    pub z: V3,
    pub at: V3,
}

impl Frame {
    pub const ID: Frame = Frame { x: [1.0, 0.0, 0.0], y: [0.0, 1.0, 0.0], z: [0.0, 0.0, 1.0], at: [0.0; 3] };

    pub fn turn(self, v: V3) -> V3 {
        add(add(mul(self.x, v[0]), mul(self.y, v[1])), mul(self.z, v[2]))
    }

    pub fn point(self, v: V3) -> V3 {
        add(self.turn(v), self.at)
    }

    /// `inner` seen from outside.
    pub fn then(self, inner: Frame) -> Frame {
        Frame { x: self.turn(inner.x), y: self.turn(inner.y), z: self.turn(inner.z), at: self.point(inner.at) }
    }

    pub fn moved(self, v: V3) -> Frame {
        Frame { at: self.point(v), ..self }
    }

    pub fn scaled(self, k: V3) -> Frame {
        Frame { x: mul(self.x, k[0]), y: mul(self.y, k[1]), z: mul(self.z, k[2]), at: self.at }
    }

    /// Degrees around x, then z, then y, as seen from inside out.
    pub fn rotated(self, d: V3) -> Frame {
        let [x, y, z] = d.map(f32::to_radians);
        let (sx, cx) = x.sin_cos();
        let (sy, cy) = y.sin_cos();
        let (sz, cz) = z.sin_cos();
        let rx = Frame { y: [0.0, cx, sx], z: [0.0, -sx, cx], ..Frame::ID };
        let ry = Frame { x: [cy, 0.0, -sy], z: [sy, 0.0, cy], ..Frame::ID };
        let rz = Frame { x: [cz, sz, 0.0], y: [-sz, cz, 0.0], ..Frame::ID };
        self.then(ry).then(rz).then(rx)
    }
}

/// Column-major 4x4.
pub type M4 = [[f32; 4]; 4];

pub fn m4_mul(a: &M4, b: &M4) -> M4 {
    let mut o = [[0.0; 4]; 4];
    for (c, col) in o.iter_mut().enumerate() {
        for (r, v) in col.iter_mut().enumerate() {
            *v = (0..4).map(|k| a[k][r] * b[c][k]).sum();
        }
    }
    o
}

pub fn look(eye: V3, at: V3, roll: f32) -> M4 {
    let f = norm(sub(at, eye));
    let up = if f[1].abs() > 0.999 { [0.0, 0.0, 1.0] } else { [0.0, 1.0, 0.0] };
    let r0 = norm(cross(f, up));
    let u0 = cross(r0, f);
    let (s, c) = roll.to_radians().sin_cos();
    let r = add(mul(r0, c), mul(u0, s));
    let u = sub(mul(u0, c), mul(r0, s));
    [
        [r[0], u[0], -f[0], 0.0],
        [r[1], u[1], -f[1], 0.0],
        [r[2], u[2], -f[2], 0.0],
        [-dot(r, eye), -dot(u, eye), dot(f, eye), 1.0],
    ]
}

pub fn perspective(fov: f32, aspect: f32, near: f32, far: f32) -> M4 {
    let f = 1.0 / (fov.to_radians() / 2.0).tan();
    let k = far / (near - far);
    [[f / aspect, 0.0, 0.0, 0.0], [0.0, f, 0.0, 0.0], [0.0, 0.0, k, -1.0], [0.0, 0.0, near * k, 0.0]]
}

pub fn ortho(size: f32, near: f32, far: f32) -> M4 {
    let k = 1.0 / (near - far);
    [[1.0 / size, 0.0, 0.0, 0.0], [0.0, 1.0 / size, 0.0, 0.0], [0.0, 0.0, k, 0.0], [0.0, 0.0, near * k, 1.0]]
}

/// The same number for the same place, 0 to 1.
pub fn rnd(a: i32, b: i32, seed: i32) -> f32 {
    let mut h = (a as u32).wrapping_mul(0x9e37_79b1) ^ (b as u32).wrapping_mul(0x85eb_ca77) ^ (seed as u32 * 7919);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

pub fn noise(x: f32, y: f32, seed: i32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (smooth(x - ix), smooth(y - iy));
    let (ix, iy) = (ix as i32, iy as i32);
    lerp(
        lerp(rnd(ix, iy, seed), rnd(ix + 1, iy, seed), fx),
        lerp(rnd(ix, iy + 1, seed), rnd(ix + 1, iy + 1, seed), fx),
        fy,
    )
}
