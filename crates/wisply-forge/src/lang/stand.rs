//! `on 0.7`, `on seat`, `under 1.2`: a body stands on a height or on another part, so nobody has to add
//! up half heights. `axis=x` lays a round shape or an outline along another axis.

use super::*;

/// `on`/`under` of one line.
#[derive(Clone, Debug)]
pub(super) struct Stand {
    level: Level,
    /// the upper edge goes there, not the lower one
    under: bool,
}

#[derive(Clone, Debug)]
enum Level {
    At(f32),
    Part(String),
}

/// The turn that lays the own axis of a shape along `axis` (0 = x, 1 = y, 2 = z). An outline keeps its
/// height with x (a side view, its x runs along z) and becomes a floor plan with y. `None`: no such axis.
pub(super) fn lay(prim: &Prim, letters: bool, axis: u8) -> Option<Xf> {
    let m = |m: [[i8; 3]; 3]| Some(Xf { m: m.map(|r| r.map(f32::from)), t: V3::ZERO });
    let stays = || Some(Xf::IDENTITY);
    match (prim, axis) {
        (Prim::Cyl { .. } | Prim::Cone { .. } | Prim::Capsule { .. } | Prim::Tube { .. } | Prim::Lathe { .. }, k) => {
            match k {
                0 => m([[0, 1, 0], [-1, 0, 0], [0, 0, 1]]),
                1 => stays(),
                _ => m([[1, 0, 0], [0, 0, -1], [0, 1, 0]]),
            }
        }
        (Prim::Ext { .. } | Prim::Torus { .. } | Prim::Mesh(_), k) => match (k, letters) {
            (0, false) => m([[0, 0, -1], [0, 1, 0], [1, 0, 0]]),
            (1, false) => m([[1, 0, 0], [0, 0, -1], [0, 1, 0]]),
            // letters stay readable: from +X, and from above
            (0, true) => m([[0, 0, 1], [0, 1, 0], [-1, 0, 0]]),
            (1, true) => m([[1, 0, 0], [0, 0, 1], [0, -1, 0]]),
            _ => stays(),
        },
        _ => None,
    }
}

/// How far the shape, placed by `x`, reaches down (`sign` -1) or up (1).
fn reach(prim: &Prim, x: &Xf, sign: f32) -> f32 {
    // the way up, seen from the shape
    let u = v3(x.m[1][0], x.m[1][1], x.m[1][2]);
    let round = |r: f32| r * u.x.hypot(u.z);
    let far = match prim {
        Prim::Sphere { r } => r * u.len(),
        Prim::Cyl { r, h } | Prim::Tube { r, h, .. } => round(*r) + h / 2.0 * u.y.abs(),
        Prim::Capsule { r, h } => r * u.len() + (h / 2.0 - r).max(0.0) * u.y.abs(),
        Prim::Cone { r1, r2, h } => {
            let up = h / 2.0 * u.y * sign;
            (round(*r1) - up).max(round(*r2) + up)
        }
        Prim::Torus { big, r } => big * u.x.hypot(u.y) + r * u.len(),
        Prim::Ext { shape, h } => {
            let flat = |p: [f32; 2]| (p[0] * u.x + p[1] * u.y) * sign;
            outline(shape).map(flat).fold(f32::MIN, f32::max) + h / 2.0 * u.z.abs()
        }
        Prim::Lathe { shape } => outline(shape).map(|p| round(p[0].abs()) + p[1] * u.y * sign).fold(f32::MIN, f32::max),
        Prim::Wedge { w, h, d } => {
            let tip = |y: f32, z: f32| (y * u.y * h + z * u.z * d) / 2.0 * sign;
            w / 2.0 * u.x.abs() + tip(-1.0, -1.0).max(tip(-1.0, 1.0)).max(tip(1.0, -1.0))
        }
        _ => {
            let b = prim.local_bounds().transform(x);
            return if sign > 0.0 { b.max.y } else { b.min.y };
        }
    };
    x.t.y + far * sign
}

