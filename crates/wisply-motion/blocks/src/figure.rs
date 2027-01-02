//! Figures: their boxes, joints and what they hold.

use crate::act::Gait;
use crate::math::*;
use crate::model::Quad;
use crate::skin::{Body, Skin};
use crate::world::Vertex;

pub const SKIN: u32 = 1 << 31;
pub const GLINT: u32 = 1 << 30;
/// How far shining eyes stand out.
const SHINE: f32 = 0.025;
/// Side of what belongs to an eye: it stays bright where skin gets dull.
const EYE: u8 = 13;
/// A pixel of a figure in blocks.
const PX: f32 = 0.9375 / 16.0;

/// Angles in degrees: positive is forward or up, for sides outward.
#[derive(Debug, Clone, Copy, Default)]
pub struct Pose {
    /// Down, to the left, to the side.
    pub head: V3,
    /// Forward, turn, to the side.
    pub body: V3,
    pub arm: [V3; 2],
    pub leg: [V3; 2],
    pub elbow: [f32; 2],
    pub knee: [f32; 2],
    /// The whole figure tips: forward, to the side.
    pub tip: [f32; 2],
    pub lift: f32,
    /// Taller and thinner above 0.
    pub stretch: f32,
    pub mouth: f32,
    /// Rounder below 0, wider above, as a voice shapes it.
    pub lips: f32,
    pub blink: bool,
    /// How far the eyes are closed; below 0 they are wide open.
    pub lid: f32,
    /// Angry above 0, worried below.
    pub brow: f32,
    /// Where the eyes look: side, up, from -1 to 1.
    pub gaze: [f32; 2],
    /// Turns what the right hand holds.
    pub grip: f32,
    /// How far the elytra is open.
    pub spread: f32,
}

impl Pose {
    /// Two legs that carry the body: the foot on the ground stays where it is
    /// while the body moves on, the other one swings past it. `way` is how far
    /// the figure went, in blocks.
    pub fn stride(&mut self, gait: Gait, way: f32, on: f32) {
        use std::f32::consts::TAU;
        let (reach, down, high, lean) = match gait {
            Gait::Run => (44f32, 0.36, 96.0, 15.0),
            Gait::Sneak => (22.0, 0.62, 34.0, 24.0),
            Gait::Back => (22.0, 0.62, 30.0, -4.0),
            _ => (27.0, 0.58, 50.0, 3.5),
        };
        let run = gait == Gait::Run;
        let long = 2.0 * 0.703 * reach.to_radians().sin() / down;
        let turn = way / long * if gait == Gait::Back { -1.0 } else { 1.0 };
        let leg = |u: f32| {
            let u = u.rem_euclid(1.0);
            if u < down {
                let k = u / down;
                let give = (k * std::f32::consts::PI).sin();
                (
                    (reach.to_radians().sin() * (1.0 - 2.0 * k)).asin().to_degrees(),
                    4.0 + give * if run { 26.0 } else { 7.0 },
                )
            } else {
                let k = (u - down) / (1.0 - down);
                let lift = (k.powf(0.72) * std::f32::consts::PI).sin().max(0.0);
                (lerp(-reach, reach, smooth(k)) + lift * if run { 22.0 } else { 9.0 }, 4.0 + lift * high)
            }
        };
        let mut depth = [0.0f32; 2];
        for (i, half) in [0.0, 0.5].into_iter().enumerate() {
            let (thigh, knee) = leg(turn + half);
            self.leg[i] = [lerp(self.leg[i][0], thigh, on), 0.0, self.leg[i][2]];
            self.knee[i] = lerp(self.knee[i], knee, on);
            let shin = (self.leg[i][0] - self.knee[i]).to_radians();
            depth[i] = 6.0 * self.leg[i][0].to_radians().cos() + 6.0 * shin.cos() + 2.0 * shin.sin().abs();
            let other = (turn + half + 0.47).rem_euclid(1.0) * TAU;
            let fore = other.cos();
            let arm = if run { 8.0 + fore * 46.0 } else { 2.0 + fore * 24.0 };
            let bend = if run { 82.0 + fore * 16.0 } else { 15.0 + fore.max(0.0) * 20.0 };
            self.arm[i] = mix(self.arm[i], [arm, if run { 8.0 } else { 2.0 }, 5.0], on);
            self.elbow[i] = lerp(self.elbow[i], bend, on);
        }
        let beat = (turn * TAU).sin();
        let twice = (turn * 2.0 * TAU).cos();
        self.body[0] += (lean + twice * if run { 3.0 } else { 0.9 }) * on;
        self.body[1] += (turn * TAU).cos() * if run { -11.0 } else { -6.5 } * on;
        self.body[2] += beat * if run { 3.2 } else { 2.4 } * on;
        self.head[0] += (twice * if run { -2.5 } else { -1.2 } - lean * 0.25) * on;
        self.head[2] -= beat * 1.6 * on;
        let air = if run { (1.0 - 2.0 * down) * 0.5 } else { 0.0 };
        let hop = if air > 0.0 {
            let u = (turn.rem_euclid(0.5) - down).max(0.0) / air;
            (u.clamp(0.0, 1.0) * std::f32::consts::PI).sin() * 1.9
        } else {
            0.0
        };
        self.lift += (depth[0].max(depth[1]) - 12.0 + hop) * PX * on;
    }

    /// All numbers in the order of `act::JOINTS`.
    pub fn flat(&self) -> [f32; 32] {
        let mut v = [0.0; 32];
        for (i, j) in [self.head, self.body, self.arm[0], self.arm[1], self.leg[0], self.leg[1]].iter().enumerate() {
            v[i * 3..i * 3 + 3].copy_from_slice(j);
        }
        v[18..20].copy_from_slice(&self.elbow);
        v[20..22].copy_from_slice(&self.knee);
        v[22..24].copy_from_slice(&self.tip);
        v[24..29].copy_from_slice(&[self.lift, self.stretch, self.mouth, self.lid, self.brow]);
        v[29..32].copy_from_slice(&[self.gaze[0], self.gaze[1], self.grip]);
        v
    }

    pub fn fill(&mut self, v: &[f32; 32]) {
        let three = |i: usize| [v[i], v[i + 1], v[i + 2]];
        (self.head, self.body) = (three(0), three(3));
        (self.arm, self.leg) = ([three(6), three(9)], [three(12), three(15)]);
        (self.elbow, self.knee, self.tip) = ([v[18], v[19]], [v[20], v[21]], [v[22], v[23]]);
        (self.lift, self.stretch, self.mouth, self.lid, self.brow) = (v[24], v[25], v[26], v[27], v[28]);
        (self.gaze, self.grip) = ([v[29], v[30]], v[31]);
    }
}

#[derive(Debug, Clone)]
pub struct Held {
    pub quads: Vec<Quad>,
    pub block: bool,
    /// Held by its end, like a sword.
    pub tool: bool,
    pub glint: bool,
}

