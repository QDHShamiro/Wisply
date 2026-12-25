//! What the bare skin shows: tone and blood under it, lips, brows, lid lines, nails, age,
//! stubble and, when a photo is given, the face of that photo. All of it is a function of the 3D
//! position around a few landmarks, so body and face textures meet without a seam.

use super::bake::{Look, Paint, noise, own};
use super::face::{FacePhoto, ell, lookup};
use super::locks::{Skull, recede};
use crate::math::{V3, clamp01, v3};

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// Landmarks of a built person in node space. Index 0 = the person's left (`+side`).
#[derive(Clone)]
pub(super) struct Marks {
    pub side: V3,
    pub fwd: V3,
    pub eye: [V3; 2],
    /// radius of the eyeball
    pub eye_r: f32,
    /// middle of the line between the lips
    pub mouth: V3,
    /// half width of the mouth and the heights of the two lips
    pub lips: (f32, f32, f32),
    pub nose: V3,
    pub ears: [V3; 2],
    pub hands: [V3; 2],
    pub knees: [V3; 2],
    pub elbows: [V3; 2],
    /// middle and dorsal direction of every finger nail
    pub nails: Vec<(V3, V3)>,
    /// back of the hand direction per side
    pub dorsal: [V3; 2],
    /// lid margins per eye: upper and lower edge, from the inner to the outer corner
    pub lids: [[Vec<V3>; 2]; 2],
}

