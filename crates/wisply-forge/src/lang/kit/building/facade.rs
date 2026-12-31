//! The walls of a `building` and everything that sits on them: which opening goes where, windows
//! with reveals, sills and what is behind the glass, the entrance, balconies, shop fronts, the
//! base course and the cornices. Faces of two solids never share a plane: trim reaches a few
//! millimetres into the opening or back into the wall.

use super::super::house::without;
use super::geo::{Face, Kit};
use super::{PLINTH, Spec, Style, WALL};
use crate::math::v3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Window,
    Door,
    BackDoor,
    French,
    Shop,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Hole {
    pub side: usize,
    pub floor: usize,
    pub bay: usize,
    pub kind: Kind,
    /// centre along the wall
    pub u: f32,
    pub w: f32,
    pub y0: f32,
    pub y1: f32,
    /// room beside it for a pair of shutters
    pub shutters: bool,
}

fn balcony_bay(s: &Spec, bays: usize, bay: usize, floor: usize) -> bool {
    if !s.balcony || floor == 0 {
        return false;
    }
    let mid = bay % 2 == bays / 2 % 2;
    match s.style {
        Style::Town => match s.balconies % 3 {
            0 => mid,
            1 => !mid,
            _ => floor == 1,
        },
        // always over the door, where nothing is in the way
        _ => floor == 1 + s.balconies as usize % (s.floors - 1).max(1) && bay == bays / 2,
    }
}

/// Where the openings of all four walls are.
pub(super) fn plan(s: &Spec) -> Vec<Hole> {
    let mut out = Vec::new();
    for side in 0..4 {
        let len = if side < 2 { s.w } else { s.d };
        let usable = len - 1.0;
        let bays = ((usable / s.bay).floor() as usize).clamp(1, 24);
        let pitch = usable / bays as f32;
        if pitch < 0.9 {
            continue;
        }
        let mut ww = (pitch - 0.75).clamp(0.55, 1.2);
        // a house keeps its windows narrow enough for shutters on both sides
        let beside = (pitch - 0.3) / 2.0;
        if s.style == Style::House && beside >= 0.7 {
            ww = ww.min(beside);
        }
        let door_bay = if s.style == Style::Shop { 0 } else { bays / 2 };
        for floor in 0..s.floors {
            let base = PLINTH + floor as f32 * s.h;
            let top = (base + s.h - 0.45).min(base + 2.4);
            for bay in 0..bays {
                let u = -usable / 2.0 + pitch * (bay as f32 + 0.5);
                let mut hole = Hole {
                    side,
                    floor,
                    bay,
                    kind: Kind::Window,
                    u,
                    w: ww,
                    y0: base + s.sill,
                    y1: top,
                    shutters: s.shutters && pitch >= 2.0 * ww + 0.3 - 1e-4,
                };
                match (side, floor) {
                    (0, 0) if bay == door_bay => {
                        (hole.kind, hole.w, hole.y0, hole.y1) =
                            (Kind::Door, 1.1f32.min(pitch - 0.3), base, base + 2.45);
                    }
                    (0, 0) if s.style == Style::Shop => {
                        (hole.kind, hole.w, hole.y0, hole.y1) = (Kind::Shop, pitch - 0.3, base + 0.2, base + 2.4);
                    }
                    (1, 0) if bay == 0 => {
                        (hole.kind, hole.w, hole.y0, hole.y1) =
                            (Kind::BackDoor, 0.95f32.min(pitch - 0.3), base, base + 2.2);
                    }
                    (0, _) if balcony_bay(s, bays, bay, floor) => {
                        (hole.kind, hole.w, hole.y0) = (Kind::French, (pitch - 0.45).clamp(0.6, 1.3), base);
                    }
                    // gable and party walls get fewer windows
                    (2 | 3, _) if bays > 1 && (bay + side + usize::from(bays > 2)) % 2 == 1 => continue,
                    _ => {}
                }
                if hole.y1 - hole.y0 > 0.4 && hole.w > 0.4 {
                    out.push(hole);
                }
            }
        }
    }
    out
}

/// The walls with their openings cut out exactly, floor by floor.
pub(super) fn walls(k: &mut Kit, s: &Spec, holes: &[Hole]) {
    for side in s.sides() {
        let f = s.face(side);
        // side walls end inside the front and back walls
        let half = if side < 2 { s.w / 2.0 } else { s.d / 2.0 - WALL };
        for floor in 0..s.floors {
            let y0 = PLINTH + floor as f32 * s.h;
            let y1 = if floor + 1 == s.floors { s.eaves() } else { y0 + s.h };
            let cut: Vec<[f32; 4]> = holes
                .iter()
                .filter(|h| h.side == side && h.floor == floor)
                .map(|h| [h.u - h.w / 2.0, h.u + h.w / 2.0, h.y0, h.y1])
                .collect();
            for r in without([-half, half, y0, y1], &cut) {
                f.cube(k, "walls", &s.wall, (r[0], r[1]), (r[2], r[3]), (-WALL, 0.0));
            }
        }
    }
}

/// A band around the house: front and back run past the corners, the sides stop at them.
pub(super) fn band(k: &mut Kit, s: &Spec, part: &'static str, mat: &str, y: (f32, f32), proud: f32) {
    for side in s.sides() {
        // the sides stop where the front and back bands begin, or their tops share a plane
        let half = if side < 2 { s.w / 2.0 + proud } else { s.d / 2.0 - 0.02 };
        s.face(side).cube(k, part, mat, (-half, half), y, (-0.02, proud));
    }
}

