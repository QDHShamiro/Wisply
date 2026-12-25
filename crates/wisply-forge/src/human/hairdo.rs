//! The hair of one person: the cap of `cap` with cards laid out the way the style flows.

use super::cap::{Card, Dome, angles, dir, strip, turn};
use super::hair::{self, HeadFrame, Radial, curtain_radius, smooth};
use super::hairtex::{self, SHEET, STRANDS, WISP, column};
use super::locks::{self, Skull, rnd};
use super::{Asset, HumanSpec, make_mesh};
use crate::math::FastMap;
use crate::math::{V3, v3};
use crate::mesh::Mesh;
use crate::tex::Tex;
use std::f32::consts::{PI, TAU};

const UP: V3 = V3 { x: 0.0, y: 1.0, z: 0.0 };

/// The shaped head the hair grows on.
pub(super) struct Scalp<'a> {
    pub a: &'a Asset,
    pub pos: &'a [V3],
    pub nrm: &'a [V3],
    /// every face of the head
    pub faces: Vec<&'a [(u16, u16); 4]>,
    pub sk: Skull,
}

/// What a style needs to know about the head and the body under it.
struct Wearer<'a> {
    dome: Dome,
    hf: HeadFrame,
    /// points of the head and of the clothed body: hanging hair stays outside them
    skin: Vec<V3>,
    body: &'a [V3],
    detail: f32,
}

/// The hair mesh of the person's style and its texture. `body` are the points of the clothed body,
/// long hair hangs outside them.
pub(super) fn build(scalp: &Scalp<'_>, spec: &HumanSpec, body: &[V3], neck_y: f32, detail: f32) -> (Mesh, Tex) {
    let (style, male, color) = (spec.hair.as_str(), locks::recede(spec.male, spec.age), spec.hair_col);
    let sk = &scalp.sk;
    let skin = make_mesh(scalp.a, scalp.pos, scalp.nrm, &scalp.faces, 0.0);
    let tris: Vec<[V3; 3]> = skin.idx.chunks_exact(3).map(|t| [0, 1, 2].map(|i| skin.pos[t[i] as usize])).collect();
    let mut clock = crate::math::Clock::new("  hair");
    let crown = skin.pos.iter().fold(sk.eye.y, |m, p| m.max(p.y));
    let hf = HeadFrame { c: v3(sk.centre.x, sk.eye.y, sk.centre.z), fwd: sk.fwd, side: sk.side, crown, neck: neck_y };
    let lift = match style {
        "curly" => 0.0078,
        "long" | "shoulder" => 0.0072,
        "short" => 0.0062,
        _ => 0.0048,
    };
    let dome = Dome::new(sk, male, lift * sk.k, &tris);
    clock.mark("dome");
    let on = Wearer { dome, hf, skin: skin.pos, body, detail };
    // a game model (detail 0.6) has 7 mm between points
    // the cap takes most of the triangles; under long hair and curls it hardly shows its outline
    let cover = if matches!(style, "short" | "ponytail" | "bun") { 1.0 } else { 1.12 };
    let step = (0.0065 / detail.max(0.1)).clamp(0.0065, 0.0115) * cover;
    let tie = (sk.rel(0.0, if style == "bun" { 0.03 } else { 0.04 }, -0.19) - sk.centre).norm();
    // the spot the strands run away from, for the cap and for the cards on it alike
    let pole = match style {
        "ponytail" | "braid" | "bun" => tie,
        "long" | "shoulder" => dir(sk, 0.0, 0.42),
        _ => dir(sk, PI, 0.45),
    };
    let mut m = on.dome.cap(step, pole);
    clock.mark("cap");
    match style {
        "curly" => ringlets(&on, &mut m),
        "long" | "shoulder" => long(&on, &mut m, pole, neck_y - if style == "long" { 0.2 } else { 0.02 }),
        "ponytail" | "braid" | "bun" => tied_up(&on, &mut m, style, tie),
        _ => {
            flowing(&on, &mut m, pole, 36);
            fringe(&on, &mut m, false);
        }
    }
    clock.mark("locks");
    let grey = ((spec.age - 50.0) / 40.0).clamp(0.0, 0.45);
    let t = hairtex::texture(color, grey, style == "curly");
    clock.mark("texture");
    (m, t)
}