impl Marks {
    pub fn shift(&mut self, d: V3) {
        let all = self
            .eye
            .iter_mut()
            .chain(self.ears.iter_mut())
            .chain(self.hands.iter_mut())
            .chain(self.knees.iter_mut())
            .chain(self.elbows.iter_mut())
            .chain([&mut self.mouth, &mut self.nose])
            .chain(self.nails.iter_mut().map(|n| &mut n.0))
            .chain(self.lids.iter_mut().flatten().flatten());
        for p in all {
            *p += d;
        }
    }
    pub fn mid_eyes(&self) -> V3 {
        (self.eye[0] + self.eye[1]) * 0.5
    }
    /// Face-plane coordinates of a point: x in eye distances to the image right, y in
    /// eye-to-mouth distances downwards, and the depth in front of the eyes (metres).
    pub fn plane(&self, p: V3) -> (f32, f32, f32) {
        let mid = self.mid_eyes();
        let ipd = (self.eye[0] - self.eye[1]).len().max(0.01);
        let em = (mid.y - self.mouth.y).max(0.02);
        let d = p - mid;
        (d.dot(self.side) / ipd, -d.y / em, d.dot(self.fwd))
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = clamp01(t);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp01((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

fn bump(x: f32, w: f32) -> f32 {
    crate::math::exp_neg(-(x / w) * (x / w))
}

fn lum(c: [f32; 3]) -> f32 {
    0.3 * c[0] + 0.59 * c[1] + 0.11 * c[2]
}

fn seg_dist(p: (f32, f32), a: (f32, f32), b: (f32, f32)) -> f32 {
    let (dx, dy) = (b.0 - a.0, b.1 - a.1);
    let t = clamp01(((p.0 - a.0) * dx + (p.1 - a.1) * dy) / (dx * dx + dy * dy).max(1e-12));
    ((p.0 - a.0 - dx * t).powi(2) + (p.1 - a.1 - dy * t).powi(2)).sqrt()
}

fn line_dist(p: V3, pts: &[V3]) -> f32 {
    pts.windows(2).fold(1.0, |best, w| {
        let d = w[1] - w[0];
        let t = clamp01((p - w[0]).dot(d) / d.dot(d).max(1e-12));
        best.min((p - (w[0] + d * t)).len())
    })
}

fn deepen(c: [f32; 3]) -> [f32; 3] {
    [c[0] * 0.95, c[1] * 0.86, c[2] * 0.81]
}

/// The photo laid over the face: a `face::texture` of it, balanced to the skin colour.
pub(super) struct Shot {
    pub size: usize,
    pub px: Vec<u8>,
}

/// Median tone of the middle of the face in a photo (cheeks, nose, forehead).
pub(super) fn photo_tone(ph: &FacePhoto) -> [f32; 3] {
    let mut ch: [Vec<f32>; 3] = [Vec::new(), Vec::new(), Vec::new()];
    for j in 0..48 {
        for i in 0..48 {
            let (x, y) = (-0.8 + 1.6 * i as f32 / 47.0, -0.5 + 1.6 * j as f32 / 47.0);
            if ell(x, y) < 0.65 {
                let c = ph.sample(ph.at(x, y));
                for k in 0..3 {
                    ch[k].push(c[k]);
                }
            }
        }
    }
    ch.map(|mut v| {
        v.sort_by(f32::total_cmp);
        v.get(v.len() / 2).copied().unwrap_or(0.5)
    })
}

pub(super) struct Flesh<'a> {
    pub marks: &'a Marks,
    /// base skin colour, sRGB
    pub base: [f32; 3],
    pub male: f32,
    pub age: f32,
    pub hair: [f32; 3],
    /// colour and kind of a beard (`stubble`, `short`, `full`)
    pub beard: Option<([f32; 3], &'a str)>,
    pub shot: Option<Shot>,
    /// the head the hair grows on; the skin under hair is darker
    pub scalp: Option<&'a Skull>,
}

/// What the landmarks say about one point.
struct Spot {
    /// metres to the side, above the eyes and in front of them
    x: f32,
    y: f32,
    z: f32,
    lip: f32,
    /// the dark line between the lips
    slit: f32,
    nail: f32,
    /// facing forwards and on the front of the head
    front: bool,
}

impl Flesh<'_> {
    fn spot(&self, p: V3, n: V3) -> Spot {
        let m = self.marks;
        let d = p - m.mid_eyes();
        let (x, y, z) = (d.dot(m.side), d.y, d.dot(m.fwd));
        let front = z > -0.05 && y < 0.09 && y > -0.14 && n.dot(m.fwd) > -0.2;
        let (w, hu, hl) = m.lips;
        let q = p - m.mouth;
        let (mx, my) = (q.dot(m.side), q.y);
        let mut lip = 0.0;
        let mut slit = 0.0;
        if front && q.dot(m.fwd) > -0.025 && mx.abs() < w * 1.15 && my.abs() < 0.03 {
            let u = clamp01(1.0 - (mx / w).powi(2));
            // the upper lip dips in the middle, the lower one is one soft bow
            let top = hu * u.powf(0.8) * (1.0 - 0.28 * bump(mx, w * 0.2)) + 0.0006;
            let low = -hl * u.powf(0.6) - 0.0006;
            lip = smooth(-0.0012, 0.0008, my - low) * smooth(-0.0012, 0.0008, top - my);
            slit = bump(my, 0.0009) * smooth(0.0, 0.15, u);
        }
        let mut nail: f32 = 0.0;
        for &(c, up) in &m.nails {
            let r = p - c;
            let l = r.len();
            if l < 0.012 && n.dot(up) > 0.35 {
                nail = nail.max(smooth(0.0068, 0.0052, l));
            }
        }
        Spot { x, y, z, lip, slit, nail, front }
    }

    /// Hairs of the brows: coverage 0..1.
    fn brow(&self, s: &Spot) -> f32 {
        if !s.front {
            return 0.0;
        }
        let m = self.marks;
        let xc = (m.eye[0] - m.eye[1]).len() * 0.5;
        let (inner, outer) = (xc - 0.020, xc + 0.025);
        let t = (s.x.abs() - inner) / (outer - inner);
        if !(-0.1..=1.1).contains(&t) {
            return 0.0;
        }
        // a man's brows sit lower, run flatter and are thicker
        let bow = 0.0058 * (1.0 - 0.5 * self.male) * (1.0 - (1.7 * t - 1.05).powi(2)).max(0.0);
        let arc = 0.0165 - 0.0015 * self.male + bow - 0.003 * clamp01(t - 0.75) * 4.0;
        let thick = (0.0026 + 0.0024 * self.male) * (1.0 - 0.45 * clamp01(t));
        let cover = smooth(thick, thick * 0.35, (s.y - arc).abs()) * smooth(-0.1, 0.12, t) * smooth(1.1, 0.85, t);
        if cover <= 0.0 {
            return 0.0;
        }
        // single hairs, slanting up and outwards
        let (u, v) = (s.x.abs() * 0.8 + s.y * 0.6, s.y * 0.8 - s.x.abs() * 0.6);
        let strand = noise(v3(u * 0.22, v, 0.0), 0.0007, 41);
        cover * clamp01(0.72 + 0.6 * strand)
    }

    /// Wrinkle grooves of an older face, 0..1.
    fn wrinkles(&self, p: V3, s: &Spot) -> f32 {
        let a = clamp01((self.age - 38.0) / 38.0);
        if a <= 0.0 || !s.front {
            return 0.0;
        }
        let m = self.marks;
        let mut g: f32 = 0.0;
        let wave = noise(p, 0.02, 51) * 0.0022;
        for k in 0..3 {
            let y = 0.034 + 0.0095 * k as f32 + wave;
            g = g.max(bump(s.y - y, 0.0011) * smooth(0.05, 0.028, s.x.abs()));
        }
        // from the nose past the corners of the mouth
        let (mx, my) = (m.mouth.y - m.mid_eyes().y, m.lips.0);
        let pt = (s.x.abs(), s.y);
        let nose_y = m.nose.y - m.mid_eyes().y;
        g = g.max(bump(seg_dist(pt, (0.018, nose_y), (my + 0.007, mx - 0.006)), 0.0017));
        // from the mouth corners down
        g = g.max(0.7 * bump(seg_dist(pt, (my + 0.002, mx - 0.002), (my + 0.006, mx - 0.022)), 0.0015));
        // crow's feet
        let xo = (m.eye[0] - m.eye[1]).len() * 0.5 + m.eye_r * 1.25;
        for slope in [-0.45f32, 0.0, 0.5] {
            g = g.max(0.8 * bump(seg_dist(pt, (xo, 0.0), (xo + 0.016, 0.016 * slope)), 0.0009));
        }
        // under the eyes
        let bag = -0.014 - 0.002 * clamp01(1.0 - ((s.x.abs() - xo + 0.018) / 0.018).powi(2));
        g = g.max(0.8 * bump(s.y - bag, 0.0012) * smooth(0.02, 0.008, (s.x.abs() - (xo - 0.018)).abs()));
        g * a * smooth(-0.04, 0.0, s.z)
    }

    fn tone(&self, p: V3, n: V3, s: &Spot) -> [f32; 3] {
        let m = self.marks;
        let light = lum(self.base);
        // the studio light bleaches skin: paint it a little deeper and warmer
        let mut c = deepen(self.base);
        // blood under thin skin
        let red = [clamp01(c[0] * 1.02 + 0.04), c[1] * 0.80, c[2] * 0.80];
        let mut flush: f32 = 0.0;
        for lr in 0..2 {
            let cheek = m.eye[lr] - UP * 0.037 + m.side * if lr == 0 { 0.012 } else { -0.012 };
            flush = flush.max(0.5 * bump((p - cheek).len(), 0.024));
            flush = flush.max(0.65 * bump((p - m.ears[lr]).len(), 0.032));
            flush = flush.max(0.22 * bump((p - m.knees[lr]).len(), 0.04));
            flush = flush.max(0.22 * bump((p - m.elbows[lr]).len(), 0.035));
            flush = flush.max(0.16 * bump((p - m.hands[lr]).len(), 0.07));
        }
        flush = flush.max(0.55 * bump((p - m.nose).len(), 0.015));
        c = mix(c, red, flush * (0.5 + 0.5 * light));
        // nothing is one flat colour
        let blotch = noise(p, 0.016, 61) * 0.6 + noise(p, 0.005, 62) * 0.4;
        let fine = noise(p, 0.0018, 63);
        c = [
            c[0] * (1.0 + blotch * 0.028 + fine * 0.02),
            c[1] * (1.0 + blotch * 0.036 + fine * 0.02),
            c[2] * (1.0 + blotch * 0.03 + fine * 0.02),
        ];
        // palms are lighter than the backs of the hands, the more the darker the skin
        for lr in 0..2 {
            if (p - m.hands[lr]).len() < 0.11 && n.dot(m.dorsal[lr]) < -0.2 {
                let k = clamp01((0.62 - light) * 1.3) * smooth(-0.2, -0.6, n.dot(m.dorsal[lr]));
                c = mix(c, [0.78, 0.57, 0.49], k * 0.6);
            }
        }
        // age spots
        if self.age > 60.0 {
            let spot = smooth(0.55, 0.75, noise(p, 0.006, 64)) * clamp01((self.age - 60.0) / 25.0);
            c = mix(c, [c[0] * 0.72, c[1] * 0.62, c[2] * 0.56], spot * 0.6);
        }
        if s.nail > 0.0 {
            c = mix(c, mix(self.base, [0.82, 0.55, 0.55], 0.42), s.nail);
        }
        c
    }

    /// Beard shadow and stubble, 0..1 coverage over the skin.
    fn stubble(&self, p: V3, s: &Spot) -> Option<([f32; 3], f32)> {
        if !s.front {
            return None;
        }
        let (col, shade, dots) = match self.beard {
            Some((col, "stubble")) => (col, 0.3, 0.3),
            Some((col, _)) => (col, 0.5, 0.9),
            // a grown man shaves and still shows it
            None if self.male > 0.6 && self.age > 19.0 => (self.hair, 0.09 * self.male, 0.0),
            None => return None,
        };
        let m = self.marks;
        let mouth_y = m.mouth.y - m.mid_eyes().y;
        let x = s.x.abs();
        // sideburns at the ears, down to the mouth corners, a moustache over the lip
        let top = (-0.06 + 1.5 * (x - 0.03)).clamp(mouth_y + 0.017, 0.0);
        // the upper edge fades out over the cheek
        let inside = smooth(-0.022, 0.01, top - s.y)
            * smooth(-0.012, 0.01, s.y - (mouth_y - 0.075))
            * smooth(-0.055, -0.03, s.z)
            * (1.0 - s.lip);
        let dot = speck(p);
        Some((col, inside * (shade + dots * dot * 0.55)))
    }
}

/// Short separate hairs: a dot at a scattered point in most cells of about a millimetre, each of
/// its own size. Thresholded noise, or dots as evenly spaced as their cells, join up into lines.
fn speck(p: V3) -> f32 {
    const CELL: f32 = 0.0012;
    let q = p * (1.0 / CELL);
    let base = [q.x, q.y, q.z].map(|x| {
        let (x, whole) = (x - 0.5, (x - 0.5) as i32);
        whole - i32::from(x < whole as f32)
    });
    (0..8).fold(0.0f32, |most, n| {
        let at = [base[0] + (n & 1), base[1] + ((n >> 1) & 1), base[2] + (n >> 2)];
        if own(at, 75) < -0.35 {
            return most;
        }
        let c = v3(at[0] as f32, at[1] as f32, at[2] as f32);
        let off = v3(own(at, 71), own(at, 72), own(at, 73)) * 0.5;
        let size = 0.38 + 0.16 * own(at, 74);
        let far = (q - c - v3(0.5, 0.5, 0.5) - off).len();
        most.max(smooth(size, size * 0.4, far))
    })
}

/// What the relief and the colour of a point both need.
struct Shared {
    s: Spot,
    brow: f32,
    wrinkles: f32,
}

impl Flesh<'_> {
    fn shared(&self, p: V3, n: V3) -> Shared {
        let s = self.spot(p, n);
        Shared { brow: self.brow(&s), wrinkles: self.wrinkles(p, &s), s }
    }

    fn relief(&self, p: V3, Shared { s, brow, wrinkles }: &Shared) -> f32 {
        // pores
        let mut h = noise(p, 0.0022, 81) * 0.00007 + noise(p, 0.008, 82) * 0.00012;
        h -= wrinkles * 0.0008;
        // the lips are lined across and part in the middle
        if s.lip > 0.0 || s.slit > 0.0 {
            let across = noise(v3((p - self.marks.mouth).dot(self.marks.side) * 1.0, p.y * 0.2, 0.0), 0.0012, 83);
            h += s.lip * (0.0007 + across * 0.00012) - s.slit * 0.0004;
        }
        h += s.nail * 0.0005;
        h += brow * 0.0004;
        // the fold of the upper lid
        if s.front {
            for e in &self.marks.eye {
                let d = p - *e;
                let dx = d.dot(self.marks.side);
                let fold = self.marks.eye_r * 0.86 - 0.0042 * (dx / self.marks.eye_r).powi(2);
                h -= bump(d.y - fold, 0.0011) * smooth(1.45, 0.9, (dx / self.marks.eye_r).abs()) * 0.0007;
            }
        }
        h
    }

    fn colour(&self, p: V3, n: V3, &Shared { ref s, brow, wrinkles: w }: &Shared) -> Look {
        let light = lum(self.base);
        let mut c = self.tone(p, n, s);
        let mut rough = 0.52 - 0.08 * bump((p - self.marks.nose).len(), 0.02) - 0.14 * s.nail;
        let mut ao = 1.0;
        if let Some((col, k)) = self.stubble(p, s) {
            c = mix(c, col, k);
            rough += 0.2 * k;
        }
        // lips: redder and darker than the skin around them
        if s.lip > 0.0 {
            let rose = [0.72 * (0.4 + 0.75 * light), 0.42 * (0.45 + 0.7 * light), 0.42 * (0.45 + 0.7 * light)];
            let amount = s.lip * (0.6 - 0.28 * self.male);
            c = mix(c, rose, amount);
            // the upper lip turns away from the light
            if (p - self.marks.mouth).y > 0.0 {
                c = c.map(|v| v * (1.0 - 0.04 * s.lip));
            }
            rough -= 0.18 * s.lip;
        }
        // where the lips meet: a soft shade, not a drawn line
        c = mix(c, [c[0] * 0.75, c[1] * 0.6, c[2] * 0.6], s.slit * 0.6);
        ao *= 1.0 - 0.15 * s.slit;
        // grey brows in full grey would not show on the skin at all
        let dim = 0.85 - 0.3 * smooth(0.35, 0.7, lum(self.hair));
        c = mix(c, self.hair.map(|v| v * dim), brow * 0.92);
        c = c.map(|v| v * (1.0 - 0.13 * w));
        if s.front {
            let m = self.marks;
            for (lr, lid) in m.lids.iter().enumerate() {
                if (p - m.eye[lr]).len() > m.eye_r * 2.6 {
                    continue;
                }
                // the lash line along the lids, soft shadow of the socket above
                let up = line_dist(p, &lid[0]);
                let low = line_dist(p, &lid[1]);
                let strong = 0.75 - 0.2 * self.male;
                c = mix(c, self.hair.map(|v| v * 0.4), bump(up, 0.0013) * strong + bump(low, 0.0008) * strong * 0.45);
                let socket = bump((p - (m.eye[lr] + UP * 0.009)).len(), 0.011);
                c = c.map(|v| v * (1.0 - 0.07 * socket));
                ao *= 1.0 - 0.12 * socket;
            }
        }
        if let Some(shot) = &self.shot {
            let (x, y, z) = self.marks.plane(p);
            let facing = smooth(0.2, 0.6, n.dot(self.marks.fwd));
            let w = (1.0 - smooth(0.74, 1.02, ell(x, y))) * facing * smooth(-0.045, -0.02, z) * (1.0 - s.nail);
            if w > 0.0 {
                // the photo is deepened like the skin around it, and the painted lips stay half:
                // without both a face from a photo is chalk white
                c = mix(c, deepen(lookup(&shot.px, shot.size, x, y)), w * (1.0 - 0.55 * s.lip));
                rough = rough + (0.55 - rough) * w * 0.5;
            }
        }
        // under the hair the skin reads as roots: no bare head between the clumps
        if let Some(sk) = self.scalp {
            // short hairs stand ever thinner in front of the edge of the cap, so that hair does not
            // end at a line
            let thin = sk.thinning(p);
            let h = sk.hairline(p, recede(self.male, self.age), -0.003 - thin, 0.001);
            let mut roots = smooth(-0.003 - thin, 0.001, h) * (1.0 - s.lip);
            if roots > 0.0 && roots < 1.0 {
                let short = noise(v3(p.x, p.y * 0.22, p.z), 0.0011, 73);
                roots = clamp01(roots * roots.sqrt() * (1.0 + short) + 0.35 * short * roots * (1.0 - roots));
            }
            if roots > 0.0 {
                let grain = 0.88 + 0.12 * noise(p, 0.0012, 72);
                c = mix(c, self.hair.map(|v| v * 0.8 * grain), roots * 0.9);
                rough += 0.18 * roots;
            }
        }
        // behind the lips it is dark
        let q = p - self.marks.mouth;
        // (the fold under the lower lip is as deep but faces forwards)
        let inward = n.dot(self.marks.fwd) < 0.35;
        // (only as deep as a mouth: without the far limit the nape gets the same dark patch)
        let depth = q.dot(self.marks.fwd);
        if inward
            && (-0.05..-0.012).contains(&depth)
            && q.y.abs() < 0.009
            && q.dot(self.marks.side).abs() < self.marks.lips.0 * 0.85
        {
            c = c.map(|v| v * 0.3);
            ao = 0.45;
        }
        Look { color: c.map(clamp01), rough, ao }
    }
}

impl Paint for Flesh<'_> {
    fn height(&self, p: V3, n: V3) -> f32 {
        self.relief(p, &self.shared(p, n))
    }

    fn look(&self, p: V3, n: V3) -> Look {
        self.colour(p, n, &self.shared(p, n))
    }

    fn both(&self, p: V3, n: V3) -> (f32, Look) {
        let s = self.shared(p, n);
        (self.relief(p, &s), self.colour(p, n, &s))
    }
}

// ---------------------------------------------------------------- eyes

/// White, iris with its fibres and dark rim, pupil and the glint of the cornea.
pub(super) struct Eyes<'a> {
    pub marks: &'a Marks,
    pub iris: [f32; 3],
}

