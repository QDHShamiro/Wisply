//! Expressions: one deformation of the face (jaw, lips, cheeks, lids, brows) with a handful of
//! numbers. A mood bakes it into the mesh; the named shapes become morph targets for animation.

use super::skinpaint::Marks;
use crate::anim::{axis_angle, rotate};
use crate::math::{V3, clamp01, v3};
use crate::mesh::Mesh;

pub const MOODS: &[&str] = &["neutral", "smile", "sad", "angry", "surprised"];
/// morph targets of every person
pub const SHAPES: [&str; 8] = ["smile", "blink", "jawOpen", "vowelA", "vowelE", "vowelI", "vowelO", "vowelU"];

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// Lengths in metres of an adult head, the jaw in degrees.
#[derive(Clone, Copy, Default)]
pub(super) struct Shape {
    jaw: f32,
    /// mouth corners up and outwards (negative = down, inwards)
    up: f32,
    out: f32,
    /// lips pushed forward, lips pressed together
    round: f32,
    press: f32,
    cheek: f32,
    /// inner, middle and outer brow
    brow: [f32; 3],
    /// upper lid opening (negative closes), lower lid rising
    lid: f32,
    squint: f32,
    blink: f32,
}

pub(super) fn mood(name: &str) -> Shape {
    let z = Shape::default();
    match name {
        "smile" => Shape { up: 0.0058, out: 0.0046, cheek: 0.0038, squint: 0.0014, ..z },
        "sad" => Shape { up: -0.0048, out: -0.0005, brow: [0.0055, 0.0012, -0.0015], lid: -0.0012, press: 0.0004, ..z },
        "angry" => {
            Shape { up: -0.0016, press: 0.0012, brow: [-0.0058, -0.0022, 0.0012], lid: -0.0009, squint: 0.0012, ..z }
        }
        "surprised" => {
            Shape { jaw: 9.0, out: -0.0028, round: 0.0016, brow: [0.0065, 0.0075, 0.0052], lid: 0.0018, ..z }
        }
        // at rest: the base head's corners of the mouth hang, which reads as sullen
        "" => Shape { up: 0.0026, out: 0.0010, cheek: 0.0008, ..z },
        _ => z,
    }
}

fn shape(name: &str) -> Shape {
    let z = Shape::default();
    match name {
        "smile" => Shape { jaw: 1.5, ..mood("smile") },
        "blink" => Shape { blink: 1.0, ..z },
        "jawOpen" => Shape { jaw: 15.0, ..z },
        "vowelA" => Shape { jaw: 11.0, out: 0.001, ..z },
        "vowelE" => Shape { jaw: 5.0, out: 0.0036, ..z },
        "vowelI" => Shape { jaw: 3.0, out: 0.0052, up: 0.001, ..z },
        "vowelO" => Shape { jaw: 9.0, out: -0.0055, round: 0.0034, ..z },
        "vowelU" => Shape { jaw: 3.5, out: -0.0075, round: 0.0055, ..z },
        _ => z,
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Flesh,
    /// lower teeth and tongue ride on the jaw
    Jaw,
    Still,
}

fn kind(what: &str) -> Option<Kind> {
    match what {
        "skin" | "face" | "head" | "beard" | "lash" => Some(Kind::Flesh),
        "teeth_low" | "tongue" => Some(Kind::Jaw),
        "teeth" | "eye" => Some(Kind::Still),
        _ => None,
    }
}

/// What the deformation needs to know about the head.
pub(super) struct Head<'a> {
    pub marks: &'a Marks,
    /// points of the two lips: they part exactly between them
    pub upper: &'a [V3],
    pub lower: &'a [V3],
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = clamp01((x - a) / (b - a));
    t * t * (3.0 - 2.0 * t)
}

fn bump(d: f32, w: f32) -> f32 {
    (-(d / w) * (d / w)).exp()
}