#[derive(Clone, Copy)]
pub struct Look<'a> {
    pub skin: &'a Skin,
    /// Nothing but the head, on the ground.
    pub bust: bool,
    pub layer: u32,
    /// Layers of the armour and of its legs.
    pub armor: Option<(u32, u32)>,
    pub held: [Option<&'a Held>; 2],
    pub light: [u8; 2],
    pub hurt: f32,
    pub size: f32,
    /// Eyes and brows that move, with the colour of the pupils if it was said.
    pub face: bool,
    pub eyes: Option<[u8; 3]>,
    /// Thick brows in that colour, in front of the face.
    pub brows: Option<[u8; 3]>,
    /// Large clean eyes, lids, brows and mouth instead of those of the skin.
    pub big: bool,
    /// The eyes shine in that colour.
    pub glow: bool,
    /// Page of the elytra.
    pub wings: Option<u32>,
    pub time: f32,
}

/// Which part of the body a box is, for the shade where parts meet. Arms and
/// legs carry their side.
#[derive(Clone, Copy)]
enum Spot {
    Free,
    Head,
    Trunk,
    Arm(f32),
    Leg(f32),
}

impl Spot {
    /// How much light reaches a point of the standing figure: less under the
    /// chin, at the armpits and between the legs.
    fn open(self, side: usize, p: V3) -> f32 {
        let near = |d: f32, reach: f32| (-d.max(0.0) / reach).exp();
        let inside = |s: f32| side == if s < 0.0 { 3 } else { 2 };
        match self {
            Spot::Free => 1.0,
            Spot::Head if side == 5 => 0.45,
            Spot::Head => 1.0 - 0.22 * near(p[1], 1.3),
            Spot::Trunk if side == 2 || side == 3 => 0.45,
            Spot::Trunk => (1.0 - 0.55 * near(12.0 - p[1], 1.8)) * (1.0 - 0.28 * near(4.0 - p[0].abs(), 0.8)),
            Spot::Arm(s) if inside(s) => 0.55,
            Spot::Leg(s) if inside(s) => 0.55,
            Spot::Leg(_) => 1.0 - 0.3 * near(-p[1], 1.7),
            Spot::Arm(_) => 1.0,
        }
    }
}

struct Box3 {
    min: V3,
    size: V3,
    uv: [f32; 2],
    grow: f32,
    /// Pixels of the full box above this piece.
    cut: f32,
    mirror: bool,
    spot: Spot,
}

impl Box3 {
    /// Its six sides: front, back, west, east, top, bottom, each with its
    /// corners and its place on the page.
    fn sides(&self, g: f32) -> [([V3; 4], [f32; 4]); 6] {
        let [x0, y0, z0] = sub(self.min, [g; 3]);
        let [x1, y1, z1] = add(add(self.min, self.size), [g; 3]);
        let [w, h, d] = self.size;
        let [u, v] = self.uv;
        let top = v + d + self.cut;
        let (mut west, mut east) = (u, u + d + w);
        if self.mirror {
            std::mem::swap(&mut west, &mut east);
        }
        [
            ([[x0, y1, z1], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1]], [u + d, top, w, h]),
            ([[x1, y1, z0], [x1, y0, z0], [x0, y0, z0], [x0, y1, z0]], [u + 2.0 * d + w, top, w, h]),
            ([[x0, y1, z0], [x0, y0, z0], [x0, y0, z1], [x0, y1, z1]], [west, top, d, h]),
            ([[x1, y1, z1], [x1, y0, z1], [x1, y0, z0], [x1, y1, z0]], [east, top, d, h]),
            ([[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]], [u + d, v, w, d]),
            ([[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]], [u + d + w, v, w, d]),
        ]
    }
}

struct Pen<'a> {
    out: &'a mut Vec<Vertex>,
    tex: u32,
    light: [u8; 4],
    color: [u8; 4],
    /// The skin whose page is drawn pixel by pixel.
    fine: Option<(u32, &'a Skin)>,
}

impl Pen<'_> {
    fn quad(&mut self, at: [V3; 4], uv: [[f32; 2]; 4]) {
        let v = [0, 1, 2, 3].map(|i| Vertex {
            at: at[i],
            uv: uv[i],
            tex: self.tex,
            color: self.color,
            light: self.light,
            gi: [0; 4],
        });
        self.out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    }

    fn cube(&mut self, f: Frame, b: &Box3) {
        if let Some((_, skin)) = self.fine.filter(|(page, _)| *page == self.tex) {
            return self.carve(f, b, skin);
        }
        for (at, [a, b0, w, h]) in b.sides(b.grow) {
            let (mut l, mut r) = ((a + 0.01) / 64.0, (a + w - 0.01) / 64.0);
            if b.mirror {
                std::mem::swap(&mut l, &mut r);
            }
            let (t, s) = ((b0 + 0.01) / 64.0, (b0 + h - 0.01) / 64.0);
            self.quad(at.map(|p| f.point(p)), [[l, t], [l, s], [r, s], [r, t]]);
        }
    }

    /// The same box pixel by pixel: what the outer layer shows stands out as
    /// small blocks, and corners close to something else are darker.
    fn carve(&mut self, f: Frame, b: &Box3, skin: &Skin) {
        let outer = b.grow > 0.0;
        let low = b.sides(0.0);
        let over = Skin::over(b.uv);
        for (side, (at, [a, top, w, h])) in b.sides(b.grow).into_iter().enumerate() {
            let under = low[side].0;
            let (a, rows) = (a as i32, top.floor() as i32..(top + h).ceil() as i32);
            let up = |i: i32, y: i32| (0..w as i32).contains(&i) && rows.contains(&y) && skin.stands(a + i, y);
            let covers = |i: i32, y: i32| {
                let inside = (0..w as i32).contains(&i) && rows.contains(&y);
                over.is_some_and(|[dx, dy]| inside && skin.stands(a + i + dx, y + dy))
            };
            let point = |c: &[V3; 4], i: f32, y: f32| {
                let s = if b.mirror { 1.0 - i / w } else { i / w };
                let q = ((y - top) / h).clamp(0.0, 1.0);
                mix(mix(c[0], c[3], s), mix(c[1], c[2], s), q)
            };
            for y in rows.clone() {
                for i in 0..w as i32 {
                    if if outer { !up(i, y) } else { covers(i, y) } {
                        continue;
                    }
                    let corner = [[i, y], [i, y + 1], [i + 1, y + 1], [i + 1, y]];
                    let uv = [[0.02, 0.02], [0.02, 0.98], [0.98, 0.98], [0.98, 0.02]]
                        .map(|[x, z]: [f32; 2]| [((a + i) as f32 + x) / 64.0, (y as f32 + z) / 64.0]);
                    let place = |c: &[V3; 4], [i, y]: [i32; 2]| point(c, i as f32, y as f32);
                    let open = corner.map(|[x, z]| {
                        let p = place(&under, [x, z]);
                        let hid = [[x - 1, z - 1], [x, z - 1], [x - 1, z], [x, z]];
                        let hid = hid.iter().filter(|[x, z]| !outer && covers(*x, *z)).count();
                        b.spot.open(side, p) * (1.0 - 0.17 * hid as f32)
                    });
                    self.shaded(corner.map(|c| f.point(place(&at, c))), uv, open);
                    if !outer {
                        continue;
                    }
                    let beside = [[i - 1, y], [i, y + 1], [i + 1, y], [i, y - 1]];
                    for (k, [x, z]) in beside.into_iter().enumerate() {
                        if up(x, z) {
                            continue;
                        }
                        let (m, n) = (corner[k], corner[(k + 1) % 4]);
                        let wall = [place(&at, m), place(&under, m), place(&under, n), place(&at, n)];
                        let (p, q) = (open[k], open[(k + 1) % 4]);
                        self.shaded(wall.map(|p| f.point(p)), [uv[k]; 4], [p * 0.85, p * 0.5, q * 0.5, q * 0.85]);
                    }
                }
            }
        }
    }

    fn shaded(&mut self, at: [V3; 4], uv: [[f32; 2]; 4], open: [f32; 4]) {
        let [r, g, b, _] = self.color;
        let v = [0, 1, 2, 3].map(|i| Vertex {
            at: at[i],
            uv: uv[i],
            tex: self.tex,
            color: [r, g, b, (open[i].clamp(0.0, 1.0) * 255.0) as u8],
            light: self.light,
            gi: [0; 4],
        });
        self.out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    }
}