/// Base course, string courses, eaves cornice with its little blocks, and corner stones.
pub(super) fn mouldings(k: &mut Kit, s: &Spec) {
    for side in s.sides() {
        let f = s.face(side);
        let half = if side < 2 { s.w / 2.0 + 0.045 } else { s.d / 2.0 };
        // stone blocks with joints, not one smooth slab
        let n = (2.0 * half / 0.85).ceil().max(1.0) as usize;
        let step = 2.0 * half / n as f32;
        let end = if side < 2 { half } else { half - WALL };
        f.cube(k, "plinth", "concrete", (-end, end), (0.0, PLINTH - 0.06), (-WALL, 0.028));
        for i in 0..n {
            let a = -half + i as f32 * step;
            f.cube(
                k,
                "plinth_blocks",
                "#8d887e rough=0.9",
                (a + 0.008, a + step - 0.008),
                (0.02, PLINTH - 0.08),
                (0.0, 0.048),
            );
        }
        f.cube(k, "plinth", "concrete", (-end, end), (PLINTH - 0.06, PLINTH), (-WALL, 0.062));
    }
    for floor in 1..s.floors {
        let y = PLINTH + floor as f32 * s.h;
        band(k, s, "trim", &s.trim, (y - 0.09, y + 0.02), 0.055);
        band(k, s, "trim", &s.trim, (y + 0.02, y + 0.045), 0.085);
    }
    let e = s.eaves();
    band(k, s, "trim", &s.trim, (e - 0.34, e - 0.28), 0.035);
    band(k, s, "trim", &s.trim, (e - 0.2, e - 0.12), 0.09);
    band(k, s, "trim", &s.trim, (e - 0.12, e - 0.001), 0.15);
    for side in s.sides() {
        let f = s.face(side);
        let len = f.len();
        let n = (len / 0.2).floor().max(1.0) as usize;
        k.near(|k| {
            for i in 0..n {
                let u = -len / 2.0 + (i as f32 + 0.5) * len / n as f32;
                f.cube(k, "trim", &s.trim, (u - 0.04, u + 0.04), (e - 0.279, e - 0.2), (-0.01, 0.075));
            }
        });
    }
    k.near(|k| quoins(k, s));
    if s.inside {
        k.far(|k| quoins(k, s));
    } else {
        k.far(|k| quoin_blocks(k, s));
    }
}

/// The corner stones as one block round each corner; it reaches through the wall.
fn quoin_blocks(k: &mut Kit, s: &Spec) {
    if s.style == Style::Shop {
        return;
    }
    let (w, d) = (s.w / 2.0, s.d / 2.0);
    let rows = ((s.eaves() - 0.36 - PLINTH) / 0.32).floor() as usize;
    for row in 0..rows {
        let y = (PLINTH + row as f32 * 0.32 + 0.012, PLINTH + (row + 1) as f32 * 0.32 - 0.012);
        let (a, b) = if row % 2 == 0 { (0.42, 0.26) } else { (0.26, 0.42) };
        for (x, z) in [(-1.0f32, 1.0f32), (1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)] {
            let from = v3(x * (w + 0.024), y.0, z * (d + 0.024));
            k.cube("quoins", &s.trim, from, v3(x * (w - a), y.1, z * (d - b)));
        }
    }
}

fn quoins(k: &mut Kit, s: &Spec) {
    if s.style == Style::Shop {
        return;
    }
    let top = s.eaves() - 0.36;
    let rows = ((top - PLINTH) / 0.32).floor() as usize;
    for row in 0..rows {
        let y = (PLINTH + row as f32 * 0.32 + 0.012, PLINTH + (row + 1) as f32 * 0.32 - 0.012);
        let (long, short) = if row % 2 == 0 { (0.42, 0.26) } else { (0.26, 0.42) };
        for side in s.sides() {
            let f = s.face(side);
            let half = f.len() / 2.0;
            if side < 2 {
                f.cube(k, "quoins", &s.trim, (-half - 0.024, -half + long), y, (-0.015, 0.024));
                f.cube(k, "quoins", &s.trim, (half - long, half + 0.024), y, (-0.015, 0.024));
            } else {
                // start behind the front and back stones
                f.cube(k, "quoins", &s.trim, (-half + 0.016, -half + short), y, (-0.015, 0.024));
                f.cube(k, "quoins", &s.trim, (half - short, half - 0.016), y, (-0.015, 0.024));
            }
        }
    }
}

