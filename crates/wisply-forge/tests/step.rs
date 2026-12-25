//! STEP export: read back with a checker that shares nothing with the writer (closed shells, edges
//! on their surfaces, volume from the surfaces), compared with the mesh and with the formulas.
use std::f64::consts::PI;
use std::path::Path;
use wisply_forge::export::{step, step_read::Check, step_read::check};
use wisply_forge::pipeline::{self, Model, Quality};

fn model(name: &str, src: &str) -> Model {
    model_in(name, src, Quality::Normal)
}

fn model_in(name: &str, src: &str, quality: Quality) -> Model {
    let opts = pipeline::BuildOpts { outs: vec!["x.step".into()], quality, ..Default::default() };
    let (b, diags) = wisply_forge::extras::build_seeded(&format!("{name}.forge"), src, &opts, 0);
    let m = b.unwrap_or_else(|| panic!("{name}: {diags:?}")).model;
    assert!(m.cad.is_some());
    m
}

fn read(name: &str, m: &Model) -> Check {
    let c = check(&step::write(m).0).unwrap_or_else(|e| panic!("{name}: {e}"));
    assert!(c.problems.is_empty(), "{name}: {:?}", c.problems);
    c
}

/// Signed volume of the mesh in mm3.
fn mesh_volume(m: &Model) -> f64 {
    let mut v = 0.0;
    for (_, p) in m.world_prims() {
        for t in p.idx.as_chunks::<3>().0 {
            let [a, b, c] = [0, 1, 2].map(|k| p.pos[t[k] as usize].arr().map(|x| x as f64 * 1000.0));
            v += a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]);
        }
    }
    v / 6.0
}

/// Sizes that differ by more than `tol`. The mesh is no exact measure: circles are polygons, sharp
/// boxes get a small bevel, and the grid mesh of a cut part bulges a little at the edges of a hole.
fn other_size(m: &Model, c: &Check, tol: f64) -> Option<String> {
    let s = m.bounds.size();
    let far = [s.x, s.z, s.y].into_iter().enumerate().filter_map(|(k, mesh)| {
        let (file, mesh) = (c.max[k] - c.min[k], mesh as f64 * 1000.0);
        ((file - mesh).abs() > mesh * tol + 0.1).then(|| format!("size {k} is {file} mm, mesh {mesh} mm"))
    });
    far.reduce(|a, b| a + ", " + &b)
}

/// The same scene with 96 corners per circle: the game mesh of a thin capsule is up to 10 % smaller
/// than the exact one. Blended and cut parts keep their mesh (the file has the same one).
fn fine_volume(m: &Model) -> f64 {
    let mut scene = (**m.cad.as_ref().unwrap()).clone();
    for p in scene.parts.iter_mut().filter(|p| !p.is_sdf()) {
        for b in &mut p.bodies {
            b.seg = b.seg.or(Some(96));
        }
    }
    mesh_volume(&pipeline::mesh_scene(&scene, &mut Vec::new()))
}

#[test]
fn every_example_is_a_clean_step_file() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut n = 0;
    for f in std::fs::read_dir(dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())) {
        if f.extension().is_none_or(|x| x != "forge") {
            continue;
        }
        let name = f.file_stem().unwrap().to_string_lossy().into_owned();
        let m = model(&name, &std::fs::read_to_string(&f).unwrap());
        let c = read(&name, &m);
        let parts: Vec<&String> = m.nodes.iter().map(|n| &n.name).collect();
        assert!(c.parts.iter().eq(parts), "{name}: parts {:?}", c.parts);
        assert_eq!(c.open, 0, "{name}: open surfaces");
        assert!(c.colors >= c.solids, "{name}: a solid has no colour");
        assert_eq!(other_size(&m, &c, 0.004), None, "{name}");
        // 3.5 %: the tube of a thin torus still has only 8 sides, a tenth less than a round one
        let v = fine_volume(&m);
        assert!((c.volume - v).abs() < 0.035 * v, "{name}: volume {} mm3, mesh {v} mm3", c.volume);
        assert_eq!(step::write(&m).0, step::write(&m).0, "{name}: STEP differs between runs");
        n += 1;
    }
    assert!(n >= 20);
}