fn long(on: &Wearer<'_>, m: &mut Mesh, pole: V3, end: f32) {
    let sk = &on.dome.sk;
    // arms held out must not push the hanging hair sideways
    let mut pts: Vec<V3> =
        on.body.iter().copied().filter(|p| (*p - sk.centre).dot(sk.side).abs() < 0.2 * sk.k).collect();
    pts.extend_from_slice(&on.skin);
    let rad = Radial::new(&pts, &on.hf, on.hf.neck - 0.5);
    flowing(on, m, pole, 16);
    hanging(on, m, &rad, end);
    front_locks(on, m, &rad, end);
    fringe(on, m, false);
}

/// Ponytail, braid and bun: drawn back to a tie.
fn tied_up(on: &Wearer<'_>, m: &mut Mesh, style: &str, tie: V3) {
    let (dome, k) = (&on.dome, on.dome.sk.k);
    pulled(on, m, tie);
    fringe(on, m, true);
    if style == "bun" {
        bun(m, dome.at(tie, 0.026 * k), 0.04 * k, tie);
        return;
    }
    let mut pts = on.body.to_vec();
    pts.extend_from_slice(&on.skin);
    let rad = Radial::new(&pts, &on.hf, on.hf.neck - 0.5);
    let start = dome.hair(tie, 0.006);
    if style == "braid" {
        let mut tail = hair::tail(&rad, &on.hf, true);
        for uv in &mut tail.uv {
            let along = (uv[1] / 0.12).rem_euclid(2.0) - 1.0;
            *uv = [column(SHEET, uv[0]), 0.3 + 0.18 * along.abs()];
        }
        m.append(&tail);
    } else {
        bundle(m, &on.hf, start, &hair::tail_path(&rad, &on.hf, 0.34, 0.03));
    }
    band(m, start, tie, 0.02 * k);
}

/// A knot: a core of hair and cards wound round it every way, so that its outline is strands.
fn bun(m: &mut Mesh, c: V3, r: f32, axis: V3) {
    let mut core = locks::knot(c, r);
    // the core takes its strands from the opaque half of the texture
    core.uv.iter_mut().for_each(|uv| uv[1] = 0.56 + 0.4 * uv[1]);
    m.append(&core);
    let u = axis.cross(UP).norm();
    let w = axis.cross(u);
    for i in 0..14 {
        // the plane of this winding: tipped against the axis of the knot
        let lean = 0.3 + 0.9 * rnd(i, 23);
        let around = TAU * i as f32 / 14.0;
        let pole = (axis * lean.cos() + (u * around.cos() + w * around.sin()) * lean.sin()).norm();
        let e1 = pole.cross(if pole.y.abs() < 0.9 { UP } else { u }).norm();
        let e2 = pole.cross(e1);
        let from = TAU * rnd(i, 24);
        let off = r * (1.07 + 0.09 * rnd(i, 25));
        let rows: Vec<[(V3, V3); 3]> = (0..=5)
            .map(|k| {
                let s = k as f32 / 5.0;
                let a = from + 2.6 * s;
                let d = e1 * a.cos() + e2 * a.sin();
                let half = r * 0.34 * (1.0 - 0.6 * (2.0 * s - 1.0).powi(2));
                [-1.0f32, 0.0, 1.0].map(|side| {
                    let n = (d * off + pole * (side * half)).norm();
                    let lift = if side == 0.0 { 1.04 } else { 1.0 };
                    (c + n * (off * lift), n)
                })
            })
            .collect();
        strip(m, &rows, STRANDS + i % 2);
    }
}

