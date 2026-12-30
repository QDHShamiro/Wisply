//! The roof of a `building` and what stands on it: tile courses, ridge, verge boards, gutters and
//! downpipes, chimney, vents, skylight and aerials; or a parapet with plant on a flat roof.

use super::geo::{Face, Kit};
use super::{GLASS, Spec, Top, WALL, letters};
use crate::math::{V3, v3};

/// How far the roof reaches past a wall and past a gable.
const OVER: f32 = 0.38;
const VERGE: f32 = 0.24;
const TILE: f32 = 0.25;
const COURSE: f32 = 0.31;
const SHADES: [&str; 3] = ["tiles_a", "tiles_b", "tiles_c"];
const TONES: [f32; 3] = [1.0, 1.14, 0.84];

/// The same colour a little lighter or darker.
fn tone(base: &str, k: f32) -> String {
    let hex = base.strip_prefix('#').filter(|h| h.len() == 6).and_then(|h| u32::from_str_radix(h, 16).ok());
    match hex {
        Some(c) => {
            let t = |s: u32| (((c >> s) & 255) as f32 * k).min(255.0) as u32;
            format!("#{:02x}{:02x}{:02x} rough=0.8", t(16), t(8), t(0))
        }
        None => base.to_string(),
    }
}

/// One sloping side: `u` along the eave, `s` up the slope from the eave edge, `lift` off the plane.
#[derive(Clone, Copy)]
struct Slope {
    face: Face,
    /// height and outward offset of the eave edge
    y: f32,
    v: f32,
    sin: f32,
    cos: f32,
}

impl Slope {
    fn q(&self, s: f32, lift: f32) -> [f32; 2] {
        [self.y + s * self.sin + lift * self.cos, self.v - s * self.cos + lift * self.sin]
    }

    fn at(&self, u: f32, s: f32, lift: f32) -> V3 {
        let [y, v] = self.q(s, lift);
        self.face.p(u, y, v)
    }

    /// A strip from `s0` to `s1` and `u0` to `u1`, `lo`..`hi` thick (lifts at each end).
    #[allow(clippy::too_many_arguments)]
    fn slab(
        &self,
        k: &mut Kit,
        part: &'static str,
        mat: &str,
        u: (f32, f32),
        s: (f32, f32),
        lo: (f32, f32),
        hi: (f32, f32),
    ) {
        let q = [self.q(s.0, lo.0), self.q(s.0, hi.0), self.q(s.1, hi.1), self.q(s.1, lo.1)];
        self.face.wedge(k, part, mat, u, q);
    }

    /// Tile courses; `half(s)` is the half length of the slope at height `s`.
    fn tiles(&self, k: &mut Kit, spec: &Spec, len: f32, half: impl Fn(f32) -> f32) {
        let n = (len / COURSE).ceil().max(1.0) as usize;
        let step = len / n as f32;
        k.near(|k| self.single_tiles(k, spec, len, &half));
        // long runs of tiles; every shade gets some, or its single tiles would stay
        k.far(|k| {
            let mut count = 0;
            for row in 0..n {
                let e = half((row as f32 * step - 0.035).max(0.0) + step * 0.5) - 0.001 * (row % 2) as f32;
                if e > 0.02 {
                    let s = (row as f32 * step - 0.035, ((row + 1) as f32 * step + 0.03).min(len - 0.005));
                    let key = (row * 977 + self.face.side * 100_003) as u32;
                    let cut = e * (k.rand(key, 63) * 1.2 - 0.6);
                    for (i, u) in [(-e, cut), (cut, e)].into_iter().enumerate() {
                        let shade = if count < 3 {
                            count
                        } else {
                            [0, 1, 0, 2, 0][(k.rand(key, 64 + i as u32) * 4.99) as usize]
                        };
                        count += 1;
                        let mat = tone(&spec.tiles, TONES[shade]);
                        self.slab(k, SHADES[shade], &mat, u, s, (0.002, -0.006), (0.037, 0.006));
                    }
                }
            }
        });
    }