/// Line of a part, faces, volume in mm3.
fn shapes() -> Vec<(&'static str, usize, f64)> {
    let cyl = PI * 100.0 * 100.0 * 200.0;
    let ball = |r: f64| 4.0 / 3.0 * PI * r * r * r;
    let bx = 100.0 * 200.0 * 300.0;
    let rbox = {
        let (a, b, c, r) = (80.0, 180.0, 280.0, 10.0);
        a * b * c + 2.0 * r * (a * b + b * c + a * c) + PI * r * r * (a + b + c) + ball(r)
    };
    vec![
        ("cyl 0.1 0.2", 3, cyl),
        ("cyl 0.1 0.2 rot 30 40 50 at 1 2 3", 3, cyl),
        ("cyl 0.1 0.2 seg=6", 8, 1.5 * 3f64.sqrt() * 100.0 * 100.0 * 200.0),
        ("cyl 0.1 0.2 at 0.3 0 0 mirror x", 6, 2.0 * cyl),
        ("cyl 0.1 0.2 scale 2", 3, 8.0 * cyl),
        ("sphere 0.1", 1, ball(100.0)),
        ("sphere 0.1 rot 10 20 30 at 0.5 0 0 mirror x", 2, 2.0 * ball(100.0)),
        ("cone 0.1 0.05 0.2", 3, PI * 200.0 / 3.0 * (100.0f64 * 100.0 + 50.0 * 100.0 + 50.0 * 50.0)),
        ("cone 0.1 0 0.2 rot 90 0 0", 2, PI * 200.0 / 3.0 * 100.0 * 100.0),
        ("cone 0.02 0.1 0.2 rot 0 0 30", 3, PI * 200.0 / 3.0 * (100.0f64 * 100.0 + 20.0 * 100.0 + 20.0 * 20.0)),
        ("tube 0.1 0.02 0.2", 4, PI * 200.0 * (100.0 * 100.0 - 80.0 * 80.0)),
        ("capsule 0.05 0.3", 3, PI * 50.0 * 50.0 * 200.0 + ball(50.0)),
        ("torus 0.1 0.02", 1, 2.0 * PI * PI * 100.0 * 20.0 * 20.0),
        ("torus 0.1 0.02 rot 20 70 0 at 0.4 0.1 0 mirror x", 2, 4.0 * PI * PI * 100.0 * 20.0 * 20.0),
        ("box 0.1 0.2 0.3", 6, bx),
        ("box 0.1 0.2 0.3 rot 10 20 30 at 0.5 0 0 mirror x", 12, 2.0 * bx),
        ("box 0.1 0.2 0.3 round 0.01", 26, rbox),
        ("box 0.1 0.2 0.3 round 0.01 rot 10 20 30 at 0.5 0 0 mirror x", 52, 2.0 * rbox),
        ("wedge 0.1 0.2 0.3", 5, bx / 2.0),
        ("wedge 0.1 0.2 0.3 rot 5 6 7 at 0.5 0 0 mirror x", 10, bx),
        (
            "ext \"rect 0.2 0.1 - circle 0.02 at 0.05 0 - circle 0.02 at -0.05 0\" 0.05",
            8,
            (20000.0 - 800.0 * PI) * 50.0,
        ),
        ("ext \"rounded 0.2 0.1 0.02\" 0.05", 10, (20000.0 - (4.0 - PI) * 400.0) * 50.0),
        (
            "ext \"rounded 0.2 0.1 0.02\" 0.05 rot 10 20 30 at 0.5 0 0 mirror x",
            20,
            2.0 * (20000.0 - (4.0 - PI) * 400.0) * 50.0,
        ),
        ("ext \"poly 0,0 0.1,0 0,0.1\" 0.05 at 0.3 0 0 mirror x", 10, 2.0 * 5000.0 * 50.0),
        // cuts: through, blind, stepped, several, from the side
        ("box 0.1 0.02 0.1\n  - cyl 0.01 0.05", 7, 200000.0 - 2000.0 * PI),
        ("box 0.1 0.02 0.1\n  - cyl 0.01 0.02 at 0 0.01 0", 8, 200000.0 - 1000.0 * PI),
        ("box 0.1 0.02 0.1\n  - cyl 0.01 0.05\n  - cyl 0.02 0.01 at 0 0.01 0", 9, 200000.0 - 1500.0 * PI - 2000.0 * PI),
        ("box 0.1 0.02 0.1\n  - cyl 0.005 0.05 at 0.03 0 0.03 mirror xz", 10, 200000.0 - 4.0 * 500.0 * PI),
        ("box 0.1 0.02 0.1 rot 0 30 20\n  - cyl 0.01 0.2 rot 0 30 20", 7, 200000.0 - 2000.0 * PI),
        ("box 0.1 0.02 0.1\n  - cyl 0.005 0.3 rot 0 0 90", 7, 200000.0 - 2500.0 * PI),
        ("box 0.1 0.1 0.1\n  - box 0.08 0.1 0.08 at 0 0.02 0", 11, 1e6 - 80.0 * 80.0 * 80.0),
        ("cyl 0.1 0.2\n  - cyl 0.08 0.2 at 0 0.02 0", 5, cyl - PI * 6400.0 * 180.0),
        ("cyl 0.1 0.2\n  - cyl 0.03 0.5 seg=6", 9, cyl - 1.5 * 3f64.sqrt() * 900.0 * 200.0),
        ("box 0.1 0.02 0.1\n  - cyl 0.01 0.05 at 1 0 0", 6, 200000.0),
        // pockets from both sides that meet
        (
            "box 0.1 0.04 0.1\n  - cyl 0.02 0.04 at 0 0.01 0\n  - cyl 0.01 0.04 at 0 -0.02 0",
            9,
            400000.0 - PI * 400.0 * 30.0 - PI * 100.0 * 10.0,
        ),
    ]
}