/// Directions spread evenly over the part of the head that has hair, `inside` radians off the rim.
fn scattered(dome: &Dome, want: usize, inside: f32) -> Vec<V3> {
    let at = |n: usize| -> Vec<V3> {
        (0..n)
            .filter_map(|i| {
                let y = 1.0 - (i as f32 + 0.5) / n as f32 * 1.87;
                let (th, phi) = (y.acos(), (i as f32 * 2.399_963).rem_euclid(TAU) - PI);
                (th < dome.rim(phi) - inside).then(|| dir(&dome.sk, phi, th))
            })
            .collect()
    };
    let mut n = want * 2;
    let mut found = at(n);
    while found.len() < want && n < want * 8 {
        n += want / 4 + 1;
        found = at(n);
    }
    found.truncate(want);
    found
}

/// Pull `to` back so that it does not end more than `over` radians beyond the hairline.
fn within(dome: &Dome, from: V3, to: V3, over: f32) -> V3 {
    let mut t = 1.0;
    loop {
        let d = (from * (1.0 - t) + to * t).norm();
        let (phi, th) = angles(&dome.sk, d);
        if th <= dome.rim(phi) + over || t < 0.2 {
            return d;
        }
        t -= 0.08;
    }
}

/// Cards lying on the cap, running away from `pole` as the cap's strands do.
fn flowing(on: &Wearer<'_>, m: &mut Mesh, pole: V3, count: usize) {
    let dome = &on.dome;
    let sk = &dome.sk;
    let segs = if on.detail > 0.8 { 6 } else { 3 };
    for (i, &d) in scattered(dome, count, 0.12).iter().enumerate() {
        let flow = (pole * -1.0 + d * pole.dot(d)).norm();
        let jit = rnd(i, 2) - 0.5;
        let len = (0.04 + 0.05 * rnd(i, 3)) * sk.k;
        let r = (dome.at(d, 0.0) - sk.centre).len();
        let tip = turn(d, d.cross(flow).norm(), len / r);
        let tip = within(dome, d, turn(tip, d, jit * 0.3), 0.04);
        let root = turn(d, d.cross(flow).norm(), -0.1);
        let extra = [0.0004, 0.0018 + 0.001 * rnd(i, 4), 0.0012];
        let width = (0.022 + 0.01 * rnd(i, 5)) * sk.k;
        let twist = 0.0022 * (rnd(i, 19) - 0.5);
        let bow = 0.16 * (rnd(i, 20) - 0.5);
        dome.card(m, &Card { a: root, b: tip, extra, width, col: STRANDS + i % 2, segs, twist, bow });
    }
}

/// Short cards all along the hairline, so that skin does not end at a line. `back`: the hair is
/// brushed back from it and only its shortest hairs stand out, else it falls over it.
fn fringe(on: &Wearer<'_>, m: &mut Mesh, back: bool) {
    let dome = &on.dome;
    let sk = &dome.sk;
    // points along the rim about 2 cm apart
    let at = |phi: f32| dome.at(dir(sk, phi, dome.rim(phi)), 0.0);
    let mut phi = -PI;
    let mut i = 0;
    let mut last = at(phi);
    let mut run = 0.0;
    while phi < PI && i < 30 {
        phi += 0.01;
        let p = at(phi);
        run += (p - last).len();
        last = p;
        if run < 0.021 {
            continue;
        }
        run = 0.0;
        let rim = dome.rim(phi);
        let jit = rnd(i, 6) - 0.5;
        let inner = dir(sk, phi - 0.05 * jit, rim - 0.17);
        // the points of the strands towards the skin: their roots end in a straight line
        let over = if back { 0.012 } else { 0.035 };
        let outer = dir(sk, phi + 0.08 * jit, rim + over + 0.025 * rnd(i, 7));
        let width = (0.022 + 0.008 * rnd(i, 8)) * sk.k;
        let extra = [0.0003, 0.001, 0.0004];
        let bow = 0.08 * (rnd(i, 21) - 0.5);
        dome.card(m, &Card { a: inner, b: outer, extra, width, col: WISP, segs: 2, twist: 0.0, bow });
        i += 1;
    }
}