    fn single_tiles(&self, k: &mut Kit, spec: &Spec, len: f32, half: &impl Fn(f32) -> f32) {
        let shades = TONES.map(|t| tone(&spec.tiles, t));
        let n = (len / COURSE).ceil().max(1.0) as usize;
        let step = len / n as f32;
        for row in 0..n {
            let s0 = row as f32 * step - 0.035;
            let s1 = ((row + 1) as f32 * step + 0.03).min(len - 0.005);
            let h = half(s0.max(0.0) + step * 0.5);
            let shift = if row % 2 == 0 { 0.0 } else { TILE / 2.0 };
            let count = (2.0 * h / TILE).ceil() as usize + 1;
            for i in 0..count {
                let a = -h - shift + i as f32 * TILE;
                // courses overlap, so every other one ends a millimetre short
                let e = h - 0.001 * (row % 2) as f32;
                let (a, b) = ((a + 0.004).max(-e), (a + TILE - 0.004).min(e));
                if b - a < 0.03 {
                    continue;
                }
                let key = (row * 977 + i + self.face.side * 100_003) as u32;
                let shade = match (k.rand(key, 61) * 10.0) as u32 {
                    0..=5 => 0,
                    6..=7 => 1,
                    _ => 2,
                };
                let bump = 0.006 * k.rand(key, 62);
                self.slab(k, SHADES[shade], &shades[shade], (a, b), (s0, s1), (0.002, -0.006), (0.034 + bump, 0.006));
            }
        }
    }
}

fn pitched(spec: &Spec) -> (f32, f32, f32, f32) {
    let t = spec.pitch.to_radians();
    // high enough that the eaves cornice stays under the tiles
    let base = spec.eaves() + 0.15 * t.tan() + 0.03;
    (base, t.sin(), t.cos(), t.tan())
}

fn slope(spec: &Spec, side: usize) -> Slope {
    let (base, sin, cos, tan) = pitched(spec);
    Slope { face: spec.face(side), y: base - OVER * tan, v: OVER, sin, cos }
}

/// Height of the roof surface above the plan point (x, z).
fn height(spec: &Spec, x: f32, z: f32) -> f32 {
    if spec.top == Top::Flat {
        return spec.eaves() + 0.1;
    }
    let (base, _, _, tan) = pitched(spec);
    let mut run = spec.d / 2.0 - z.abs();
    if spec.top == Top::Hip && spec.w > spec.d {
        run = run.min(spec.w / 2.0 - x.abs());
    }
    base + run * tan
}

/// Board at the eave, gutter in front of it and two downpipes.
fn gutters(k: &mut Kit, spec: &Spec, sides: &[usize], half: impl Fn(usize) -> f32) {
    let zinc = "#8c9499 metal=0.8 rough=0.45";
    for &side in sides {
        let sl = slope(spec, side);
        let f = sl.face;
        let h = half(side);
        let y = sl.y;
        // front and back gutters run full length, side gutters of a hip stop inside them
        let h = if side < 2 { h } else { h - 0.02 };
        // a hair shorter than the gutter, or their end faces share a plane
        f.cube(k, "fascia", &spec.frame, (0.001 - h, h - 0.001), (y - 0.16, y - 0.012), (OVER - 0.02, OVER + 0.014));
        f.cube(k, "gutter", zinc, (-h, h), (y - 0.13, y - 0.108), (OVER + 0.012, OVER + 0.13));
        f.cube(k, "gutter", zinc, (0.0006 - h, h - 0.0006), (y - 0.108, y - 0.035), (OVER + 0.115, OVER + 0.13));
        f.cube(k, "gutter", zinc, (-h - 0.0006, h + 0.0006), (y - 0.04, y - 0.025), (OVER + 0.108, OVER + 0.142));
        for end in [-h - 0.0012, h - 0.0128] {
            f.cube(k, "gutter", zinc, (end, end + 0.014), (y - 0.109, y - 0.036), (OVER + 0.013, OVER + 0.116));
        }
        let mut u = -h + 0.3;
        while u < h - 0.2 {
            f.cube(k, "iron", "iron", (u, u + 0.03), (y - 0.14, y - 0.129), (OVER - 0.01, OVER + 0.135));
            u += 0.9;
        }
        if side >= 2 {
            continue;
        }
        let at = f.len() / 2.0 - 0.2;
        let u = if side == 0 { -at } else { at };
        let e = spec.eaves();
        let route = [
            [u, y - 0.12, OVER + 0.07],
            [u, y - 0.2, OVER + 0.06],
            [u, e - 0.62, 0.085],
            [u, 0.28, 0.085],
            [u, 0.08, 0.24],
        ];
        for w in route.windows(2) {
            f.rod(k, "downpipes", zinc, w[0], w[1], 0.045, 10);
        }
        for p in &route[1..4] {
            k.blob("downpipes", zinc, f.p(p[0], p[1], p[2]), 0.052);
        }
        let mut y = 0.913;
        while y < e - 0.8 {
            f.cube(k, "iron", "iron", (u - 0.065, u + 0.065), (y, y + 0.03), (-0.005, 0.135));
            y += 1.7;
        }
    }
}

