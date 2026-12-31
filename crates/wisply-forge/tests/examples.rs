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

/// Detail levels and colliders are for games: in a printed file they lay on top of the part.
#[test]
fn printed_files_hold_every_part_once() {
    let src = "model t\npart a mat=red\n  cyl 0.1 0.2\npart b mat=red\n  sphere 0.1 at 0.5 0 0\n";
    let files = |lod: u32| {
        let opts = pipeline::BuildOpts { lod, ..pipeline::BuildOpts::default() };
        let (b, d) = wisply_forge::extras::build_seeded("t.forge", src, &opts, 0);
        let m = b.unwrap_or_else(|| panic!("{d:?}")).model;
        (m.nodes.len(), stl::write(&m), threemf::write(&m))
    };
    let (one, three) = (files(1), files(3));
    assert_eq!((one.0, three.0), (2, 6));
    assert!(one.1 == three.1, "the STL holds more than the part itself");
    assert_eq!(threemf::read(&one.2).unwrap(), threemf::read(&three.2).unwrap());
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

/// A model built by a path with a folder finds its own pictures next to it.
#[test]
fn own_textures_are_found_from_any_folder() {
    let dir = std::env::temp_dir().join(format!("forge_tex_{}", std::process::id()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    let red = [200u8, 30, 30].repeat(16 * 16);
    wisply_forge::tex::write_png(&dir.join("sub/skin.png"), &red, 16, 16, 3).unwrap();
    let src = "part tile\n  box 0.2 0.02 0.2 mat \"skin.png\"\n";
    std::fs::write(dir.join("sub/tile.forge"), src).unwrap();
    for (cwd, file) in [("", "sub/tile.forge"), ("sub", "tile.forge"), ("sub", "../sub/tile.forge")] {
        let o = std::process::Command::new(env!("CARGO_BIN_EXE_wisply-forge"))
            .args(["build", file, "-o", "tile.glb"])
            .env("FORGE_HOME", dir.join("home"))
            .current_dir(dir.join(cwd))
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout).to_string();
        assert!(out.starts_with("ok tris=") && !out.contains("cannot read"), "{file}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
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
        let o = std::process::Command::new(exe).args(args).env("FORGE_HOME", dir.join("home")).output().unwrap();
        String::from_utf8_lossy(&o.stdout).to_string()
    };
    let s = src.to_str().unwrap();
    let glb = dir.join("stool.glb");
    let out = run(&["build", s, "-o", glb.to_str().unwrap(), "--lod", "3", "--collider", "hull"]);
    assert!(out.starts_with("ok tris="), "{out}");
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
    let core = wisply_forge::grammar::text::<&str>(&[]).unwrap();
    assert!(core.lines().count() <= 130 && core.len() <= 9_000, "{} lines, {}", core.lines().count(), core.len());
    let g = wisply_forge::grammar::text(&["all"]).unwrap();
    for w in [
        "style realistic",
        "use \"std\"",
        "--lod",
        "--collider",
        "--variants",
        "rnd(seed)",
        "b=0.1",
        "sweep \"",
        "cable \"",
        "text \"",
        "mesh \"",
        "room ",
        "door ",
        "window ",
        "scatter ",
        "doctor",
        "use \"chair\"",
        "wisply-forge find",
        "joint door hinge",
        "with=a",
        "camera 0 at",
        "--frames",
        "gear 20",
    ] {
        assert!(g.contains(w), "{w}");
    }
    for n in wisply_forge::stdlib::names() {
        assert!(g.contains(&format!(" {n} ")) || g.contains(&format!("{n} ")), "std part {n} not in grammar.md");
    }
}

/// Unit mistakes and runaway values are refused with a hint instead of making a broken model.
#[test]
fn unsafe_input_is_refused_with_a_hint() {
    let opts = wisply_forge::BuildOpts::default();
    let cases = [
        ("part a\n  sphere 1e9\n", "max 1000 m"),
        ("part a\n  sphere 1e-9\n", "no triangles"),
        ("part a\n  box 0.1 0.1 0.1 rep 100000 0.1 0 0\n", "allowed 1..1000"),
        ("part a\n  box 0.1 0.1 0.1 ring 5000 1\n", "allowed 1..1000"),
        ("part a\n  sphere 0.1 scale 0 1 1\n", "not usable"),
    ];
    for (src, want) in cases {
        let r = wisply_forge::build("t.forge", src, &opts);
        let all = r.diags.join("\n");
        assert!(!r.ok, "{src} built: {all}");
        assert!(all.contains(want) && all.contains("hint:"), "{src}: {all}");
    }
    let ok = wisply_forge::build("t.forge", "part a\n  box 0.4 0.9 0.4 rep 3 0.5 0 0\n", &opts);
    assert!(ok.ok, "{:?}", ok.diags);
}

#[test]
fn sweep_cable_text_and_mesh_build_closed() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("forge_extra");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("cube.obj"),
        "v -1 -1 -1\nv 1 -1 -1\nv 1 1 -1\nv -1 1 -1\nv -1 -1 1\nv 1 -1 1\nv 1 1 1\nv -1 1 1\n\
         f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n",
    )
    .unwrap();
    let file = dir.join("t.forge").to_string_lossy().into_owned();
    let cases = [
        ("part rail\n  sweep \"circle 0.02\" path \"0,0,0 0,1,0 1,1,0\" smooth\n", 1.04, 1.04),
        ("part hoop\n  sweep \"circle 0.02\" path \"1,0,0 0,0,1 -1,0,0 0,0,-1\" closed smooth\n", 2.04, 0.04),
        ("part wire\n  cable \"0,2,0 3,2,0\" r=0.01 sag=0.3\n", 3.02, 0.32),
        ("part sign\n  text \"PIZZA 24\" h=0.2 depth=0.02\n", 0.0, 0.2),
        ("part crate\n  mesh \"cube.obj\" fit=0.5\n", 0.5, 0.5),
    ];
    for (src, w, h) in cases {
        let (m, diags) = pipeline::build_model(&file, src);
        let bad: Vec<_> = diags.iter().filter(|d| matches!(d.level, Level::Error)).map(|d| d.msg.clone()).collect();
        assert!(bad.is_empty(), "{src}: {bad:?}");
        let m = m.unwrap();
        assert!(m.nodes.iter().all(|n| n.closed), "{src}: not watertight");
        let s = m.bounds.size();
        if w > 0.0 {
            assert!(near(s.x, w, 0.08), "{src}: width {} want {w}", s.x);
        }
        assert!(near(s.y, h, 0.12), "{src}: height {} want {h}", s.y);
    }
    let bad = wisply_forge::build(&file, "part a\n  mesh \"nope.glb\"\n", &wisply_forge::BuildOpts::default());
    assert!(!bad.ok && bad.diags.join(" ").contains("hint:"), "{:?}", bad.diags);
}

#[test]
fn doctor_finds_five_broken_files_and_fix_leaves_none() {
    use wisply_forge::import::doctor_cmd;
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("forge_doctor");
    std::fs::create_dir_all(&dir).unwrap();
    let cube = |k: f32| -> String {
        let mut s = String::new();
        for p in [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]] {
            s += &format!("v {} {} {}\n", p[0] as f32 * k, p[1] as f32 * k, p[2] as f32 * k);
        }
        s + "f 1 4 3 2\nf 5 6 7 8\nf 1 2 6 5\nf 2 3 7 6\nf 3 4 8 7\nf 4 1 5 8\n"
    };
    // every face with its own 4 points (unwelded)
    let mut loose = String::new();
    let faces = [[1, 4, 3, 2], [5, 6, 7, 8], [1, 2, 6, 5], [2, 3, 7, 6], [3, 4, 8, 7], [4, 1, 5, 8]];
    let pts = [[0, 0, 0], [1, 0, 0], [1, 1, 0], [0, 1, 0], [0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]];
    for (i, f) in faces.iter().enumerate() {
        for &v in f {
            let p = pts[v - 1];
            loose += &format!("v {} {} {}\n", p[0], p[1], p[2]);
        }
        loose += &format!("f {} {} {} {}\n", i * 4 + 1, i * 4 + 2, i * 4 + 3, i * 4 + 4);
    }
    let files = [
        ("centimetres", cube(120.0), "scale"),
        ("hole", cube(1.0).replace("f 4 1 5 8\n", ""), "open"),
        ("zfight", cube(1.0) + "f 1 4 3 2\nf 1 1 2\n", "zfight"),
        ("unwelded", loose, "duplicates"),
        ("nan", cube(1.0).replacen("v 1 1 1", "v nan 1 1", 1), "nan"),
    ];
    for (name, src, want) in files {
        let p = dir.join(format!("{name}.obj"));
        std::fs::write(&p, src).unwrap();
        let (rep, clean) = doctor_cmd(&p, None).unwrap();
        assert!(!clean && rep.contains(want), "{name}: {rep}");
        let out = dir.join(format!("{name}_fixed.glb"));
        let (rep, clean) = doctor_cmd(&p, Some(&out)).unwrap();
        assert!(clean, "{name} after --fix: {rep}");
        assert!(rep.contains("0 problems left"), "{rep}");
    }
}