/// Hair drawn back to the tie: cards from near the hairline and from half way.
fn pulled(on: &Wearer<'_>, m: &mut Mesh, tie: V3) {
    let dome = &on.dome;
    let sk = &dome.sk;
    let segs = if on.detail > 0.8 { 6 } else { 3 };
    for i in 0..34 {
        let inner = i >= 17;
        let phi = -PI + TAU * ((i % 17) as f32 + if inner { 1.0 } else { 0.5 }) / 17.0;
        let root = dir(sk, phi, dome.rim(phi) * if inner { 0.55 } else { 0.93 });
        let gap = root.dot(tie).clamp(-1.0, 1.0).acos();
        if gap < 0.25 {
            continue;
        }
        let t = (0.8 / gap).min(1.0);
        let tip = (root * (1.0 - t) + tie * t).norm();
        let width = (0.022 + 0.008 * rnd(i, 9)) * sk.k;
        let extra = [0.0004, 0.0016, 0.0012];
        let twist = 0.0016 * (rnd(i, 19) - 0.5);
        dome.card(m, &Card { a: root, b: tip, extra, width, col: STRANDS + i % 2, segs, twist, bow: 0.0 });
    }
}

/// Curls: many short bent cards with curly hair, turned every way and arching off the cap.
fn ringlets(on: &Wearer<'_>, m: &mut Mesh) {
    let dome = &on.dome;
    let sk = &dome.sk;
    let segs = if on.detail > 0.8 { 5 } else { 3 };
    for (i, &d) in scattered(dome, 84, -0.03).iter().enumerate() {
        let any = d.cross(if d.y.abs() < 0.9 { UP } else { sk.fwd }).norm();
        let flow = turn(any, d, rnd(i, 10) * TAU);
        let r = (dome.at(d, 0.0) - sk.centre).len();
        let half = (0.015 + 0.006 * rnd(i, 11)) * sk.k / r;
        let axis = d.cross(flow).norm();
        let a = within(dome, d, turn(d, axis, -half), 0.03);
        let b = within(dome, d, turn(d, axis, half), 0.03);
        let stand = 0.002 + 0.006 * rnd(i, 12);
        let width = (0.024 + 0.008 * rnd(i, 13)) * sk.k;
        let extra = [0.0005, stand, stand * 0.45];
        let twist = 0.004 * (rnd(i, 19) - 0.5);
        let bow = (0.5 + rnd(i, 20)) * half * if i % 2 == 0 { 0.5 } else { -0.5 };
        dome.card(m, &Card { a, b, extra, width, col: STRANDS + i % 3, segs, twist, bow });
    }
}

/// Long hair: the curtain behind, and cards from the parting that hang over it.
fn hanging(on: &Wearer<'_>, m: &mut Mesh, rad: &Radial, end: f32) {
    let (dome, hf) = (&on.dome, &on.hf);
    let sk = &dome.sk;
    let below = HeadFrame { crown: hf.c.y + 0.045, ..*hf };
    let curtain = hair::curtain(rad, &below, end, on.detail * 0.6);
    const N: usize = 20;
    for i in 0..N {
        // angle seen from above: 0 = back, +-pi = face; cards stay inside the curtain's edge
        let t = (i as f32 / (N - 1) as f32 - 0.5) * 2.0 * 1.5;
        let phi = if t >= 0.0 { PI - t } else { -PI - t };
        let jit = rnd(i, 14) - 0.5;
        let root = dir(sk, phi.signum() * (0.5 + 0.4 * t.abs().min(1.2)), 0.12 + 0.06 * jit);
        let knee = dir(sk, phi, (dome.rim(phi) - 0.12).min(1.75));
        let mid = (root + knee).norm();
        let lift = 0.001 + 0.002 * rnd(i, 16);
        let mut path: Vec<(V3, V3)> = [root, (root + mid).norm(), mid, (mid + knee).norm(), knee]
            .iter()
            .map(|&d| (dome.hair(d, lift), dome.normal(d)))
            .collect();
        let start = path[path.len() - 1].0;
        let dy = 0.048 / on.detail.max(0.5);
        let mut y = start.y - dy;
        while y > start.y - 0.6 {
            let t = hair::gathered(hf, t, y);
            let out = hf.fwd * -t.cos() + hf.side * t.sin();
            let Some(r) = curtain_radius(&curtain, hf, t, y) else { break };
            let wave = 0.0015 * (y * 38.0 + i as f32 * 1.7).sin();
            path.push((hf.c + out * (r + 0.004 + lift + wave) + UP * (y - hf.c.y), out));
            y -= dy;
        }
        // every third one ends higher, so the ends are not cut in one line
        path.truncate(path.len() - usize::from(i % 3 == 1));
        hung_card(m, &path, (0.042 + 0.014 * rnd(i, 15)) * sk.k, STRANDS + i % 2);
    }
    m.append(&sheet(curtain));
}