/// Half round ridge tiles from `a` to `b`.
fn ridge(k: &mut Kit, spec: &Spec, a: V3, b: V3) {
    // a millimetre past the roof deck, or their end faces share a plane
    let past = (b - a).norm() * 0.001;
    let (a, b) = (a - past, b + past);
    let len = (b - a).len();
    let n = (len / 0.42).ceil().max(1.0) as usize;
    let mat = tone(&spec.tiles, 0.75);
    k.near(|k| {
        for i in 0..n {
            let p = a + (b - a) * (i as f32 / n as f32);
            let q = a + (b - a) * ((i + 1) as f32 / n as f32);
            k.cone("ridge", &mat, p, q, 0.095, 0.078, 10);
        }
    });
    k.far(|k| k.rod("ridge", &mat, a, b, 0.088, 6));
}

fn gable(k: &mut Kit, spec: &Spec) {
    let (base, sin, cos, tan) = pitched(spec);
    let (w, d) = (spec.w / 2.0, spec.d / 2.0);
    let len = (OVER + d) / cos;
    let top = base + d * tan;
    for side in 0..2 {
        let sl = slope(spec, side);
        // the two halves differ by a hair so their ends never share a plane
        let h = w + VERGE - side as f32 * 0.002;
        sl.slab(k, "roof_deck", "#6a5442 rough=0.9", (-h, h), (0.0, len), (-0.09, -0.09), (0.0, 0.0));
        sl.tiles(k, spec, len, |_| w + VERGE - 0.02);
        for end in [-1.0f32, 1.0] {
            let a = end * (w + VERGE - 0.025 - side as f32 * 0.002);
            let b = end * (w + VERGE + 0.03 + side as f32 * 0.002);
            sl.slab(
                k,
                "verge",
                &spec.frame,
                (a.min(b), a.max(b)),
                (-0.01, len + 0.002),
                (-0.15, -0.15),
                (0.045, 0.045),
            );
        }
        // rafter ends under the overhang
        let mut u = -w + 0.25;
        while u < w - 0.2 {
            sl.slab(
                k,
                "rafters",
                "#5c4636 rough=0.9",
                (u, u + 0.08),
                (0.03, OVER / cos + 0.05),
                (-0.17, -0.17),
                (-0.089, -0.089),
            );
            u += 0.62;
        }
    }
    gutters(k, spec, &[0, 1], |_| w + VERGE - 0.03);
    ridge(k, spec, v3(-w - VERGE, top + 0.02 / cos, 0.0), v3(w + VERGE, top + 0.02 / cos, 0.0));
    for side in 2..4 {
        let f = spec.face(side);
        let e = spec.eaves();
        let low = base - 0.05;
        f.cube(k, "walls", &spec.wall, (-d, d), (e, low), (-WALL, 0.0));
        let apex = low + d * tan;
        let q = |u: f32, y: f32, v: f32| f.p(u, y, v);
        let c = [
            q(-d, low, -WALL),
            q(d, low, -WALL),
            q(d, low, 0.0),
            q(-d, low, 0.0),
            q(0.0, apex, -WALL),
            q(0.0, apex, -WALL),
            q(0.0, apex, 0.0),
            q(0.0, apex, 0.0),
        ];
        k.block("walls", &spec.wall, c);
        attic_window(k, spec, &f, low, apex - low);
    }
    let _ = sin;
}