/// Dark or lit room seen through the glass, with curtains or blinds in front of it.
fn behind(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    let key = (h.side * 1000 + h.floor * 40 + h.bay) as u32;
    let lit = k.rand(key, 1) < s.lit;
    if !s.inside {
        let (part, mat) = match (lit, k.rand(key, 2)) {
            (false, _) => ("dark", "#11151c rough=0.25"),
            (true, x) if x < 0.6 => ("lit", "#ffc474 emit=1.5"),
            (true, _) => ("lit_cool", "#ffe2b0 emit=0.9"),
        };
        f.cube(k, part, mat, (u0, u1), (h.y0, h.y1), (-WALL + 0.001, -WALL + 0.012));
    }
    let (part, mat) = match (k.rand(key, 3) * 4.0) as u32 {
        0 => ("curtain_white", "#e9e4da rough=0.9"),
        1 => ("curtain_red", "#8e3b34 rough=0.9"),
        2 => ("curtain_blue", "#4a6076 rough=0.9"),
        _ => ("curtain_ochre", "#b98e46 rough=0.9"),
    };
    let top = h.y1 - 0.05;
    let folds = |k: &mut Kit, from: f32, to: f32, low: f32| {
        let n = ((to - from) / 0.05).round().max(1.0) as usize;
        let step = (to - from) / n as f32;
        k.near(|k| {
            for i in 0..n {
                let a = from + i as f32 * step;
                // one sheet in zigzag: each fold starts where the last one ends, or light shows between
                let (from, to) = if i % 2 == 0 { (-0.215, -0.24) } else { (-0.24, -0.215) };
                f.pleat(k, part, mat, (a, a + step), (low, top), (from, to));
            }
        });
        k.far(|k| f.cube(k, part, mat, (from, to), (low, top), (-0.235, -0.215)));
    };
    match (k.rand(key, 4) * 6.0) as u32 {
        // drawn to both sides
        0 | 1 => {
            let open = h.w * (0.16 + 0.14 * k.rand(key, 5));
            folds(k, u0 + 0.05, u0 + 0.05 + open, h.y0 + 0.04);
            folds(k, u1 - 0.05 - open, u1 - 0.05, h.y0 + 0.04);
        }
        // one side pulled across
        2 => folds(k, u0 + 0.05, u0 + h.w * 0.55, h.y0 + 0.04),
        3 => {
            let low = h.y1 - (h.y1 - h.y0) * (0.35 + 0.65 * k.rand(key, 6));
            let n = ((top - low) / 0.07).floor().max(0.0) as usize;
            k.near(|k| {
                for i in 0..n {
                    let y = top - (i + 1) as f32 * 0.07;
                    f.cube(k, "blinds", "#d8d6cf", (u0 + 0.065, u1 - 0.065), (y, y + 0.045), (-0.205, -0.188));
                }
            });
            let y = (top - n as f32 * 0.07, top);
            k.far(|k| f.cube(k, "blinds", "#d8d6cf", (u0 + 0.065, u1 - 0.065), y, (-0.205, -0.188)));
        }
        4 => {
            let low = h.y1 - (h.y1 - h.y0) * (0.25 + 0.4 * k.rand(key, 6));
            f.cube(k, part, mat, (u0 + 0.055, u1 - 0.055), (low, top), (-0.2, -0.188));
            f.cube(k, "blinds", "#d8d6cf", (u0 + 0.055, u1 - 0.055), (low - 0.03, low), (-0.205, -0.183));
        }
        _ => {}
    }
}

/// Stone surround, head moulding and (for windows) the sill.
fn surround(k: &mut Kit, s: &Spec, h: &Hole, width: f32, sill: bool) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    // never flush with the wall below the hole
    let low = if sill { h.y0 + 0.012 } else { h.y0 + 0.002 };
    f.cube(k, "trim", &s.trim, (u0 - width, u0 + 0.006), (low, h.y1 - 0.006), (-0.015, 0.026));
    f.cube(k, "trim", &s.trim, (u1 - 0.006, u1 + width), (low, h.y1 - 0.006), (-0.015, 0.026));
    f.cube(k, "trim", &s.trim, (u0 - width, u1 + width), (h.y1 - 0.006, h.y1 + width), (-0.017, 0.028));
    f.cube(
        k,
        "trim",
        &s.trim,
        (u0 - width - 0.05, u1 + width + 0.05),
        (h.y1 + width, h.y1 + width + 0.06),
        (-0.022, 0.075),
    );
    // keystone
    f.cube(k, "trim", &s.trim, (h.u - 0.07, h.u + 0.07), (h.y1 - 0.02, h.y1 + width - 0.004), (0.0, 0.048));
    if sill {
        f.cube(k, "sills", "concrete", (u0 - 0.12, u1 + 0.12), (h.y0 - 0.055, h.y0 + 0.012), (-0.11, 0.095));
        f.cube(k, "sills", "concrete", (u0 - 0.09, u1 + 0.09), (h.y0 - 0.1, h.y0 - 0.055), (-0.01, 0.05));
    }
}

/// Rain streaks running down from the ends of a sill.
fn grime(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let key = (h.side * 1000 + h.floor * 40 + h.bay) as u32;
    let y = h.y0 - 0.1;
    for i in 0..6u32 {
        let end = if i % 2 == 0 { -1.0 } else { 1.0 };
        let u = h.u + end * (h.w / 2.0 + 0.09 - 0.075 * (i / 2) as f32 * (0.4 + k.rand(key, 20 + i)));
        // lengths in 5 mm steps plus the streak's own millimetre, so no two bottoms line up
        let len = (0.12 + 0.6 * k.rand(key, 30 + i).powi(2)) * if i < 2 { 1.0 } else { 0.55 };
        let len = (len * 200.0).floor() / 200.0 + 0.0006 * i as f32;
        let (top, low) = (0.014 + 0.02 * k.rand(key, 40 + i), 0.004);
        // streaks overlap, so each has its own front, back and top
        let v = 0.0008 + 0.0004 * i as f32;
        let back = -0.001 - 0.0004 * i as f32;
        let y = y - 0.0003 * i as f32;
        let q = |u: f32, y: f32, v: f32| f.p(u, y, v);
        let c = [
            q(u - low, y - len, back),
            q(u + low, y - len, back),
            q(u + low, y - len, v),
            q(u - low, y - len, v),
            q(u - top, y, back),
            q(u + top, y, back),
            q(u + top, y, v),
            q(u - top, y, v),
        ];
        if i < 2 {
            k.block("grime", &s.grime, c);
        } else {
            k.near(|k| k.block("grime", &s.grime, c));
        }
    }
}

