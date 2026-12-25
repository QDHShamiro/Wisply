//! The dark studio of `env studio`: large softboxes and strip lights that show as clean streaks
//! in metal, a dim room around them, a dark polished floor and a near-black backdrop.
//! The rig follows the look of a product film in a studio.

use crate::math::{V3, smoothstep, v3};

/// One light: a rectangle far away.
#[derive(Clone, Copy)]
pub struct Soft {
    pub dir: V3,
    u: V3,
    v: V3,
    /// half size as tangents of the half angles
    hu: f32,
    hv: f32,
    /// solid angle of the box and how far its light reaches round an edge
    omega: f32,
    wrap: f32,
    /// brighter towards +u / +v
    grad: (f32, f32),
    col: V3,
}

/// Lights of the rig; the first two cast shadows.
pub const BOXES: usize = 5;

#[derive(Clone, Copy)]
pub struct Rig {
    pub boxes: [Soft; BOXES],
    /// azimuth of the camera the rig was set up for
    turn: f32,
    pub gain: f32,
}

fn soft(az: f32, el: f32, half_w: f32, half_h: f32, grad: (f32, f32), col: V3) -> Soft {
    let (sa, ca) = az.to_radians().sin_cos();
    let (se, ce) = el.to_radians().sin_cos();
    let dir = v3(sa * ce, se, ca * ce);
    // u stays level, v points up (towards the back for the light straight above)
    let u = v3(ca, 0.0, -sa);
    let v = dir.cross(u);
    let tan = |d: f32| d.to_radians().tan();
    let (hu, hv) = (tan(half_w), tan(half_h));
    let (omega, wrap) = (4.0 * hu.atan() * hv.atan(), 0.5 * (hu.atan() + hv.atan()));
    Soft { dir, u, v, hu, hv, omega, wrap, grad, col }
}

/// Share of the interval `a - s .. a + s` that lies inside `-h .. h`.
fn cover(a: f32, h: f32, s: f32) -> f32 {
    ((a + s).min(h) - (a - s).max(-h)).max(0.0) / (2.0 * s)
}

fn gauss(x: f32, at: f32, w: f32) -> f32 {
    let d = (x - at) / w;
    (-d * d).exp()
}

impl Rig {
    /// `turn`: azimuth of the camera (radians, from +Z towards +X), so the key is front left.
    /// `gain` brightens or darkens the lights (`ev=`).
    pub fn new(turn: f32, gain: f32) -> Rig {
        let t = turn.to_degrees();
        let warm = |p: f32| v3(1.0, 0.86, 0.71) * (p * gain);
        let cool = |p: f32| v3(0.72, 0.85, 1.0) * (p * gain);
        Rig {
            boxes: [
                soft(t - 38.0, 30.0, 8.0, 19.0, (0.25, 0.45), warm(13.0)),
                // a long strip from front to back above the model
                soft(t + 8.0, 78.0, 9.0, 38.0, (0.2, 0.3), v3(1.0, 0.92, 0.84) * (9.0 * gain)),
                soft(t + 72.0, 17.0, 28.0, 3.6, (-0.35, 0.2), v3(1.0, 0.93, 0.87) * (10.0 * gain)),
                soft(t - 137.0, 22.0, 4.6, 19.0, (0.0, 0.3), cool(14.0)),
                soft(t + 137.0, 14.0, 3.2, 17.0, (0.0, 0.35), cool(12.0)),
            ],
            turn,
            gain,
        }
    }

    /// The way the camera of the rig looks.
    pub fn view(&self) -> V3 {
        v3(-self.turn.sin(), 0.0, -self.turn.cos())
    }

    /// The room between the lights: grey ceiling, black floor, a band at the horizon and a few
    /// dim panels that give long metal parts a second edge.
    fn room(&self, d: V3, blur: f32) -> V3 {
        let up = smoothstep(-0.35, 0.75, d.y);
        let mut c = v3(0.014, 0.013, 0.012).lerp(v3(0.085, 0.082, 0.080), up);
        let az = d.x.atan2(d.z) - self.turn;
        let w = |base: f32| (base * base + blur * blur).sqrt();
        let band = gauss(d.y, 0.10, w(0.12)) * (0.55 + 0.45 * (az - 0.6).cos()) * (0.12 / w(0.12)).sqrt();
        c += v3(0.16, 0.14, 0.122) * band;
        let tall = smoothstep(-0.05 - blur, 0.05 + blur, d.y) * smoothstep(0.62 + blur, 0.45 - blur, d.y);
        for (at, width, col) in [
            (2.05, 0.09, v3(0.62, 0.66, 0.72)),
            (-0.25, 0.06, v3(0.70, 0.60, 0.48)),
            (0.95, 0.14, v3(0.42, 0.40, 0.38)),
            (-2.35, 0.11, v3(0.40, 0.44, 0.50)),
        ] {
            let wrapped = (az - at + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU) - std::f32::consts::PI;
            c += col * (gauss(wrapped, 0.0, w(width)) * width / w(width) * tall);
        }
        c
    }