/// A small window up in the gable.
fn attic_window(k: &mut Kit, spec: &Spec, f: &Face, low: f32, rise: f32) {
    if rise < 1.5 {
        return;
    }
    let (w, h) = (0.62, 0.72f32.min(rise * 0.34));
    let y = low + rise * 0.18;
    let (a, b) = (-w / 2.0, w / 2.0);
    // both reach into the frame, each by its own amount, so no two faces share a plane
    f.cube(k, "dark", "#11151c rough=0.25", (a - 0.002, b + 0.002), (y - 0.002, y + h + 0.002), (0.001, 0.008));
    f.cube(k, "glass", GLASS, (a - 0.004, b + 0.004), (y - 0.004, y + h + 0.004), (0.016, 0.022));
    f.cube(k, "frames", &spec.frame, (a - 0.06, a), (y, y + h), (-0.005, 0.045));
    f.cube(k, "frames", &spec.frame, (b, b + 0.06), (y, y + h), (-0.005, 0.045));
    f.cube(k, "frames", &spec.frame, (a - 0.06, b + 0.06), (y + h, y + h + 0.07), (-0.007, 0.05));
    f.cube(k, "frames", &spec.frame, (-0.018, 0.018), (y, y + h), (0.0, 0.035));
    f.cube(k, "frames", &spec.frame, (a, -0.018), (y + h * 0.55, y + h * 0.55 + 0.03), (0.0, 0.032));
    f.cube(k, "frames", &spec.frame, (0.018, b), (y + h * 0.55, y + h * 0.55 + 0.03), (0.0, 0.032));
    f.cube(k, "sills", "concrete", (a - 0.11, b + 0.11), (y - 0.06, y), (-0.01, 0.09));
}

fn hip(k: &mut Kit, spec: &Spec) {
    let (base, _, cos, tan) = pitched(spec);
    let (w, d) = (spec.w / 2.0, spec.d / 2.0);
    let len = (OVER + d) / cos;
    let (top, r) = (base + d * tan, w - d);
    let ye = base - OVER * tan;
    // one closed solid under all four slopes
    let (x, z) = (w + OVER - 0.01, d + OVER - 0.01);
    let (lo, hi) = (ye - 0.1, ye - 0.012);
    let deck = k.raw("roof_deck", "#6a5442 rough=0.9");
    let n = deck.pos.len() as u32;
    deck.pos.extend([v3(-x, lo, -z), v3(x, lo, -z), v3(x, lo, z), v3(-x, lo, z)]);
    deck.pos.extend([v3(-x, hi, -z), v3(x, hi, -z), v3(x, hi, z), v3(-x, hi, z)]);
    deck.pos.extend([v3(-r, top - 0.012, 0.0), v3(r, top - 0.012, 0.0)]);
    let tris: [[u32; 3]; 16] = [
        [0, 1, 2],
        [0, 2, 3],
        [0, 4, 5],
        [0, 5, 1],
        [1, 5, 6],
        [1, 6, 2],
        [2, 6, 7],
        [2, 7, 3],
        [3, 7, 4],
        [3, 4, 0],
        [7, 6, 9],
        [7, 9, 8],
        [5, 4, 8],
        [5, 8, 9],
        [6, 5, 9],
        [4, 7, 8],
    ];
    deck.tri.extend(tris.map(|t| t.map(|i| i + n)));
    for side in 0..4 {
        let sl = slope(spec, side);
        let long = if side < 2 { w } else { d };
        sl.tiles(k, spec, len, |s| (long + OVER - s * cos).max(0.0));
    }
    gutters(k, spec, &[0, 1, 2, 3], |side| if side < 2 { w + OVER } else { d + OVER });
    let lift = 0.03;
    ridge(k, spec, v3(-r, top + lift, 0.0), v3(r, top + lift, 0.0));
    for (sx, sz) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0f32)] {
        let corner = v3(sx * (w + OVER), ye + lift, sz * (d + OVER));
        ridge(k, spec, corner, v3(sx * r, top + lift, 0.0));
    }
}