fn shutters(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let w = h.w / 2.0;
    for (a, b) in
        [(h.u - h.w / 2.0 - 0.1 - w, h.u - h.w / 2.0 - 0.1), (h.u + h.w / 2.0 + 0.1, h.u + h.w / 2.0 + 0.1 + w)]
    {
        let (y0, y1) = (h.y0 + 0.02, h.y1 - 0.01);
        f.cube(k, "shutters", &s.door, (a, a + 0.05), (y0, y1), (0.012, 0.05));
        f.cube(k, "shutters", &s.door, (b - 0.05, b), (y0, y1), (0.012, 0.05));
        let mid = (y0 + y1) / 2.0;
        for (lo, hi) in [(y0, y0 + 0.07), (mid - 0.035, mid + 0.035), (y1 - 0.07, y1)] {
            f.cube(k, "shutters", &s.door, (a + 0.05, b - 0.05), (lo, hi), (0.012, 0.048));
        }
        // louvres lean outwards
        for (from, to) in [(y0 + 0.07, mid - 0.035), (mid + 0.035, y1 - 0.07)] {
            let n = ((to - from) / 0.075).floor().max(1.0) as usize;
            let step = (to - from) / n as f32;
            for i in 0..n {
                let y = from + i as f32 * step;
                let q = [[y + 0.008, 0.038], [y + 0.022, 0.052], [y + step, 0.026], [y + step - 0.014, 0.012]];
                f.wedge(k, "shutters", &s.door, (a + 0.051, b - 0.051), q);
            }
        }
        for y in [y0 + 0.18, y1 - 0.18] {
            let hinge = if a < h.u { (b - 0.02, b + 0.06) } else { (a - 0.06, a + 0.02) };
            f.cube(k, "iron", "iron", hinge, (y - 0.015, y + 0.015), (0.045, 0.058));
        }
    }
}

fn flower_box(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0 + 0.02, h.u + h.w / 2.0 - 0.02);
    let y = h.y0 - 0.14;
    f.cube(k, "boxes", "#6e4a30 rough=0.8", (u0, u1), (y - 0.16, y), (0.06, 0.25));
    for u in [u0 + 0.12, u1 - 0.12] {
        f.cube(k, "iron", "iron", (u - 0.012, u + 0.012), (y - 0.185, y - 0.16), (0.01, 0.23));
    }
    let n = ((u1 - u0) / 0.085).floor().max(1.0) as usize;
    let key = (h.side * 1000 + h.floor * 40 + h.bay) as u32;
    let flower = match (k.rand(key, 9) * 3.0) as u32 {
        0 => ("flowers_red", "#c23b32 rough=0.7"),
        1 => ("flowers_pink", "#d9698f rough=0.7"),
        _ => ("flowers_yellow", "#e2b83a rough=0.7"),
    };
    k.far(|k| f.cube(k, "leaves", "#3f6b2c rough=0.8", (u0 + 0.02, u1 - 0.02), (y - 0.01, y + 0.045), (0.075, 0.235)));
    for i in 0..n * 3 {
        let t = i as u32;
        let u = u0 + 0.05 + (u1 - u0 - 0.1) * k.rand(key + t, 10);
        let v = 0.09 + 0.14 * k.rand(key + t, 11);
        let up = 0.01 + 0.09 * k.rand(key + t, 12);
        let r = 0.03 + 0.025 * k.rand(key + t, 13);
        k.near(|k| k.blob("leaves", "#3f6b2c rough=0.8", f.p(u, y + up * 0.6, v), r));
        if i % 2 == 0 {
            let c = f.p(u + 0.02, y + up + 0.025, v + 0.01);
            k.near(|k| k.blob(flower.0, flower.1, c, 0.018));
            if i % 6 == 0 {
                let r = v3(0.024, 0.024, 0.024);
                k.far(|k| k.cube(flower.0, flower.1, c - r, c + r));
            }
        }
    }
}