/// Three locks a side from the parting over the top of the ear and down in front of the shoulder.
fn front_locks(on: &Wearer<'_>, m: &mut Mesh, rad: &Radial, end: f32) {
    let (dome, hf) = (&on.dome, &on.hf);
    let sk = &dome.sk;
    for i in 0..6 {
        let (turned, nth) = (if i < 3 { 1.0f32 } else { -1.0 }, i % 3);
        // each one starts further back than the one before and covers its edge
        let deep = 0.12 * nth as f32;
        // (around the head from the front, down from the top, off the cap): the last one over the ear
        let guide = [
            (0.45, 0.32 + deep, 0.001),
            (0.95 + deep, 0.8 + deep, 0.002),
            (1.3 + deep, 1.2 + deep, 0.006),
            (1.5 + deep, 1.55, 0.016),
        ];
        let mut path: Vec<(V3, V3)> = guide
            .iter()
            .map(|&(phi, th, off)| {
                let d = dir(sk, turned * phi, th);
                (dome.hair(d, off), dome.normal(d))
            })
            .collect();
        let start = path[path.len() - 1].0;
        let from = start - hf.c;
        let (x0, z0) = (from.dot(hf.side), from.dot(hf.fwd));
        let low = (end + 0.04 + 0.03 * rnd(i, 22)).min(start.y - 0.06);
        const DOWN: usize = 8;
        // how far to the front the body reaches beside the middle, at a height
        let chest = |x: f32, y: f32| {
            (0..48)
                .map(|j| PI * (0.5 + 0.5 * j as f32 / 48.0))
                .map(|t| (rad.at(t, y), t))
                .filter(|&(r, t)| (r * t.sin() - x.abs()).abs() < 0.014)
                .fold(f32::MIN, |m, (r, t)| m.max(-r * t.cos()))
        };
        for k in 1..=DOWN {
            let s = k as f32 / DOWN as f32;
            let y = start.y + (low - start.y) * s;
            // straight down, a little towards the middle, and in front of the shoulder onto the chest
            let x = x0 * (1.0 - 0.12 * s);
            let ahead = z0 + [0.03, 0.022, 0.01][nth] * smooth(0.0, 0.45, s);
            let z = ahead.max(chest(x, y) + 0.006 + 0.003 * nth as f32);
            // the card turns its face to the front on the way down: edge-on it reads as a wire
            let out =
                (hf.side * x0.signum() * (1.0 - 0.75 * smooth(0.0, 0.6, s)) + hf.fwd * smooth(0.0, 0.6, s)).norm();
            path.push((hf.c + hf.side * x + hf.fwd * z + UP * (y - hf.c.y), out));
        }
        // no corner where the lock leaves the head
        for _ in 0..2 {
            let old = path.clone();
            for k in 1..path.len() - 1 {
                path[k].0 = old[k].0 * 0.5 + (old[k - 1].0 + old[k + 1].0) * 0.25;
                path[k].1 = (old[k].1 * 2.0 + old[k - 1].1 + old[k + 1].1).norm();
            }
        }
        let width = [0.05, 0.046, 0.054][nth];
        hung_card(m, &path, width * sk.k, STRANDS + i % 2);
    }
}