/// The head of a skin as something to hold.
pub fn bust(skin: &Skin, layer: u32) -> Vec<Quad> {
    let (mut out, tex) = (Vec::new(), SKIN | layer);
    let f = Frame { at: [0.5, -0.15, 0.5], ..Frame::ID }.scaled([1.3 / 8.0; 3]);
    let mut pen = Pen { out: &mut out, tex, light: [0; 4], color: [255; 4], fine: None };
    let skull = part([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], [0.0, 0.0], 0.0);
    pen.cube(f, &skull);
    if !skin.old {
        pen.cube(f, &Box3 { uv: [32.0, 0.0], grow: 0.5, ..skull });
    }
    out.chunks(6)
        .map(|v| Quad {
            at: [v[0].at, v[1].at, v[2].at, v[5].at],
            uv: [v[0].uv, v[1].uv, v[2].uv, v[5].uv],
            tex,
            side: 3,
            cull: None,
            tint: false,
            shade: true,
        })
        .collect()
}

fn held(out: &mut Vec<Vertex>, h: &Held, hand: Frame, light: [u8; 4], side: f32, grip: f32) -> Option<(V3, V3)> {
    let f = if h.block {
        hand.moved([0.0, -1.5, 4.0]).rotated([0.0, 45.0, 0.0]).scaled([6.0; 3]).moved([-0.5; 3])
    } else if h.tool {
        let f = hand.moved([0.0, -0.5, 1.0]).rotated([grip, 0.0, 0.0]);
        let (s, c) = (-27f32).to_radians().sin_cos();
        let turned = Frame { x: [0.0, s, c], y: [0.0, c, -s], z: [-1.0, 0.0, 0.0], at: [0.0; 3] };
        f.then(turned).scaled([14.5; 3]).moved([-0.2, -0.2, -0.5])
    } else {
        let f = hand.moved([side * 0.5, -1.0, 2.5]);
        f.then(Frame { x: [0.0, 0.0, 1.0], y: [0.0, 1.0, 0.0], z: [-1.0, 0.0, 0.0], at: [0.0; 3] })
            .scaled([8.5; 3])
            .moved([-0.5; 3])
    };
    for q in &h.quads {
        let at = q.at.map(|p| f.point(p));
        let tex = q.tex | if h.glint { GLINT } else { 0 };
        let v = [0, 1, 2, 3].map(|i| Vertex { at: at[i], uv: q.uv[i], tex, color: [255; 4], light, gi: [0; 4] });
        out.extend([v[0], v[1], v[2], v[0], v[2], v[3]]);
    }
    h.tool.then(|| (f.point([0.68, 0.68, 0.5]), f.point([1.0, 1.0, 0.5])))
}

/// A limb of two halves around its joint. Gives the frame of the hand or
/// foot.
fn limb(pen: &mut Pen, f: Frame, b: &Box3, bend: f32, layers: &[(u32, [f32; 2], f32)]) -> Frame {
    let half = b.size[1] / 2.0;
    let top = b.min[1] + b.size[1];
    let z = if bend < 0.0 { b.min[2] + b.size[2] } else { b.min[2] };
    let (z, lower) = if bend == 0.0 {
        (0.0, f)
    } else {
        let mid = (z + b.min[2] + b.size[2] / 2.0) / 2.0;
        (mid, f.moved([0.0, top - half, mid]).rotated([bend, 0.0, 0.0]).moved([0.0, half - top, -mid]))
    };
    let _ = z;
    for (tex, uv, grow) in layers {
        pen.tex = *tex;
        let piece = |y: f32, h: f32, cut: f32| Box3 {
            min: [b.min[0], y, b.min[2]],
            size: [b.size[0], h, b.size[2]],
            uv: *uv,
            grow: *grow,
            cut,
            mirror: b.mirror,
            spot: b.spot,
        };
        if bend == 0.0 {
            pen.cube(f, &piece(b.min[1], b.size[1], 0.0));
        } else {
            pen.cube(f, &piece(top - half, half, 0.0));
            pen.cube(lower, &piece(b.min[1], half + 0.6, half - 0.6));
        }
    }
    lower.moved([b.min[0] + b.size[0] / 2.0, b.min[1], b.min[2] + b.size[2] / 2.0])
}

const fn part(min: V3, size: V3, uv: [f32; 2], grow: f32) -> Box3 {
    Box3 { min, size, uv, grow, cut: 0.0, mirror: false, spot: Spot::Free }
}

