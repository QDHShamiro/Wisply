//! Every example builds without warnings, is watertight, and survives a round trip through
//! every exporter (read back with our own parsers: same triangle count, same size).
use std::path::Path;
use wisply_forge::diag::Level;
use wisply_forge::export::{TexFiles, fbx, glb, obj, stl, threemf};
use wisply_forge::pipeline::{self, Model};

fn examples() -> Vec<(String, String)> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let mut v: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.extension().is_some_and(|x| x == "forge"))
        .map(|p| (p.file_stem().unwrap().to_string_lossy().into_owned(), std::fs::read_to_string(&p).unwrap()))
        .collect();
    v.sort();
    v
}

fn model(name: &str, src: &str) -> Model {
    let (m, diags) = pipeline::build_model(&format!("{name}.forge"), src);
    let bad: Vec<_> =
        diags.iter().filter(|d| matches!(d.level, Level::Warn | Level::Error)).map(|d| d.msg.clone()).collect();
    assert!(bad.is_empty(), "{name}: {bad:?}");
    m.unwrap_or_else(|| panic!("{name}: no model"))
}

fn near(a: f32, b: f32, tol: f32) -> bool {
    (a - b).abs() <= tol * b.abs().max(1e-3)
}

#[test]
fn twenty_examples_watertight_and_round_trip() {
    let ex = examples();
    assert!(ex.len() >= 20, "only {} examples", ex.len());
    for (name, src) in &ex {
        assert!(src.len() <= 1000, "{name}: {} chars", src.len());
        let m = model(name, src);
        for n in &m.nodes {
            assert!(n.closed, "{name}: part '{}' is not watertight", n.name);
        }
        let tris = m.tri_count();
        let size = m.bounds.size();
        let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
        let files = vec![TexFiles::default(); m.mats.len()];

        let g = glb::read(&glb::write(&m, &none)).unwrap_or_else(|e| panic!("{name} glb: {e}"));
        assert_eq!(g.tris, tris, "{name} glb tris");
        for k in 0..3 {
            assert!(near(g.size[k], size[k], 0.01), "{name} glb size {:?} vs {size:?}", g.size);
        }

        let f = fbx::read(&fbx::write(&m, &files)).unwrap_or_else(|e| panic!("{name} fbx: {e}"));
        let (ft, models, _, unit, fs) = fbx::stats(&f);
        assert_eq!(ft, tris, "{name} fbx tris");
        assert_eq!(models, m.nodes.len(), "{name} fbx models");
        assert_eq!(unit, 1.0, "{name} fbx unit must be cm");
        for k in 0..3 {
            assert!(near(fs[k] as f32, size[k], 0.01), "{name} fbx size {fs:?} vs {size:?}");
        }

        let (o, _) = obj::write(&m, &files, name);
        assert_eq!(obj::count(&String::from_utf8_lossy(&o)).0, tris, "{name} obj tris");

        let (st, mn, mx) = stl::read(&stl::write(&m)).unwrap_or_else(|e| panic!("{name} stl: {e}"));
        assert_eq!(st, tris, "{name} stl tris");
        let mm = [size.x * 1000.0, size.z * 1000.0, size.y * 1000.0];
        for k in 0..3 {
            assert!(near(mx[k] - mn[k], mm[k], 0.01), "{name} stl size");
        }
        assert!(mn[2].abs() < 1e-3 * mm[2].max(1.0) || mn[2] >= -1e-3, "{name} stl must sit on z=0, min z {}", mn[2]);

        let (t3, objs, _, s3) = threemf::read(&threemf::write(&m)).unwrap_or_else(|e| panic!("{name} 3mf: {e}"));
        assert_eq!(t3, tris, "{name} 3mf tris");
        assert_eq!(objs, m.nodes.len(), "{name} 3mf objects");
        for k in 0..3 {
            assert!(near(s3[k], mm[k], 0.01), "{name} 3mf size");
        }
    }
}