/// Frame, mullion, transom and glass, set back in the reveal.
fn sashes(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    let fr = "frames";
    let low = if h.kind == Kind::French { 0.12 } else { 0.065 };
    f.cube(k, fr, &s.frame, (u0, u0 + 0.065), (h.y0, h.y1), (-0.175, -0.108));
    f.cube(k, fr, &s.frame, (u1 - 0.065, u1), (h.y0, h.y1), (-0.175, -0.108));
    f.cube(k, fr, &s.frame, (u0 + 0.065, u1 - 0.065), (h.y1 - 0.065, h.y1), (-0.175, -0.108));
    f.cube(k, fr, &s.frame, (u0 + 0.065, u1 - 0.065), (h.y0, h.y0 + low), (-0.175, -0.108));
    let t = h.y0 + (h.y1 - h.y0) * 0.68;
    if h.w > 0.75 {
        f.cube(k, fr, &s.frame, (h.u - 0.028, h.u + 0.028), (h.y0 + low, h.y1 - 0.065), (-0.168, -0.112));
        f.cube(k, fr, &s.frame, (u0 + 0.065, h.u - 0.028), (t - 0.02, t + 0.02), (-0.163, -0.117));
        f.cube(k, fr, &s.frame, (h.u + 0.028, u1 - 0.065), (t - 0.02, t + 0.02), (-0.163, -0.117));
        // handles
        f.cube(k, "brass", "brass", (h.u - 0.012, h.u + 0.012), (h.y0 + 0.55, h.y0 + 0.67), (-0.112, -0.09));
    } else {
        f.cube(k, fr, &s.frame, (u0 + 0.065, u1 - 0.065), (t - 0.02, t + 0.02), (-0.163, -0.117));
    }
    f.cube(k, "glass", s.glass(), (u0 + 0.05, u1 - 0.05), (h.y0 + 0.05, h.y1 - 0.05), (-0.146, -0.138));
}

fn window(k: &mut Kit, s: &Spec, h: &Hole) {
    behind(k, s, h);
    sashes(k, s, h);
    surround(k, s, h, 0.09, true);
    grime(k, s, h);
    let key = (h.side * 1000 + h.floor * 40 + h.bay) as u32;
    if h.shutters {
        k.near(|k| shutters(k, s, h));
        k.far(|k| {
            let (f, w) = (s.face(h.side), h.w / 2.0);
            for a in [h.u - 2.0 * w - 0.1, h.u + w + 0.1] {
                f.cube(k, "shutters", &s.door, (a, a + w), (h.y0 + 0.02, h.y1 - 0.01), (0.012, 0.046));
            }
        });
    }
    if h.side == 0 && k.rand(key, 8) < if h.floor == 0 { 0.3 } else { 0.5 } {
        flower_box(k, s, h);
    }
}

/// Wall lantern next to a door.
fn lantern(k: &mut Kit, f: &Face, u: f32, y: f32) {
    f.cube(k, "iron", "iron", (u - 0.05, u + 0.05), (y - 0.08, y + 0.12), (-0.01, 0.025));
    f.cube(k, "iron", "iron", (u - 0.014, u + 0.014), (y + 0.09, y + 0.115), (0.025, 0.15));
    f.cube(k, "glow", "#ffd28a emit=2.5", (u - 0.055, u + 0.055), (y - 0.09, y + 0.07), (0.085, 0.195));
    for (du, dv) in [(-0.062, 0.078), (0.05, 0.078), (-0.062, 0.19), (0.05, 0.19)] {
        f.cube(k, "iron", "iron", (u + du, u + du + 0.012), (y - 0.095, y + 0.075), (dv, dv + 0.012));
    }
    f.cube(k, "iron", "iron", (u - 0.08, u + 0.08), (y + 0.069, y + 0.095), (0.062, 0.222));
    f.cube(k, "iron", "iron", (u - 0.065, u + 0.065), (y - 0.11, y - 0.089), (0.075, 0.205));
}

/// Steps up to the threshold, with a hand rail on each side.
fn steps(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let half = h.w / 2.0 + 0.32;
    let n = (PLINTH / 0.17).ceil() as usize;
    let rise = PLINTH / n as f32;
    let landing = 0.75;
    f.cube(k, "steps", "concrete", (h.u - half, h.u + half), (0.0, PLINTH - 0.04), (0.06, landing - 0.03));
    f.cube(
        k,
        "step_tops",
        "#b3aea4 rough=0.85",
        (h.u - half - 0.02, h.u + half + 0.02),
        (PLINTH - 0.04, PLINTH),
        (0.062, landing),
    );
    for i in 1..n {
        let top = PLINTH - i as f32 * rise;
        let a = landing + (i - 1) as f32 * 0.29;
        f.cube(k, "steps", "concrete", (h.u - half, h.u + half), (0.0, top - 0.04), (a - 0.03, a + 0.26));
        f.cube(
            k,
            "step_tops",
            "#b3aea4 rough=0.85",
            (h.u - half - 0.02, h.u + half + 0.02),
            (top - 0.04, top),
            (a, a + 0.29),
        );
    }
    let end = landing + (n - 1) as f32 * 0.29;
    for u in [h.u - half + 0.05, h.u + half - 0.05] {
        f.rod(k, "iron", "iron", [u, PLINTH - 0.01, landing - 0.04], [u, PLINTH + 0.92, landing - 0.04], 0.02, 8);
        f.rod(k, "iron", "iron", [u, 0.002, end - 0.06], [u, 0.92, end - 0.06], 0.02, 8);
        f.rod(k, "iron", "iron", [u, PLINTH + 0.92, 0.0], [u, PLINTH + 0.92, landing - 0.04], 0.025, 8);
        f.rod(k, "iron", "iron", [u, PLINTH + 0.92, landing - 0.04], [u, 0.92, end - 0.06], 0.025, 8);
        k.blob("iron", "iron", f.p(u, PLINTH + 0.92, landing - 0.04), 0.03);
        k.blob("iron", "iron", f.p(u, 0.94, end - 0.06), 0.032);
    }
    f.cube(k, "mat", "#4b4038 rough=1", (h.u - 0.35, h.u + 0.35), (PLINTH - 0.006, PLINTH + 0.012), (0.12, 0.52));
}