impl Head<'_> {
    fn k(&self) -> f32 {
        ((self.marks.eye[0] - self.marks.eye[1]).len() / 0.062).clamp(0.6, 1.3)
    }

    /// How much a point follows the lower jaw.
    fn jaw_weight(&self, p: V3) -> f32 {
        let m = self.marks;
        let k = self.k();
        let d = p - m.mouth;
        let (x, y, z) = (d.dot(m.side).abs(), d.y, d.dot(m.fwd));
        let w = m.lips.0;
        // sharp between the lips, soft across the cheeks
        let near = |set: &[V3]| set.iter().any(|q| (*q - p).len() < 2e-4);
        let sharp = if near(self.lower) {
            1.0
        } else if near(self.upper) {
            0.0
        } else {
            smooth(0.0015, -0.0015, y)
        };
        let soft = smooth(0.016 * k, -0.022 * k, y);
        let side = smooth(0.75 * w, 1.5 * w, x);
        let lip = sharp + (soft - sharp) * side;
        // neither the neck nor the back of the head
        lip * smooth(m.mouth.y - 0.066 * k, m.mouth.y - 0.048 * k, p.y)
            * smooth(-0.075 * k, -0.035 * k, z)
            * smooth(0.075 * k, 0.05 * k, x)
    }

    fn jaw_turn(&self, p: V3, degrees: f32) -> V3 {
        let m = self.marks;
        let ears = (m.ears[0] + m.ears[1]) * 0.5;
        let pivot = if (ears - m.mouth).len() > 0.02 { ears } else { m.mouth - m.fwd * 0.09 };
        rotate(axis_angle(m.side, degrees), p - pivot) + pivot - p
    }

    fn lids(&self, p: V3, s: &Shape) -> V3 {
        let m = self.marks;
        let r = m.eye_r;
        for (lr, eye) in m.eye.iter().enumerate() {
            let rel = p - *eye;
            let (x, y, z) = (rel.dot(m.side), rel.y, rel.dot(m.fwd));
            if rel.len() > r * 2.2 || z <= 0.0 {
                continue;
            }
            // elevation of a lid margin as seen from the middle of the eyeball
            let margin = |i: usize, or: f32| {
                let line = &m.lids[lr][i];
                let q = line.get(line.len() / 2).map(|q| *q - *eye);
                q.map_or(or, |q| q.y.atan2(q.dot(m.fwd)))
            };
            let (up, low) = (margin(0, 0.3), margin(1, -0.35));
            let at = y.atan2(z);
            let across = smooth(1.75 * r, 1.0 * r, x.abs());
            let turn = if at > (up + low) * 0.5 {
                let f = smooth(up + 0.8, up + 0.12, at) * across;
                (up - low).max(0.0) * s.blink * f - s.lid / r * f
            } else {
                let f = smooth(low - 0.65, low - 0.1, at) * across;
                -s.squint / r * f
            };
            if turn != 0.0 {
                return rotate(axis_angle(m.side, turn.to_degrees()), rel) - rel;
            }
        }
        V3::ZERO
    }

    fn delta(&self, p: V3, kind: Kind, s: &Shape) -> V3 {
        let m = self.marks;
        let k = self.k();
        match kind {
            Kind::Still => return V3::ZERO,
            Kind::Jaw => return self.jaw_turn(p, s.jaw),
            Kind::Flesh => {}
        }
        let mut out = V3::ZERO;
        let d = p - m.mouth;
        if d.len() < 0.16 * k {
            if s.jaw != 0.0 {
                out += self.jaw_turn(p, s.jaw * self.jaw_weight(p));
            }
            let (x, y, z) = (d.dot(m.side), d.y, d.dot(m.fwd));
            if z > -0.045 * k {
                let w = m.lips.0;
                for sign in [1.0f32, -1.0] {
                    let corner = m.mouth + m.side * (w * sign) - m.fwd * 0.004;
                    let g = bump((p - corner).len(), 0.015 * k);
                    out += (UP * s.up + m.side * (s.out * sign) - m.fwd * (s.out.max(0.0) * 0.45)) * (g * k);
                }
                let lip = bump(x, 1.25 * w) * bump(y, 0.014 * k) * smooth(-0.04 * k, -0.02 * k, z);
                out += m.fwd * (s.round * lip * k);
                out += UP * (-y.signum() * s.press * lip * k);
            }
        }
        for (lr, eye) in m.eye.iter().enumerate() {
            let sign = if lr == 0 { 1.0 } else { -1.0 };
            let cheek = *eye - UP * (0.036 * k) + m.side * (0.012 * k * sign) + m.fwd * (0.008 * k);
            out += (UP + m.fwd * 0.5) * (s.cheek * k * bump((p - cheek).len(), 0.017 * k));
            for (i, off) in [-0.016f32, 0.0, 0.021].into_iter().enumerate() {
                let at = *eye + UP * (0.019 * k) + m.side * (off * k * sign) + m.fwd * (0.014 * k);
                let g = bump((p - at).len(), 0.0115 * k);
                out += UP * (s.brow[i] * k * g);
                // a frown also draws the brows together
                if i == 0 {
                    out += m.side * (s.brow[0].min(0.0) * 0.5 * sign * k * g);
                }
            }
        }
        out + self.lids(p, s)
    }
}

