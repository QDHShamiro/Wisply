//! What keeps the walls of a room from looking bare: a skirting board, pictures or a shelf and a
//! standing lamp, chosen by the seed. Boxes only, a few dozen triangles to a room.

use super::Room;
use crate::lang::kit::building::facade::Hole;
use crate::lang::kit::building::{Spec, stairs_fit};
use crate::math::hash32;

/// Wall numbers as in `facade`: front, back, right, left.
const FRONT: usize = 0;
const BACK: usize = 1;
const RIGHT: usize = 2;
const LEFT: usize = 3;

const SKIRT: [f32; 2] = [0.08, 0.016];

/// Canvas, what is painted on it below, and the accent.
const PAINT: [[&str; 3]; 4] = [
    ["#a9c3d6 rough=0.9", "#5f7d4a rough=0.9", "#e8c15a rough=0.9"],
    ["#e6dcc6 rough=0.9", "#9b4a36 rough=0.9", "#2f4858 rough=0.9"],
    ["#d9b9a0 rough=0.9", "#3d5a80 rough=0.9", "#f2efe6 rough=0.9"],
    ["#2e3d4f rough=0.9", "#b98b3c rough=0.9", "#d8d2c4 rough=0.9"],
];

impl Room<'_> {
    pub(super) fn decorate(&mut self, s: &Spec, holes: &[Hole], floor: usize, x: f32, z: f32) {
        // the wall spans its openings take, along x on front and back and along z on the sides
        let taken = |side: usize, low: f32, high: f32| -> Vec<[f32; 2]> {
            let face = s.face(side);
            let mut spans: Vec<[f32; 2]> = holes
                .iter()
                .filter(|h| h.side == side && h.floor == floor && h.y0 < self.y + high && h.y1 > self.y + low)
                .map(|h| {
                    let at = |u: f32| {
                        let p = face.p(u, 0.0, 0.0);
                        if side < RIGHT { p.x } else { p.z }
                    };
                    let (a, b) = (at(h.u - h.w / 2.0), at(h.u + h.w / 2.0));
                    [a.min(b), a.max(b)]
                })
                .collect();
            spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
            spans
        };
        let skirt: Vec<(usize, Vec<[f32; 2]>)> =
            [FRONT, BACK, RIGHT, LEFT].map(|side| (side, taken(side, -0.05, 0.1))).into();
        let high = [taken(RIGHT, 1.1, 2.1), taken(BACK, 1.1, 2.1)];

        self.part("skirting", "#f3efe6 rough=0.5");
        for (side, cuts) in skirt {
            let end = if side < RIGHT { x } else { z - SKIRT[1] };
            let mut from = -end;
            for [a, b] in cuts.into_iter().chain([[end, end]]) {
                if a.min(end) - from > 0.03 {
                    self.on_wall(side, [x, z], [from, a.min(end)], [0.0, SKIRT[0]], [0.0, SKIRT[1]]);
                }
                from = from.max(b);
            }
        }

        let seed = hash32(s.seed ^ hash32(floor as u32 + 1));
        let mut shelf = seed & 1 == 0;
        let back = (!stairs_fit(s)).then_some((BACK, x, &high[1], &[0.5f32][..]));
        let walls = [Some((RIGHT, z, &high[0], &[0.3f32, 0.72][..])), back];
        for (n, (side, half, cuts, spots)) in walls.into_iter().flatten().enumerate() {
            let mut used = cuts.clone();
            for (i, &spot) in spots.iter().enumerate() {
                let r = hash32(seed ^ (n * 8 + i + 1) as u32);
                let wide = [0.5, 0.64, 0.82][r as usize % 3];
                let mid = -half + 2.0 * half * spot + ((r >> 8) % 5) as f32 * 0.06 - 0.12;
                // the nearest free place to where it should hang
                let free =
                    [0.0, 0.25, -0.25, 0.5, -0.5, 0.75, -0.75, 1.0, -1.0].into_iter().map(|d| mid + d).find(|&c| {
                        let (a, b) = (c - wide / 2.0 - 0.12, c + wide / 2.0 + 0.12);
                        a > -half + 0.1 && b < half - 0.1 && !used.iter().any(|u| u[0] < b && u[1] > a)
                    });
                let Some(c) = free else { continue };
                used.push([c - wide / 2.0, c + wide / 2.0]);
                if std::mem::take(&mut shelf) {
                    self.wall_shelf(side, [x, z], c, wide + 0.1);
                } else {
                    self.picture(side, [x, z], c, wide, r >> 3);
                }
            }
        }
    }

    /// A box on a wall: `along` it, `up` from the floor and `out` into the room.
    fn on_wall(&mut self, side: usize, room: [f32; 2], along: [f32; 2], up: [f32; 2], out: [f32; 2]) {
        let [x, z] = room;
        match side {
            FRONT => self.block(along, up, [z - out[1], z - out[0]]),
            BACK => self.block(along, up, [-z + out[0], -z + out[1]]),
            RIGHT => self.block([x - out[1], x - out[0]], up, along),
            _ => self.block([-x + out[0], -x + out[1]], up, along),
        }
    }

    fn picture(&mut self, side: usize, room: [f32; 2], c: f32, wide: f32, pick: u32) {
        let tall = wide * [0.68, 0.8, 1.2][pick as usize % 3];
        let tall = tall.min(0.72);
        let (y0, y1) = (1.56 - tall / 2.0, 1.56 + tall / 2.0);
        let paint = PAINT[(pick >> 4) as usize % PAINT.len()];
        let (a, b) = (c - wide / 2.0, c + wide / 2.0);
        self.part("frames", if pick & 8 == 0 { "oak" } else { "#2b2522 rough=0.4" });
        self.on_wall(side, room, [a, b], [y0, y1], [0.0, 0.028]);
        self.part(&format!("canvas{}", (pick >> 4) % 4), paint[0]);
        self.on_wall(side, room, [a + 0.035, b - 0.035], [y0 + 0.035, y1 - 0.035], [0.027, 0.032]);
        self.part(&format!("paint{}", (pick >> 4) % 4), paint[1]);
        let land = y0 + tall * (0.3 + 0.04 * ((pick >> 7) % 4) as f32);
        self.on_wall(side, room, [a + 0.036, b - 0.036], [y0 + 0.036, land], [0.031, 0.034]);
        self.part(&format!("accent{}", (pick >> 4) % 4), paint[2]);
        let sun = a + wide * (0.22 + 0.13 * ((pick >> 10) % 5) as f32);
        self.on_wall(side, room, [sun, sun + wide * 0.16], [y1 - tall * 0.36, y1 - tall * 0.18], [0.031, 0.035]);
    }

    fn wall_shelf(&mut self, side: usize, room: [f32; 2], c: f32, wide: f32) {
        let (a, b) = (c - wide / 2.0, c + wide / 2.0);
        self.part("wall_shelf", "oak");
        self.on_wall(side, room, [a, b], [1.42, 1.45], [0.0, 0.22]);
        for (i, mat) in ["#8e3b34 rough=0.8", "#3f6a58 rough=0.8", "#c79a46 rough=0.8"].iter().enumerate() {
            self.part(&format!("books{i}"), mat);
            let from = a + 0.05 + i as f32 * 0.047;
            self.on_wall(side, room, [from, from + 0.042], [1.45, 1.65 + 0.025 * ((i * 2) % 3) as f32], [0.02, 0.18]);
        }
        self.part("vase", "#b5523b rough=0.3");
        self.on_wall(side, room, [b - 0.19, b - 0.08], [1.45, 1.62], [0.05, 0.16]);
    }
}