/// Panelled leaf with fanlight, canopy on brackets, lantern and house number.
fn entrance(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    let leaf_top = (h.y0 + 2.08).min(h.y1 - 0.2);
    f.cube(k, "frames", &s.frame, (u0, u0 + 0.07), (h.y0, h.y1), (-0.215, -0.12));
    f.cube(k, "frames", &s.frame, (u1 - 0.07, u1), (h.y0, h.y1), (-0.215, -0.12));
    f.cube(k, "frames", &s.frame, (u0 + 0.07, u1 - 0.07), (h.y1 - 0.07, h.y1), (-0.215, -0.12));
    f.cube(k, "frames", &s.frame, (u0 + 0.07, u1 - 0.07), (leaf_top, leaf_top + 0.07), (-0.215, -0.115));
    f.cube(k, "frames", &s.frame, (h.u - 0.018, h.u + 0.018), (leaf_top + 0.07, h.y1 - 0.07), (-0.19, -0.14));
    f.cube(k, "glass", s.glass(), (u0 + 0.06, u1 - 0.06), (leaf_top + 0.06, h.y1 - 0.06), (-0.17, -0.162));
    // with a hall behind it the fanlight shows what is outside, like any window
    if !s.inside {
        f.cube(k, "lit", "#ffc474 emit=1.5", (u0, u1), (leaf_top + 0.02, h.y1), (-WALL + 0.001, -WALL + 0.012));
    }
    f.cube(k, "door", &s.door, (u0 + 0.072, u1 - 0.072), (h.y0 + 0.012, leaf_top - 0.004), (-0.21, -0.155));
    let half = (h.w - 0.144) / 2.0;
    for side in [-1.0f32, 1.0] {
        let c = h.u + side * half / 2.0;
        for (a, b) in [(0.14, 0.82), (0.98, 1.9)] {
            let y = (h.y0 + a, (h.y0 + b).min(leaf_top - 0.1));
            let w = half / 2.0 - 0.07;
            f.cube(k, "door", &s.door, (c - w, c + w), y, (-0.156, -0.142));
            f.cube(k, "door", &s.door, (c - w + 0.04, c + w - 0.04), (y.0 + 0.04, y.1 - 0.04), (-0.143, -0.132));
        }
    }
    f.cube(k, "brass", "brass", (h.u - 0.14, h.u + 0.14), (h.y0 + 0.87, h.y0 + 0.93), (-0.156, -0.145));
    f.rod(k, "brass", "brass", [u1 - 0.17, h.y0 + 1.02, -0.158], [u1 - 0.17, h.y0 + 1.02, -0.09], 0.016, 8);
    k.blob("brass", "brass", f.p(u1 - 0.17, h.y0 + 1.02, -0.08), 0.033);
    surround(k, s, h, 0.14, false);
    // canopy: a sloped hood with lead on top, on two brackets
    let y = h.y1 + 0.34;
    let half = h.w / 2.0 + 0.36;
    let q = [[y - 0.02, -0.01], [y - 0.2, 0.82], [y - 0.13, 0.82], [y + 0.07, -0.01]];
    f.wedge(k, "canopy", &s.frame, (h.u - half, h.u + half), q);
    let q = [[y + 0.07, -0.012], [y - 0.13, 0.84], [y - 0.1, 0.84], [y + 0.1, -0.012]];
    f.wedge(k, "canopy_top", "#59636b metal=0.6 rough=0.5", (h.u - half - 0.02, h.u + half + 0.02), q);
    for u in [h.u - half + 0.09, h.u + half - 0.09] {
        let q = [[y - 0.62, -0.016], [y - 0.6, 0.06], [y - 0.17, 0.62], [y - 0.09, -0.016]];
        f.wedge(k, "trim", &s.trim, (u - 0.04, u + 0.04), q);
    }
    let beside = u1 + 0.34;
    lantern(k, &f, beside, h.y0 + 1.95);
    let u = u0 - 0.34;
    f.cube(k, "plate", "#1f3f6e rough=0.35", (u - 0.11, u + 0.11), (h.y0 + 1.72, h.y0 + 1.9), (-0.005, 0.016));
    let number = 1 + (k.rand(7, 77) * 98.0) as u32;
    super::letters(k, &f, &number.to_string(), u, h.y0 + 1.76, 0.1, 0.017);
    // letter box and bell
    f.cube(k, "brass", "brass", (u - 0.06, u + 0.06), (h.y0 + 1.28, h.y0 + 1.38), (-0.005, 0.02));
    if h.kind == Kind::Door {
        steps(k, s, h);
    }
}