/// Draws a figure. It looks to +z of `at`, feet on the ground.
/// Gives the blade in its right hand, from the guard to the tip.
pub fn draw(out: &mut Vec<Vertex>, at: Frame, p: &Pose, l: &Look) -> Option<(V3, V3)> {
    let slim = 1.0 - p.stretch * 0.5;
    let f = at.moved([0.0, p.lift, 0.0]).scaled([l.size; 3]);
    let f = f.rotated([p.tip[0], 0.0, p.tip[1]]).scaled([PX * slim, PX * (1.0 + p.stretch), PX * slim]);
    let light = [l.light[0] * 17, l.light[1] * 17, 7, (l.hurt.clamp(0.0, 1.0) * 255.0) as u8];
    let own = SKIN | l.layer;
    let fine = l.face && matches!(l.skin.body, Body::Player | Body::Slim) && !l.skin.up.is_empty();
    let mut pen = Pen { out, tex: own, light, color: [255; 4], fine: fine.then_some((own, l.skin)) };
    let (thick, thin) = match (fine, l.big) {
        (true, true) => (0.42, 0.24),
        (true, _) => (0.62, 0.34),
        _ => (0.5, 0.25),
    };
    match l.skin.body {
        Body::Pig | Body::Cow => {
            beast(&mut pen, f, p, l.skin.body);
            return None;
        }
        Body::Wolf => {
            wolf(&mut pen, f, p);
            return None;
        }
        Body::Crystal => {
            crystal(&mut pen, f, p.head[1]);
            return None;
        }
        Body::Dragon => {
            dragon(&mut pen, f, p, l.time);
            return None;
        }
        Body::Creeper => {
            let b = f.moved([0.0, 6.0, 0.0]);
            pen.cube(b, &part([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], [16.0, 16.0], 0.0));
            let h = b.moved([0.0, 12.0, 0.0]).rotated(p.head);
            pen.cube(h, &part([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], [0.0, 0.0], 0.0));
            for (i, (x, z)) in [(-2.0, 4.0), (2.0, 4.0), (-2.0, -4.0), (2.0, -4.0)].into_iter().enumerate() {
                let swing = p.leg[usize::from(i % 3 != 0)][0];
                let g = f.moved([x, 6.0, z]).rotated([-swing, 0.0, 0.0]);
                pen.cube(g, &part([-2.0, -6.0, -2.0], [4.0, 6.0, 4.0], [0.0, 16.0], 0.0));
            }
            return None;
        }
        _ => {}
    }
    let kind = l.skin.body;
    if l.bust {
        let head = f.rotated(p.head);
        let skull = Box3 { spot: Spot::Head, ..part([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], [0.0, 0.0], 0.0) };
        pen.cube(head, &skull);
        if !l.skin.old {
            pen.cube(head, &Box3 { uv: [32.0, 0.0], grow: thick, ..skull });
        }
        if matches!(kind, Body::Player | Body::Slim) {
            face(&mut pen, head, p, l);
        }
        return None;
    }
    let mut blade = None;
    let (long, wide, arm, leg) = match kind {
        Body::Ender => (30.0, 2.0, 30.0, 2.0),
        Body::Bones => (12.0, 2.0, 12.0, 2.0),
        Body::Slim => (12.0, 3.0, 12.0, 4.0),
        _ => (12.0, 4.0, 12.0, 4.0),
    };
    let second = !l.skin.old && !matches!(kind, Body::Ender | Body::Villager);
    let hip = f.moved([0.0, long, 0.0]);
    let body = hip.rotated([p.body[0], p.body[1], p.body[2]]);
    let trunk = Box3 { spot: Spot::Trunk, ..part([-4.0, 0.0, -2.0], [8.0, 12.0, 4.0], [16.0, 16.0], 0.0) };
    let (legs_uv, arms_uv, trunk_uv) = match kind {
        Body::Ender => ([[56.0, 0.0]; 2], [[56.0, 0.0]; 2], [32.0, 16.0]),
        Body::Villager => ([[0.0, 22.0]; 2], [[44.0, 22.0]; 2], [16.0, 20.0]),
        _ if l.skin.old => ([[0.0, 16.0]; 2], [[40.0, 16.0]; 2], [16.0, 16.0]),
        _ => ([[0.0, 16.0], [16.0, 48.0]], [[40.0, 16.0], [32.0, 48.0]], [16.0, 16.0]),
    };
    if kind == Body::Villager {
        pen.cube(body, &part([-4.0, 0.0, -3.0], [8.0, 12.0, 6.0], trunk_uv, 0.0));
        pen.cube(body, &part([-4.0, -6.0, -3.0], [8.0, 18.0, 6.0], [0.0, 38.0], 0.5));
    } else {
        pen.cube(body, &Box3 { uv: trunk_uv, ..trunk });
        if second {
            pen.cube(body, &Box3 { uv: [16.0, 32.0], grow: thin, ..trunk });
        }
    }
    if let Some((a, b)) = l.armor {
        pen.tex = SKIN | a;
        pen.cube(body, &Box3 { grow: 1.0, ..trunk });
        pen.tex = SKIN | b;
        pen.cube(body, &Box3 { grow: 0.5, ..trunk });
        pen.tex = own;
    }
    if let Some(page) = l.wings {
        pen.tex = SKIN | page;
        let k = p.spread;
        for s in [-1.0f32, 1.0] {
            let x = if s < 0.0 { 0.0 } else { -10.0 };
            let g = body.moved([s * 5.0, 12.0, -2.0]);
            let g = g.rotated([lerp(15.0, 20.0, k), lerp(0.0, 8.0, k) * s, lerp(15.0, 82.0, k) * s]);
            let b = part([x, -20.0, -2.0], [10.0, 20.0, 2.0], [22.0, 0.0], 1.0);
            pen.cube(g, &Box3 { mirror: s < 0.0, ..b });
        }
        pen.tex = own;
    }
    let neck = body.moved([0.0, 12.0, 0.0]);
    let level = [p.head[0] - p.body[0] * 0.8, p.head[1] - p.body[1] * 0.8, p.head[2] - p.body[2] * 0.8];
    let head = neck.rotated(level);
    let skull = Box3 { spot: Spot::Head, ..part([-4.0, 0.0, -4.0], [8.0, 8.0, 8.0], [0.0, 0.0], 0.0) };
    if kind == Body::Villager {
        pen.cube(head, &Box3 { size: [8.0, 10.0, 8.0], ..skull });
        pen.cube(head, &part([-1.0, -1.0, 4.0], [2.0, 4.0, 2.0], [24.0, 0.0], 0.0));
    } else {
        pen.cube(head, &skull);
        if second || l.skin.old && kind == Body::Player {
            pen.cube(head, &Box3 { uv: [32.0, 0.0], grow: thick, ..skull });
        }
        if kind == Body::Player || kind == Body::Slim {
            face(&mut pen, head, p, l);
        }
    }
    if let Some((a, _)) = l.armor {
        pen.tex = SKIN | a;
        pen.cube(head, &Box3 { grow: 1.0, ..skull });
    }
    for (i, s) in [-1.0f32, 1.0].into_iter().enumerate() {
        let [fore, turn, out_] = p.arm[i];
        let at = body.moved([s * 5.0, 10.0, 0.0]).rotated([0.0, turn * -s, 0.0]).rotated([-fore, 0.0, out_ * s]);
        let x = if s < 0.0 { 1.0 - wide } else { -1.0 };
        let b = Box3 {
            mirror: i == 1 && l.skin.old,
            spot: Spot::Arm(s),
            ..part([x, 2.0 - arm, -wide.min(4.0) / 2.0], [wide, arm, wide], [0.0; 2], 0.0)
        };
        let deep = if matches!(kind, Body::Player | Body::Slim | Body::Villager) { 4.0 } else { wide };
        let b = Box3 { min: [b.min[0], b.min[1], -deep / 2.0], size: [wide, arm, deep], ..b };
        let mut skins = vec![(own, arms_uv[i], 0.0)];
        if second {
            skins.push((own, [[40.0, 32.0], [48.0, 48.0]][i], thin));
        }
        let hand = limb(&mut pen, at, &b, -p.elbow[i], &skins);
        if let Some((a, _)) = l.armor {
            let x = if s < 0.0 { -3.0 } else { -1.0 };
            let b = Box3 { min: [x, 2.0 - arm, -2.0], size: [4.0, arm, 4.0], mirror: i == 1, ..b };
            limb(&mut pen, at, &b, -p.elbow[i], &[(SKIN | a, [40.0, 16.0], 1.0)]);
        }
        if let Some(h) = l.held[i] {
            let b = held(pen.out, h, hand, light, s, if i == 0 { p.grip } else { 0.0 });
            blade = blade.or(b.filter(|_| i == 0));
        }
        let [fore, turn, out_] = p.leg[i];
        let at = hip.moved([s * 1.95, 0.0, 0.0]).rotated([-fore, turn * -s, out_ * s]);
        let deep = if leg > 2.0 { 4.0 } else { 2.0 };
        let b = Box3 {
            mirror: i == 1 && l.skin.old,
            spot: Spot::Leg(s),
            ..part([-leg / 2.0, -long, -deep / 2.0], [leg, long, deep], [0.0; 2], 0.0)
        };
        let mut skins = vec![(own, legs_uv[i], 0.0)];
        if second {
            skins.push((own, [[0.0, 32.0], [0.0, 48.0]][i], thin));
        }
        limb(&mut pen, at, &b, p.knee[i], &skins);
        if let Some((a, legs)) = l.armor {
            let b = Box3 { min: [-2.0, -long, -2.0], size: [4.0, long, 4.0], mirror: i == 1, ..b };
            limb(&mut pen, at, &b, p.knee[i], &[(SKIN | legs, [0.0, 16.0], 0.5), (SKIN | a, [0.0, 16.0], 1.0)]);
        }
        pen.tex = own;
    }
    blade
}

