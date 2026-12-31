//! The house kit on top of `room`: `storey` stacks another floor with the same plan, `roof`,
//! `stairs`, `balcony` and `chimney` finish it, `fill` puts frames, glass and door leaves into
//! openings. Everything is exact boxes and prisms that only touch, never share a visible face.

use super::roof::{Roof, RoofKind};
use super::stairs::{hole, steps};
use super::{RoomSpec, f, split_opts};
use crate::diag::Diag;
use crate::lang::{Frame, Interp, Line, Res, lines_of};
use crate::math::{Xf, v3};
use crate::mesh::Raw;
use crate::scene::{MeshData, Prim};
use std::fmt::Write;
use std::sync::Arc;

const MAX_STOREYS: u32 = 60;
/// Thickness of the floor finish on an upper storey.
const FINISH: f32 = 0.02;

/// A rectangle in the plan: x0, x1, z0, z1.
pub(super) type Rect = [f32; 4];

#[derive(Clone, Debug, Default)]
pub(crate) struct House {
    /// 0 = ground floor
    pub(super) level: u32,
    /// height of this storey's floor above the ground floor
    pub(super) base: f32,
    /// thickness of the floor slab under an upper storey
    pub(super) slab: f32,
    /// another storey follows: its slab is the ceiling
    pub(super) covered: bool,
    /// stair holes in this storey's floor
    pub(super) holes: Vec<Rect>,
    pub(super) stairs: Vec<Stairs>,
    pub(super) balconies: Vec<Balcony>,
    pub(super) roof: Option<Roof>,
    pub(super) chimneys: Vec<(f32, f32, f32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Flights {
    Straight,
    L,
    U,
}

#[derive(Clone, Debug)]
pub(super) struct Stairs {
    pub kind: Flights,
    /// -1/1 in x and z: the corner it stands in
    pub corner: (f32, f32),
    /// the first wall runs along x (n or s), else along z
    pub along_x: bool,
    pub width: f32,
    line: Line,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Balcony {
    side: usize,
    w: f32,
    d: f32,
    at: f32,
}

pub(super) fn solid_box(src: &mut String, c: [f32; 3], s: [f32; 3]) {
    let _ =
        writeln!(src, "  box {} {} {} at {} {} {} bevel 0.0005", f(s[0]), f(s[1]), f(s[2]), f(c[0]), f(c[1]), f(c[2]));
}

/// A box from the rectangle `r` in the plan and the heights y0..y1.
fn slab_box(src: &mut String, r: Rect, y0: f32, y1: f32) {
    if r[1] - r[0] > 1e-4 && r[3] - r[2] > 1e-4 && y1 - y0 > 1e-4 {
        let c = [(r[0] + r[1]) / 2.0, (y0 + y1) / 2.0, (r[2] + r[3]) / 2.0];
        solid_box(src, c, [r[1] - r[0], y1 - y0, r[3] - r[2]]);
    }
}

/// `area` without the holes, as rectangles (row by row along x).
pub(super) fn without(area: Rect, holes: &[Rect]) -> Vec<Rect> {
    let cuts = |a: f32, b: f32, i: usize| {
        let mut v: Vec<f32> = holes.iter().flat_map(|h| [h[i], h[i + 1]]).filter(|x| *x > a && *x < b).collect();
        v.extend([a, b]);
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-4);
        v
    };
    let (xs, zs) = (cuts(area[0], area[1], 0), cuts(area[2], area[3], 2));
    let mut out = Vec::new();
    for z in zs.windows(2) {
        let mut run: Option<Rect> = None;
        for x in xs.windows(2) {
            let (cx, cz) = ((x[0] + x[1]) / 2.0, (z[0] + z[1]) / 2.0);
            let open = holes.iter().any(|h| cx > h[0] && cx < h[1] && cz > h[2] && cz < h[3]);
            match (&mut run, open) {
                (Some(r), false) => r[1] = x[1],
                (None, false) => run = Some([x[0], x[1], z[0], z[1]]),
                (_, true) => out.extend(run.take()),
            }
        }
        out.extend(run);
    }
    out
}

impl RoomSpec {
    /// The name of this storey's parts: `house`, `house2`, ...
    pub(super) fn storey_name(&self) -> String {
        match self.house.level {
            0 => self.name.clone(),
            k => format!("{}{}", self.name, k + 1),
        }
    }

    /// Floor of an upper storey (with the stair holes); false on the ground floor.
    pub(super) fn upper_floor(&self, src: &mut String) -> bool {
        let h = &self.house;
        if h.level == 0 {
            return false;
        }
        let n = self.storey_name();
        let (w, d, t) = (self.w / 2.0, self.d / 2.0, self.t);
        let outer = [-w - t, w + t, -d - t, d + t];
        let _ = writeln!(src, "part {n}_slab mat={}", self.wall_mat);
        for r in without(outer, &h.holes) {
            slab_box(src, r, -h.slab, -FINISH);
        }
        // the ring under the walls, so the finish does not show outside
        for r in without(outer, &[[-w, w, -d, d]]) {
            slab_box(src, r, -FINISH, 0.0);
        }
        let _ = writeln!(src, "part {n}_floor mat={}", self.floor_mat);
        for r in without([-w, w, -d, d], &h.holes) {
            slab_box(src, r, -FINISH, 0.0);
        }
        true
    }

    /// Ceiling: none below another storey or a flat roof, with holes above stairs on the top one.
    pub(super) fn ceiling_source(&self, src: &mut String) {
        let flat = self.house.roof.as_ref().is_some_and(|r| r.kind == RoofKind::Flat);
        if !self.ceiling || self.house.covered || flat {
            return;
        }
        let n = self.storey_name();
        let (w, d, h) = (self.w / 2.0, self.d / 2.0, self.h);
        let holes: Vec<Rect> =
            self.house.stairs.iter().filter_map(|s| hole(&steps(self, s, h + 0.2).ok()?, h)).collect();
        let _ = writeln!(src, "part {n}_ceiling mat={}", self.wall_mat);
        for r in without([-w, w, -d, d], &holes) {
            slab_box(src, r, h, h + 0.05);
        }
    }

    /// Stairs, balconies and chimneys as part source; errors go to `diags`.
    pub(super) fn fittings(&self, src: &mut String, diags: &mut Vec<Diag>) {
        let n = self.storey_name();
        let house = &self.house;
        let rise = |next: bool| if next { self.h + self.floor.max(0.2) } else { self.h + 0.2 };
        for (i, s) in house.stairs.iter().enumerate() {
            match steps(self, s, rise(house.covered)) {
                Ok(list) => {
                    let _ = writeln!(src, "part {n}_stairs{} mat={}", i + 1, self.floor_mat);
                    // over the stairwell of the flight below a step cannot reach down to the floor:
                    // it keeps a slab under its tread, so the flight carries itself from its foot
                    let meets = |r: &Rect, h: &Rect| {
                        r[0] < h[1] - 1e-3 && r[1] > h[0] + 1e-3 && r[2] < h[3] - 1e-3 && r[3] > h[2] + 1e-3
                    };
                    let open = list.iter().any(|(r, _)| house.holes.iter().any(|h| meets(r, h)));
                    let step = list.iter().map(|s| s.1).fold(f32::MAX, f32::min);
                    for (r, top) in list {
                        let under = top - step - 0.12;
                        slab_box(src, r, if open && under > 0.2 { under } else { 0.0 }, top);
                    }
                }
                Err(msg) => {
                    let hint = "use `stairs u`, a smaller width= or a bigger room";
                    diags.push(Diag::error(&s.line.file, s.line.no, 1, msg, hint));
                }
            }
        }
        for (i, b) in house.balconies.iter().enumerate() {
            balcony(src, self, &format!("{n}_balcony{}", i + 1), *b);
        }
        let top = self.roof_height();
        for (i, &(x, z, s)) in house.chimneys.iter().enumerate() {
            let (y0, y1) = (self.h + 0.06, top(x, z) + 0.6);
            let _ = writeln!(src, "part {n}_chimney{} mat=brick", i + 1);
            solid_box(src, [x, (y0 + y1) / 2.0, z], [s, y1 - y0, s]);
            let _ = writeln!(src, "part {n}_chimney{}_cap mat=concrete", i + 1);
            solid_box(src, [x, y1 - 0.01, z], [s + 0.1, 0.08, s + 0.1]);
        }
    }
}

/// Slab with posts and a hand rail outside the wall, at the storey's floor.
fn balcony(src: &mut String, r: &RoomSpec, name: &str, b: Balcony) {
    let ns = b.side < 2;
    let out = if b.side == 0 || b.side == 3 { -1.0 } else { 1.0 };
    let face = if ns { r.d / 2.0 } else { r.w / 2.0 } + r.t;
    // u along the wall, v outwards from its face
    let rect = |u0: f32, u1: f32, v0: f32, v1: f32| -> Rect {
        let (p, q) = (out * (face + v0), out * (face + v1));
        let (p, q) = (p.min(q), p.max(q));
        if ns { [u0, u1, p, q] } else { [p, q, u0, u1] }
    };
    let (u0, u1, d) = (b.at - b.w / 2.0, b.at + b.w / 2.0, b.d);
    let _ = writeln!(src, "part {name} mat=concrete");
    slab_box(src, rect(u0, u1, 0.0, d), -0.15, 0.0);
    let _ = writeln!(src, "part {name}_rail mat=iron");
    let post =
        |src: &mut String, u: f32, v: f32| slab_box(src, rect(u - 0.012, u + 0.012, v - 0.012, v + 0.012), 0.0, 0.97);
    let n = ((b.w - 0.06) / 0.12).ceil().max(1.0) as usize;
    for i in 0..=n {
        post(src, u0 + 0.03 + (b.w - 0.06) * i as f32 / n as f32, d - 0.03);
    }
    let side = ((d - 0.06) / 0.12).ceil().max(1.0) as usize;
    for i in 1..side {
        let v = (d - 0.03) * i as f32 / side as f32;
        post(src, u0 + 0.03, v);
        post(src, u1 - 0.03, v);
    }
    // the side rails end where the front rail starts
    slab_box(src, rect(u0, u1, d - 0.06, d), 0.95, 1.0);
    slab_box(src, rect(u0, u0 + 0.06, 0.0, d - 0.06), 0.95, 1.0);
    slab_box(src, rect(u1 - 0.06, u1, 0.0, d - 0.06), 0.95, 1.0);
}

impl Interp<'_> {
    /// `storey`, `roof`, `stairs`, `balcony`, `chimney`: all belong to the `room` above them.
    pub(crate) fn house_stmt(&mut self, l: &Line, kind: &str) -> Res<()> {
        if self.room.is_none() {
            let msg = format!("{kind} needs a room line above it");
            return Err(self.err(l, &l.toks[0], msg, "room house 8 6 2.6"));
        }
        match kind {
            "storey" => self.storey(l),
            "roof" => self.roof(l),
            "stairs" => self.stairs(l),
            "balcony" => self.balcony(l),
            _ => self.chimney(l),
        }
    }

    /// `storey [h] [wall=MAT] [floormat=MAT]`: the next floor up, same plan.
    fn storey(&mut self, l: &Line) -> Res<()> {
        let usage = "storey 2.6 (height; then its door/window lines)";
        let (pos, o) = split_opts(l, 1);
        let Some(mut low) = self.room.take() else { return Ok(()) };
        let h = match pos.first() {
            Some(t) => self.num(l, t),
            None => Ok(low.h),
        };
        let h = match h {
            Ok(h) if (0.3..=50.0).contains(&h) && low.house.level + 1 < MAX_STOREYS => h,
            _ => {
                self.room = Some(low);
                let msg = format!("storey needs a height of 0.3..50 m and at most {MAX_STOREYS} storeys");
                return Err(self.err(l, &l.toks[0], msg, usage));
            }
        };
        let mut up = low.clone();
        let slab = low.floor.max(0.2);
        up.h = h;
        up.open.clear();
        if let Some((v, _)) = o.get("wall") {
            up.wall_mat = v.clone();
        }
        if let Some((v, _)) = o.get("floormat") {
            up.floor_mat = v.clone();
        }
        up.house = House {
            level: low.house.level + 1,
            base: low.house.base + low.h + slab,
            slab,
            holes: low.house.stairs.iter().filter_map(|s| hole(&steps(&low, s, low.h + slab).ok()?, low.h)).collect(),
            roof: low.house.roof.take(),
            chimneys: std::mem::take(&mut low.house.chimneys),
            ..House::default()
        };
        low.house.covered = true;
        self.room = Some(low);
        self.flush_room();
        self.room = Some(up);
        self.cur = None;
        Ok(())
    }

    /// `roof gable|hip|flat|shed [pitch=35] [over=0.4] [mat=terracotta] [ridge=x|z]`
    fn roof(&mut self, l: &Line) -> Res<()> {
        let usage = "roof gable pitch=35 over=0.4 mat=terracotta (gable hip flat shed)";
        let (pos, o) = split_opts(l, 1);
        let kind = match pos.first().map(|t| t.s.to_ascii_lowercase()).as_deref() {
            None | Some("gable") => RoofKind::Gable,
            Some("hip") => RoofKind::Hip,
            Some("flat") => RoofKind::Flat,
            Some("shed") => RoofKind::Shed,
            Some(_) => return Err(self.err(l, &pos[0], "roof is gable, hip, flat or shed", usage)),
        };
        let (pitch, over) = match kind {
            RoofKind::Gable => (35.0, 0.4),
            RoofKind::Hip => (30.0, 0.4),
            RoofKind::Shed => (12.0, 0.3),
            RoofKind::Flat => (0.0, 0.0),
        };
        let pitch = self.opt_num(l, &o, "pitch", pitch)?;
        let over = self.opt_num(l, &o, "over", over)?;
        if kind != RoofKind::Flat && !(5.0..=70.0).contains(&pitch) || !(0.0..=3.0).contains(&over) {
            return Err(self.err(l, &l.toks[0], "pitch must be 5..70 degrees, over 0..3 m", usage));
        }
        let ridge_x = o.get("ridge").map(|(v, _)| !v.eq_ignore_ascii_case("z"));
        let mat = o.get("mat").map_or_else(|| "terracotta".into(), |(v, _)| v.clone());
        if let Some(r) = self.room.as_mut() {
            r.house.roof = Some(Roof { kind, pitch, over, mat, ridge_x });
        }
        Ok(())
    }

    /// `stairs [straight|l|u] [nw|ne|sw|se] [along=n] [width=0.9]`: up to the next storey.
    fn stairs(&mut self, l: &Line) -> Res<()> {
        let usage = "stairs u nw width=0.9 (straight l u; corner nw ne sw se)";
        let (pos, o) = split_opts(l, 1);
        let (mut kind, mut corner) = (Flights::Straight, (-1.0, -1.0));
        for t in &pos {
            match t.s.to_ascii_lowercase().as_str() {
                "straight" => kind = Flights::Straight,
                "l" => kind = Flights::L,
                "u" => kind = Flights::U,
                "nw" => corner = (-1.0, -1.0),
                "ne" => corner = (1.0, -1.0),
                "sw" => corner = (-1.0, 1.0),
                "se" => corner = (1.0, 1.0),
                _ => return Err(self.err(l, t, format!("stairs do not know '{}'", t.s), usage)),
            }
        }
        let width = self.opt_num(l, &o, "width", 0.9)?;
        if !(0.5..=4.0).contains(&width) {
            return Err(self.err(l, &l.toks[0], "stairs width must be 0.5..4 m", usage));
        }
        let along = o.get("along").map(|(v, _)| v.to_ascii_lowercase());
        let Some(r) = self.room.as_mut() else { return Ok(()) };
        let along_x = match along.as_deref() {
            Some("n" | "s") => true,
            Some("w" | "e") => false,
            _ => r.w >= r.d,
        };
        if r.house.stairs.len() < 8 {
            r.house.stairs.push(Stairs { kind, corner, along_x, width, line: l.clone() });
        }
        Ok(())
    }

    /// `balcony n|s|e|w width [depth] [at=0]`
    fn balcony(&mut self, l: &Line) -> Res<()> {
        let usage = "balcony s 2.4 1.0 at=0 (side, width, depth)";
        let (pos, o) = split_opts(l, 1);
        let side = pos.first().and_then(|t| ["n", "s", "e", "w"].iter().position(|s| t.s.eq_ignore_ascii_case(s)));
        let (Some(side), Some(w)) = (side, pos.get(1)) else {
            return Err(self.err(l, &l.toks[0], "balcony needs side and width", usage));
        };
        let w = self.num(l, w)?;
        let d = match pos.get(2) {
            Some(t) => self.num(l, t)?,
            None => 1.0,
        };
        let at = self.opt_num(l, &o, "at", 0.0)?;
        if !(0.4..=50.0).contains(&w) || !(0.3..=5.0).contains(&d) || !(-100.0..=100.0).contains(&at) {
            return Err(self.err(l, &l.toks[0], "balcony width must be 0.4..50 m, depth 0.3..5 m", usage));
        }
        if let Some(r) = self.room.as_mut()
            && r.house.balconies.len() < 32
        {
            r.house.balconies.push(Balcony { side, w, d, at });
        }
        Ok(())
    }

    /// `chimney x z [size]`
    fn chimney(&mut self, l: &Line) -> Res<()> {
        let usage = "chimney 2 -1 0.5 (x z in the room plan, size)";
        let (pos, _) = split_opts(l, 1);
        if pos.len() < 2 {
            return Err(self.err(l, &l.toks[0], "chimney needs x and z", usage));
        }
        let (x, z) = (self.num(l, &pos[0])?, self.num(l, &pos[1])?);
        let s = match pos.get(2) {
            Some(t) => self.num(l, t)?,
            None => 0.5,
        };
        if !(-200.0..=200.0).contains(&x) || !(-200.0..=200.0).contains(&z) || !(0.2..=3.0).contains(&s) {
            return Err(self.err(l, &l.toks[0], "chimney is out of range", usage));
        }
        if let Some(r) = self.room.as_mut()
            && r.house.chimneys.len() < 16
        {
            r.house.chimneys.push((x, z, s));
        }
        Ok(())
    }

    /// Run the source of a room's parts at the height of its storey, then add the roof solids.
    pub(super) fn build_room(&mut self, r: &RoomSpec, src: &str) {
        let outer = self.part_outer.clone();
        let raised = r.house.base != 0.0;
        if raised {
            self.frames.push(Frame { copies: vec![Xf::translate(v3(0.0, r.house.base, 0.0))], mat: None });
        }
        self.part_outer = vec![Xf::IDENTITY];
        self.run_at(&r.line, src);
        let n = r.storey_name();
        for (part, mat, mesh) in r.roof_solids() {
            self.mesh_part(&r.line, &format!("{n}_{part}"), &mat, mesh);
        }
        if raised {
            self.frames.pop();
        }
        // bodies need a new `part` after a room
        self.cur = None;
        self.part_outer = outer;
    }

    /// A part holding one ready mesh: written as a box line, then given its shape.
    pub(crate) fn mesh_part(&mut self, at: &Line, name: &str, mat: &str, mesh: impl Into<Arc<Raw>>) {
        self.mesh_part_far(at, name, mat, mesh.into(), None);
    }

    /// [`Self::mesh_part`] with a lighter mesh of the same thing for far away.
    pub(crate) fn mesh_part_far(&mut self, at: &Line, name: &str, mat: &str, mesh: Arc<Raw>, far: Option<Arc<Raw>>) {
        let before = self.scene.parts.len();
        self.run_at(at, &format!("part {name} mat={mat}\n  box 1 1 1\n"));
        if self.scene.parts.len() > before
            && let Some(b) = self.scene.parts.last_mut().and_then(|p| p.bodies.first_mut())
        {
            b.prim = Prim::Mesh(MeshData(mesh, far));
        }
    }

    pub(super) fn run_at(&mut self, at: &Line, src: &str) {
        let mut lines = lines_of(&at.file, src);
        for x in lines.iter_mut() {
            x.no = at.no;
        }
        self.run(&lines);
    }
}