fn bricks(k: &mut Kit, x: f32, z: f32, base: f32, step: f32, rows: usize) {
    for i in 0..rows {
        let y = base + i as f32 * step;
        let shift = if i % 2 == 0 { 0.0 } else { 0.11 };
        let mut a = -0.285f32 - shift;
        while a < 0.285 {
            let (u0, u1) = ((a + 0.006).max(-0.285), (a + 0.214).min(0.285));
            if u1 - u0 > 0.04 {
                k.cube(
                    "chimney",
                    "#96503c rough=0.9",
                    v3(x + u0, y + 0.006, z - 0.215),
                    v3(x + u1, y + step - 0.006, z + 0.215),
                );
            }
            a += 0.22;
        }
    }
}

fn chimney(k: &mut Kit, spec: &Spec, x: f32, z: f32, pots: u32) {
    let base = height(spec, x, z + 0.3) - 0.35;
    let top = height(spec, 0.0, 0.0) + 0.55;
    let rows = ((top - base) / 0.085).ceil().max(1.0) as usize;
    let step = (top - base) / rows as f32;
    k.cube("mortar", "#b9b0a0 rough=1", v3(x - 0.27, base, z - 0.2), v3(x + 0.27, top, z + 0.2));
    k.near(|k| bricks(k, x, z, base, step, rows));
    k.far(|k| {
        k.cube("chimney", "#96503c rough=0.9", v3(x - 0.285, base, z - 0.215), v3(x + 0.285, top - 0.006, z + 0.215));
    });
    k.cube("chimney_cap", "concrete", v3(x - 0.34, top, z - 0.27), v3(x + 0.34, top + 0.07, z + 0.27));
    let y = height(spec, x, z) - 0.02;
    k.cube(
        "flashing",
        "#6d747a metal=0.7 rough=0.5",
        v3(x - 0.33, y - 0.2, z - 0.25),
        v3(x + 0.33, y + 0.09, z + 0.25),
    );
    for i in 0..pots {
        let px = x - 0.14 + 0.28 * i as f32;
        k.cone("chimney_pots", "terracotta", v3(px, top + 0.069, z), v3(px, top + 0.36, z), 0.09, 0.07, 10);
        k.cone("chimney_pots", "terracotta", v3(px, top + 0.33, z), v3(px, top + 0.39, z), 0.092, 0.092, 10);
        k.rod("soot", "#141312 rough=1", v3(px, top + 0.38, z), v3(px, top + 0.393, z), 0.055, 10);
    }
}

/// A mast with a row of cross bars.
fn aerial(k: &mut Kit, at: V3) {
    let top = at + v3(0.0, 1.35, 0.0);
    k.rod("aerial", "iron", at, top, 0.018, 8);
    let boom = top - v3(0.0, 0.08, 0.0);
    k.rod("aerial", "iron", boom - v3(0.0, 0.0, 0.42), boom + v3(0.0, 0.0, 0.42), 0.012, 6);
    for i in 0..6 {
        let z = -0.36 + 0.14 * i as f32;
        let half = 0.24 - 0.02 * i as f32;
        k.rod("aerial", "iron", boom + v3(-half, 0.0, z), boom + v3(half, 0.0, z), 0.007, 6);
    }
}

fn dish(k: &mut Kit, spec: &Spec) {
    let f = spec.face(2);
    let (u, y) = (spec.d / 2.0 - 0.6, spec.eaves() - 0.85);
    f.rod(k, "iron", "iron", [u, y - 0.2, 0.0], [u, y - 0.2, 0.22], 0.02, 8);
    f.rod(k, "iron", "iron", [u, y - 0.21, 0.22], [u, y, 0.22], 0.02, 8);
    k.cone("dish", "#d9dbdc rough=0.4", f.p(u, y, 0.24), f.p(u, y + 0.03, 0.33), 0.07, 0.3, 18);
    f.rod(k, "iron", "iron", [u, y - 0.24, 0.3], [u, y + 0.03, 0.56], 0.008, 6);
    k.blob("iron", "iron", f.p(u, y + 0.035, 0.57), 0.035);
}