    /// What a mirror sees towards `d`; `blur` is the spread of the reflection (radians) and
    /// `vis` how much of each light is free.
    pub fn radiance(&self, d: V3, blur: f32, vis: &[f32; BOXES]) -> V3 {
        let mut c = self.room(d, blur);
        let s = blur.max(0.025);
        for (b, k) in self.boxes.iter().zip(vis) {
            let dn = d.dot(b.dir);
            if dn < 0.12 {
                continue;
            }
            let (a, e) = (d.dot(b.u) / dn, d.dot(b.v) / dn);
            let in_u = cover(a, b.hu, s.max(0.12 * b.hu));
            let in_v = cover(e, b.hv, s.max(0.12 * b.hv));
            if in_u * in_v <= 0.0 {
                continue;
            }
            let g = 1.0 + b.grad.0 * (a / b.hu).clamp(-1.0, 1.0) + b.grad.1 * (e / b.hv).clamp(-1.0, 1.0);
            c += b.col * (in_u * in_v * g.max(0.0) * k * smoothstep(0.12, 0.3, dn));
        }
        c
    }

    /// Light arriving at a surface with normal `n`, ready to be multiplied by the albedo.
    pub fn irradiance(&self, n: V3, vis: &[f32; BOXES]) -> V3 {
        let mut c = v3(0.012, 0.011, 0.010).lerp(v3(0.075, 0.072, 0.070), n.y * 0.5 + 0.5);
        for (b, k) in self.boxes.iter().zip(vis) {
            let facing = ((n.dot(b.dir) + b.wrap) / (1.0 + b.wrap)).max(0.0);
            c += b.col * (facing * b.omega * k / std::f32::consts::PI);
        }
        c
    }

    /// Share of every light that is free, from the shadow of the key and of the top light.
    pub fn visibility(key: f32, top: f32) -> [f32; BOXES] {
        let other = 0.3 + 0.7 * top;
        [key, top, other, other, other]
    }

    /// The dark wall far behind the model, with a soft glow at the horizon; `view` is the way the
    /// camera looks.
    pub fn backdrop(d: V3, view: V3) -> V3 {
        let flat = v3(d.x, 0.0, d.z);
        let ahead = v3(view.x, 0.0, view.z);
        let same = if flat.len() > 1e-5 && ahead.len() > 1e-5 { flat.norm().dot(ahead.norm()) } else { 0.0 };
        let glow = (0.30 + 0.70 * (-2.6 * (1.0 - same)).exp()) * (-((d.y + 0.02).max(0.0) * 2.6).powi(2) * 1.7).exp();
        v3(0.0036, 0.0033, 0.0032) + v3(0.0120, 0.0105, 0.0095) * glow
    }
}

/// The curve of the studio picture: more contrast than the daylight one, hue kept, very bright
/// light turns white. Input is linear light, output linear 0..1.
pub fn curve(c: V3) -> V3 {
    let m = c.max_elem().max(1e-6);
    let mut hue = c * (1.0 / m);
    let hot = 1.0 - (-(m - 1.1).max(0.0) * 0.16).exp();
    if hot > 0.0 {
        let white = v3(hue.x.max(1e-4).powf(0.42), hue.y.max(1e-4).powf(0.42), hue.z.max(1e-4).powf(0.42))
            .lerp(V3::splat(1.0), 0.22 * hot);
        hue = hue.lerp(white, hot);
    }
    // Lottes: middle grey stays 0.18, 20 reaches 1
    const A: f32 = 1.34;
    const D: f32 = 0.96;
    let (mid_a, mid_ad) = (0.18f32.powf(A), 0.18f32.powf(A * D));
    let (white_a, white_ad) = (20f32.powf(A), 20f32.powf(A * D));
    let b = (-mid_a + white_a * 0.18) / ((white_ad - mid_ad) * 0.18);
    let k = (white_ad * mid_a - white_a * mid_ad * 0.18) / ((white_ad - mid_ad) * 0.18);
    let y = m.powf(A) / (m.powf(A * D) * b + k);
    hue * y.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_light_keeps_its_energy_when_blurred() {
        // the integral of the covered share over all positions is the width of the box
        for s in [0.01, 0.1, 0.7] {
            let step = 0.002;
            let sum: f32 = (-2000..2000).map(|i| cover(i as f32 * step, 0.3, s) * step).sum();
            assert!((sum - 0.6).abs() < 0.005, "{s} {sum}");
        }
    }

    #[test]
    fn the_curve_keeps_middle_grey_and_stays_in_range() {
        assert!((curve(V3::splat(0.18)).x - 0.18).abs() < 0.002);
        assert!((curve(V3::splat(20.0)).x - 1.0).abs() < 0.002);
        for v in [0.0, 0.01, 1.0, 50.0, 1e6] {
            let c = curve(v3(v, v * 0.5, 0.0));
            assert!(c.max_elem() <= 1.0 && c.x >= 0.0, "{v} {c:?}");
        }
    }
}