/// The base body rests with its lips a little apart, and teeth glint through the gap: turns
/// the lower jaw shut and returns the lip points moved along, so every shape and mood starts
/// from a closed mouth.
pub(super) fn close(head: &Head, parts: &mut [(&'static str, &mut Mesh)]) -> (Vec<V3>, Vec<V3>) {
    let m = head.marks;
    let front = |set: &[V3]| -> Vec<f32> {
        let near_middle = |p: &&V3| {
            let d = **p - m.mouth;
            d.dot(m.side).abs() < 0.35 * m.lips.0 && d.dot(m.fwd) > -0.012
        };
        set.iter().filter(near_middle).map(|p| p.y).collect()
    };
    let top = front(head.upper).into_iter().fold(f32::MAX, f32::min);
    let bottom = front(head.lower).into_iter().fold(f32::MIN, f32::max);
    if top == f32::MAX || bottom == f32::MIN || top <= bottom {
        return (head.upper.to_vec(), head.lower.to_vec());
    }
    let ears = (m.ears[0] + m.ears[1]) * 0.5;
    let reach = (m.mouth - ears).dot(m.fwd).max(0.05);
    // a hair more than the gap: lips that only just touch still show a line of light
    let degrees = -(((top - bottom).min(0.005) + 0.0003) / reach).to_degrees();
    let k = head.k();
    let shut = |p: V3| {
        if (p - m.mouth).len() < 0.16 * k { p + head.jaw_turn(p, degrees * head.jaw_weight(p)) } else { p }
    };
    for (what, mesh) in parts.iter_mut() {
        match kind(what) {
            Some(Kind::Flesh) => mesh.pos.iter_mut().for_each(|p| *p = shut(*p)),
            Some(Kind::Jaw) => mesh.pos.iter_mut().for_each(|p| *p += head.jaw_turn(*p, degrees)),
            _ => {}
        }
    }
    (head.upper.iter().map(|&p| shut(p)).collect(), head.lower.iter().map(|&p| shut(p)).collect())
}

/// Bake a mood into the face.
pub(super) fn apply(head: &Head, s: &Shape, parts: &mut [(&'static str, &mut Mesh)]) {
    for (what, m) in parts.iter_mut() {
        let Some(kind) = kind(what) else { continue };
        for p in m.pos.iter_mut() {
            *p += head.delta(*p, kind, s);
        }
    }
}

/// Offsets of every shape for one mesh, or None when it is not part of the head.
pub(super) fn deltas(head: &Head, what: &str, m: &Mesh) -> Option<Vec<Vec<V3>>> {
    let kind = kind(what)?;
    Some(SHAPES.iter().map(|n| m.pos.iter().map(|&p| head.delta(p, kind, &shape(n))).collect()).collect())
}

/// Two arcs of teeth and a tongue behind the lips: (upper teeth, lower teeth, tongue).
pub(super) fn mouth_parts(m: &Marks) -> [Mesh; 3] {
    let k = ((m.eye[0] - m.eye[1]).len() / 0.062).clamp(0.6, 1.3);
    let radius = 0.021 * k;
    let arc = |a: f32| m.mouth - m.fwd * (0.0145 * k + radius * (1.0 - a.cos())) + m.side * (radius * a.sin());
    let mut teeth = [Mesh::default(), Mesh::default()];
    for (j, out) in teeth.iter_mut().enumerate() {
        let dir = if j == 0 { 1.0 } else { -1.0 };
        for i in 0..10 {
            let a = (i as f32 - 4.5) * 0.245;
            let across = (m.side * a.cos() + m.fwd * -a.sin()) * (0.0024 * k);
            let depth = (m.fwd * a.cos() + m.side * a.sin()) * (0.0014 * k);
            let front = i == 4 || i == 5;
            let tall = if front { 0.0075 } else { 0.0062 } * k;
            // bite edge a little narrower than the gum
            let edge = arc(a) + UP * (0.0003 * dir);
            let gum = edge + UP * (tall * dir);
            block(out, edge, gum, across, depth);
        }
    }
    let [upper, lower] = teeth;
    let mut tongue = Mesh::default();
    let c = m.mouth - m.fwd * (0.031 * k) - UP * (0.0065 * k);
    let (nu, nv) = (10u32, 6u32);
    for j in 0..=nv {
        let th = std::f32::consts::PI * j as f32 / nv as f32;
        for i in 0..=nu {
            let ph = std::f32::consts::TAU * i as f32 / nu as f32;
            let d = v3(th.sin() * ph.cos(), th.cos(), th.sin() * ph.sin());
            let n = (m.side * (d.x / 0.015) + UP * (d.y / 0.0045) + m.fwd * (d.z / 0.018)).norm();
            tongue.pos.push(c + m.side * (d.x * 0.015 * k) + UP * (d.y * 0.0045 * k) + m.fwd * (d.z * 0.018 * k));
            tongue.nrm.push(n);
            tongue.uv.push([0.0, 0.0]);
        }
    }
    for j in 0..nv {
        for i in 0..nu {
            let a = j * (nu + 1) + i;
            let b = a + nu + 1;
            tongue.idx.extend_from_slice(&[a, a + 1, b, a + 1, b + 1, b]);
        }
    }
    [upper, lower, tongue]
}

/// One tooth: a tapered block from the biting edge to the gum.
fn block(out: &mut Mesh, edge: V3, gum: V3, across: V3, depth: V3) {
    let ring = |c: V3, s: f32| {
        [c - across * s + depth * s, c + across * s + depth * s, c + across * s - depth * s, c - across * s - depth * s]
    };
    let low = ring(edge, 0.82);
    let high = ring(gum, 1.0);
    let middle = (edge + gum) * 0.5;
    let mut quad = |q: [V3; 4]| {
        let base = out.pos.len() as u32;
        let mut n = (q[1] - q[0]).cross(q[3] - q[0]).norm();
        let flip = n.dot((q[0] + q[1] + q[2] + q[3]) / 4.0 - middle) < 0.0;
        if flip {
            n = n * -1.0;
        }
        for p in q {
            out.pos.push(p);
            out.nrm.push(n);
            out.uv.push([0.0, 0.0]);
        }
        let t: [u32; 6] = if flip { [0, 2, 1, 0, 3, 2] } else { [0, 1, 2, 0, 2, 3] };
        out.idx.extend(t.iter().map(|i| base + i));
    };
    quad(low);
    for i in 0..4 {
        quad([low[i], low[(i + 1) % 4], high[(i + 1) % 4], high[i]]);
    }
}
