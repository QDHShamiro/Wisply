//! Exact cuts: volumes against formulas, inside/outside against the distance field of the same
//! part (an independent evaluator), closed meshes, and the same bytes on every run.
use std::f32::consts::PI;
use wisply_forge::export::glb;
use wisply_forge::math::{V3, v3};
use wisply_forge::mesh::Raw;
use wisply_forge::pipeline::{self, mesh_part_groups};
use wisply_forge::scene::Part;
use wisply_forge::sdf::Field;

fn part(body: &str) -> Part {
    let src = format!("model t\npart a mat=red\n{body}\n");
    let r = wisply_forge::lang::parse("t.forge", &src, &|_| Err(std::io::Error::other("no files")), false);
    assert!(r.diags.iter().all(|d| !d.is_error()), "{body}: {:?}", r.diags.iter().map(|d| &d.msg).collect::<Vec<_>>());
    r.scene.parts[0].clone()
}

/// All groups of the part; they must come from the exact path and be closed.
fn groups(body: &str) -> Vec<(usize, Raw)> {
    let p = part(body);
    let unit = Field::from_part(&p).bounds.size().max_elem();
    let (g, warns) = mesh_part_groups(&p, unit);
    assert!(warns.is_empty(), "{body}: {:?}", warns.iter().map(|d| &d.msg).collect::<Vec<_>>());
    for (_, raw, grid) in &g {
        assert!(!grid, "{body}: went to the grid mesher");
        assert!(raw.is_closed(), "{body}: not closed");
    }
    g.into_iter().map(|(i, r, _)| (i, r)).collect()
}

fn solid(body: &str) -> Raw {
    let mut all = Raw::default();
    groups(body).iter().for_each(|(_, r)| all.append(r));
    all
}

#[track_caller]
fn volume(body: &str, want: f32) -> Raw {
    let r = solid(body);
    let v = r.volume();
    assert!((v - want).abs() <= 2e-4 * want.abs(), "{body}: volume {v:e}, expected {want:e}");
    r
}

/// Area of the polygon that stands for a circle.
fn disc(r: f32, seg: u32) -> f32 {
    seg as f32 / 2.0 * r * r * (2.0 * PI / seg as f32).sin()
}

#[test]
fn thin_walls_keep_their_thickness() {
    // a tray with 2 mm walls and floor
    let r = volume(
        "  box 0.4 0.03 0.25 at 0 0.015 0\n  - box 0.396 0.03 0.246 at 0 0.017 0",
        0.4 * 0.03 * 0.25 - 0.396 * 0.028 * 0.246,
    );
    assert!(r.tri_count() <= 40, "{} triangles", r.tri_count());
    // a hollow box, wall 0.5 mm, in a 1 m model
    volume("  box 1 1 1\n  - box 0.999 0.999 0.999", 1.0 - 0.999f32.powi(3));
    // a cup: both round walls get the same number of flats, so the wall is even
    let (h, n) = (0.1, 64);
    volume(
        &format!("  cyl 0.04 {h} seg {n}\n  - cyl 0.039 {h} at 0 0.002 0 seg {n}"),
        disc(0.04, n) * h - disc(0.039, n) * (h - 0.002),
    );
    let cup = solid("  cyl 0.04 0.1\n  - cyl 0.039 0.1 at 0 0.002 0");
    let near = cup.pos.iter().filter(|p| p.y > 0.04).map(|p| p.x.hypot(p.z)).fold(f32::MAX, f32::min);
    assert!((near - 0.039).abs() < 1e-5, "inner radius {near}");
}

#[test]
fn holes_go_through_and_keep_their_size() {
    // flush with both faces
    volume("  box 0.1 0.02 0.1\n  - cyl 0.01 0.02 seg 32", (0.1 * 0.1 - disc(0.01, 32)) * 0.02);
    // a flange: eight bolt holes and the bore
    let flange = "  cyl 0.06 0.01 seg 96\n  - cyl 0.02 0.03 seg 48\n  - cyl 0.004 0.03 at 0.045 0 0 ring 8 0 seg 24";
    let p = part(flange);
    assert!(p.bodies[2].copies.len() == 8);
    solid(flange);
    // a plate with 15 x 9 holes in one step
    let mut plate = String::from("  box 0.4 0.005 0.25");
    for z in 0..9 {
        plate += &format!("\n  - cyl 0.006 0.02 at -0.175 0 {} rep 15 0.025 0 0 seg 16", -0.1 + 0.025 * z as f32);
    }
    volume(&plate, (0.4 * 0.25 - 135.0 * disc(0.006, 16)) * 0.005);
}