/// Eyes and mouth. The eyes are the pixels of the skin itself: the pupil slides
/// inside them and the lid comes down in the colour above them.
/// Where two hands hold something between them, turned like the chest.
pub fn between(at: Frame, p: &Pose, l: &Look) -> Frame {
    let f = at.moved([0.0, p.lift, 0.0]).scaled([l.size; 3]).rotated([p.tip[0], 0.0, p.tip[1]]).scaled([PX; 3]);
    let body = f.moved([0.0, 12.0, 0.0]).rotated(p.body);
    let hand = |i: usize, s: f32| {
        let [fore, turn, out] = p.arm[i];
        let arm = body.moved([s * 5.0, 10.0, 0.0]).rotated([0.0, turn * -s, 0.0]).rotated([-fore, 0.0, out * s]);
        arm.moved([0.0, -4.0, 0.0]).rotated([-p.elbow[i], 0.0, 0.0]).moved([0.0, -4.6, 0.0]).at
    };
    Frame { at: mix(hand(0, -1.0), hand(1, 1.0), 0.5), x: norm(body.x), y: norm(body.y), z: norm(body.z) }
}

/// A face of large flat parts: white eyes with a pupil, a lid, a thick brow and
/// a mouth, all in the colours of the skin around them.
fn rig(pen: &mut Pen, head: Frame, p: &Pose, l: &Look) {
    const TOP: f32 = 3.72;
    const LOW: f32 = 5.9;
    const IN: f32 = 3.18;
    const OUT: f32 = 0.86;
    let dye = |c: [u8; 4], k: f32| [c[0], c[1], c[2]].map(|v| (f32::from(v) * k).min(255.0) as u8);
    let skin = l.skin.face(1, 6);
    let (shade, dark) = (dye(skin, 0.8), dye(skin, 0.4));
    let brow = l.brows.unwrap_or([16, 14, 18]);
    let anger = p.brow.clamp(-1.0, 1.0);
    let open = (1.0 - if p.blink { 1.0 } else { p.lid }).clamp(0.0, 2.0);
    let wide = (open - 1.0).max(0.0) * 0.34;
    let shut = (1.0 - open).max(0.0);
    let top = TOP - wide;
    let low = LOW + wide * 0.5 - shut.min(0.6) * 0.45;
    let edge = top + (low - top) * shut;
    let was = (pen.tex, pen.color, pen.light);
    pen.tex = 0;
    let mut slab = |at: [[f32; 2]; 4], from: f32, to: f32, c: [u8; 3], side: u8, flip: bool| {
        let x = |v: f32| if flip { 8.0 - v } else { v };
        let put = |deep: f32| at.map(|[a, b]| head.point([x(a) - 4.0, 8.0 - b, 4.0 + deep]));
        let (near, far) = (put(to), put(from));
        pen.light[2] = side;
        let mut quad = |mut q: [V3; 4], k: f32| {
            if flip {
                q.reverse();
            }
            pen.color = [dye([c[0], c[1], c[2], 255], k).as_slice(), &[255]].concat().try_into().unwrap_or([255; 4]);
            pen.quad(q, [[0.5 / 64.0; 2]; 4]);
        };
        quad(near, 1.0);
        if to - from > 0.05 {
            for i in 0..4 {
                let n = (i + 1) % 4;
                quad([near[i], far[i], far[n], near[n]], if i == 3 { 1.0 } else { 0.7 });
            }
        }
    };
    let flat = |x0: f32, x1: f32, y0: f32, y1: f32| [[x0, y0], [x0, y1], [x1, y1], [x1, y0]];
    for right in [false, true] {
        slab(flat(OUT - 0.1, IN + 0.1, top - 0.1, low + 0.12), 0.0, 0.02, shade, 7, right);
        if let Some(c) = l.eyes.filter(|_| l.glow && shut < 0.97) {
            slab(flat(OUT, IN, edge.min(low - 0.3), low), 0.0, 0.05, c, 8, right);
        } else if shut < 0.97 {
            slab(flat(OUT, IN, top, low), 0.0, 0.035, [238, 235, 230], EYE, right);
            let look = p.gaze[0].clamp(-1.0, 1.0) * if right { -0.62 } else { 0.62 };
            let small = 1.0 - (open - 1.0).max(0.0) * 0.2;
            let (w, h) = (1.02 * small, 1.34 * small);
            let x = (1.84 + look + (1.02 - w) / 2.0).clamp(OUT, IN - w);
            let y = (lerp(top, low, 0.5) - h / 2.0 - p.gaze[1].clamp(-1.0, 1.0) * 0.42).clamp(top, low - h);
            let c = l.eyes.unwrap_or([24, 21, 28]);
            slab(flat(x, x + w, y, y + h), 0.0, 0.05, c, EYE, right);
        }
        if shut > 0.02 {
            slab(
                [[OUT - 0.04, top - 0.1], [OUT - 0.04, edge], [IN + 0.04, edge], [IN + 0.04, top - 0.1]],
                0.0,
                0.16,
                dye(skin, 0.9),
                7,
                right,
            );
            if shut > 0.9 {
                slab(flat(OUT, IN, low - 0.2, low), 0.0, 0.18, dark, 7, right);
            }
        }
        let base = top + 0.1 + shut * 0.62 - (-anger).max(0.0) * 0.42;
        let (y0, y1) = (base - anger * 0.34, base + if anger > 0.0 { anger * 0.72 } else { anger * 0.34 });
        slab(
            [[OUT - 0.5, y0 - 0.86], [OUT - 0.5, y0], [IN + 0.3, y1], [IN + 0.3, y1 - 0.86]],
            0.0,
            0.52,
            brow,
            7,
            right,
        );
    }
    let say = p.mouth.clamp(0.0, 1.0);
    if say < 0.06 {
        slab(flat(2.9, 5.1, 6.86, 7.02), 0.0, 0.03, dark, 7, false);
    } else {
        let (half, tall) = (1.02 + say * 0.2 + p.lips * 0.42, 0.24 + say * (1.02 - p.lips * 0.24));
        let y = 6.95 - tall * 0.5;
        slab(flat(4.0 - half, 4.0 + half, y, y + tall), 0.0, 0.03, [34, 13, 17], 7, false);
        if say > 0.5 {
            slab(
                flat(4.0 - half * 0.6, 4.0 + half * 0.6, y + tall - 0.3, y + tall),
                0.0,
                0.045,
                [158, 62, 66],
                7,
                false,
            );
        }
    }
    (pen.tex, pen.color, pen.light) = was;
}