fn outline(shape: &Shape2) -> impl Iterator<Item = [f32; 2]> + '_ {
    shape.items.iter().filter(|i| i.op == Op::Add).flat_map(|i| i.polygon(72))
}

impl Interp<'_> {
    /// Is `t` a line of the words `on`/`under` with the place they name?
    pub(super) fn stand(&mut self, l: &Line, t: &Tok, what: Option<&Tok>) -> Res<Option<Stand>> {
        let word = t.s.to_ascii_lowercase();
        let under = word == "under";
        let hint = format!("{word} 0.7  or  {word} seat (a part above this line)");
        let Some(w) = what else {
            return Err(self.err(l, t, format!("{word} needs a height or a part"), hint));
        };
        let name = w.s.trim_matches('"');
        if !self.named(name).is_empty() {
            return Ok(Some(Stand { level: Level::Part(name.to_string()), under }));
        }
        if expr::looks_numeric(name) || expr::eval(name, &ScopeView(&self.scopes)).is_ok() {
            return Ok(Some(Stand { level: Level::At(self.num(l, w)?), under }));
        }
        if matches!(name, "floor" | "ground") {
            return Ok(Some(Stand { level: Level::At(0.0), under }));
        }
        let names: Vec<String> = self.scene.parts.iter().map(|p| p.name.clone()).collect();
        let msg = format!("no part '{name}' above this line");
        match nearest(name, names.iter().map(String::as_str)) {
            Some(n) => {
                self.warn(l, format!("{msg}, using '{n}'"));
                Ok(Some(Stand { level: Level::Part(n.to_string()), under }))
            }
            None => {
                let have = if names.is_empty() || names.len() > 12 {
                    hint
                } else {
                    format!("{word} 0.7, or a part: {}", names.join(" "))
                };
                self.warn_fix(l, format!("{msg}, left where 'at' puts it"), &have);
                Ok(None)
            }
        }
    }

    /// The part of this name, or all parts of the used model or group `name`.
    fn named(&self, name: &str) -> Vec<usize> {
        let near = self.latest(name);
        if let Some(i) = self.scene.parts.iter().rposition(|p| p.name == near) {
            return vec![i];
        }
        let own = |p: &Part| p.name.strip_prefix(name).is_some_and(|r| r.starts_with('_'));
        (0..self.scene.parts.len()).filter(|&i| own(&self.scene.parts[i])).collect()
    }

    /// The surface of the parts at x, z: the highest point, `under` the lowest. Beside them it is their
    /// highest or lowest point at all.
    fn surface(&self, name: &str, x: f32, z: f32, under: bool) -> Option<f32> {
        let sign = if under { -1.0 } else { 1.0 };
        let (mut here, mut all) = (f32::MIN, f32::MIN);
        for i in self.named(name) {
            let part = &self.scene.parts[i];
            let (mut top, mut flat) = (f32::MIN, vec![]);
            for b in part.bodies.iter().filter(|b| b.op == Op::Add) {
                let lb = b.prim.local_bounds();
                for c in &b.copies {
                    let edge = reach(&b.prim, c, sign) * sign;
                    all = all.max(edge);
                    let a = lb.transform(c);
                    let e = 1e-4;
                    if x > a.min.x - e && x < a.max.x + e && z > a.min.z - e && z < a.max.z + e {
                        top = top.max(edge);
                        flat.push(edge);
                    }
                }
            }
            if top == f32::MIN {
                continue;
            }
            if part.bodies.iter().any(|b| matches!(b.prim, Prim::Mesh(_))) {
                here = here.max(top);
                continue;
            }
            // straight towards the part until something is hit; a flat face is exactly where it was written
            let field = crate::sdf::Field::from_part(part);
            let (mut y, end) = (top + 1e-3, if under { -field.bounds.max.y } else { field.bounds.min.y });
            for _ in 0..400 {
                let d = field.dist(v3(x, y * sign, z));
                if d < 2e-5 {
                    let face = flat.iter().copied().find(|f| (f - y).abs() < 2e-4);
                    here = here.max(face.unwrap_or(y));
                    break;
                }
                y -= d * 0.9;
                if y < end {
                    break;
                }
            }
        }
        let y = if here > f32::MIN { here } else { all };
        (y > f32::MIN).then_some(y * sign)
    }

    /// The height `s` asks for at the point `spot`, both as seen inside `outer`.
    fn level(&self, s: &Stand, spot: V3, outer: &Xf) -> f32 {
        match &s.level {
            Level::At(y) => *y,
            Level::Part(name) => {
                let p = outer.apply(spot);
                self.surface(name, p.x, p.z, s.under).map_or(0.0, |y| outer.inverse().apply(v3(p.x, y, p.z)).y)
            }
        }
    }

    /// Move the copies of a body so that their lowest (or highest) edge is where the line says.
    pub(super) fn stand_body(&self, mods: &Mods, prim: &Prim, copies: &mut [Xf]) {
        let (Some(s), Some(first)) = (&mods.on, copies.first()) else { return };
        let outer = self.part_outer.first().copied().unwrap_or_default();
        let want = self.level(s, first.apply(prim.local_bounds().center()), &outer);
        let sign = if s.under { 1.0 } else { -1.0 };
        let prims = || std::iter::once(prim).chain(&self.more_prims);
        let edge = copies.iter().flat_map(|c| prims().map(move |p| reach(p, c, sign) * sign)).fold(f32::MIN, f32::max);
        let up = want - edge * sign;
        copies.iter_mut().for_each(|c| c.t.y += up);
    }

    /// A part, a macro or a used model stands with its own y = 0 on that height.
    pub(super) fn stand_group(&mut self, l: &Line, mods: &mut Mods, outer: &[Xf]) {
        if mods.axis.is_some() {
            self.warn(l, "axis= is for one round shape or outline, not for a group; use rot");
        }
        if let Some(s) = mods.on.take() {
            if s.under {
                self.warn(l, "under is for one shape; a group stands with its y = 0 at that height");
            }
            mods.at.y = self.level(&s, mods.at, &outer.first().copied().unwrap_or_default());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parts(src: &str) -> Scene {
        let p = parse("t.forge", src, &|_| Err(std::io::Error::other("no")), false);
        assert!(p.diags.is_empty(), "{:?}", p.diags);
        p.scene
    }

    /// Lowest and highest point of a part, from its mesh.
    fn span(src: &str, name: &str) -> (f32, f32) {
        let mut s = parts(src);
        s.parts.retain(|p| p.name == name);
        assert_eq!(s.parts.len(), 1, "no {name}");
        let b = crate::pipeline::mesh_scene(&s, &mut Vec::new()).bounds;
        (b.min.y, b.max.y)
    }

    #[test]
    fn every_shape_stands_on_its_height() {
        let shapes = [
            "box 0.2 0.1 0.3",
            "sphere 0.1",
            "cyl 0.05 0.2",
            "cone 0.1 0.02 0.2",
            "cone 0.02 0.1 0.2",
            "capsule 0.05 0.3",
            "torus 0.1 0.02",
            "wedge 0.2 0.1 0.3",
            "tube 0.1 0.01 0.2",
            "ext \"poly 0,0 0.3,0 0,0.2\" 0.1",
            "lathe \"poly 0,0.1 0.1,0.1 0.05,0.4 0,0.4\"",
        ];
        for s in shapes {
            for turn in ["", " rot 0 30 0", " rot 90 0 0", " rot 30 0 50", " axis=x", " axis=z", " scale 1 2 0.5"] {
                if turn.contains("axis") && ["box", "sphe", "wedg"].iter().any(|w| s.starts_with(w)) {
                    continue;
                }
                let (lo, _) = span(&format!("origin keep\npart a\n  {s}{turn} seg 64 on 0.7\n"), "a");
                // an edge has a small rounding of its own, seen when it stands on a corner
                let near = if turn.contains("50") { 4e-3 } else { 1.5e-3 };
                assert!((lo - 0.7).abs() < near, "{s}{turn} on 0.7 starts at {lo}");
                let (_, hi) = span(&format!("origin keep\npart a\n  {s}{turn} seg 64 under 0.7\n"), "a");
                assert!((hi - 0.7).abs() < near, "{s}{turn} under 0.7 ends at {hi}");
            }
        }
    }

    #[test]
    fn a_thing_stands_on_what_is_below_it() {
        let bench = "origin keep\npart bench\n  box 1 0.05 0.4 on 0.4\n  box 1 0.5 0.04 at 0 -0.18 on bench\n  \
                     - box 0.2 0.02 0.2 at 0.3 0 0.05 under bench\n";
        let on = |line: &str, name: &str| span(&format!("{bench}{line}\n"), name);
        // the seat, not the top of the back; the back itself stood on the seat; beside it, the top of all
        assert!((on("part cup\n  cyl 0.04 0.1 at -0.2 0.05 on bench", "cup").0 - 0.45).abs() < 1e-5);
        assert!((on("", "bench").1 - 0.95).abs() < 1e-5);
        assert!((on("part cup\n  cyl 0.04 0.1 at 3 0 on bench", "cup").0 - 0.95).abs() < 1e-5);
        // a part of its own, built from y = 0, and a macro
        assert!(
            (on("part cup on bench at -0.2 0.05\n  cyl 0.04 0.1 on 0\n  sphere 0.02 on cup", "cup").1 - 0.59).abs()
                < 1e-5
        );
        assert!(
            (on("def mug\n  cyl 0.04 0.1 on 0\nend\npart cups\n  mug on bench at -0.2 0.05", "cups").0 - 0.45).abs()
                < 1e-5
        );
        // on a ball
        let ball = "origin keep\npart ball\n  sphere 0.1 on 0\npart hat\n  box 0.02 0.02 0.02 at 0.05 0 on ball\n";
        assert!((span(ball, "hat").0 - (0.1 + (0.01f32 - 0.0025).sqrt())).abs() < 1e-4);
    }

    #[test]
    fn an_outline_can_be_a_side_view_or_a_floor_plan() {
        let b = |src: &str| {
            let s = parts(&format!("part a\n  {src}\n"));
            s.parts[0].bodies[0].prim.local_bounds().transform(&s.parts[0].bodies[0].copies[0])
        };
        let l = "ext \"poly 0,0 0.3,0 0,0.5\" 0.1";
        let side = b(&format!("{l} axis=x"));
        assert_eq!((side.min, side.max), (v3(-0.05, 0.0, 0.0), v3(0.05, 0.5, 0.3)));
        let plan = b(&format!("{l} axis=y"));
        assert_eq!((plan.min, plan.max), (v3(0.0, -0.05, 0.0), v3(0.3, 0.05, 0.5)));
        let rod = b("cyl 0.01 0.6 axis=x");
        assert_eq!((rod.min, rod.max), (v3(-0.3, -0.01, -0.01), v3(0.3, 0.01, 0.01)));
        // a cone keeps its tip at the plus end
        let tip = |a: &str| {
            let s = parts(&format!("part a\n  cone 0.1 0 0.4 axis={a}\n"));
            s.parts[0].bodies[0].copies[0].apply(v3(0.0, 0.2, 0.0))
        };
        assert_eq!((tip("x"), tip("z")), (v3(0.2, 0.0, 0.0), v3(0.0, 0.0, 0.2)));
    }

    #[test]
    fn a_wrong_name_is_told() {
        let p = parse("t.forge", "part a\n  box 1 1 1 on shelf\n", &|_| Err(std::io::Error::other("no")), false);
        assert!(p.diags.iter().any(|d| d.msg.contains("no part 'shelf'")), "{:?}", p.diags);
        assert!(!p.diags.iter().any(|d| d.is_error()), "{:?}", p.diags);
    }
}
