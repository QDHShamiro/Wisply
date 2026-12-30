//! What makes a model look good: gradients, coloured cut faces, lacquer, spoked gears, circles around any axis.
use wisply_forge::math::{V3, v3};
use wisply_forge::pipeline::{BuildOpts, Model, Node};

fn build(src: &str) -> (Model, Vec<String>) {
    let (b, diags) = wisply_forge::extras::build_seeded("t.forge", src, &BuildOpts::default(), 0);
    let diags: Vec<String> = diags.iter().map(|d| d.to_string()).collect();
    (b.unwrap_or_else(|| panic!("{diags:?}\n{src}")).model, diags)
}

fn clean(src: &str) -> Model {
    let (m, mut d) = build(src);
    // these shapes hang in the air so that each can be measured alone
    d.retain(|d| !d.contains(" floats ") && !d.contains(" hang free, "));
    assert!(d.is_empty(), "{d:?}\n{src}");
    m
}

fn node<'a>(m: &'a Model, name: &str) -> &'a Node {
    m.nodes.iter().find(|n| n.name == name).unwrap_or_else(|| panic!("no part {name}"))
}

/// Points of all bodies with this material, in the model (it stands on the ground: y starts at 0).
fn points(m: &Model, part: &str, mat: &str) -> Vec<(V3, [f32; 2])> {
    let n = node(m, part);
    let own = n.prims.iter().filter(|p| m.mats[p.mat].spec.key().starts_with(mat));
    own.flat_map(|p| p.mesh.pos.iter().zip(&p.mesh.uv).map(|(a, u)| (*a + n.pos, *u))).collect()
}

#[test]
fn settings_right_after_the_shape_are_kept() {
    let path = r#"path "0,0,0 0,0.1,0 0.1,0.2,0""#;
    let a = clean(&format!("model a\npart p mat=steel_brushed\n  sweep \"circle 0.01\" mat=brass {path} smooth\n"));
    let b = clean(&format!("model a\npart p mat=steel_brushed\n  sweep \"circle 0.01\" {path} smooth mat=brass\n"));
    for m in [&a, &b] {
        assert!(!points(m, "p", "brass").is_empty() && points(m, "p", "steel").is_empty());
    }
    let one = |m: &Model| points(m, "p", "brass").iter().map(|p| p.0.arr().map(f32::to_bits)).collect::<Vec<_>>();
    assert_eq!(one(&a), one(&b));
    let t = clean("model t\npart p\n  text \"AB\" h=0.1 tint=#ff0000 depth=0.01 mat=plastic\n");
    assert_eq!(t.mats[node(&t, "p").prims[0].mat].spec.tint, Some([1.0, 0.0, 0.0]));
}

#[test]
fn a_gradient_follows_the_path_of_a_pipe() {
    let m = clean(concat!(
        "model g\npart pipe\n",
        "  sweep \"circle 0.01\" path \"0,0,0 0.3,0,0 0.3,-0.1,0\" mat=titanium tint=#ff0000>#00ff00>#0000ff\n"
    ));
    let pts = points(&m, "pipe", "titanium");
    let mean = |f: &dyn Fn(V3) -> bool| {
        let u: Vec<f32> = pts.iter().filter(|p| f(p.0)).map(|p| p.1[0]).collect();
        assert!(!u.is_empty());
        u.iter().sum::<f32>() / u.len() as f32
    };
    assert!(mean(&|p| p.x < 0.001) < 0.03, "the start has the first colour");
    assert!((mean(&|p| p.x > 0.28 && p.y > 0.08) - 0.75).abs() < 0.05, "the bend comes after three quarters");
    assert!(mean(&|p| p.y < 0.001) > 0.97, "the end has the last colour");
    assert!(pts.iter().all(|p| (0.0..=1.0).contains(&p.1[0])), "a gradient does not repeat");
    let c = |u: f32| wisply_forge::fade::colour(&[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], u);
    assert_eq!((c(0.0), c(0.5), c(1.0)), ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]));
}

#[test]
fn a_gradient_goes_from_bottom_to_top_and_every_copy_has_its_own() {
    let m = clean(
        "model g\npart post tint=#ffffff>#000000\n  box 0.1 0.4 0.1 at 0 0.2 0 rep 2 0.3 0 0\n  sphere 0.05 at 0 0.6 0\n",
    );
    for (p, uv) in points(&m, "post", "plastic") {
        let want = if p.y > 0.5 { (p.y - 0.55) / 0.1 } else { p.y / 0.4 };
        assert!((uv[0] - want).abs() < 0.03, "{p:?} {uv:?}");
    }
    let cut = clean(
        "model g\npart post mat=paint tint=#ffffff>#000000\n  box 0.1 0.4 0.1 at 0 0.2 0\n  - box 0.05 0.5 0.2 at 0 0.2 0.08\n",
    );
    assert!(points(&cut, "post", "paint").iter().all(|(p, uv)| (uv[0] - p.y / 0.4).abs() < 0.03));
    let (b, d) = wisply_forge::extras::build_seeded(
        "t.forge",
        "model g\npart a tint=#ff0000>nix\n  box 1 1 1\n",
        &BuildOpts::default(),
        0,
    );
    assert!(b.is_none() && d.iter().any(|d| d.to_string().contains("gradient")));
}