#[test]
fn shapes_keep_their_exact_surfaces() {
    let mut bad = Vec::new();
    for (line, faces, volume) in shapes() {
        let src = format!("model t\npart a mat=red\n  {line}\n");
        // the fine mesh: a coarse circle is up to 1.2 % smaller than the exact one
        let m = model_in(line, &src, Quality::Photo);
        let c = match check(&step::write(&m).0) {
            Ok(c) => c,
            Err(e) => {
                bad.push(format!("{line}: {e}"));
                continue;
            }
        };
        if !c.problems.is_empty() || c.faces != faces || (c.volume / volume - 1.0).abs() > 2e-4 {
            bad.push(format!(
                "{line}: faces {} (want {faces}), volume {:.1} (want {volume:.1}), {:?}",
                c.faces, c.volume, c.problems
            ));
        }
        bad.extend(other_size(&m, &c, 0.02).map(|e| format!("{line}: {e}")));
    }
    assert!(bad.is_empty(), "\n{}", bad.join("\n"));
}

/// A ball pressed flat along any axis is round, not a coarse stone: it lost 11 % once.
#[test]
fn a_flattened_ball_keeps_its_size() {
    let ball = |x: f64, y: f64, z: f64| 4.0 / 3.0 * PI * x * y * z;
    for (src, want) in [
        ("sphere 0.1 scale 1 0.35 1", ball(100.0, 35.0, 100.0)),
        ("sphere 0.1 scale 1 2 1", ball(100.0, 200.0, 100.0)),
        ("sphere 0.1 scale 0.5 1 1", ball(50.0, 100.0, 100.0)),
        ("sphere 0.1 scale 1 1 0.5 rot 20 30 0", ball(100.0, 100.0, 50.0)),
        ("sphere 0.013 scale 1 0.35 1", ball(13.0, 4.55, 13.0)),
    ] {
        let m = model("ball", &format!("model ball\npart a mat=steel\n  {src}\n"));
        let c = read(src, &m);
        assert!((c.volume / want - 1.0).abs() < 0.005, "{src}: {} mm3 instead of {want}", c.volume);
    }
}