fn face(pen: &mut Pen, head: Frame, p: &Pose, l: &Look) {
    if l.face && l.big {
        return rig(pen, head, p, l);
    }
    let (skin, e) = (l.skin, l.skin.eyes);
    let hat = |x: u32, y: u32| if l.face { skin.stands(40 + x as i32, 8 + y as i32) } else { skin.hat(x, y) };
    let hat = (e.row..e.row + e.high).any(|y| (e.left..e.left + e.wide).any(|x| hat(x, y) || hat(7 - x, y)));
    let front = if !hat {
        4.03
    } else if l.face {
        4.66
    } else {
        4.6
    };
    let mut shape = |at: [[f32; 2]; 4], deep: f32, color: [u8; 4], side: u8| {
        let at = at.map(|[x, y]| head.point([x - 4.0, 8.0 - y, front + deep]));
        let old = (pen.tex, pen.color, pen.light);
        (pen.tex, pen.color) = (0, color);
        pen.light[2] = side;
        pen.quad(at, [[0.5 / 64.0, 0.5 / 64.0]; 4]);
        (pen.tex, pen.color, pen.light) = old;
    };
    let (row, high) = (e.row as f32, e.high as f32);
    let wide = (-p.lid).clamp(0.0, 1.0) * 0.4;
    let droop = (-p.gaze[1]).clamp(0.0, 1.0) * 0.2;
    let shut = if p.blink { 1.0 } else { (p.lid.max(0.0) + droop).min(1.0) };
    for right in [false, true] {
        let col = |x: u32| if right { 7 - x } else { x };
        let mut block = |x: f32, w: f32, top: [f32; 2], low: [f32; 2], deep: f32, c: [u8; 4], side: u8| {
            let (a, b) = (x, x + w);
            if right {
                shape([[8.0 - b, top[1]], [8.0 - b, low[1]], [8.0 - a, low[0]], [8.0 - a, top[0]]], deep, c, side);
            } else {
                shape([[a, top[0]], [a, low[0]], [b, low[1]], [b, top[1]]], deep, c, side);
            }
        };
        let (left, span) = (e.left as f32, e.wide as f32);
        if let Some(c) = l.eyes.filter(|_| l.glow) {
            block(left, span, [row; 2], [row + high; 2], SHINE, [c[0], c[1], c[2], 255], 8);
        } else if l.face {
            let look = p.gaze[0].clamp(-1.0, 1.0) * if right { -1.0 } else { 1.0 };
            let at = (e.pupil as f32 + look).clamp(left, left + span - 1.0);
            for y in e.row..e.row + e.high {
                let top = y as f32 - if y == e.row { wide } else { 0.0 };
                let low = y as f32 + 1.0;
                let clear = (e.left..e.left + e.wide).find(|x| *x != e.pupil).unwrap_or(e.left);
                let white =
                    if e.own { skin.face(col(clear), y).map(|v| v.saturating_add((255 - v) / 2)) } else { [255; 4] };
                block(left, span, [top; 2], [low; 2], 0.0, white, EYE);
                let own = if e.own { skin.face(col(e.pupil), y) } else { [26, 22, 30, 255] };
                block(at, 1.0, [top; 2], [low; 2], 0.025, l.eyes.map_or(own, |c| [c[0], c[1], c[2], 255]), EYE);
            }
        }
        let tilt = if l.face { p.brow.clamp(-1.0, 1.0) * high * 0.45 } else { 0.0 };
        let top = row - wide;
        let edge = top + (high + wide) * shut;
        let line = [edge - tilt.min(0.0), edge + tilt.max(0.0)].map(|v| v.clamp(top, row + high));
        if line[0].max(line[1]) > top + 0.02 {
            let dim = if e.own { 0.94 } else { 1.0 };
            let lid = skin.face(col(e.left), e.row.saturating_sub(1)).map(|v| (v as f32 * dim) as u8);
            // A hair wider than the eye: no white line may show around the lid.
            block(left - 0.05, span + 0.1, [top - 0.05; 2], line, 0.05, [lid[0], lid[1], lid[2], 255], 7);
            if shut > 0.9 {
                let low = row + high;
                block(left, span, [low - 0.2; 2], [low; 2], 0.07, [lid[0] / 3, lid[1] / 3, lid[2] / 3, 255], 7);
            }
        }
    }
    if p.mouth > 0.05 {
        let tall = if l.face { ((0.6 + p.mouth * 1.3) * 2.0).round() / 2.0 } else { 0.35 + p.mouth * 1.2 };
        let y = (row + high + 0.9).min(7.85 - tall);
        let mut patch = |x0: f32, x1: f32, high: f32, color: [u8; 4]| {
            shape([[x0, y], [x0, y + high], [x1, y + high], [x1, y]], 0.02, color, 7);
        };
        patch(3.0, 5.0, tall, [30, 14, 17, 255]);
        if p.mouth > 0.75 {
            patch(3.1, 4.9, 0.35, [236, 232, 226, 255]);
        }
    }
    if let Some(c) = l.brows.filter(|_| l.face) {
        let anger = p.brow.clamp(-1.0, 1.0);
        let base = row - wide - 0.12 - (-anger).max(0.0) * 0.55 + p.lid.max(0.0) * high * 0.45;
        let (x0, x1) = (e.left as f32 - 0.45, (e.left + e.wide) as f32 + 0.3);
        let (y0, y1) = (base - anger * 0.5, base + anger * if anger > 0.0 { 0.75 } else { 0.35 });
        let dark = c.map(|v| (f32::from(v) * 0.6) as u8);
        for right in [false, true] {
            let at = |x: f32, y: f32, deep: f32| {
                let x = if right { 8.0 - x } else { x };
                head.point([x - 4.0, 8.0 - y, front + deep])
            };
            let (near, thick) = (0.42, 0.92);
            let [a, b, c0, d] =
                [at(x0, y0 - thick, near), at(x0, y0, near), at(x1, y1, near), at(x1, y1 - thick, near)];
            let [e0, f, g, h] = [at(x0, y0 - thick, 0.0), at(x0, y0, 0.0), at(x1, y1, 0.0), at(x1, y1 - thick, 0.0)];
            let old = (pen.tex, pen.color, pen.light);
            (pen.tex, pen.light[2]) = (0, 7);
            for (mut side, c) in [
                ([a, b, c0, d], c),
                ([b, f, g, c0], dark),
                ([e0, a, d, h], c),
                ([e0, f, b, a], dark),
                ([d, c0, g, h], dark),
            ] {
                if right {
                    side.reverse();
                }
                pen.color = [c[0], c[1], c[2], 255];
                pen.quad(side, [[0.5 / 64.0, 0.5 / 64.0]; 4]);
            }
            (pen.tex, pen.color, pen.light) = old;
        }
    }
}

