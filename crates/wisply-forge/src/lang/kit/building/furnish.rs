//! What stands in the rooms of a building with `inside`: parts of the built-in library against the
//! walls and near the front windows, so a look through the glass shows a home. Written as forge
//! source, so equal buildings share the meshes and a `def table` of the author wins as everywhere.

mod decor;

use super::super::f;
use super::facade::{Kind, plan};
use super::{PLINTH, Spec, Style, WALL, stairs_fit};
use crate::cine::indoor::Lamp;
use crate::math::v3;
use std::fmt::Write;

/// The furniture as source, and the lamps among it by storey (building coordinates).
pub(super) fn source(s: &Spec, name: &str) -> (String, Vec<(usize, Lamp)>) {
    let (x, z) = (s.w / 2.0 - WALL, s.d / 2.0 - WALL);
    // the back wall belongs to the stairs, the last step before the front to the curtains
    let back = if stairs_fit(s) { -z + 1.15 } else { -z + 0.12 };
    let front = z - 0.3;
    let mut src = String::new();
    let mut lamps = Vec::new();
    if front - back < 1.6 || x < 1.5 {
        return (src, lamps);
    }
    let holes = plan(s);
    for floor in 0..s.floors {
        // the kitchen table stands behind a front window, where the street sees its lamp
        let mut windows: Vec<f32> = holes
            .iter()
            .filter(|h| h.side == 0 && h.floor == floor && h.kind == Kind::Window)
            .map(|h| h.u.clamp(1.4 - x, x - 0.75))
            .collect();
        windows.sort_by(f32::total_cmp);
        let behind = windows.last().copied().unwrap_or(0.0);
        // the left wall carries the kitchen and the bookcase: where its windows are, as spans in z
        let left = holes
            .iter()
            .filter(|h| h.side == 3 && h.floor == floor)
            .map(|h| [h.u - h.w / 2.0, h.u + h.w / 2.0])
            .collect();
        let mut room = Room { src: &mut src, name, y: PLINTH + floor as f32 * s.h, h: s.h, left, lamps: Vec::new() };
        // a big room with everything along its walls looks empty: a group stands in the middle
        let middle = ((back + front) / 2.0).min(front - 2.5);
        let roomy = 4.0 * x * z > 16.0 && x >= 2.6 && middle - 1.0 >= back;
        match floor {
            0 if s.style == Style::Shop => room.shop(x, back, front),
            0 => {
                room.kitchen(x, back, front, behind);
                if roomy {
                    room.seats(1.2, middle, 1.8);
                }
            }
            n if n % 2 == 1 => {
                room.bedroom(x, back, front);
                // a lamp on a cord belongs over a table, or it hangs in the middle of the view
                if roomy {
                    room.table_group(-0.3, middle);
                    room.pendant(-0.3, middle);
                }
            }
            _ => room.living(x, back, front, roomy.then_some(middle)),
        }
        // a standing lamp in the back corner where nothing stands yet; bed and nightstand reach to here
        let bed = (front - 0.75).max(back + 0.75) - 1.3;
        let corner = match floor {
            0 => s.style != Style::Shop,
            n => n % 2 == 1 && bed > back + 0.55,
        };
        if corner {
            room.lamp(x - 0.3, back + 0.3);
        }
        room.decorate(s, &holes, floor, x, z);
        lamps.extend(room.lamps.into_iter().map(|l| (floor, l)));
    }
    (src, lamps)
}

struct Room<'a> {
    src: &'a mut String,
    name: &'a str,
    y: f32,
    h: f32,
    left: Vec<[f32; 2]>,
    lamps: Vec<Lamp>,
}