/// Vent pipe, skylight and the odd loose thing on the back slope and the front.
fn on_slopes(k: &mut Kit, spec: &Spec) {
    let (w, d) = (spec.w / 2.0, spec.d / 2.0);
    let (x, z) = (-w * 0.45, -d * 0.5);
    let y = height(spec, x, z);
    k.rod("vents", "#7d8488 metal=0.7 rough=0.5", v3(x, y - 0.1, z), v3(x, y + 0.5, z), 0.065, 10);
    k.cone("vents", "#7d8488 metal=0.7 rough=0.5", v3(x, y + 0.5, z), v3(x, y + 0.6, z), 0.13, 0.02, 12);
    let front = slope(spec, 0);
    let back = slope(spec, 1);
    for (sl, u) in [(back, -w * 0.15), (front, w * 0.3)] {
        let s = (OVER + d * 0.38) / sl.cos;
        sl.slab(
            k,
            "skylight_frame",
            "#3b4248 metal=0.6 rough=0.5",
            (u - 0.4, u + 0.4),
            (s, s + 0.85),
            (0.02, 0.02),
            (0.085, 0.085),
        );
        sl.slab(
            k,
            "skylight",
            "#1b2733 rough=0.08",
            (u - 0.33, u + 0.33),
            (s + 0.07, s + 0.78),
            (0.07, 0.07),
            (0.092, 0.092),
        );
        sl.slab(
            k,
            "skylight_frame",
            "#3b4248 metal=0.6 rough=0.5",
            (u - 0.012, u + 0.012),
            (s + 0.065, s + 0.785),
            (0.08, 0.08),
            (0.098, 0.098),
        );
    }
    // snow hooks
    for i in 0..((2.0 * w / 0.7) as usize) {
        let u = -w + 0.35 + i as f32 * 0.7;
        let p = front.at(u, OVER / front.cos + 0.25, 0.03);
        k.rod("iron", "iron", p, p + v3(0.0, 0.09, 0.0), 0.012, 5);
    }
}

fn unit(k: &mut Kit, x: f32, z: f32, y: f32) {
    let body = "#c9ccce rough=0.55";
    for dx in [-0.3, 0.3] {
        k.cube("feet", "iron", v3(x + dx - 0.04, y, z - 0.25), v3(x + dx + 0.04, y + 0.08, z + 0.25));
    }
    k.cube("plant", body, v3(x - 0.42, y + 0.079, z - 0.3), v3(x + 0.42, y + 0.68, z + 0.3));
    k.rod("fan", "#1c1e20 rough=0.7", v3(x - 0.1, y + 0.38, z + 0.29), v3(x - 0.1, y + 0.38, z + 0.305), 0.23, 16);
    for i in 0..7 {
        let h = y + 0.19 + i as f32 * 0.063;
        k.cube("grille", body, v3(x - 0.34, h, z + 0.306), v3(x + 0.14, h + 0.012, z + 0.316));
    }
    k.rod("pipes", "#8c9499 metal=0.8 rough=0.45", v3(x + 0.41, y + 0.3, z), v3(x + 0.75, y + 0.3, z), 0.035, 8);
    k.rod("pipes", "#8c9499 metal=0.8 rough=0.45", v3(x + 0.74, y + 0.31, z), v3(x + 0.74, y, z), 0.035, 8);
}