fn beast(pen: &mut Pen, f: Frame, p: &Pose, kind: Body) {
    let cow = kind == Body::Cow;
    let (legs, high) = if cow { (12.0, 12.0) } else { (6.0, 6.0) };
    let lie = f.moved([0.0, legs + 5.0, 0.0]).rotated([-90.0, 180.0, 0.0]);
    if cow {
        pen.cube(lie, &part([-6.0, -9.0, -5.0], [12.0, 18.0, 10.0], [18.0, 4.0], 0.0));
    } else {
        pen.cube(lie, &part([-5.0, -8.0, -4.0], [10.0, 16.0, 8.0], [28.0, 8.0], 0.0));
    }
    let h = f.moved([0.0, legs + if cow { 8.0 } else { 6.0 }, 8.0]).rotated(p.head);
    if cow {
        pen.cube(h, &part([-4.0, -4.0, 0.0], [8.0, 8.0, 6.0], [0.0, 0.0], 0.0));
        pen.cube(h, &part([-3.0, -4.0, 6.0], [6.0, 3.0, 1.0], [1.0, 33.0], 0.0));
        pen.cube(h, &part([-5.0, 2.0, 2.0], [1.0, 3.0, 1.0], [22.0, 0.0], 0.0));
        pen.cube(h, &part([4.0, 2.0, 2.0], [1.0, 3.0, 1.0], [22.0, 0.0], 0.0));
    } else {
        pen.cube(h, &part([-4.0, -4.0, -1.0], [8.0, 8.0, 8.0], [0.0, 0.0], 0.0));
        pen.cube(h, &part([-2.0, -3.0, 7.0], [4.0, 3.0, 1.0], [16.0, 16.0], 0.0));
    }
    for (i, (x, z)) in [(-3.0, 6.0), (3.0, 6.0), (-3.0, -6.0), (3.0, -6.0)].into_iter().enumerate() {
        let swing = p.leg[usize::from(i % 3 != 0)][0];
        let g = f.moved([x, legs, z]).rotated([-swing, 0.0, 0.0]);
        pen.cube(g, &part([-2.0, -high, -2.0], [4.0, high, 4.0], [0.0, 16.0], 0.0));
    }
}

/// Sits as far as the left knee says, wags as the left elbow says.
fn wolf(pen: &mut Pen, f: Frame, p: &Pose) {
    let k = p.knee[1];
    let at = |stand: V3, sit: V3| f.moved(mix(stand, sit, k));
    let lie = |a: f32, b: f32| [-lerp(a, b, k), 180.0, 0.0];
    let mane = at([0.0, 10.0, 3.0], [0.0, 8.0, 3.0]).rotated(lie(90.0, 72.0));
    pen.cube(mane, &part([-4.0, -3.0, -3.0], [8.0, 6.0, 7.0], [21.0, 0.0], 0.0));
    let body = at([0.0, 10.0, -2.0], [0.0, 6.0, 0.0]).rotated(lie(90.0, 45.0));
    pen.cube(body, &part([-3.0, -7.0, -3.0], [6.0, 9.0, 6.0], [18.0, 14.0], 0.0));
    let tail = at([0.0, 12.0, -8.0], [0.0, 3.0, -6.0]).rotated([lerp(84.0, 78.0, k), p.elbow[1], 0.0]);
    pen.cube(tail, &part([-1.0, -8.0, -1.0], [2.0, 8.0, 2.0], [9.0, 18.0], 0.0));
    for (i, x) in [1.5, -1.5, 1.5, -1.5].into_iter().enumerate() {
        let swing = -p.leg[usize::from(i % 3 != 0)][0] * (1.0 - k);
        let g = if i < 2 {
            at([x, 8.0, 4.0], [x, 7.0, 4.0]).rotated([swing - 27.0 * k, 0.0, 0.0])
        } else {
            at([x, 8.0, -7.0], [x, 1.3, -2.0]).rotated([swing - 90.0 * k, 0.0, 0.0])
        };
        pen.cube(g, &part([-1.0, -8.0, -1.0], [2.0, 8.0, 2.0], [0.0, 18.0], 0.0));
    }
    let h = f.moved([0.0, 10.5, 7.0]).rotated(p.head);
    pen.cube(h, &part([-3.0, -3.0, -2.0], [6.0, 6.0, 4.0], [0.0, 0.0], 0.0));
    pen.cube(h, &part([-1.5, -3.0, 1.0], [3.0, 3.0, 4.0], [0.0, 10.0], 0.0));
    for x in [-3.0, 1.0] {
        pen.cube(h, &part([x, 3.0, -1.0], [2.0, 2.0, 1.0], [16.0, 14.0], 0.0));
    }
}