/// iris and pupil radius as angles seen from the middle of the eyeball
const IRIS: f32 = 0.47;
const PUPIL: f32 = 0.17;

impl Paint for Eyes<'_> {
    fn height(&self, p: V3, n: V3) -> f32 {
        // the cornea is a small dome over the iris
        let _ = n;
        let (_, ang, _) = self.angle(p);
        0.0009 * smooth(IRIS * 1.15, IRIS * 0.3, ang)
    }
    fn look(&self, p: V3, _: V3) -> Look {
        let (d, ang, lr) = self.angle(p);
        let m = self.marks;
        let (x, y) = (d.dot(m.side), d.y);
        // white of the eye: warmer towards the corners, shaded under the upper lid
        let corner = smooth(0.45, 0.95, x.abs());
        let vein = smooth(0.45, 0.8, noise(d * 0.012, 0.0016, 91)) * corner;
        let mut c = mix([0.87, 0.85, 0.83], [0.76, 0.58, 0.55], corner * 0.45 + vein * 0.5);
        if ang < IRIS * 1.04 {
            let around = y.atan2(x);
            let fibre = noise(v3(around.cos() * 9.0, around.sin() * 9.0, ang * 5.0), 1.0, 92 + lr as u32);
            let r = ang / IRIS;
            let mut iris = self.iris.map(|v| v * (0.95 + 0.45 * fibre));
            // a lighter ring around the pupil, a dark one at the rim
            iris = mix(iris, [iris[0] * 1.5 + 0.08, iris[1] * 1.35 + 0.05, iris[2] * 1.1], bump(r - 0.46, 0.14) * 0.6);
            iris = mix(iris, self.iris.map(|v| v * 0.28), smooth(0.74, 0.97, r));
            // light falls through the cornea onto the lower half
            iris = iris.map(|v| v * (1.0 + 0.35 * clamp01(-y * 3.0)));
            c = mix(iris, c, smooth(IRIS * 0.95, IRIS * 1.04, ang));
            c = mix([0.02, 0.015, 0.015], c, smooth(PUPIL * 0.9, PUPIL * 1.12, ang));
        }
        let shade = 1.0 - 0.42 * smooth(0.12, 0.55, y);
        c = c.map(|v| clamp01(v * shade));
        // the glint, on the same side in both eyes
        // (low enough that the upper lid does not cover it)
        let spark = (m.fwd + m.side * -0.2 + UP * 0.07).norm();
        let glint = smooth(0.125, 0.075, d.dot(spark).clamp(-1.0, 1.0).acos());
        c = mix(c, [1.0, 1.0, 1.0], glint);
        Look { color: c, rough: 0.06, ao: clamp01(shade + 0.1) }
    }
}

impl Eyes<'_> {
    /// Direction from the nearer eyeball's middle, its angle from the view direction, the eye.
    fn angle(&self, p: V3) -> (V3, f32, usize) {
        let m = self.marks;
        let lr = usize::from((p - m.eye[1]).len() < (p - m.eye[0]).len());
        let d = (p - m.eye[lr]).norm();
        (d, d.dot(m.fwd).clamp(-1.0, 1.0).acos(), lr)
    }
}