#[test]
fn turned_flush_cuts_leave_no_film() {
    for a in [17, 30, 45, 90, 123] {
        let t = 0.02;
        volume(
            &format!("  box 0.2 {t} 0.1 rot 0 0 {a}\n  - box 0.05 {t} 0.05 rot 0 0 {a}"),
            (0.2 * 0.1 - 0.05 * 0.05) * t,
        );
        // a slot that is open at one side
        volume(&format!("  box 0.2 {t} 0.1 rot {a} 0 0\n  - box 0.2 {t} 0.05 rot {a} 0 0"), 0.2 * 0.05 * t);
    }
}

#[test]
fn intersections_and_the_order_of_lines() {
    volume("  box 0.2 0.2 0.2\n  & box 0.2 0.2 0.2 at 0.1 0.05 0", 0.1 * 0.15 * 0.2);
    // what is added after a cut stays whole
    volume("  box 0.2 0.02 0.2\n  - box 0.1 0.1 0.1\n  box 0.02 0.02 0.02", (0.04 - 0.01 + 0.0004) * 0.02);
    // bodies apart from each other, one cutter through both
    volume("  box 0.1 0.1 0.1 at 0.2 0 0 mirror x\n  - box 1 0.05 0.05", 2.0 * 0.1 * (0.01 - 0.0025));
    // overlapping bodies become one shell
    volume("  box 0.2 0.1 0.1\n  box 0.1 0.2 0.1\n  - box 0.05 0.05 0.2", (0.02 + 0.02 - 0.01 - 0.0025) * 0.1);
    // a taper is cut like it is drawn (the grid mesher ignores it)
    let r = volume("  box 0.2 0.1 0.2 taper 0.5\n  - box 0.02 0.2 0.02", 0.1 / 3.0 * (0.04 + 0.01 + 0.02) - 4e-5);
    assert!((r.bounds().size().x - 0.2).abs() < 1e-6);
}

#[test]
fn materials_stay_apart() {
    // the smaller body stays whole, the plate makes room for it, the hole goes through both
    let g = groups("  box 0.2 0.02 0.2\n  box 0.05 0.02 0.05 mat blue\n  - box 0.01 0.1 0.01");
    assert_eq!(g.iter().map(|g| g.0).collect::<Vec<_>>(), [0, 1]);
    let want = [(0.04 - 0.0025) * 0.02, (0.0025 - 0.0001) * 0.02];
    for ((_, r), w) in g.iter().zip(want) {
        assert!((r.volume() - w).abs() < 2e-4 * w, "{} {w}", r.volume());
    }
}

#[test]
fn a_part_that_is_cut_away_does_no_harm() {
    let p = part("  box 0.1 0.1 0.1\n  - box 0.2 0.2 0.2");
    assert!(mesh_part_groups(&p, 0.1).0.iter().all(|g| g.1.tri.is_empty()));
    let (m, _) =
        pipeline::build_model("t.forge", "model t\npart a\n  box 0.1 0.1 0.1\n  - box 0.2 0.2 0.2\npart b\n  box 1\n");
    assert!(m.is_some_and(|m| m.tri_count() > 0));
}

#[test]
fn blends_still_use_the_grid() {
    let (g, _) = mesh_part_groups(
        &{
            let mut p = part("  box 0.2 0.2 0.2\n  - sphere 0.1 at 0 0.1 0");
            p.blend = 0.02;
            p
        },
        0.2,
    );
    assert!(g.iter().all(|g| g.2 && g.1.is_closed()));
}

struct Rng(u32);

impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.0 >> 8) as f32 / (1u32 << 24) as f32
    }
    fn of(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.next()
    }
    fn body(&mut self) -> String {
        let (a, b, c) = (self.of(0.05, 0.3), self.of(0.05, 0.3), self.of(0.05, 0.3));
        let shape = match (self.next() * 4.0) as u32 {
            0 => format!("cyl {a} {b} seg 64"),
            1 => format!("sphere {a} seg 64"),
            2 => format!("wedge {a} {b} {c}"),
            _ => format!("box {a} {b} {c}"),
        };
        // coarse steps, so that faces often lie flush
        let at = [0; 3].map(|_| (self.of(-3.0, 3.0)).round() * 0.05);
        let rot = if self.next() < 0.5 { 0.0 } else { (self.of(0.0, 12.0)).round() * 15.0 };
        format!("{shape} at {} {} {} rot 0 {rot} {}", at[0], at[1], at[2], if rot > 90.0 { 30 } else { 0 })
    }
}

/// How often a ray from `p` runs out of the mesh, minus how often it runs in.
fn winding(r: &Raw, p: V3, d: V3) -> i32 {
    let mut n = 0;
    for t in &r.tri {
        let [a, b, c] = t.map(|i| r.pos[i as usize] - p);
        // signed volumes of the ray with the three edges
        let s = [a.cross(b).dot(d), b.cross(c).dot(d), c.cross(a).dot(d)];
        let side = if s.iter().all(|x| *x > 0.0) {
            1
        } else if s.iter().all(|x| *x < 0.0) {
            -1
        } else {
            continue;
        };
        let nn = (b - a).cross(c - a);
        if a.dot(nn) / d.dot(nn) > 0.0 {
            n += side;
        }
    }
    n
}

#[test]
fn random_parts_match_the_distance_field() {
    let mut rng = Rng(7);
    let mut checked = 0;
    for round in 0..150 {
        let n = 2 + (rng.next() * 5.0) as usize;
        let body: Vec<String> = (0..n)
            .map(|i| {
                let op = if i == 0 { "" } else { ["", "- ", "- ", "& "][(rng.next() * 3.3) as usize] };
                format!("  {op}{}", rng.body())
            })
            .collect();
        let body = body.join("\n");
        let p = part(&body);
        let f = Field::from_part(&p);
        let g = mesh_part_groups(&p, f.bounds.size().max_elem()).0;
        let bb = f.bounds.grow(0.01);
        assert!(g.iter().all(|g| !g.2 && g.1.is_closed()), "round {round}: grid or open\n{body}");
        for _ in 0..200 {
            let k = v3(rng.next(), rng.next(), rng.next());
            let q = bb.min + bb.size().mul(k);
            let d = f.dist(q);
            // the flats of a circle with 64 sides lie up to 0.4 mm inside
            if d.abs() < 1e-3 {
                continue;
            }
            // bodies that no cutter touches keep their own shells: count, don't compare with 1
            let w: i32 = g.iter().map(|g| winding(&g.1, q, v3(0.371, 0.557, 0.743))).sum();
            assert_eq!(w > 0, d < 0.0, "round {round}: {q:?} distance {d}, winding {w}\n{body}");
            assert!(w >= 0, "round {round}: inside out at {q:?}\n{body}");
            checked += 1;
        }
    }
    assert!(checked > 20_000, "{checked}");
}

#[test]
fn the_same_bytes_every_time() {
    let src = "model t\npart a mat=steel_brushed\n  cyl 0.06 0.01\n  - cyl 0.004 0.03 at 0.045 0 0 ring 8 0\n  \
               box 0.05 0.03 0.02 mat brass\n  - cyl 0.01 0.1\n";
    let bytes = || {
        let (m, d) = pipeline::build_model("t.forge", src);
        let m = m.unwrap_or_else(|| panic!("{:?}", d.iter().map(|d| &d.msg).collect::<Vec<_>>()));
        glb::write(&m, &(0..m.mats.len()).map(|_| None).collect::<Vec<_>>())
    };
    let first = bytes();
    assert!((0..5).all(|_| bytes() == first));
}