#[test]
fn builds_are_deterministic() {
    for (name, src) in examples().iter().filter(|(n, _)| ["head", "pizza", "chair"].contains(&n.as_str())) {
        let none = |m: &Model| (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
        let (a, b) = (model(name, src), model(name, src));
        assert_eq!(glb::write(&a, &none(&a)), glb::write(&b, &none(&b)), "{name}: GLB differs between runs");
    }
}

#[test]
fn full_build_writes_textured_files() {
    let dir = std::env::temp_dir().join(format!("forge-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/barrel.forge")).unwrap();
    let outs: Vec<_> = ["glb", "fbx", "obj", "stl", "3mf"].iter().map(|e| dir.join(format!("barrel.{e}"))).collect();
    let opts = pipeline::BuildOpts { outs: outs.clone(), png: Some(dir.join("barrel.png")), ..Default::default() };
    let r = pipeline::build("barrel.forge", &src, &opts);
    assert!(r.ok, "{:?}", r.diags);
    let g = glb::read(&std::fs::read(&outs[0]).unwrap()).unwrap();
    assert!(g.images >= 3 && g.has_tangents, "{g:?}");
    for o in &outs {
        assert!(std::fs::metadata(o).unwrap().len() > 100, "{o:?}");
    }
    let png = std::fs::read(dir.join("barrel.png")).unwrap();
    assert!(png.starts_with(b"\x89PNG"));
    // the optional Khronos validator: run it when it is installed, otherwise note the skip
    match std::process::Command::new("gltf_validator").arg(&outs[0]).output() {
        Ok(o) => assert!(o.status.success(), "gltf_validator: {}", String::from_utf8_lossy(&o.stdout)),
        Err(_) => eprintln!("note: gltf_validator not on PATH, skipped"),
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The 20 sources a cheap model wrote in the first eval run (forge-eval, 21.12.): every part stays
/// watertight and the average stays under Sculta's 1592 triangles (same set, same prompts).
#[test]
fn eval_set_watertight_and_lean() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/eval");
    let mut files: Vec<_> = std::fs::read_dir(&dir).unwrap().filter_map(|e| e.ok().map(|e| e.path())).collect();
    files.sort();
    assert_eq!(files.len(), 20);
    let mut total = 0;
    for f in &files {
        let src = std::fs::read_to_string(f).unwrap();
        let (m, diags) = pipeline::build_model(&f.to_string_lossy(), &src);
        let m = m.unwrap_or_else(|| panic!("{f:?}: {diags:?}"));
        for n in &m.nodes {
            assert!(n.closed, "{f:?}: part '{}' is not watertight", n.name);
        }
        total += m.tri_count();
    }
    let avg = total / files.len();
    assert!(avg < 1592, "eval set: {avg} triangles on average");
}

/// The command line flags of the ideas list, end to end through the exe.
#[test]
fn cli_lod_collider_variants() {
    let dir = std::env::temp_dir().join(format!("forge_cli_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("stool.forge");
    std::fs::write(&src, "style cartoon\npart seat mat=oak\n  cyl 0.17 0.04 at 0 0.45 0\npart legs mat=steel_brushed\n  leg 0.43 0.015*(1+rnd(seed)) at 0.11 0 0 ring 3 0.11\n").unwrap();
    let exe = env!("CARGO_BIN_EXE_wisply-forge");
    let run = |args: &[&str]| {
        let o = std::process::Command::new(exe).args(args).output().unwrap();
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let s = src.to_str().unwrap();
    let glb = dir.join("stool.glb");
    let out = run(&["build", s, "-o", glb.to_str().unwrap(), "--lod", "3", "--collider", "hull"]);
    assert!(out.starts_with("ok stool"), "{out}");
    assert!(out.contains("lod tris=") && out.contains("collider hull parts=2"), "{out}");
    let info = run(&["info", glb.to_str().unwrap()]);
    assert!(info.contains("nodes=8"), "{info}");
    let bytes = String::from_utf8_lossy(&std::fs::read(&glb).unwrap()).to_string();
    for n in ["\"seat_LOD0\"", "\"legs_LOD2\"", "\"UCX_seat\"", "\"UCX_legs\""] {
        assert!(bytes.contains(n), "{n} missing in the glb");
    }
    let out = run(&["build", s, "-o", glb.to_str().unwrap(), "--variants", "3", "--json"]);
    assert!(out.contains("\"ok\":true") && out.contains("variants 3"), "{out}");
    for k in 1..=3 {
        assert!(dir.join(format!("stool_{k:02}.glb")).exists());
    }
    assert!(dir.join("stool_variants.png").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// grammar.md (the prompt for AIs) stays short and documents every feature.
#[test]
fn grammar_is_short_and_complete() {
    let g = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/grammar.md")).unwrap();
    assert!(g.lines().count() <= 150, "{} lines", g.lines().count());
    for w in ["style realistic", "use \"std\"", "--lod", "--collider", "--variants", "rnd(seed)", "b=0.1"] {
        assert!(g.contains(w), "{w}");
    }
    for n in wisply_forge::stdlib::names() {
        assert!(g.contains(&format!(" {n} ")) || g.contains(&format!("{n} ")), "std part {n} not in grammar.md");
    }
}