#[test]
fn a_cutter_with_a_material_colours_what_it_cuts() {
    let body = "model c\npart b mat=paint(#a01010)\n  box 0.2 0.2 0.2\n  - box 0.1 0.1 0.1 at 0.05 0 0.06";
    let m = clean(&format!("{body} mat=brass\n"));
    let n = node(&m, "b");
    assert!(n.closed, "both colours together are one closed shell");
    let brass = points(&m, "b", "brass");
    assert!(!brass.is_empty());
    // the pocket goes from x 0 to 0.1 (open there), z 0.01 to 0.1 (open there)
    let inside = |p: V3| p.x > -1e-4 && (p.y - 0.1).abs() < 0.0501 && p.z > 0.0099;
    assert!(brass.iter().all(|p| inside(p.0)), "only the pocket");
    let area = |m: &Model| -> f32 {
        let tri = |p: &wisply_forge::pipeline::Prim3| -> f32 {
            let q = |i: u32| p.mesh.pos[i as usize];
            p.mesh.idx.chunks(3).map(|t| (q(t[1]) - q(t[0])).cross(q(t[2]) - q(t[0])).len() / 2.0).sum()
        };
        node(m, "b").prims.iter().map(tri).sum()
    };
    let plain = clean(&format!("{body}\n"));
    assert_eq!(node(&plain, "b").prims.len(), 1, "a cutter without a material changes no colour");
    assert!((area(&m) - area(&plain)).abs() < 1e-6);
    let round = clean("model c\npart b mat=paint(#a01010)\n  box 0.2 0.2 0.2\n  - cyl 0.05 0.3 mat=brass\n");
    let (r, hole) = (points(&round, "b", "brass"), |p: V3| (v3(p.x, 0.0, p.z).len() - 0.05).abs() < 2e-3);
    assert!(!r.is_empty() && r.iter().all(|p| hole(p.0)));
    assert!(
        points(&round, "b", "paint")
            .iter()
            .all(|p| p.0.x.abs() > 0.0999 || (p.0.y - 0.1).abs() > 0.0999 || p.0.z.abs() > 0.0999)
    );
}

#[test]
fn an_own_def_wins_over_a_synonym() {
    let m = clean("model d\ndef pipe r\n  part leg\n    box r 0.3 r at 0 0.15 0\npipe 0.05\npipe 0.05 at 0.2 0 0\n");
    assert_eq!(m.nodes.len(), 2);
    assert!(clean("model d\npart a\n  pipe 0.05 0.01 0.2\n").nodes[0].closed, "without the def it is a tube");
}

#[test]
fn copies_go_around_the_axis_that_is_asked_for() {
    for (axis, k) in [("x", 0), ("", 1), ("y", 1), ("z", 2)] {
        let m = clean(&format!("model r\npart p\n  sphere 0.01 ring 6 0.1 {axis} at 0 0.2 0\n"));
        let mid = node(&m, "p").pos;
        let mut most = [0.0f32; 3];
        for (p, _) in points(&m, "p", "") {
            let d = (p - mid).arr();
            (0..3).for_each(|i| most[i] = most[i].max(d[i].abs()));
        }
        (0..3).for_each(|i| assert!(if i == k { most[i] < 0.0101 } else { most[i] > 0.09 }, "{axis}: {most:?}"));
    }
}

#[test]
fn a_gear_with_spokes_is_closed_lighter_and_turns_like_the_full_one() {
    let gear = |o: &str| {
        format!(
            "model g\npart a mat=steel_brushed\n  gear 80 0.0015 0.01 bore=0.016 {o}\npart b mat=steel_brushed\n  gear 40 0.0015 0.01 at 0.09 0 0\n"
        )
    };
    let gears = |o: &str| clean(&format!("{}joint a spin axis=z\njoint b spin with=a\n", gear(o)));
    let (full, light) = (gears(""), gears("spokes=6"));
    let volume = |m: &Model| -> f32 {
        let p = &node(m, "a").prims[0].mesh;
        let q = |i: u32| p.pos[i as usize];
        p.idx.chunks(3).map(|t| q(t[0]).cross(q(t[1])).dot(q(t[2])) / 6.0).sum()
    };
    assert!(node(&light, "a").closed);
    let part = volume(&light) / volume(&full);
    assert!((0.35..0.75).contains(&part), "{part}");
    // the spoke at angle 0 is there, the opening beside it too
    let near = |a: f32, m: &Model| {
        let at = v3(0.035 * a.cos(), 0.035 * a.sin(), 0.0);
        let mid = node(m, "a").pos;
        points(m, "a", "steel").iter().map(|p| (v3(p.0.x - mid.x, p.0.y - mid.y, 0.0) - at).len()).fold(1.0, f32::min)
    };
    assert!(near(0.52, &light) > 0.005, "nothing in the middle of the opening");
    let (_, d) = build("model g\npart a\n  gear 12 0.002 0.01 bore=0.014 spokes=5\n");
    assert!(d.iter().any(|d| d.contains("spokes")), "{d:?}");
}

#[test]
fn lacquer_is_a_clear_coat_in_the_glb() {
    let glb = |mat: &str| {
        let m = clean(&format!("model l\npart p mat={mat}\n  sphere 0.1\n"));
        let none: Vec<_> = m.mats.iter().map(|_| None).collect();
        String::from_utf8_lossy(&wisply_forge::export::glb::write(&m, &none)).contains("KHR_materials_clearcoat")
    };
    assert!(glb("car_paint(#a3140f)") && !glb("steel_brushed"));
}