fn back_door(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    f.cube(k, "frames", &s.frame, (u0, u0 + 0.06), (h.y0, h.y1), (-0.18, -0.11));
    f.cube(k, "frames", &s.frame, (u1 - 0.06, u1), (h.y0, h.y1), (-0.18, -0.11));
    f.cube(k, "frames", &s.frame, (u0 + 0.06, u1 - 0.06), (h.y1 - 0.06, h.y1), (-0.18, -0.11));
    f.cube(k, "door", &s.door, (u0 + 0.062, u1 - 0.062), (h.y0 + 0.012, h.y1 - 0.062), (-0.17, -0.125));
    f.cube(k, "brass", "brass", (u1 - 0.17, u1 - 0.13), (h.y0 + 1.0, h.y0 + 1.04), (-0.126, -0.08));
    surround(k, s, h, 0.08, false);
    let n = (PLINTH / 0.17).ceil() as usize;
    for i in 0..n {
        let top = PLINTH - i as f32 * PLINTH / n as f32;
        let a = 0.064 + i as f32 * 0.28;
        f.cube(k, "steps", "concrete", (u0 - 0.15, u1 + 0.15), (0.0, top), (a, a + 0.279));
    }
}

fn balcony(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let y = h.y0;
    let half = (h.w / 2.0 + 0.4).min((h.w + 0.75) / 2.0);
    let (a, b) = (h.u - half, h.u + half);
    f.cube(k, "balcony_slab", "concrete", (a, b), (y - 0.14, y - 0.004), (-0.024, 1.0));
    f.cube(k, "trim", &s.trim, (a - 0.02, b + 0.02), (y - 0.1, y - 0.03), (0.09, 1.02));
    for u in [a + 0.16, b - 0.16] {
        let q = [[y - 0.62, -0.014], [y - 0.58, 0.09], [y - 0.141, 0.75], [y - 0.141, -0.014]];
        f.wedge(k, "balcony_slab", "concrete", (u - 0.055, u + 0.055), q);
    }
    let rail = 1.02;
    // posts, hand rail and foot rail
    for (u, v) in [(a + 0.04, 0.96), (b - 0.04, 0.96), (a + 0.04, 0.04), (b - 0.04, 0.04)] {
        f.cube(k, "rail", "iron", (u - 0.025, u + 0.025), (y - 0.004, y + rail), (v - 0.025, v + 0.025));
        k.blob("rail", "iron", f.p(u, y + rail + 0.08, v), 0.035);
    }
    f.cube(k, "handrail", "#6b4a32 rough=0.6", (a, b), (y + rail, y + rail + 0.05), (0.92, 1.0));
    f.cube(k, "handrail", "#6b4a32 rough=0.6", (a, a + 0.08), (y + rail, y + rail + 0.05), (0.0, 0.92));
    f.cube(k, "handrail", "#6b4a32 rough=0.6", (b - 0.08, b), (y + rail, y + rail + 0.05), (0.0, 0.92));
    f.cube(k, "rail", "iron", (a + 0.065, b - 0.065), (y + 0.08, y + 0.11), (0.945, 0.975));
    f.cube(k, "rail", "iron", (a + 0.065, b - 0.065), (y + 0.84, y + 0.865), (0.945, 0.975));
    let n = ((2.0 * half - 0.13) / 0.11).floor().max(1.0) as usize;
    for i in 1..n {
        let u = a + 0.065 + (2.0 * half - 0.13) * i as f32 / n as f32;
        k.near(|k| {
            f.rod(k, "rail", "iron", [u, y + 0.109, 0.96], [u, y + rail + 0.001, 0.96], 0.011, 6);
            k.blob("rail", "iron", f.p(u, y + 0.48, 0.96), 0.022);
        });
        k.far(|k| f.cube(k, "rail", "iron", (u - 0.01, u + 0.01), (y + 0.109, y + rail + 0.001), (0.95, 0.97)));
    }
    for u in [a + 0.04, b - 0.04] {
        f.cube(k, "rail", "iron", (u - 0.015, u + 0.015), (y + 0.08, y + 0.11), (0.066, 0.935));
        for i in 1..8 {
            let v = 0.065 + 0.87 * i as f32 / 8.0;
            k.near(|k| f.rod(k, "rail", "iron", [u, y + 0.109, v], [u, y + rail + 0.001, v], 0.011, 6));
            k.far(|k| {
                f.cube(k, "rail", "iron", (u - 0.01, u + 0.01), (y + 0.109, y + rail + 0.001), (v - 0.01, v + 0.01));
            });
        }
    }
    // a pot with a shrub
    let u = if k.rand(h.floor as u32, h.bay as u32 + 50) < 0.5 { a + 0.22 } else { b - 0.22 };
    k.cone("pots", "terracotta", f.p(u, y - 0.004, 0.75), f.p(u, y + 0.26, 0.75), 0.09, 0.13, 10);
    for i in 0..9 {
        let p =
            f.p(u + 0.1 * (k.rand(i, 51) - 0.5), y + 0.32 + 0.16 * k.rand(i, 52), 0.75 + 0.1 * (k.rand(i, 53) - 0.5));
        k.blob("leaves", "#3f6b2c rough=0.8", p, 0.07);
    }
}

fn french(k: &mut Kit, s: &Spec, h: &Hole) {
    behind(k, s, h);
    sashes(k, s, h);
    surround(k, s, h, 0.09, false);
    balcony(k, s, h);
}