fn flat(k: &mut Kit, spec: &Spec) {
    let (w, d) = (spec.w / 2.0, spec.d / 2.0);
    let e = spec.eaves();
    let y = e + 0.1;
    k.cube("roof_deck", "#55534f rough=1", v3(-w + WALL, e, -d + WALL), v3(w - WALL, y, d - WALL));
    let high = e + 0.62;
    for side in 0..4 {
        let f = spec.face(side);
        let half = if side < 2 { w } else { d - WALL };
        f.cube(k, "walls", &spec.wall, (-half, half), (e, high), (-WALL, 0.0));
        let half = if side < 2 { w + 0.06 } else { d - WALL - 0.06 };
        f.cube(k, "coping", "concrete", (-half, half), (high, high + 0.08), (-WALL - 0.06, 0.06));
    }
    unit(k, -w * 0.45, -d * 0.4, y);
    if w > 3.5 {
        unit(k, w * 0.2, -d * 0.35, y);
    }
    // a hatch, two vents, a tank and a cable run
    k.cube(
        "hatch",
        "#59636b metal=0.6 rough=0.5",
        v3(w * 0.35, y, d * 0.1),
        v3(w * 0.35 + 0.9, y + 0.35, d * 0.1 + 0.9),
    );
    k.cube(
        "hatch_lid",
        "#7b848b metal=0.6 rough=0.4",
        v3(w * 0.35 - 0.05, y + 0.35, d * 0.1 - 0.05),
        v3(w * 0.35 + 0.95, y + 0.42, d * 0.1 + 0.95),
    );
    for x in [-w * 0.1, w * 0.02] {
        k.rod("vents", "#7d8488 metal=0.7 rough=0.5", v3(x, y, d * 0.2), v3(x, y + 0.55, d * 0.2), 0.07, 10);
        k.cone(
            "vents",
            "#7d8488 metal=0.7 rough=0.5",
            v3(x, y + 0.55, d * 0.2),
            v3(x, y + 0.66, d * 0.2),
            0.14,
            0.02,
            12,
        );
    }
    k.cube(
        "duct",
        "#aab0b4 metal=0.7 rough=0.5",
        v3(-w * 0.7, y + 0.1, d * 0.15),
        v3(-w * 0.7 + 0.35, y + 0.4, d * 0.6),
    );
    aerial(k, v3(-w + 0.6, y, -d + 0.6));
    // downpipes from the parapet
    let zinc = "#8c9499 metal=0.8 rough=0.45";
    for (side, u) in [(0, -w + 0.2), (1, w - 0.2)] {
        let f = spec.face(side);
        f.rod(k, "downpipes", zinc, [u, e - 0.36, 0.21], [u, 0.25, 0.085], 0.045, 10);
        k.cone("downpipes", zinc, f.p(u, e - 0.4, 0.21), f.p(u, e - 0.14, 0.21), 0.05, 0.11, 10);
        f.rod(k, "downpipes", zinc, [u, 0.26, 0.085], [u, 0.08, 0.24], 0.045, 10);
    }
    if spec.style == super::Style::Shop {
        let f = spec.face(0);
        let half = (w - 0.4).min(1.9);
        f.cube(k, "sign", "#24343c rough=0.5", (-half, half), (e + 0.1, e + 0.56), (-0.005, 0.07));
        letters(
            k,
            &f,
            ["BAKERY", "BOOKS", "CAFE", "MARKET", "FLOWERS", "PHARMACY", "TOYS", "BIKES"][spec.seed as usize % 8],
            0.0,
            e + 0.19,
            0.28,
            0.072,
        );
    }
}

pub(super) fn build(k: &mut Kit, spec: &Spec) {
    let (w, d) = (spec.w / 2.0, spec.d / 2.0);
    match spec.top {
        Top::Flat => return flat(k, spec),
        Top::Hip if spec.w > spec.d + 0.4 => hip(k, spec),
        _ => gable(k, spec),
    }
    let left = k.rand(3, 71) < 0.5;
    let x = if left { -w * 0.55 } else { w * 0.55 };
    chimney(k, spec, x.clamp(-w + 0.8, w - 0.8), -d * 0.22, 2);
    if spec.w > 9.0 {
        chimney(k, spec, -x * 0.9, -d * 0.3, 1);
    }
    on_slopes(k, spec);
    let ax = -x * 0.35;
    aerial(k, v3(ax, height(spec, ax, -0.12) - 0.03, -0.12));
    dish(k, spec);
}