impl Room<'_> {
    fn part(&mut self, part: &str, mat: &str) {
        let _ = writeln!(self.src, "part {}_{part} mat={mat}", self.name);
    }

    /// One body line: `what at x y z`, with y counted from the floor of the room.
    fn put(&mut self, what: &str, x: f32, y: f32, z: f32, after: &str) {
        let _ = writeln!(self.src, "  {what} at {} {} {} {after}", f(x), f(self.y + y), f(z));
    }

    fn window_at(&self, z: f32, half: f32) -> bool {
        self.left.iter().any(|w| w[0] < z + half && w[1] > z - half)
    }

    /// A rug from corner to corner, thin and clear of the floor's own face.
    fn rug(&mut self, x: [f32; 2], z: [f32; 2]) {
        self.part("rug", "#8a4a3c rough=1");
        self.block(x, [0.001, 0.013], z);
    }

    fn table_group(&mut self, x: f32, z: f32) {
        self.rug([x - 1.0, x + 1.0], [z - 1.0, z + 1.0]);
        self.part("table", "oak");
        self.put("table 1.2 0.8 0.74", x, 0.0, z, "");
        self.part("chairs", "#6e4a30 rough=0.6");
        self.put("chair", x, 0.0, z - 0.63, "");
        self.put("chair", x, 0.0, z + 0.63, "rot 0 180 0");
        self.part("crockery", "#f4f1ea rough=0.25");
        self.put("cup", x - 0.25, 0.74, z + 0.1, "");
    }

    /// A sofa with its back at `x`, a coffee table on a rug in front of it.
    fn seats(&mut self, x: f32, z: f32, long: f32) {
        self.rug([x - 2.0, x - 0.5], [z - 1.0, z + 1.0]);
        self.part("sofa", "#5b6f80 rough=0.95");
        let base = format!("box 0.82 0.24 {} round 0.03", f(long));
        self.put(&base, x - 0.43, 0.2, z, "");
        let rest = format!("box 0.2 0.56 {} round 0.07", f(long - 0.02));
        self.put(&rest, x - 0.13, 0.55, z, "");
        for side in [-1.0, 1.0] {
            self.put("box 0.8 0.34 0.16 round 0.06", x - 0.45, 0.42, z + side * (long / 2.0 - 0.07), "");
            self.put("cushion 0.58 0.14 0.66", x - 0.54, 0.3, z + side * 0.34, "");
        }
        self.part("sofa_legs", "iron");
        for (dx, dz) in [(-0.78, -1.0), (-0.78, 1.0), (-0.08, -1.0), (-0.08, 1.0)] {
            self.put("cyl 0.025 0.1", x + dx, 0.05, z + dz * (long / 2.0 - 0.08), "");
        }
        self.part("coffee_table", "oak");
        self.put("table 0.6 0.95 0.42", x - 1.45, 0.0, z, "");
        self.part("coffee_cup", "#f4f1ea rough=0.25");
        self.put("cup", x - 1.45, 0.42, z + 0.15, "");
    }

    fn kitchen(&mut self, x: f32, back: f32, front: f32, window: f32) {
        let pitch = 0.624;
        let n = (((front - back) / pitch) as usize).min(4);
        let wall = -x + 0.005;
        let at = |i: usize| back + 0.31 + i as f32 * pitch;
        // own carcasses and fronts: the library cabinet and jar have faces that fight each other
        for i in 0..n {
            self.unit("cupboards", wall, [0.075, 0.83], at(i), 0.555, 0.74);
        }
        let run = [at(0) - 0.31, at(n - 1) + 0.31];
        self.part("kick", "iron");
        self.block([wall + 0.01, wall + 0.48], [0.0, 0.077], [run[0] + 0.015, run[1] - 0.015]);
        self.part("worktop", "oak");
        self.block([wall - 0.003, wall + 0.605], [0.828, 0.86], run);
        self.part("sink", "steel");
        self.put("box 0.4 0.012 0.34", -x + 0.31, 0.866, at(n / 2), "");
        self.put("cyl 0.012 0.24", -x + 0.08, 0.98, at(n / 2), "");
        self.put("box 0.18 0.02 0.02", -x + 0.16, 1.1, at(n / 2), "");
        self.part("jars", "#b5523b rough=0.3");
        self.put("cyl 0.055 0.13", -x + 0.17, 0.923, at(0), "");
        self.put("bottle 0.035 0.26", -x + 0.15, 0.86, at(0) + 0.16, "");
        self.part("jar_lids", "steel");
        self.put("cyl 0.058 0.03", -x + 0.17, 0.99, at(0), "");
        // eye level from the street is above the sill: what hangs and stands high shows
        for i in (0..n).filter(|&i| !self.window_at(at(i), 0.36)).collect::<Vec<_>>() {
            self.unit("wall_cupboards", wall, [1.45, 2.11], at(i), 0.325, 1.56);
        }
        let (tx, tz) = (window, (front - 0.65).max((back + front) / 2.0));
        self.part("table", "oak");
        self.put("table 1.2 0.8 0.74", tx, 0.0, tz, "");
        if front - back >= 1.72 {
            self.part("chairs", "#6e4a30 rough=0.6");
            self.put("chair", tx, 0.0, tz - 0.63, "");
            self.put("chair", tx, 0.0, tz + 0.63, "rot 0 180 0");
        }
        self.part("crockery", "#f4f1ea rough=0.25");
        self.put("cup", tx - 0.25, 0.74, tz + 0.1, "");
        self.put("saucer 0.11", tx + 0.2, 0.74, tz - 0.12, "");
        self.pendant(tx, tz);
    }

    fn shop(&mut self, x: f32, back: f32, front: f32) {
        self.part("shelves", "oak");
        let n = (((front - back) / 0.95) as usize).min(5);
        for i in 0..n {
            let zc = back + 0.45 + i as f32 * 0.95;
            self.put("shelf 0.9 1.8 0.32", -x + 0.18, 0.0, zc, "rot 0 90 0");
        }
        self.goods(-x + 0.18, back, n, 0.95, 1.8);
        self.part("counter", "#5a3f2c rough=0.5");
        self.put("box 0.6 0.95 1.4 round 0.02", x - 0.7, 0.475, (back + front) / 2.0, "");
        self.lamp(x - 0.25, front - 0.25);
    }

    fn bedroom(&mut self, x: f32, back: f32, front: f32) {
        let zb = (front - 0.75).max(back + 0.75);
        self.part("bed", "oak");
        self.put("box 1.96 0.3 1.44 round 0.015", x - 1.06, 0.15, zb, "");
        self.put("box 0.06 0.9 1.5 round 0.015", x - 0.05, 0.47, zb, "");
        self.part("bedding", "#ece7dc rough=0.95");
        self.put("cushion 1.9 0.18 1.38", x - 1.05, 0.29, zb, "");
        self.put("pillow 0.36 0.11 0.56", x - 0.36, 0.45, zb - 0.32, "");
        self.put("pillow 0.36 0.11 0.56", x - 0.36, 0.45, zb + 0.32, "");
        self.part("blanket", "#4a6076 rough=0.95");
        self.put("box 1.24 0.07 1.42 round 0.025", x - 1.42, 0.47, zb, "");
        if zb - 1.2 > back {
            self.nightstand(x, zb - 1.0);
        }
        self.bookcase(x, back, front);
    }

    fn living(&mut self, x: f32, back: f32, front: f32, middle: Option<f32>) {
        let long = (front - back - 0.1).min(1.8);
        match middle {
            Some(z) => self.seats(1.2, z, long),
            None => {
                let z = (front - 0.95).max(back + 0.9).min(front - 0.7);
                self.seats(x, z, long);
            }
        }
        self.bookcase(x, back, front);
        if middle.is_some() || front - back > 2.6 {
            self.lamp(x - 0.3, back + 0.3);
        }
    }

    /// A bookcase on the left wall, with books, where no window is.
    fn bookcase(&mut self, x: f32, back: f32, front: f32) {
        let mut zc = (front - 0.8).max(back + 0.42);
        while self.window_at(zc, 0.45) {
            zc -= 0.1;
            if zc < back + 0.42 {
                return;
            }
        }
        self.part("bookcase", "#6e4a30 rough=0.6");
        // clear of the skirting board behind it
        self.put("shelf 0.8 1.6 0.3", -x + 0.17, 0.0, zc, "rot 0 90 0");
        self.goods(-x + 0.18, zc - 0.45, 1, 0.9, 1.6);
    }

    /// A box by its two ends on each axis, y counted from the floor.
    fn block(&mut self, x: [f32; 2], y: [f32; 2], z: [f32; 2]) {
        let size = format!("box {} {} {}", f(x[1] - x[0]), f(y[1] - y[0]), f(z[1] - z[0]));
        let mid = |v: [f32; 2]| (v[0] + v[1]) / 2.0;
        self.put(&size, mid(x), mid(y), mid(z), "");
    }

    /// A kitchen unit on the left wall: carcass, two doors and their handles at height `grip`.
    fn unit(&mut self, part: &str, wall: f32, y: [f32; 2], z: f32, depth: f32, grip: f32) {
        let face = wall + depth;
        self.part(part, "#e9e4d8 rough=0.5");
        self.block([wall, face], y, [z - 0.3, z + 0.3]);
        // the doors stand proud of the carcass with a gap between them, or they read as one box
        self.part(&format!("{part}_doors"), "#f1ede3 rough=0.4");
        for side in [[z - 0.297, z - 0.003], [z + 0.003, z + 0.297]] {
            self.block([face - 0.002, face + 0.018], [y[0] + 0.02, y[1] - 0.02], side);
        }
        self.part(&format!("{part}_handles"), "brass");
        for side in [-0.04, 0.04] {
            self.block([face + 0.014, face + 0.034], [grip - 0.06, grip + 0.06], [z + side - 0.007, z + side + 0.007]);
        }
    }

    /// Beside the head of the bed, against the right wall, with its lamp.
    fn nightstand(&mut self, x: f32, z: f32) {
        self.part("nightstand", "#6e4a30 rough=0.6");
        self.block([x - 0.4, x - 0.005], [0.06, 0.5], [z - 0.21, z + 0.21]);
        self.block([x - 0.37, x - 0.02], [0.0, 0.062], [z - 0.18, z + 0.18]);
        self.block([x - 0.43, x - 0.004], [0.498, 0.522], [z - 0.225, z + 0.225]);
        self.block([x - 0.416, x - 0.398], [0.34, 0.46], [z - 0.19, z + 0.19]);
        self.part("nightlight", "lamp");
        self.put("cone 0.11 0.07 0.17", x - 0.24, 0.66, z, "");
        self.shine(x - 0.24, 0.66, z, 0.25);
        self.part("nightlight_foot", "brass");
        self.put("cyl 0.015 0.07", x - 0.24, 0.55, z, "");
        self.block([x - 0.43, x - 0.414], [0.39, 0.41], [z - 0.012, z + 0.012]);
    }

    /// Books or boxes on `n` shelf units of height `h`, the first one starting at `z0`.
    fn goods(&mut self, x: f32, z0: f32, n: usize, pitch: f32, h: f32) {
        let step = (h - 0.02) / 3.0;
        for (kind, mat) in ["#8e3b34 rough=0.8", "#3f6a58 rough=0.8", "#c79a46 rough=0.8"].iter().enumerate() {
            self.part(&format!("books{kind}"), mat);
            for i in 0..n {
                for level in 0..3 {
                    let from = z0 + 0.14 + i as f32 * pitch + ((level + kind) % 3) as f32 * 0.22;
                    let tall = 0.2 + 0.03 * ((level * 2 + kind + i) % 3) as f32;
                    let y = 0.02 + level as f32 * step + tall / 2.0;
                    self.put(&format!("box 0.2 {} 0.042", f(tall)), x, y, from, "rep 4 0 0 0.048");
                }
            }
        }
    }

    /// A lamp on a cord from the ceiling.
    fn pendant(&mut self, x: f32, z: f32) {
        let cord = self.h - 0.1 - 1.85;
        self.part("cord", "iron");
        self.put(&format!("cyl 0.006 {}", f(cord)), x, 1.85 + cord / 2.0, z, "");
        self.part("pendant", "lamp");
        self.put("cone 0.2 0.07 0.18", x, 1.78, z, "");
        self.shine(x, 1.7, z, 0.8);
    }

    /// A standing lamp.
    fn lamp(&mut self, x: f32, z: f32) {
        self.part("lamp", "iron");
        self.put("cyl 0.15 0.03", x, 0.015, z, "");
        self.put("cyl 0.014 1.42", x, 0.72, z, "");
        self.part("lampshade", "lamp");
        self.put("cone 0.2 0.12 0.26", x, 1.52, z, "");
        self.shine(x, 1.52, z, 1.0);
    }

    /// The light of a lamp that was just put down.
    fn shine(&mut self, x: f32, y: f32, z: f32, power: f32) {
        self.lamps.push(Lamp { at: v3(x, self.y + y, z), power });
    }
}