/// Shelves of bread and jars and a counter; unequal things, or it reads as a bar chart.
fn goods(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    for (row, y) in [h.y0 + 0.62, h.y0 + 1.1, h.y0 + 1.55].into_iter().enumerate() {
        f.cube(k, "shelves", "#7a5636 rough=0.8", (u0 + 0.02, u1 - 0.02), (y, y + 0.03), (-0.285, -0.17));
        let top = y + 0.03;
        let mut u = u0 + 0.16;
        let mut i = row as u32 * 97 + h.bay as u32 * 31;
        while u < u1 - 0.16 {
            i += 1;
            let size = 0.8 + 0.4 * k.rand(i, 61);
            match (k.rand(i, 62) * 4.0) as u32 {
                // long loaf
                0 => {
                    let r = 0.045 * size;
                    let ends = [[u - 0.09 * size, top + r, -0.215], [u + 0.09 * size, top + r, -0.215]];
                    f.rod(k, "bread", "#c88438 emit=0.55", ends[0], ends[1], r, 10);
                }
                // round loaves
                1 => {
                    let r = 0.07 * size;
                    k.blob("bread_dark", "#a9662c emit=0.55", f.p(u, top + r * 0.8, -0.22), r);
                }
                // jar with a lid
                2 => {
                    let t = 0.13 * size;
                    f.rod(k, "jars", "#c24a32 emit=0.55", [u, top, -0.22], [u, top + t, -0.22], 0.045, 10);
                    f.rod(k, "lids", "#e9e2cf emit=0.45", [u, top + t, -0.22], [u, top + t + 0.025, -0.22], 0.048, 10);
                }
                // carton
                _ => {
                    let t = 0.11 * size;
                    f.cube(k, "cartons", "#e4c98f emit=0.45", (u - 0.06, u + 0.06), (top, top + t), (-0.265, -0.2));
                }
            }
            u += 0.2 + 0.08 * k.rand(i, 63);
        }
    }
    f.cube(k, "counter", "#8a623f rough=0.7", (u0 + 0.12, u1 - 0.12), (h.y0, h.y0 + 0.38), (-0.27, -0.18));
    f.cube(k, "counter_top", "#e8e2d6 emit=0.25", (u0 + 0.1, u1 - 0.1), (h.y0 + 0.38, h.y0 + 0.42), (-0.285, -0.165));
}

/// Wide display window with a stall riser, awning and goods behind the glass.
fn shop(k: &mut Kit, s: &Spec, h: &Hole) {
    let f = s.face(h.side);
    let (u0, u1) = (h.u - h.w / 2.0, h.u + h.w / 2.0);
    f.cube(k, "lit", "#ffd9a0 emit=1.1", (u0, u1), (h.y0, h.y1), (-WALL + 0.001, -WALL + 0.012));
    goods(k, s, h);
    f.cube(k, "frames", &s.door, (u0, u0 + 0.08), (h.y0, h.y1), (-0.17, -0.07));
    f.cube(k, "frames", &s.door, (u1 - 0.08, u1), (h.y0, h.y1), (-0.17, -0.07));
    f.cube(k, "frames", &s.door, (u0 + 0.08, u1 - 0.08), (h.y1 - 0.08, h.y1), (-0.17, -0.07));
    f.cube(k, "frames", &s.door, (u0 + 0.08, u1 - 0.08), (h.y0, h.y0 + 0.1), (-0.17, -0.06));
    f.cube(k, "frames", &s.door, (u0 + 0.08, u1 - 0.08), (h.y1 - 0.48, h.y1 - 0.43), (-0.15, -0.09));
    f.cube(
        k,
        "shop_glass",
        if s.inside { s.glass() } else { "glass(#585c5e)" },
        (u0 + 0.07, u1 - 0.07),
        (h.y0 + 0.09, h.y1 - 0.07),
        (-0.125, -0.117),
    );
    surround(k, s, h, 0.07, false);
    // striped awning with a scalloped front
    let n = (h.w / 0.2).round().max(1.0) as usize;
    let step = h.w / n as f32;
    let y = h.y1 + 0.22;
    let stripe = ["#9b2f2a rough=0.9", "#2f5c44 rough=0.9", "#2e4a70 rough=0.9", "#a9762c rough=0.9"];
    let stripe = stripe[s.seed as usize % stripe.len()];
    for i in 0..n {
        let a = u0 + i as f32 * step;
        let (part, mat) = if i % 2 == 0 { ("awning_a", stripe) } else { ("awning_b", "#ece5d6 rough=0.9") };
        let q = [[y - 0.02, -0.01], [y - 0.38, 0.95], [y - 0.355, 0.955], [y + 0.01, -0.01]];
        f.wedge(k, part, mat, (a, a + step), q);
        f.cube(k, part, mat, (a, a + step), (y - 0.5, y - 0.381), (0.94, 0.952));
        f.cube(k, part, mat, (a + step * 0.2, a + step * 0.8), (y - 0.55, y - 0.5), (0.94, 0.952));
    }
    for u in [u0 + 0.02, u1 - 0.02] {
        f.rod(k, "iron", "iron", [u, y - 0.6, 0.0], [u, y - 0.37, 0.92], 0.012, 6);
    }
}

pub(super) fn openings(k: &mut Kit, s: &Spec, holes: &[Hole]) {
    for h in holes.iter().filter(|h| s.sides().contains(&h.side)) {
        match h.kind {
            Kind::Window => window(k, s, h),
            Kind::Door => entrance(k, s, h),
            Kind::BackDoor => back_door(k, s, h),
            Kind::French => french(k, s, h),
            Kind::Shop => shop(k, s, h),
        }
    }
}