/// The dragon: it beats its wings by itself, its neck and tail swing, and it
/// opens its mouth. Its page is four times as large as that of the others.
fn dragon(pen: &mut Pen, f: Frame, p: &Pose, t: f32) {
    const K: f32 = 0.25;
    let beat = t * 4.2;
    let cube = |pen: &mut Pen, f: Frame, min: V3, size: V3, uv: [f32; 2], mirror: bool| {
        let min = [min[0], -min[1] - size[1], -min[2] - size[2]];
        let b = Box3 { mirror, ..part(mul(min, K), mul(size, K), [uv[0] * K, uv[1] * K], 0.0) };
        pen.cube(f.scaled([1.0 / K; 3]), &b);
    };
    let put = |f: Frame, at: V3, turn: V3| f.moved([at[0], -at[1], -at[2]]).rotated([turn[0], -turn[1], -turn[2]]);
    let heave = (beat - 1.0).sin() * 3.0;
    let body = put(f.moved([0.0, 52.0 + heave, 0.0]), [0.0, 0.0, 0.0], [p.body[0], p.body[1], p.body[2]]);
    cube(pen, body, [-12.0, 0.0, -16.0], [24.0, 24.0, 64.0], [0.0, 0.0], false);
    for z in [-10.0, 10.0, 30.0] {
        cube(pen, body, [-1.0, -6.0, z], [2.0, 6.0, 12.0], [220.0, 53.0], false);
    }
    let sway = |i: f32, k: f32| (t * 1.7 - i * 0.45).sin() * k;
    let joint = |pen: &mut Pen, f: Frame| {
        cube(pen, f, [-5.0, -5.0, -5.0], [10.0; 3], [192.0, 104.0], false);
        cube(pen, f, [-1.0, -9.0, -3.0], [2.0, 4.0, 6.0], [48.0, 0.0], false);
    };
    let mut neck = put(body, [0.0, 8.0, -18.0], [0.0; 3]);
    for i in 0..5 {
        let n = i as f32;
        joint(pen, neck);
        let rise = [-16.0, -12.0, 0.0, 10.0, 12.0][i] + p.head[0] * 0.2;
        neck = neck.rotated([rise + sway(n, 3.0), p.head[1] * 0.2 + sway(n + 1.0, 3.0), 0.0]).moved([0.0, 0.0, 10.0]);
    }
    let head = neck.rotated([6.0 + heave * 0.6, 0.0, p.head[2]]);
    cube(pen, head, [-6.0, -1.0, -24.0], [12.0, 5.0, 16.0], [176.0, 44.0], false);
    cube(pen, head, [-8.0, -8.0, -10.0], [16.0; 3], [112.0, 30.0], false);
    for x in [-5.0, 3.0] {
        cube(pen, head, [x, -12.0, -4.0], [2.0, 4.0, 6.0], [0.0, 0.0], x < 0.0);
        cube(pen, head, [x, -3.0, -22.0], [2.0, 2.0, 4.0], [112.0, 0.0], x < 0.0);
    }
    let jaw = put(head, [0.0, 4.0, -8.0], [0.0; 3]).rotated([4.0 + p.mouth * 34.0, 0.0, 0.0]);
    cube(pen, jaw, [-6.0, 0.0, -16.0], [12.0, 4.0, 16.0], [176.0, 65.0], false);
    let mut tail = put(body, [0.0, 10.0, 50.0], [0.0; 3]);
    for i in 0..12 {
        joint(pen, tail);
        let n = i as f32;
        let fall = if i < 5 { 5.0 } else { -4.0 };
        tail = tail.rotated([fall + sway(n, 3.5), sway(n * 0.7, 6.0), 0.0]).moved([0.0, 0.0, -10.0]);
    }
    for s in [1.0f32, -1.0] {
        let m = s < 0.0;
        let x = |from: f32, wide: f32| if m { -from - wide } else { from };
        let up = -(beat.sin() + 0.125) * 46.0;
        let wing = put(body, [12.0 * s, 5.0, 2.0], [7.0 - beat.cos() * 11.0, -14.0 * s, up * s]);
        let tip = put(wing, [56.0 * s, 0.0, 0.0], [0.0, 0.0, ((beat + 2.0).sin() + 0.5) * 43.0 * s]);
        for (f, bone, uv, skin) in [(wing, 8.0, 88.0, 88.0), (tip, 4.0, 136.0, 144.0)] {
            cube(pen, f, [x(0.0, 56.0), -bone / 2.0, -bone / 2.0], [56.0, bone, bone], [112.0, uv], !m);
            let (a, b, v) = (0.01 / 256.0, 55.99 / 256.0, skin / 256.0);
            let (a, b) = if s > 0.0 { (b, a) } else { (a, b) };
            let at =
                [[0.0, -2.0], [0.0, -58.0], [56.0 * s, -58.0], [56.0 * s, -2.0]].map(|[x, z]| f.point([x, 0.0, z]));
            pen.quad(at, [[b, v], [b, v + 0.21875], [a, v + 0.21875], [a, v]]);
        }
        let front = put(body, [12.0 * s, 20.0, 2.0], [64.0, 0.0, 0.0]);
        cube(pen, front, [-4.0, -4.0, -4.0], [8.0, 24.0, 8.0], [112.0, 104.0], m);
        let shin = put(front, [0.0, 20.0, -1.0], [-30.0, 0.0, 0.0]);
        cube(pen, shin, [-3.0, -1.0, -3.0], [6.0, 24.0, 6.0], [226.0, 138.0], m);
        let foot = put(shin, [0.0, 23.0, 0.0], [43.0, 0.0, 0.0]);
        cube(pen, foot, [-4.0, 0.0, -12.0], [8.0, 4.0, 16.0], [144.0, 104.0], m);
        let back = put(body, [16.0 * s, 16.0, 42.0], [57.0, 0.0, 0.0]);
        cube(pen, back, [-8.0, -4.0, -8.0], [16.0, 32.0, 16.0], [0.0, 0.0], m);
        let shin = put(back, [0.0, 32.0, -4.0], [28.0, 0.0, 0.0]);
        cube(pen, shin, [-6.0, -2.0, 0.0], [12.0, 32.0, 12.0], [196.0, 0.0], m);
        let foot = put(shin, [0.0, 31.0, 4.0], [43.0, 0.0, 0.0]);
        cube(pen, foot, [-9.0, 0.0, -20.0], [18.0, 6.0, 24.0], [112.0, 0.0], m);
    }
}

/// Two shells of glass around a core, each turned against the other.
fn crystal(pen: &mut Pen, f: Frame, spin: f32) {
    let bob = (spin / 17.0).sin() * 1.6;
    let mut g = f.moved([0.0, 14.0 + bob, 0.0]).scaled([2.0; 3]).rotated([0.0, spin, 0.0]).rotated([45.0, 0.0, 35.0]);
    let cube = |uv| part([-4.0; 3], [8.0; 3], uv, 0.0);
    pen.cube(g, &cube([0.0, 0.0]));
    g = g.scaled([0.875; 3]).rotated([35.0, spin, 45.0]);
    pen.cube(g, &cube([0.0, 0.0]));
    pen.cube(g.scaled([0.7; 3]).rotated([20.0, spin, 30.0]), &cube([32.0, 0.0]));
}
