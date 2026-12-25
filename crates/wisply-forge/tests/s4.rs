//! Buildings step: shared copies, house kit, city kit and decals, measured on the built meshes and
//! read back from the files with code that shares nothing with the writer.
use std::path::PathBuf;
use wisply_forge::export::{TexFiles, fbx, glb, obj};
use wisply_forge::import::read_glb;
use wisply_forge::math::{V3, v3};
use wisply_forge::pipeline::{BuildOpts, Model};

/// Where the models a test `use`s live.
fn dir(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s4-{name}"));
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn build_in(dir: &std::path::Path, src: &str) -> (Model, Vec<String>) {
    let file = dir.join("t.forge");
    let (b, diags) = wisply_forge::extras::build_seeded(file.to_str().unwrap(), src, &BuildOpts::default(), 0);
    let diags: Vec<String> = diags.iter().map(|d| d.to_string()).collect();
    (b.unwrap_or_else(|| panic!("{diags:?}\n{src}")).model, diags)
}

#[track_caller]
fn clean_in(dir: &std::path::Path, src: &str) -> Model {
    let (m, d) = build_in(dir, src);
    // a street or a row of copies is rightly bigger than the "one object" size
    assert!(d.iter().all(|d| d.to_string().contains(" m big")), "{d:?}\n{src}");
    m
}

fn glb_of(m: &Model) -> Vec<u8> {
    glb::write(m, &m.mats.iter().map(|_| None).collect::<Vec<_>>())
}

/// A lopsided little thing: a swapped or mirrored axis shows.
const HUT: &str = "model hut\npart walls mat=red\n  box 1 0.6 0.8 at 0 0.3 0\npart flag mat=blue\n  \
                   box 0.1 0.5 0.2 at 0.4 0.8 -0.27\n  sphere 0.1 at 0.4 1.1 -0.2\n";

/// (at, turn around y in degrees, mirrored in x)
const SPOTS: [([f32; 3], f32, bool); 5] = [
    ([0.0, 0.0, 0.0], 0.0, false),
    ([3.0, 0.0, 0.0], 90.0, false),
    ([6.0, 0.0, 1.0], 37.0, false),
    ([9.0, 0.0, 0.0], 0.0, true),
    ([12.0, 0.0, -2.0], 205.0, true),
];

fn street() -> String {
    let mut s = String::from("model street\n");
    for (at, turn, mirrored) in SPOTS {
        let m = if mirrored { " mirror x" } else { "" };
        s += &format!("use \"hut\" at {} {} {} rot 0 {turn} 0{m}\n", at[0], at[1], at[2]);
    }
    s
}

/// All world vertices of the named nodes, sorted so two sets can be compared.
fn sorted(mut v: Vec<V3>) -> Vec<V3> {
    let key = |p: &V3| p.arr().map(|x| (x * 200.0).round() as i64);
    v.sort_by_key(key);
    v
}

fn verts(m: &Model, i: usize) -> Vec<V3> {
    m.prims(i).iter().flat_map(|p| p.mesh.pos.iter().map(|q| *q + m.nodes[i].pos)).collect()
}

#[test]
fn copies_share_one_mesh_in_glb_and_fbx_and_land_in_the_right_places() {
    let d = dir("street");
    std::fs::write(d.join("hut.forge"), HUT).unwrap();
    let m = clean_in(&d, &street());
    // `mirror x` keeps the copy and adds its mirror image
    let houses = SPOTS.len() + SPOTS.iter().filter(|s| s.2).count();
    assert_eq!(m.nodes.len(), 2 * houses);
    assert_eq!(m.nodes.iter().filter(|n| n.inst.is_some()).count(), 2 * (houses - 1));
    // the first house sits at the origin without a turn: every other one follows from it
    let file = glb_of(&m);
    let info = glb::read(&file).unwrap();
    let j = info.json.as_ref().unwrap();
    assert_eq!(j.len_of("meshes"), 2);
    let nodes = j.get("nodes").unwrap().arr();
    assert_eq!(nodes.iter().filter(|n| n.get("mesh").is_some()).count(), 2 * houses);
    assert_eq!(info.tris, m.tri_count());
    // an independent reader puts every copy where the spot says
    let back = read_glb(&file).unwrap();
    let read: Vec<V3> = back.meshes.iter().flat_map(|x| x.raw.pos.iter().copied()).collect();
    let mut want = Vec::new();
    for (at, turn, mirrored) in SPOTS {
        let (s, c) = turn.to_radians().sin_cos();
        for part in 0..2 {
            for p in verts(&m, part) {
                let q = v3(c * p.x + s * p.z, p.y, -s * p.x + c * p.z) + v3(at[0], at[1], at[2]);
                want.push(q);
                if mirrored {
                    want.push(v3(-q.x, q.y, q.z));
                }
            }
        }
    }
    assert_eq!(read.len(), want.len());
    for (a, b) in sorted(read).into_iter().zip(sorted(want)) {
        assert!((a - b).len() < 1e-4, "{a:?} is not {b:?}");
    }
    // the materialized copies agree with the file, and their triangles still face outwards
    for i in 0..m.nodes.len() {
        let volume: f32 = m
            .prims(i)
            .iter()
            .flat_map(|p| p.mesh.idx.as_chunks::<3>().0.iter().map(|t| [0, 1, 2].map(|k| p.mesh.pos[t[k] as usize])))
            .map(|[a, b, c]| a.dot(b.cross(c)))
            .sum();
        assert!(volume > 0.0, "node {i} is inside out");
    }
    // FBX: one geometry, many models, same size as the GLB
    let fbx = fbx::read(&fbx::write(&m, &vec![TexFiles::default(); m.mats.len()])).unwrap();
    let geos = fbx.iter().find(|n| n.name == "Objects").unwrap().children("Geometry").count();
    assert_eq!(geos, 2);
    let (tris, models, _, _, size) = fbx::stats(&fbx);
    assert_eq!((tris, models), (m.tri_count(), 2 * houses));
    for k in 0..3 {
        assert!((size[k] - info.size[k] as f64).abs() < 0.02, "{size:?} {:?}", info.size);
    }
    // formats without instancing write every copy out
    let (text, _) = obj::write(&m, &vec![TexFiles::default(); m.mats.len()], "t");
    let faces = String::from_utf8(text).unwrap().lines().filter(|l| l.starts_with("f ")).count();
    assert_eq!(faces, m.tri_count());
}

#[test]
fn a_model_without_copies_has_no_shared_nodes_and_builds_alike_twice() {
    let d = dir("single");
    let src = "model one\npart a mat=red\n  box 1 1 1\npart b mat=red\n  box 1 1 1 at 2 0 0\n";
    let m = clean_in(&d, src);
    assert!(m.nodes.iter().all(|n| n.inst.is_none()));
    assert_eq!(glb::read(&glb_of(&m)).unwrap().json.unwrap().len_of("meshes"), 2);
    assert_eq!(glb_of(&m), glb_of(&clean_in(&d, src)));
}

#[test]
fn films_and_solid_checks_see_every_copy() {
    let d = dir("seen");
    let m = clean_in(&d, "model row\nfor i in 0..4\n  part post mat=red\n    box 1 1 1 at i*3 0.5 0\nend\n");
    assert!(m.nodes.iter().any(|n| n.inst.is_some()), "the posts share one mesh");
    let film = wisply_forge::cine::geo::Geo::new(&m, &Default::default(), &[]);
    assert_eq!(film.tri.len(), m.tri_count());
    assert_eq!(wisply_forge::prove::solid::Solid::new(&m).tri.len(), m.tri_count());
}

#[test]
fn thousands_of_copies_take_one_house_of_meshes() {
    let d = dir("crowd");
    std::fs::write(d.join("hut.forge"), HUT).unwrap();
    let one = clean_in(&d, "model c\nuse \"hut\"\n");
    let m = clean_in(&d, "model c\nfor i in 0..20\n  use \"hut\" at 0 0 i*2 rep 100 2 0 0\n");
    assert_eq!(m.nodes.len(), 4000);
    let held: usize = m.nodes.iter().map(|n| n.prims.iter().map(|p| p.mesh.pos.len()).sum::<usize>()).sum();
    let single: usize = one.nodes.iter().map(|n| n.prims.iter().map(|p| p.mesh.pos.len()).sum::<usize>()).sum();
    assert_eq!(held, single);
    assert_eq!(glb::read(&glb_of(&m)).unwrap().json.unwrap().len_of("meshes"), 2);
}

/// World triangles of every node whose name passes `want`.
fn tris(m: &Model, want: impl Fn(&str) -> bool) -> Vec<[V3; 3]> {
    let mut out = Vec::new();
    for (i, n) in m.nodes.iter().enumerate().filter(|(_, n)| want(&n.name)) {
        for p in m.prims(i).iter() {
            out.extend(
                p.mesh.idx.as_chunks::<3>().0.iter().map(|t| [0, 1, 2].map(|k| p.mesh.pos[t[k] as usize] + n.pos)),
            );
        }
    }
    out
}

/// Where a ray first meets the triangles (Moller-Trumbore), as a distance along `dir`.
fn hit(tris: &[[V3; 3]], from: V3, dir: V3) -> Option<f32> {
    let one = |t: &[V3; 3]| {
        let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
        let p = dir.cross(e2);
        let det = e1.dot(p);
        if det.abs() < 1e-9 {
            return None;
        }
        let s = from - t[0];
        let u = s.dot(p) / det;
        let q = s.cross(e1);
        let v = dir.dot(q) / det;
        let k = e2.dot(q) / det;
        (u >= -1e-6 && v >= -1e-6 && u + v <= 1.0 + 1e-6 && k > 0.0).then_some(k)
    };
    tris.iter().filter_map(one).min_by(f32::total_cmp)
}

fn extent(tris: &[[V3; 3]]) -> (V3, V3) {
    let start = (V3::splat(f32::MAX), V3::splat(f32::MIN));
    tris.iter().flatten().fold(start, |a, p| (a.0.min(*p), a.1.max(*p)))
}

/// Pairs of triangles that lie in one plane, face the same way and share area: they flicker.
fn flicker(tris: &[[V3; 3]]) -> Vec<(V3, V3)> {
    use std::collections::BTreeMap;
    let mut planes: BTreeMap<[i64; 4], Vec<usize>> = BTreeMap::new();
    let normal = |t: &[V3; 3]| (t[1] - t[0]).cross(t[2] - t[0]);
    for (i, t) in tris.iter().enumerate() {
        let n = normal(t);
        if n.len() < 2e-6 {
            continue;
        }
        let n = n.norm();
        let key = [n.x, n.y, n.z, n.dot(t[0]) * 20.0].map(|v| (v * 100.0).round() as i64);
        planes.entry(key).or_default().push(i);
    }
    let apart = |a: &[V3; 3], b: &[V3; 3], n: V3| {
        [a, b].iter().any(|t| {
            (0..3).any(|k| {
                let axis = n.cross(t[(k + 1) % 3] - t[k]).norm();
                let span = |t: &[V3; 3]| {
                    t.iter().map(|p| p.dot(axis)).fold((f32::MAX, f32::MIN), |s, v| (s.0.min(v), s.1.max(v)))
                };
                let (p, q) = (span(a), span(b));
                p.1.min(q.1) - p.0.max(q.0) < 3e-4
            })
        })
    };
    let mut bad = Vec::new();
    // boxes first: a tiled roof puts thousands of triangles into one plane
    let near = |i: usize, j: usize| {
        let (a, b) = (extent(&tris[i..=i]), extent(&tris[j..=j]));
        (0..3).all(|k| a.0.arr()[k] <= b.1.arr()[k] + 3e-4 && b.0.arr()[k] <= a.1.arr()[k] + 3e-4)
    };
    for group in planes.values() {
        for (k, &i) in group.iter().enumerate() {
            let n = normal(&tris[i]).norm();
            for &j in &group[k + 1..] {
                if !near(i, j) {
                    continue;
                }
                let same_plane = (tris[j][0] - tris[i][0]).dot(n).abs() < 2e-4;
                if same_plane && !apart(&tris[i], &tris[j], n) && bad.len() < 400 {
                    bad.push((tris[i][0], tris[j][0]));
                }
            }
        }
    }
    bad
}

/// (storey, side, width, height, offset, sill)
const HOLES: [(u32, char, f32, f32, f32, f32); 9] = [
    (1, 's', 1.0, 2.1, -2.2, 0.0),
    (1, 's', 1.437, 1.312, 1.6, 0.9),
    (1, 'n', 1.2, 1.2, -2.0, 0.9),
    (1, 'w', 1.111, 1.2, 0.3, 0.85),
    (1, 'e', 0.9, 0.7, 0.0, 1.4),
    (2, 's', 1.4, 2.2, 1.6, 0.0),
    (2, 'n', 1.2, 1.2, 2.0, 0.9),
    (2, 'e', 1.2, 1.2, -0.5, 0.9),
    (3, 'w', 0.6, 0.8, 1.0, 1.1),
];

fn tall_house() -> String {
    let mut s = String::from("model tall\nroom house 8 6 2.6\n");
    for storey in 1..=3 {
        if storey > 1 {
            s += "storey 2.6\n";
        }
        for (_, side, w, h, at, sill) in HOLES.iter().filter(|o| o.0 == storey) {
            let kind = if *sill == 0.0 { "door" } else { "window" };
            let sill = if *sill == 0.0 { String::new() } else { format!(" sill={sill}") };
            s += &format!("{kind} {side} {w} {h} at={at}{sill} fill\n");
        }
    }
    s + "roof gable pitch=38\nchimney -2.4 -1\n"
}

#[test]
fn openings_are_exact_to_a_millimetre_on_every_storey() {
    let m = clean_in(&dir("tall"), &tall_house());
    let ground = extent(&tris(&m, |n| n == "house_wall_s")).0.y;
    for (storey, side, w, h, at, sill) in HOLES {
        let name = if storey == 1 { "house".to_string() } else { format!("house{storey}") };
        let wall = tris(&m, |n| n == format!("{name}_wall_{side}"));
        let (lo, hi) = extent(&wall);
        assert!((lo.y - ground - 2.8 * (storey - 1) as f32).abs() < 1e-3, "storey {storey} floor at {}", lo.y);
        let ns = side == 'n' || side == 's';
        let mid = if ns { (lo.x + hi.x) / 2.0 } else { (lo.z + hi.z) / 2.0 };
        let blocked = |u: f32, y: f32| {
            let (from, dir) = if ns {
                (v3(mid + u, lo.y + y, hi.z + 1.0), v3(0.0, 0.0, -1.0))
            } else {
                (v3(hi.x + 1.0, lo.y + y, mid + u), v3(-1.0, 0.0, 0.0))
            };
            hit(&wall, from, dir).is_some()
        };
        let what = format!("storey {storey} {side} {w}x{h} at {at}");
        let (cu, cy) = (at + 0.013, sill + h / 2.0 + 0.017);
        for (edge, out) in [(at - w / 2.0, -1.0), (at + w / 2.0, 1.0)] {
            assert!(!blocked(edge - out * 0.001, cy), "{what}: wall inside the side at {edge}");
            assert!(blocked(edge + out * 0.001, cy), "{what}: wall missing beside {edge}");
        }
        assert!(!blocked(cu, sill + h - 0.001), "{what}: wall below the head");
        assert!(blocked(cu, sill + h + 0.001), "{what}: wall missing above the head");
        if sill > 0.0 {
            assert!(!blocked(cu, sill + 0.001), "{what}: wall above the sill");
            assert!(blocked(cu, sill - 0.001), "{what}: wall missing under the sill");
        }
    }
    let bad = flicker(&tris(&m, |_| true));
    assert!(bad.is_empty(), "coplanar faces: {bad:?}");
}

#[test]
fn stairs_reach_the_next_floor_through_a_hole() {
    for kind in ["straight", "l", "u"] {
        let src = format!("model s\nroom house 8 6 2.6\nstairs {kind} nw\nstorey 2.6\nroof flat\n");
        let m = clean_in(&dir("stairs"), &src);
        let steps = tris(&m, |n| n == "house_stairs1");
        let ground = extent(&tris(&m, |n| n == "house_wall_s")).0.y;
        let (lo, hi) = extent(&steps);
        // 2.8 m of rise in steps of at most 19 cm: 15 rises, the last one is the upper floor
        assert!((hi.y - ground - 2.8 * 14.0 / 15.0).abs() < 1e-3, "{kind}: top step at {}", hi.y - ground);
        assert!((lo.y - ground).abs() < 1e-3, "{kind}: stairs start at {}", lo.y - ground);
        // above the upper steps there is no floor to bump into
        let floor = tris(&m, |n| n == "house2_slab" || n == "house2_floor");
        let mut high = 0;
        for t in steps.iter().filter(|t| t.iter().all(|p| (p.y - hi.y).abs() < 1e-4)) {
            let c = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
            assert!(hit(&floor, c + v3(0.0, 0.01, 0.0), v3(0.0, 1.0, 0.0)).is_none(), "{kind}: floor over {c:?}");
            high += 1;
        }
        assert!(high >= 2, "{kind}");
        let bad = flicker(&tris(&m, |_| true));
        assert!(bad.is_empty(), "{kind}: coplanar faces: {bad:?}");
    }
}

#[test]
fn flights_above_each_other_leave_the_stairwell_open() {
    for kind in ["straight", "l", "u"] {
        let flight = format!("stairs {kind} nw\n");
        let src = format!("model s\nroom house 8 6 2.6\n{flight}storey\n{flight}storey\nroof flat\n");
        let m = clean_in(&dir("well"), &src);
        let lower = tris(&m, |n| n == "house_stairs1");
        let upper = tris(&m, |n| n == "house2_stairs1");
        // head room over every tread of the lower flight
        for t in lower.iter().filter(|t| t.iter().all(|p| (p.y - t[0].y).abs() < 1e-4)) {
            let c = (t[0] + t[1] + t[2]) * (1.0 / 3.0);
            if let Some(d) = hit(&upper, c + v3(0.0, 0.01, 0.0), v3(0.0, 1.0, 0.0)) {
                assert!(d > 1.9, "{kind}: {d} m over {c:?}");
            }
        }
        let bad = flicker(&tris(&m, |_| true));
        assert!(bad.is_empty(), "{kind}: coplanar faces: {bad:?}");
    }
}

/// Two storeys, gable roof; `{i}`-free so every call builds the same house.
const HOME: &str = "def home\n  room h 6 5 2.6 wall=#e8dcc0\n    door s 1 2.1 at=-1.5 fill\n    window s 1.2 1.2 at=1.2 fill\n  \
                    storey\n    window s 1.2 1.2 rep 2 fill\n    roof gable pitch=38\n    chimney -1.8 -1\nend\n";

#[test]
fn twenty_houses_from_one_def_hold_one_house_of_meshes() {
    let d = dir("block");
    let one = clean_in(&d, &format!("model b\n{HOME}home\n"));
    let src = format!("model b\n{HOME}for i in 0..10\n  home at i*7 0 0\n  home at i*7 0 12 rot 0 180 0\n");
    let m = clean_in(&d, &src);
    let meshes = |m: &Model| glb::read(&glb_of(m)).unwrap().json.unwrap().len_of("meshes");
    assert_eq!(m.nodes.len(), 20 * one.nodes.len());
    assert_eq!(meshes(&m), meshes(&one));
    assert_eq!(m.tri_count(), 20 * one.tri_count());
    // the copies stand where the calls say: ten steps of 7 m
    let (lo, hi) = extent(&tris(&m, |_| true));
    let (a, b) = extent(&tris(&one, |_| true));
    assert!((hi.x - lo.x - (b.x - a.x) - 63.0).abs() < 1e-2, "{lo:?} {hi:?}");
}

/// What a one-line building must bring along.
const DETAIL: [&str; 12] = [
    "walls",
    "frames",
    "glass",
    "sills",
    "grime",
    "plinth",
    "steps",
    "canopy",
    "gutter",
    "downpipes",
    "rail",
    "chimney",
];

#[test]
fn one_line_gives_a_detailed_house_without_flickering_faces() {
    let m = clean_in(&dir("building"), "model h\nbuilding 9 8 2 seed=3\n");
    let has = |part: &str| m.nodes.iter().any(|n| n.name == format!("building_{part}"));
    for part in DETAIL {
        assert!(has(part), "no {part}: {:?}", m.nodes.iter().map(|n| &n.name).collect::<Vec<_>>());
    }
    let (mut seen, mut found) = (Vec::new(), Vec::new());
    for src in [
        "building 9 8 2 seed=3",
        "building 12 9 3 style=town seed=7 inside",
        "building 10 8 2 style=shop seed=2",
        "building 11 7 1 roof=hip seed=5",
        "building 8 10 2 style=house seed=9",
    ] {
        let m = clean_in(&dir("building"), &format!("model h\n{src}\n"));
        let all = tris(&m, |_| true);
        assert!((1_000..200_000).contains(&all.len()), "{src}: {} triangles", all.len());
        let who = |p: V3| {
            let has = |i: &usize| verts(&m, *i).iter().any(|q| (*q - p).len() < 1e-5);
            (0..m.nodes.len()).filter(has).map(|i| m.nodes[i].name.clone()).collect::<Vec<_>>()
        };
        // one line per pair of parts, over all the buildings, so one run shows everything
        for (a, b) in flicker(&all) {
            let pair = (who(a), who(b));
            if !seen.contains(&pair) {
                found.push(format!("{src}: {pair:?} at {a:?}"));
                seen.push(pair);
            }
        }
    }
    assert!(found.is_empty(), "coplanar faces:\n{}", found.join("\n"));
}

#[test]
fn twenty_buildings_hold_the_meshes_of_one() {
    let d = dir("twenty");
    let home = "def home\n  building 8 7 2 seed=11\nend\n";
    let one = clean_in(&d, &format!("model b\n{home}home\n"));
    let m = clean_in(
        &d,
        &format!("model b\n{home}for i in 0..10\n  home at i*9.5 0 0\n  home at i*9.5 0 20 rot 0 180 0\n"),
    );
    let meshes = |m: &Model| glb::read(&glb_of(m)).unwrap().json.unwrap().len_of("meshes");
    assert_eq!(meshes(&m), meshes(&one));
    // so many are shown without their single tiles
    let tris = m.tri_count();
    assert!(tris.is_multiple_of(20) && tris * 2 < 20 * one.tri_count(), "{tris} of 20 x {}", one.tri_count());
    // the same building written twenty times over shares too
    let plain = clean_in(&d, "model b\nfor i in 0..20\n  building 8 7 2 seed=11 at i*9.5 0 0\n");
    assert_eq!(meshes(&plain), meshes(&one));
}

#[test]
fn streets_bring_their_furniture_unless_told_not_to() {
    let with = clean_in(&dir("street-props"), "model s\nroad -30,0 30,0\nroad 0,-30 0,30\n");
    let without = clean_in(&dir("street-props"), "model s\nroad -30,0 30,0 props=off\nroad 0,-30 0,30 props=off\n");
    for part in ["lamp_posts", "bins", "sign_posts", "drains", "manholes", "zebra", "bollards", "bench_slats"] {
        assert!(with.nodes.iter().any(|n| n.name == part), "no {part}");
        assert!(without.nodes.iter().all(|n| n.name != part), "{part} in spite of props=off");
    }
    let bad = flicker(&tris(&with, |_| true));
    assert!(bad.is_empty(), "coplanar faces: {bad:?}");
}

#[test]
fn roads_and_terrain_join_and_things_stand_on_the_ground() {
    let src = "model land\nterrain 60 60 h=4 seed=3 hill=14\nroad -25,0 25,0\nroad 0,-25 0,25\npad 12 12 8 8 y=1\n\
               part post mat=iron\n  box 0.2 2 0.2 at -14 1 17 on terrain\n";
    let m = clean_in(&dir("land"), src);
    let ground = tris(&m, |n| n == "terrain");
    let road = tris(&m, |n| n.starts_with("road"));
    let post = tris(&m, |n| n == "post");
    let (lo, hi) = extent(&post);
    let mid = (lo + hi) * 0.5;
    let under = |p: V3| 50.0 - hit(&ground, v3(p.x, 50.0, p.z), v3(0.0, -1.0, 0.0)).unwrap();
    // model origin moves with the bounds, so compare the post with the surface right under it
    assert!((lo.y - under(mid)).abs() < 2e-3, "post floats {} m", lo.y - under(mid));
    // along both roads the ground stays below the asphalt
    let (rlo, rhi) = extent(&road);
    let centre = (rlo + rhi) * 0.5;
    for k in -24..=24 {
        for p in [v3(centre.x + k as f32, 0.0, centre.z + 1.3), v3(centre.x + 1.3, 0.0, centre.z + k as f32)] {
            let top = 50.0 - hit(&road, v3(p.x, 50.0, p.z), v3(0.0, -1.0, 0.0)).unwrap();
            assert!(top - under(p) > 0.02, "ground pokes through at {p:?}: {top} {}", under(p));
        }
    }
    let all = tris(&m, |_| true);
    let who = |p: V3| {
        let has = |i: &usize| verts(&m, *i).iter().any(|q| (*q - p).len() < 1e-5);
        (0..m.nodes.len()).filter(has).map(|i| m.nodes[i].name.clone()).collect::<Vec<_>>()
    };
    let bad: Vec<_> = flicker(&all).into_iter().map(|b| (who(b.0), who(b.1), b.0, b.1)).collect();
    assert!(bad.is_empty(), "coplanar faces: {bad:?}");
}

#[test]
fn decals_lie_just_above_the_surface_and_follow_it() {
    let src = "model d\npart wall mat=plaster\n  box 3 2 0.2 at 0 1 0\npart tank mat=iron\n  sphere 0.5 at 4 1 0\n\
               decal crack on wall at -0.5 1 0.1 size 1\ndecal blood on wall at -0.5 1 0.1 size 0.6\n\
               decal poster \"SALE\" on wall at 0.9 1 0.1\ndecal dirt on tank at 4 1 0.6 size 0.6\n";
    let m = clean_in(&dir("decal"), src);
    let face = extent(&tris(&m, |n| n == "wall")).1.z;
    for (name, lift) in [("wall_decal", 0.0015), ("wall_decal2", 0.0021), ("wall_decal3", 0.0027)] {
        let t = tris(&m, |n| n == name);
        assert!(!t.is_empty(), "{name}");
        let (lo, hi) = extent(&t);
        assert!(
            (lo.z - face - lift).abs() < 1e-4 && (hi.z - face - lift).abs() < 1e-4,
            "{name}: {} {}",
            lo.z - face,
            hi.z - face
        );
    }
    let tank = tris(&m, |n| n == "tank");
    let (lo, hi) = extent(&tank);
    let centre = (lo + hi) * 0.5;
    let dirt = tris(&m, |n| n == "tank_decal");
    for p in dirt.iter().flatten() {
        // distance to the faceted mesh, not to the ideal sphere it stands for
        let off = hit(&tank, *p, (centre - *p).norm()).unwrap();
        assert!(off > 0.0 && off < 0.004, "{off}");
    }
    let (a, b) = extent(&dirt);
    assert!(b.z - a.z > 0.05, "flat decal on a sphere");
    assert!(flicker(&tris(&m, |_| true)).is_empty());
    let texs = wisply_forge::tex::bake_all(&m.mats).0;
    let json = glb::read(&glb::write(&m, &texs)).unwrap().json.unwrap();
    let mats = json.get("materials").unwrap().arr();
    let blended = mats.iter().filter(|m| m.get("alphaMode").is_some()).count();
    assert_eq!(blended, 4, "one see-through material per picture");
    assert_eq!(glb_of(&m), glb_of(&clean_in(&dir("decal"), src)));
}

#[test]
fn hostile_lines_give_one_clear_error() {
    let d = dir("hostile");
    let room = "room a 6 5 2.6\n";
    let wall = "part w\n  box 1 1 1\n";
    for bad in [
        format!("{room}window s 1 1 rep 1000000"),
        format!("{room}window s 1 1 rep 3 1e30"),
        format!("{room}window s 1 9"),
        format!("{room}storey 1e9"),
        format!("{room}for i in 0..200\n  storey"),
        format!("{room}roof gable pitch=89"),
        format!("{room}roof cone"),
        format!("{room}stairs u width=100"),
        format!("{room}balcony s 1e9"),
        format!("{room}chimney 1e9 0"),
        "room a 1 1 2.6\nstairs straight\nstorey".to_string(),
        "storey".to_string(),
        "building 8 8".to_string(),
        "building 1 1 1".to_string(),
        "building 8 8 1e9".to_string(),
        "building 8 8 2 style=castle".to_string(),
        "building 8 8 2 roof=dome".to_string(),
        "building 8 8 2 h=99".to_string(),
        "road 0,0".to_string(),
        "road 0,0 0,0".to_string(),
        "road 0,0 1e9,0".to_string(),
        "road 0,0 10,0 0,0.1".to_string(),
        "terrain 1e9 1e9".to_string(),
        "terrain 100 100 cell=0.01".to_string(),
        "terrain 10 10 map=\"nothing.png\"".to_string(),
        "pad 0 0 -1 1".to_string(),
        format!("{wall}box 1 1 1 at 0 0 on terrain"),
        format!("{wall}decal blood on nothing at 0 0 0"),
        format!("{wall}decal ooze on w at 0 0 0"),
        format!("{wall}decal \"nothing.png\" on w at 0 0.5 0"),
        format!("{wall}decal crack on w at 0 0 0 size 0"),
        format!("{wall}decal crack on w at 1e9 0 0"),
        format!("{wall}decal crack on w at 0 90 0 dir=+x"),
        format!("{wall}decal crack on w"),
    ] {
        let src = format!("model h\n{bad}\n");
        let file = d.join("t.forge");
        let (_, diags) = wisply_forge::extras::build_seeded(file.to_str().unwrap(), &src, &BuildOpts::default(), 0);
        let errors: Vec<String> = diags.iter().filter(|x| x.is_error()).map(|x| x.to_string()).collect();
        assert!((1..=3).contains(&errors.len()), "{bad}: {errors:?}");
        assert!(errors[0].contains("hint:"), "{bad}: {errors:?}");
    }
}