#[test]
fn room_openings_are_exact_and_scatter_spreads_copies() {
    let src = "room kitchen 6 4 2.8 thick=0.15 wall=plaster floormat=tiles_white trim=0.1\n\
               door n 0.9 2.1 at=1.2\nopening e 1.2 1.0 sill=0.9\nopening w 2 2.4 at=-0.5\n";
    let m = model("room", src);
    let names: Vec<&str> = m.nodes.iter().map(|n| n.name.as_str()).collect();
    for want in
        ["kitchen_floor", "kitchen_wall_n", "kitchen_wall_s", "kitchen_wall_e", "kitchen_wall_w", "kitchen_trim"]
    {
        assert!(names.contains(&want), "{want} missing in {names:?}");
    }
    assert!(m.nodes.iter().all(|n| n.closed), "room not watertight");
    // no wall surface inside the door (n wall, x 0.75..1.65, y 0..2.1) or the window (e wall, z -0.6..0.6, y 0.9..1.9)
    let pts = |name: &str| -> Vec<(f32, f32, f32)> {
        let n = m.nodes.iter().find(|n| n.name == name).unwrap();
        let o = n.pos - m.shift; // back to scene coordinates (the origin rule lifts the floor onto y = 0)
        n.prims.iter().flat_map(|p| p.mesh.pos.iter().map(move |q| (q.x + o.x, q.y + o.y, q.z + o.z))).collect()
    };
    let door = pts("kitchen_wall_n");
    assert!(!door.iter().any(|p| p.0 > 0.751 && p.0 < 1.649 && p.1 > 0.001 && p.1 < 2.099), "geometry in the door");
    assert!(
        door.iter().any(|p| (p.0 - 0.75).abs() < 1e-3) && door.iter().any(|p| (p.0 - 1.65).abs() < 1e-3),
        "door edges"
    );
    assert!(door.iter().any(|p| (p.1 - 2.1).abs() < 1e-3), "door top");
    let win = pts("kitchen_wall_e");
    assert!(!win.iter().any(|p| p.2 > -0.599 && p.2 < 0.599 && p.1 > 0.901 && p.1 < 1.899), "geometry in the window");
    assert!(win.iter().any(|p| (p.1 - 0.9).abs() < 1e-3) && win.iter().any(|p| (p.1 - 1.9).abs() < 1e-3), "sill/top");
    // a window comes with frame and glass, unless the file builds its own
    let parts = |extra: &str| -> Vec<String> {
        let m = model("room", &format!("room shop 3 3 2.5\nwindow e 1.2 1.0 sill=0.9\n{extra}"));
        m.nodes.iter().map(|n| n.name.clone()).collect()
    };
    let ready = parts("");
    assert!(ready.contains(&"shop_windows".to_string()) && ready.contains(&"shop_glass".to_string()), "{ready:?}");
    let own = parts("part window_glass mat=glass\n  box 0.01 1 1.2 at 1.55 1.4 0\n");
    assert!(!own.contains(&"shop_windows".to_string()), "{own:?}");
    // bad openings are refused with a hint
    let r = wisply_forge::build("t.forge", "room 3 3 2.5\ndoor s 4 2\n", &wisply_forge::BuildOpts::default());
    assert!(!r.ok && r.diags.join(" ").contains("past the wall"), "{:?}", r.diags);

    let src = "part ground mat=grass\n  box 4 0.1 4\ndef pebble\n  part pebbles mat=stone\n    sphere 0.04\nend\n\
               scatter pebble 30 on ground top spacing=0.25 scale=0.8..1.2\n";
    let m = model("scatter", src);
    let peb = m.nodes.iter().find(|n| n.name == "pebbles").expect("pebbles part");
    let ys: Vec<f32> = peb.prims.iter().flat_map(|p| p.mesh.pos.iter().map(|q| q.y + peb.pos.y - m.shift.y)).collect();
    let xs: Vec<f32> = peb.prims.iter().flat_map(|p| p.mesh.pos.iter().map(|q| q.x + peb.pos.x)).collect();
    let (ylo, yhi) = ys.iter().fold((f32::MAX, f32::MIN), |a, &y| (a.0.min(y), a.1.max(y)));
    let (xlo, xhi) = xs.iter().fold((f32::MAX, f32::MIN), |a, &x| (a.0.min(x), a.1.max(x)));
    assert!(ylo > 0.0 && yhi < 0.11, "pebbles sit on the top face: {ylo}..{yhi}");
    assert!(xhi - xlo > 2.5, "spread {}", xhi - xlo);
    // 30 separate pebbles: count the connected pieces (points closer than 1 mm are one point)
    let mut pts: Vec<(f32, f32, f32)> = Vec::new();
    let mut up: Vec<usize> = Vec::new();
    fn root(up: &mut [usize], mut i: usize) -> usize {
        while up[i] != i {
            up[i] = up[up[i]];
            i = up[i];
        }
        i
    }
    for p in &peb.prims {
        let base = pts.len();
        pts.extend(p.mesh.pos.iter().map(|q| (q.x, q.y, q.z)));
        up.extend(base..pts.len());
        for t in p.mesh.idx.chunks(3) {
            for k in 1..3 {
                let (a, b) = (root(&mut up, base + t[0] as usize), root(&mut up, base + t[k] as usize));
                up[a] = b;
            }
        }
    }
    let mut key: std::collections::HashMap<(i32, i32, i32), usize> = Default::default();
    for (i, p) in pts.iter().enumerate() {
        let k = ((p.0 * 1000.0) as i32, (p.1 * 1000.0) as i32, (p.2 * 1000.0) as i32);
        let j = *key.entry(k).or_insert(i);
        let (a, b) = (root(&mut up, i), root(&mut up, j));
        up[a] = b;
    }
    let pieces: std::collections::HashSet<usize> = (0..pts.len()).map(|i| root(&mut up, i)).collect();
    assert_eq!(pieces.len(), 30, "pebbles");
}