#[test]
fn hard_cases_are_still_solid() {
    for line in [
        "sphere 0.1 scale 1 2 1",
        "cyl 0.1 0.2 scale 1 1 2",
        "cyl 0.1 0.2 round 0.02",
        "cyl 0.1 0.2 round 0.5",
        "cyl 0.1 0.2 bevel 0.02",
        "box 0.1 0.2 0.3 bevel 0.02",
        "box 0.1 0.2 0.3 round 0.5",
        "box 0.1 0.2 0.3 round 0.02 scale 1 2 1",
        "box 0.1 0.2 0.3 taper 0.5",
        "tube 0.1 0.02 0.2 round 0.005",
        "cone 0.1 0.05 0.2 round 0.01",
        "wedge 0.1 0.2 0.3 round 0.01",
        "ext \"star 5 0.1 0.05\" 0.05",
        "ext \"rect 0.2 0.1 + circle 0.08 at 0.1 0\" 0.05",
        "lathe \"poly 0,0 0.1,0 0.06,0.1 0.1,0.2 0,0.2\"",
        "lathe \"poly 0,0 0.1,0 0.06,0.1 0.1,0.2 0,0.2\" round 0.01",
        "lathe \"poly 0.05,0 0.1,0 0.1,0.02 0.05,0.02\"",
        // cuts the exact way cannot do: crossing the outline, touching it, slanted, a cavity
        "box 0.1 0.02 0.1\n  - cyl 0.03 0.05 at 0.05 0 0",
        "box 0.1 0.02 0.1\n  - cyl 0.01 0.05 at 0.04 0 0",
        "box 0.1 0.02 0.1\n  - cyl 0.01 0.2 rot 0 0 30",
        "box 0.1 0.1 0.1\n  - sphere 0.03",
        "box 0.1 0.02 0.1 round 0.004\n  - cyl 0.01 0.05",
        "sphere 0.1\n  - box 0.2 0.2 0.2 at 0.1 0 0",
        "box 0.1 0.1 0.1\n  - cyl 0.02 0.2\n  - cyl 0.02 0.2 rot 90 0 0",
        // two boxes that share only an edge
        "box 0.1 0.1 0.1\n  box 0.1 0.1 0.1 at 0.1 0.1 0",
        "box 0.1 0.1 0.1\n  & sphere 0.06",
    ] {
        let m = model(line, &format!("model t\npart a mat=red\n  {line}\n"));
        let c = read(line, &m);
        assert_eq!(c.open, 0, "{line}");
        assert_eq!(other_size(&m, &c, 0.01), None, "{line}");
        let v = mesh_volume(&m);
        assert!((c.volume / v - 1.0).abs() < 0.03, "{line}: volume {} mm3, mesh {v} mm3", c.volume);
    }
}

#[test]
fn names_and_colours_survive() {
    let m = model(
        "t",
        "model t\npart Tür_links mat=#ff0000\n  box 0.1 0.1 0.1\npart glas mat=glass\n  box 0.1 0.1 0.1 at 0.2 0 0\n",
    );
    let text = String::from_utf8(step::write(&m).0).unwrap();
    assert!(text.is_ascii());
    assert!(text.contains("T\\X2\\00FC\\X0\\r_links") && text.contains(",1.,0.,0.)"), "{text}");
    assert!(text.contains("SURFACE_STYLE_TRANSPARENT"));
    assert_eq!(read("t", &m).parts.len(), 2);
}

#[test]
fn the_checker_finds_broken_files() {
    let good = String::from_utf8(step::write(&model("t", "model t\npart a mat=red\n  cyl 0.1 0.2\n")).0).unwrap();
    let broken = |f: &dyn Fn(&str) -> String| {
        let b = f(&good);
        assert_ne!(b, good);
        check(b.as_bytes()).map_or(true, |c| !c.problems.is_empty())
    };
    let first = |k: &str| good.lines().find(|l| l.contains(k)).unwrap().to_string();
    // a missing entity, a wrong radius, a flipped face, a flipped edge, a cut file, rubbish
    assert!(broken(&|s| s.replacen(&first("EDGE_LOOP"), "", 1)));
    assert!(broken(&|s| s.replacen(
        &first("CYLINDRICAL_SURFACE"),
        &first("CYLINDRICAL_SURFACE").replace(",100.)", ",90.)"),
        1
    )));
    assert!(broken(&|s| s.replacen(&first("ADVANCED_FACE"), &first("ADVANCED_FACE").replace(".T.", ".F."), 1)));
    assert!(first("ORIENTED_EDGE").contains(".F."));
    assert!(broken(&|s| s.replacen(&first("ORIENTED_EDGE"), &first("ORIENTED_EDGE").replace(".F.", ".T."), 1)));
    assert!(broken(&|s| s[..s.len() / 2].to_string()));
    for junk in
        ["", "ISO-10303-21;", "ISO-10303-21;DATA;#1=", "ISO-10303-21;DATA;#1=A(((((;", "ISO-10303-21;DATA;#1=A('"]
    {
        assert!(check(junk.as_bytes()).is_err());
    }
    let deep = format!("ISO-10303-21;DATA;#1=A({}", "(".repeat(100_000));
    assert!(check(deep.as_bytes()).is_err());
    // cut anywhere: an answer, never a panic
    for i in (0..good.len()).step_by(37) {
        let _ = check(&good.as_bytes()[..i]);
    }
}