/// A card along free points (position, outward).
fn hung_card(m: &mut Mesh, path: &[(V3, V3)], width: f32, col: usize) {
    let rows: Vec<[(V3, V3); 3]> = (0..path.len())
        .map(|k| {
            let (p, out) = path[k];
            let along = path[(k + 1).min(path.len() - 1)].0 - path[k.saturating_sub(1)].0;
            let across = along.cross(out).norm();
            let s = k as f32 / (path.len() - 1) as f32;
            let half = width * 0.5 * (1.0 - 0.35 * s * s);
            [-1.0f32, 0.0, 1.0].map(|w| {
                let ridge = if w == 0.0 { 0.0025 } else { 0.0 };
                (p + across * (w * half) + out * ridge, (out + across * (w * 0.2)).norm())
            })
        })
        .collect();
    strip(m, &rows, col);
}

/// Give the curtain the sheet of the texture: across by column, down to its ragged end.
fn sheet(mut curtain: Mesh) -> Mesh {
    // a column is the points that share their u
    let mut span: FastMap<u32, (f32, f32)> = FastMap::default();
    for (uv, p) in curtain.uv.iter().zip(&curtain.pos) {
        let e = span.entry(uv[0].to_bits()).or_insert((p.y, p.y));
        *e = (e.0.min(p.y), e.1.max(p.y));
    }
    for (uv, p) in curtain.uv.iter_mut().zip(&curtain.pos) {
        let (y0, y1) = span[&uv[0].to_bits()];
        let s = (y1 - p.y) / (y1 - y0).max(0.01);
        let ping = ((uv[0] * 9.0).rem_euclid(2.0) - 1.0).abs();
        *uv = [column(SHEET, ping), 0.495 - 0.48 * s];
    }
    curtain
}

/// A ponytail: a bundle of cards that starts at the tie and follows the path down the back.
fn bundle(m: &mut Mesh, hf: &HeadFrame, tie: V3, path: &[(V3, f32)]) {
    // every other point is enough for a smooth fall
    let mut line: Vec<(V3, f32)> = vec![(tie, 0.012)];
    line.extend(path.iter().skip(2).step_by(3).copied());
    for i in 0..18 {
        // twelve cards outside, six inside
        let a = TAU * i as f32 / if i < 12 { 12.0 } else { 6.0 } + rnd(i, 17);
        let deep = if i < 12 { 0.85 } else { 0.35 };
        let len = line.len() - (rnd(i, 18) * 1.8) as usize;
        let rows: Vec<[(V3, V3); 3]> = (0..len)
            .map(|k| {
                let (p, r) = line[k];
                let along = (line[(k + 1).min(line.len() - 1)].0 - line[k.saturating_sub(1)].0).norm();
                let out = hf.side * a.cos() + along.cross(hf.side).norm() * a.sin();
                let across = along.cross(out).norm();
                let centre = p + out * (r * deep);
                let half = (r * 0.62).max(0.008);
                [-1.0f32, 0.0, 1.0].map(|s| {
                    let bend = if s == 0.0 { r * 0.2 } else { 0.0 };
                    (centre + across * (s * half) + out * bend, (out + across * (s * 0.5)).norm())
                })
            })
            .collect();
        strip(m, &rows, STRANDS + i % 2);
    }
}

/// The tie: a short ring round the hair where the tail starts.
fn band(m: &mut Mesh, at: V3, axis: V3, r: f32) {
    let u = axis.cross(UP).norm();
    let w = axis.cross(u);
    let base = m.pos.len() as u32;
    let n = 12u32;
    for (k, d) in [-0.005f32, 0.006].into_iter().enumerate() {
        for i in 0..n {
            let a = TAU * i as f32 / n as f32;
            let out = u * a.cos() + w * a.sin();
            m.pos.push(at + out * r + axis * d);
            m.nrm.push(out);
            m.uv.push([column(SHEET, i as f32 / n as f32), 0.49 - 0.03 * k as f32]);
        }
    }
    for i in 0..n {
        let (a, b) = (base + i, base + (i + 1) % n);
        m.idx.extend_from_slice(&[a, b, a + n, b, b + n, a + n]);
    }
}