/// `--quality game` on a person: LOD0-2 under one skeleton, AO baked, Idle/Walk/Run in GLB and FBX.
#[test]
fn game_person_has_lods_one_rig_and_clips() {
    let dir = std::env::temp_dir().join(format!("forge_game_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("hiker.forge");
    std::fs::write(
        &src,
        "model hiker\nhuman hiker height=1.75 sex=female top=tshirt:#3a6 bottom=jeans shoes=boot hair=ponytail\n",
    )
    .unwrap();
    let exe = env!("CARGO_BIN_EXE_wisply-forge");
    let (glb, fbx_path) = (dir.join("hiker.glb"), dir.join("hiker.fbx"));
    let o = std::process::Command::new(exe)
        .env("FORGE_HOME", dir.join("home"))
        .args([
            "build",
            src.to_str().unwrap(),
            "-o",
            glb.to_str().unwrap(),
            fbx_path.to_str().unwrap(),
            "--quality",
            "game",
        ])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.starts_with("ok tris=") && out.contains("lod tris="), "{out}");
    let lods: Vec<usize> = out
        .split("lod tris=")
        .nth(1)
        .unwrap()
        .split_whitespace()
        .next()
        .unwrap()
        .split('/')
        .map(|x| x.parse().unwrap())
        .collect();
    assert_eq!(lods.len(), 3);
    assert!(lods[0] <= 15000 && lods[1] < lods[0] && lods[2] < lods[1], "{lods:?}");
    let b = std::fs::read(&glb).unwrap();
    let n = u32::from_le_bytes(b[12..16].try_into().unwrap()) as usize;
    let j = String::from_utf8_lossy(&b[20..20 + n]).to_string();
    assert_eq!(j.matches("\"inverseBindMatrices\"").count(), 1, "one skeleton for all LODs");
    assert_eq!(j.matches("\"name\":\"Hips\"").count(), 1);
    for c in ["Idle", "Walk", "Run"] {
        assert!(j.contains(&format!("\"name\":\"{c}\",\"samplers\"")), "glb clip {c}");
    }
    assert!(j.contains("TEXCOORD_1") && j.contains("occlusionTexture"), "game bakes AO by default");
    let doc = fbx::read(&std::fs::read(&fbx_path).unwrap()).unwrap();
    let objects = doc.iter().find(|x| x.name == "Objects").unwrap();
    let stacks: Vec<String> = objects
        .children("AnimationStack")
        .map(|s| match &s.props[1] {
            fbx::Prop::Str(v) => String::from_utf8_lossy(v).split('\0').next().unwrap().to_string(),
            _ => String::new(),
        })
        .collect();
    assert_eq!(stacks, ["Idle", "Walk", "Run"]);
    assert!(objects.children("AnimationCurve").count() >= 3 * 15 * 3);
    let limbs =
        objects.children("Model").filter(|m| matches!(&m.props[2], fbx::Prop::Str(v) if v == b"LimbNode")).count();
    let bones = j.matches("\"translation\"").count();
    assert!(limbs > 20 && limbs < bones, "one LimbNode set: {limbs}");
    // --bake 0 / --lod 1 turn the game defaults off
    let o = std::process::Command::new(exe)
        .env("FORGE_HOME", dir.join("home"))
        .args([
            "build",
            src.to_str().unwrap(),
            "-o",
            glb.to_str().unwrap(),
            "--quality",
            "game",
            "--bake",
            "0",
            "--lod",
            "1",
        ])
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout);
    assert!(out.starts_with("ok tris=") && !out.contains("lod tris="), "{out}");
    let b = std::fs::read(&glb).unwrap();
    assert!(!String::from_utf8_lossy(&b).contains("occlusionTexture"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every `wisply forge <command>` the skill tells an AI to run is known to the program.
#[test]
fn the_commands_of_the_skill_exist() {
    let skill = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../skills/forge/SKILL.md")).unwrap();
    let mut words: Vec<&str> = skill
        .split("`wisply forge ")
        .skip(1)
        .filter_map(|s| s.split([' ', '`']).next())
        .filter(|w| w.chars().all(|c| c.is_ascii_lowercase()))
        .collect();
    words.sort_unstable();
    words.dedup();
    assert!(words.contains(&"grammar") && words.contains(&"build"), "{words:?}");
    for w in words {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_wisply-forge")).arg(w).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(!said.contains("unknown command"), "wisply forge {w}: {said}");
        if w == "grammar" {
            assert!(out.status.success() && String::from_utf8_lossy(&out.stdout).contains("## Shapes"));
        }
    }
}
