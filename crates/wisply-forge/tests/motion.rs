//! `joint` and `camera`: the keys are read back from the GLB and FBX files with code that shares
//! nothing with the writer and compared with the formulas; collisions are found, false ones are not.
use std::f64::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use wisply_forge::export::{TexFiles, fbx, glb};
use wisply_forge::motion::{self, Rig};
use wisply_forge::pipeline::{BuildOpts, Model};

fn build(src: &str) -> (Model, Vec<String>) {
    let (b, diags) = wisply_forge::extras::build_seeded("t.forge", src, &BuildOpts::default(), 0);
    let diags: Vec<String> = diags.iter().map(|d| d.to_string()).collect();
    (b.unwrap_or_else(|| panic!("{diags:?}\n{src}")).model, diags)
}

fn clean(src: &str) -> Model {
    let (m, d) = build(src);
    assert!(d.is_empty(), "{d:?}\n{src}");
    m
}

type M3 = [[f64; 3]; 3];

fn of_quat(q: &[f64]) -> M3 {
    let [x, y, z, w] = [q[0], q[1], q[2], q[3]];
    [
        [1.0 - 2.0 * (y * y + z * z), 2.0 * (x * y - z * w), 2.0 * (x * z + y * w)],
        [2.0 * (x * y + z * w), 1.0 - 2.0 * (x * x + z * z), 2.0 * (y * z - x * w)],
        [2.0 * (x * z - y * w), 2.0 * (y * z + x * w), 1.0 - 2.0 * (x * x + y * y)],
    ]
}

/// Turn by `deg` around X (0), Y (1) or Z (2).
fn turn(k: usize, deg: f64) -> M3 {
    let (s, c) = deg.to_radians().sin_cos();
    let mut m = [[0.0; 3]; 3];
    let (a, b) = ((k + 1) % 3, (k + 2) % 3);
    m[k][k] = 1.0;
    (m[a][a], m[a][b], m[b][a], m[b][b]) = (c, -s, s, c);
    m
}

fn times(a: &M3, b: &M3) -> M3 {
    let mut m = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] = (0..3).map(|k| a[i][k] * b[k][j]).sum();
        }
    }
    m
}

fn off(a: &M3, b: &M3) -> f64 {
    (0..9).map(|i| (a[i / 3][i % 3] - b[i / 3][i % 3]).abs()).fold(0.0, f64::max)
}

/// Keys of one node: times and turns, times and places.
#[derive(Default, Debug)]
struct Keys {
    rot: Vec<(f64, M3)>,
    pos: Vec<(f64, [f64; 3])>,
}

fn glb_keys(m: &Model, clip: &str, node: &str) -> Keys {
    let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
    let file = glb::write(m, &none);
    let j = glb::read(&file).unwrap().json.unwrap();
    let json_len = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let bin = &file[28 + json_len..];
    let list = |key: &str| j.get(key).map(|v| v.arr()).unwrap_or(&[]);
    let floats = |acc: usize| -> Vec<f64> {
        let a = &list("accessors")[acc];
        let v = &list("bufferViews")[a.get("bufferView").unwrap().num() as usize];
        let at = v.get("byteOffset").map_or(0.0, |x| x.num()) as usize;
        let n = match a.get("type").unwrap().str() {
            "SCALAR" => 1,
            "VEC3" => 3,
            _ => 4,
        } * a.get("count").unwrap().num() as usize;
        (0..n).map(|i| f32::from_le_bytes(bin[at + i * 4..at + i * 4 + 4].try_into().unwrap()) as f64).collect()
    };
    let mut out = Keys::default();
    let anim = list("animations").iter().find(|a| a.get("name").unwrap().str() == clip);
    let anim = anim.unwrap_or_else(|| panic!("no clip {clip} in the GLB"));
    for c in anim.get("channels").unwrap().arr() {
        let to = c.get("target").unwrap();
        let name = list("nodes")[to.get("node").unwrap().num() as usize].get("name").unwrap().str();
        if name != node {
            continue;
        }
        let s = &anim.get("samplers").unwrap().arr()[c.get("sampler").unwrap().num() as usize];
        assert_eq!(s.get("interpolation").unwrap().str(), "LINEAR");
        let t = floats(s.get("input").unwrap().num() as usize);
        let v = floats(s.get("output").unwrap().num() as usize);
        assert!(t[0] == 0.0 && t.windows(2).all(|w| w[1] > w[0]), "{t:?}");
        if to.get("path").unwrap().str() == "rotation" {
            assert_eq!(v.len(), t.len() * 4);
            out.rot = t.iter().zip(v.chunks(4)).map(|(t, q)| (*t, of_quat(q))).collect();
        } else {
            assert_eq!(v.len(), t.len() * 3);
            out.pos = t.iter().zip(v.chunks(3)).map(|(t, p)| (*t, [p[0], p[1], p[2]])).collect();
        }
    }
    out
}

fn fbx_keys(m: &Model, clip: &str, node: &str) -> Keys {
    use fbx::Prop;
    let file = fbx::read(&fbx::write(m, &vec![TexFiles::default(); m.mats.len()])).unwrap();
    let root = |n: &str| file.iter().find(|r| r.name == n).unwrap();
    let id = |n: &fbx::Node| if let Some(Prop::I64(i)) = n.props.first() { *i } else { 0 };
    let named = |n: &fbx::Node, want: &str| matches!(&n.props[1], Prop::Str(s) if s.split(|c| *c == 0).next() == Some(want.as_bytes()));
    let text = |p: Option<&Prop>| {
        if let Some(Prop::Str(s)) = p { String::from_utf8_lossy(s).into_owned() } else { String::new() }
    };
    let objects = root("Objects");
    let conns: Vec<(i64, i64, String)> = root("Connections")
        .kids
        .iter()
        .map(|c| match (&c.props[1], &c.props[2]) {
            (Prop::I64(a), Prop::I64(b)) => (*a, *b, text(c.props.get(3))),
            _ => panic!("odd connection"),
        })
        .collect();
    let model = id(objects.children("Model").find(|n| named(n, node)).unwrap());
    let stack = id(objects.children("AnimationStack").find(|n| named(n, clip)).unwrap());
    let layer = conns.iter().find(|c| c.1 == stack).unwrap().0;
    let mut out = Keys::default();
    for (cn, _, prop) in conns.iter().filter(|c| c.1 == model && c.2.starts_with("Lcl")) {
        if !conns.iter().any(|c| c.0 == *cn && c.1 == layer) {
            continue;
        }
        let axis = |ax: &str| -> (Vec<f64>, Vec<f64>) {
            let cv = conns.iter().find(|c| c.1 == *cn && c.2 == ax).unwrap().0;
            let cv = objects.children("AnimationCurve").find(|n| id(n) == cv).unwrap();
            let (Prop::AI64(t), Prop::AF32(v)) =
                (&cv.child("KeyTime").unwrap().props[0], &cv.child("KeyValueFloat").unwrap().props[0])
            else {
                panic!("odd curve")
            };
            (t.iter().map(|t| *t as f64 / 46_186_158_000.0).collect(), v.iter().map(|v| *v as f64).collect())
        };
        let ((t, x), (_, y), (_, z)) = (axis("d|X"), axis("d|Y"), axis("d|Z"));
        for i in 0..t.len() {
            if prop == "Lcl Rotation" {
                // no jump between two keys: a game goes straight from one to the next
                if i > 0 {
                    let step = [&x, &y, &z].map(|v| (v[i] - v[i - 1]).abs()).into_iter().fold(0.0, f64::max);
                    assert!(step < 90.1, "{node}: {step} degrees in one step");
                }
                out.rot.push((t[i], times(&turn(2, z[i]), &times(&turn(1, y[i]), &turn(0, x[i])))));
            } else {
                out.pos.push((t[i], [x[i] / 100.0, y[i] / 100.0, z[i] / 100.0]));
            }
        }
    }
    out
}

/// Both files say the same turn around axis `k` (degrees) at every key.
fn turns_like(m: &Model, clip: &str, node: &str, k: usize, f: impl Fn(f64) -> f64) {
    for (file, keys) in [("glb", glb_keys(m, clip, node)), ("fbx", fbx_keys(m, clip, node))] {
        assert!(keys.rot.len() >= 2, "{file}: no keys for {node}");
        for (t, r) in &keys.rot {
            let d = off(r, &turn(k, f(*t)));
            assert!(d < 1e-4, "{file} {node} at {t} s: off by {d}");
        }
    }
}

fn moves_like(m: &Model, clip: &str, node: &str, f: impl Fn(f64) -> [f64; 3]) {
    let rest = m.local_pos(m.nodes.iter().position(|n| n.name == node).unwrap()).arr().map(|v| v as f64);
    for (file, keys) in [("glb", glb_keys(m, clip, node)), ("fbx", fbx_keys(m, clip, node))] {
        assert!(keys.pos.len() >= 2, "{file}: no keys for {node}");
        for (t, p) in &keys.pos {
            let want = f(*t);
            let d = (0..3).map(|k| (p[k] - rest[k] - want[k]).abs()).fold(0.0, f64::max);
            assert!(d < 2e-6, "{file} {node} at {t} s: {p:?}, wanted {rest:?} + {want:?}");
        }
    }
}

fn pair(dist: f64) -> String {
    format!(
        "part a mat=steel_brushed\n  gear 20 0.002 0.01 bore=0.008 at 0 0.05 0 rot 0 0 7\n\
         part b mat=brass\n  gear 40 0.002 0.01 bore=0.008 at {dist} 0.05 0\n\
         joint a spin turns=1 secs=2\njoint b spin with=a\n"
    )
}

#[test]
fn gears_run_with_the_ratio_of_their_teeth() {
    let m = clean(&pair(0.06));
    assert!(m.nodes.iter().all(|n| n.closed));
    turns_like(&m, "Motion", "a", 2, |t| 360.0 * t / 2.0);
    turns_like(&m, "Motion", "b", 2, |t| -180.0 * t / 2.0);
}

/// The meshes themselves, turned like the clip says: no corner of one gear is in the other.
#[test]
fn gears_do_not_cut_each_other() {
    let m = clean(&pair(0.06));
    let rig = Rig::of(&m).unwrap();
    // the outline of a gear is where its mesh is widest: the corners of one end face
    let face = |i: usize| -> Vec<[f64; 2]> {
        let n = &m.nodes[i];
        let (mut loop_, mid) = (Vec::new(), [[0.0, 0.05], [0.06, 0.05]][i]);
        for p in n.prims.iter().flat_map(|p| &p.mesh.pos) {
            let q = [(p.x + n.pos.x - m.shift.x) as f64, (p.y + n.pos.y - m.shift.y) as f64];
            let r = (q[0] - mid[0]).hypot(q[1] - mid[1]);
            if r > 0.015 && !loop_.iter().any(|o: &[f64; 2]| (o[0] - q[0]).hypot(o[1] - q[1]) < 1e-7) {
                loop_.push(q);
            }
        }
        loop_
    };
    let outline = |i: usize, z: u32| -> Vec<[f64; 2]> {
        let g = wisply_forge::gear::Gear {
            kind: wisply_forge::gear::Kind::Outer,
            teeth: z,
            module: 0.002,
            width: 0.01,
            helix: 0.0,
        };
        let own = face(i);
        let mid = [[0.0, 0.05], [0.06, 0.05]][i];
        // turned until its corners are those of the mesh
        let at = |deg: f64| -> Vec<[f64; 2]> {
            let (s, c) = deg.to_radians().sin_cos();
            let o = g.outline();
            o.iter()
                .map(|p| (p[0] as f64, p[1] as f64))
                .map(|(x, y)| [x * c - y * s + mid[0], x * s + y * c + mid[1]])
                .collect()
        };
        // the mesh leaves out points nobody can see, so each of its corners is one of the outline, not the other way round
        let near = |p: &[f64; 2], of: &[[f64; 2]]| {
            of.iter().map(|q| (p[0] - q[0]).hypot(p[1] - q[1])).fold(f64::MAX, f64::min)
        };
        let miss = |o: &[[f64; 2]], step: usize| own.iter().step_by(step).map(|p| near(p, o)).fold(0.0, f64::max);
        let few = own.len() / 12 + 1;
        let pitch = 360.0 / z as f64;
        let best = (0..3600)
            .map(|k| pitch * k as f64 / 3600.0)
            .min_by(|a, b| miss(&at(*a), few).total_cmp(&miss(&at(*b), few)));
        let mut o = at(best.unwrap());
        assert!(miss(&o, 1) < 2e-5, "gear {i}: the mesh is not the outline ({} m)", miss(&o, 1));
        // the outline the mesh really has, in order
        o.retain(|p| near(p, &own) < 2e-5);
        assert!(o.len() >= 6 * z as usize, "gear {i}: {} corners", o.len());
        o
    };
    let (oa, ob) = (outline(0, 20), outline(1, 40));
    let inside = |p: [f64; 2], poly: &[[f64; 2]]| {
        let mut odd = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a[1] > p[1]) != (b[1] > p[1]) && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0] {
                odd = !odd;
            }
        }
        odd
    };
    let border = |p: [f64; 2], poly: &[[f64; 2]]| {
        (0..poly.len())
            .map(|i| {
                let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
                let d = [b[0] - a[0], b[1] - a[1]];
                let l = (d[0] * d[0] + d[1] * d[1]).max(1e-30);
                let k = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1]) / l).clamp(0.0, 1.0);
                (a[0] + d[0] * k - p[0]).hypot(a[1] + d[1] * k - p[1])
            })
            .fold(f64::MAX, f64::min)
    };
    let mut worst = 0.0f64;
    // one tooth of a is 1/20 of the loop
    for step in 0..=20 {
        let pose = rig.pose("Motion", step as f64 / 20.0 / 20.0);
        let put = |o: &[[f64; 2]], i: usize| -> Vec<[f64; 2]> {
            let go = |p: &[f64; 2]| {
                let q = pose[i].apply(wisply_forge::math::v3(p[0] as f32, p[1] as f32, 0.0) + m.shift) - m.shift;
                [q.x as f64, q.y as f64]
            };
            o.iter().map(go).collect()
        };
        let (a, b) = (put(&oa, 0), put(&ob, 1));
        for (p, q) in [(&a, &b), (&b, &a)] {
            for c in p.iter().filter(|c| inside(**c, q)) {
                worst = worst.max(border(*c, q));
            }
        }
    }
    assert!(worst <= 0.01 * 0.002, "{} mm deep", worst * 1000.0);
}

#[test]
fn a_wrong_distance_of_gears_is_a_warning() {
    let (_, near) = build(&pair(0.057));
    assert!(near.len() == 1 && near[0].contains("b cuts a by") && near[0].contains("60 mm"), "{near:?}");
    let (_, far) = build(&pair(0.063));
    assert!(far.len() == 1 && far[0].contains("does not mesh") && far[0].contains("3 mm too far"), "{far:?}");
    // another module never fits
    let (_, odd) = build(&pair(0.06).replace("gear 40 0.002", "gear 40 0.0025"));
    assert!(odd.iter().any(|d| d.contains("modules differ")), "{odd:?}");
}

#[test]
fn the_second_gear_of_a_shaft_drives_too() {
    // a (20) drives b (40); c (10) sits on the shaft of b and drives d (30)
    let (m, _) = build(
        "part a mat=steel_brushed\n  gear 20 0.002 0.01 at 0 0.1 0\npart b mat=brass\n  gear 40 0.002 0.01 at 0.06 0.1 0\n\
         part c mat=brass parent=b\n  gear 10 0.002 0.01 at 0.06 0.1 0.01\n\
         part d mat=steel_brushed\n  gear 30 0.002 0.01 at 0.1 0.1 0.01\n\
         joint a spin turns=6\njoint b spin with=a\njoint d spin with=c\n",
    );
    turns_like(&m, "Motion", "b", 2, |t| -1080.0 * t / 2.0);
    turns_like(&m, "Motion", "d", 2, |t| 360.0 * t / 2.0);
}

#[test]
fn a_walk_written_by_hand_does_not_stop_a_person() {
    let (m, said) = build("human anna height=1.7\njoint walk hinge by=25*sin(360*t) clip=Walk\n");
    assert!(m.nodes.len() == 1 && said.len() == 1 && said[0].contains("already moves by itself"), "{said:?}");
}

#[test]
fn a_gear_moves_a_rack_and_runs_in_a_ring() {
    let m = clean(
        "part g mat=steel_brushed\n  gear 20 0.002 0.01 at 0 0.1 0\npart r mat=brass\n  rack 30 0.002 0.01 at 0 0.08 0\n\
         joint g spin turns=0.25\njoint r slide with=g\n",
    );
    // the lowest point of a gear that turns left goes right
    moves_like(&m, "Motion", "r", |t| [0.02 * PI / 2.0 * t / 2.0, 0.0, 0.0]);
    let m = clean(
        "part sun mat=steel_brushed\n  gear 20 0.002 0.01 helix=15 at 0.04 0.1 0\n\
         part ring mat=brass\n  gear 60 0.002 0.01 ring=0.008 helix=15 at 0 0.1 0\n\
         joint sun spin turns=3\njoint ring spin with=sun\n",
    );
    assert!(m.nodes.iter().all(|n| n.closed));
    turns_like(&m, "Motion", "ring", 2, |t| 360.0 * t / 2.0);
}

const DOOR: &str = "part frame mat=oak\n  box 0.05 2.1 0.1 at -0.48 1.05 0 mirror x\n  box 1.01 0.05 0.1 at 0 2.125 0\n\
    part door mat=pine\n  box 0.9 2.08 0.04 at 0 1.045 0.02\njoint door hinge at=left to=90\n";
const DRAWER: &str = "part cabinet mat=oak\n  box 0.5 0.3 0.4 at 0 0.15 0\n  - box 0.46 0.26 0.4 at 0 0.15 0.02\n\
    part drawer mat=pine\n  box 0.45 0.2 0.36 at 0 0.13 0.02\njoint drawer slide to=0.3\n";
const FAN: &str = "part motor mat=steel_brushed\n  cyl 0.03 0.1 at 0 0.5 0.008 rot 90 0 0\n\
    part blades mat=plastic_white\n  box 0.05 0.3 0.004 at 0 0.5 0.06\n  box 0.3 0.05 0.004 at 0 0.5 0.06\njoint blades spin turns=3\n";

#[test]
fn door_drawer_and_fan_move_without_a_false_warning() {
    let swing = |t: f64| 0.5 - 0.5 * (TAU * t / 2.0).cos();
    let m = clean(DOOR);
    turns_like(&m, "Motion", "door", 1, |t| 90.0 * swing(t));
    // the hinge itself stays where it is: on the left edge, on the face the door opens to
    let door = m.nodes.iter().position(|n| n.name == "door").unwrap();
    let hinge = wisply_forge::math::v3(-0.45, 1.0, 0.0) + m.shift;
    for t in [0.1, 0.5, 0.8] {
        let p = Rig::of(&m).unwrap().pose("Motion", t)[door].apply(hinge);
        assert!((p - hinge).len() < 1e-5, "{p:?}");
    }
    moves_like(&clean(DRAWER), "Motion", "drawer", |t| [0.0, 0.0, 0.3 * swing(t)]);
    turns_like(&clean(FAN), "Motion", "blades", 2, |t| 360.0 * 3.0 * t / 2.0);
}

#[test]
fn a_joint_without_its_kind_is_read_from_what_it_says() {
    let leg = |line: &str| build(&format!("part leg mat=oak\n  box 0.05 0.4 0.05 at 0 0.2 0\njoint leg {line}\n"));
    let same = |with: &str, without: &str| {
        let ((m, _), (n, said)) = (leg(with), leg(without));
        let point = wisply_forge::math::v3(0.1, 0.2, 0.05);
        for t in [0.2, 0.7, 1.3] {
            let at = |m: &Model| Rig::of(m).unwrap().pose("Motion", t)[0].apply(point);
            assert_eq!(at(&m), at(&n), "{without}");
        }
        said.join(" ")
    };
    assert!(same("hinge axis=x at=0,0.4,0 by=25*sin(360*t)", "axis=x at=0,0.4,0 by=25*sin(360*t)").contains("hinge"));
    same("spin axis=y turns=2", "axis=y turns=2");
}

#[test]
fn a_formula_and_named_clips_arrive_in_both_files() {
    let m = clean(
        "let a = 30\npart post mat=oak\n  box 0.05 0.4 0.05 at 0 0.2 0\npart arm mat=pine\n  box 0.4 0.04 0.02 at 0 0.3 0.05\n\
         joint arm hinge axis=z at=0,0.3,0 by=a*sin(360*t) secs=3 clip=Wave\n\
         joint arm slide axis=z to=0.1 clip=Pull once secs=1\n",
    );
    turns_like(&m, "Wave", "arm", 2, |t| 30.0 * (TAU * t / 3.0).sin());
    moves_like(&m, "Pull", "arm", |t| [0.0, 0.0, 0.1 * t * t * (3.0 - 2.0 * t)]);
    assert_eq!(motion::clips(&m).iter().map(|c| c.name.as_str()).collect::<Vec<_>>(), ["Wave", "Pull"]);
}

#[test]
fn a_crank_moves_a_piston_through_a_rod() {
    let m = clean(
        "part crank mat=steel_brushed\n  cyl 0.05 0.02 at 0 0.1 0 rot 90 0 0\npart rod mat=steel_brushed\n  box 0.01 0.16 0.01 at 0 0.21 0.03\n\
         part piston mat=aluminum\n  cyl 0.03 0.05 at 0 0.29 0.03\n\
         joint crank spin axis=z\njoint piston slide axis=y with=crank pin=0,0.13,0.03\n\
         joint rod link crank piston pin=0,0.13,0.03 end=0,0.29,0.03\n",
    );
    let pin = |t: f64| (-0.03 * (PI * t).sin(), 0.1 + 0.03 * (PI * t).cos());
    let top = |t: f64| pin(t).1 + (0.16f64.powi(2) - pin(t).0.powi(2)).sqrt();
    moves_like(&m, "Motion", "piston", |t| [0.0, top(t) - 0.29, 0.0]);
    // both ends of the rod stay on their pins
    let v = |x: f64, y: f64| wisply_forge::math::v3(x as f32, y as f32, 0.03) + m.shift;
    let rod = m.nodes.iter().position(|n| n.name == "rod").unwrap();
    for i in 0..16 {
        let t = i as f64 / 16.0;
        let r = Rig::of(&m).unwrap().pose("Motion", t)[rod];
        let (low, high) =
            (r.apply(v(0.0, 0.13)) - v(pin(2.0 * t).0, pin(2.0 * t).1), r.apply(v(0.0, 0.29)) - v(0.0, top(2.0 * t)));
        assert!(low.len() < 1e-6 && high.len() < 1e-6, "{t}: {low:?} {high:?}");
    }
}

#[test]
fn a_part_that_runs_into_another_is_named() {
    let (_, d) = build(
        "part wall mat=brick\n  box 0.1 0.4 0.4 at 0.3 0.2 0\npart arm mat=steel_brushed\n  box 0.1 0.1 0.1 at 0 0.2 0\n\
         joint arm slide axis=x to=0.25\n",
    );
    assert!(d.len() == 1 && d[0].contains("t.forge:5:") && d[0].contains("arm cuts wall by 50 mm at t=0.5"), "{d:?}");
    // children go with their parent and do not cut it
    clean(
        "part arm mat=steel_brushed\n  box 0.3 0.05 0.05 at 0 0.2 0\npart hand parent=arm mat=brass\n  sphere 0.04 at 0.15 0.2 0\n\
         joint arm hinge axis=z at=left to=60\n",
    );
}

#[test]
fn mistakes_say_what_is_wrong() {
    let bad = |line: &str, want: &str| {
        let r = wisply_forge::check("t.forge", &format!("part door mat=oak\n  box 1 2 0.05 at 0 1 0\n{line}\n"));
        assert!(!r.ok && r.diags.iter().any(|d| d.contains(want)), "{line}: {:?}", r.diags);
    };
    bad("joint dor hinge", "did you mean door?");
    bad("joint door hing", "did you mean hinge?");
    bad("joint door hinge by=30*sni(t)", "sin");
    bad("joint door hinge with=door", "door");
    bad("joint door", "hinge, slide, spin or link");
    bad("joint door spin turns=100000", "turns");
    bad("camera look 0 0 0", "camera needs a place");
    bad("camera 7 at 1 1 1", "from 0 (start) to 1 (end)");
}

#[test]
fn a_used_model_keeps_moving_in_its_new_place() {
    let dir = std::env::temp_dir().join(format!("forge-motion-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("gate.forge"), DOOR).unwrap();
    std::fs::write(dir.join("chest.forge"), DRAWER).unwrap();
    let src =
        "use \"gate.forge\" at 2 0 0 rot 0 90 0\nuse \"gate.forge\" at -2 0 0\nuse \"chest.forge\" at 0 0 3 scale 2\n";
    let file = dir.join("house.forge").to_string_lossy().replace('\\', "/");
    let (b, d) = wisply_forge::extras::build_seeded(&file, src, &BuildOpts::default(), 0);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(d.is_empty(), "{d:?}");
    let m = b.unwrap().model;
    let clips = motion::clips(&m);
    assert_eq!((clips.len(), clips[0].tracks.len()), (1, 3), "{clips:?}");
    let drawer = m.nodes.iter().rposition(|n| n.name.ends_with("drawer")).unwrap();
    let far = Rig::of(&m).unwrap().pose("Motion", 0.5)[drawer].t;
    assert!((far.z - 0.6).abs() < 1e-5, "a drawer twice as big comes out twice as far: {far:?}");
}

fn toy() -> String {
    std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples-extra/push_toy.forge")).unwrap()
}

#[test]
fn the_push_toy_is_short_and_runs_clean() {
    let src = toy();
    assert!(src.len() < 1500, "{} characters", src.len());
    let m = clean(&src);
    let clips = motion::clips(&m);
    assert_eq!((clips.len(), clips[0].tracks.len()), (1, 8));
    // the wheels of the second axle belong to the second axle
    let at = |n: &str| m.nodes.iter().position(|x| x.name == n).unwrap();
    assert_eq!(m.nodes[at("wheels_2")].parent, Some(at("axle_2")));
    turns_like(&m, "Motion", "axle", 0, |t| 720.0 * t / 1.2);
    turns_like(&m, "Motion", "leg", 0, |t| 24.0 * (TAU * t / 1.2).sin());
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    let n = std::fs::read_dir(dir)
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().extension().is_some_and(|x| x == "forge"));
    assert_eq!(n.count(), 20);
}

#[test]
fn the_same_text_makes_the_same_bytes() {
    let one = || {
        let m = clean(&toy());
        let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
        (glb::write(&m, &none), fbx::write(&m, &vec![TexFiles::default(); m.mats.len()]))
    };
    assert!(one() == one());
}

fn png(p: &Path) -> (Vec<u8>, u32, u32) {
    let b = std::fs::read(p).unwrap_or_else(|e| panic!("{}: {e}", p.display()));
    let n = |o: usize| u32::from_be_bytes(b[o..o + 4].try_into().unwrap());
    let size = (n(16), n(20));
    (b, size.0, size.1)
}

#[test]
fn strip_and_frames_show_the_motion() {
    let dir: PathBuf = std::env::temp_dir().join(format!("forge-film-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let mut f = wisply_forge::film::Frames::new(&dir.join("film").to_string_lossy());
    for w in ["fps=8", "size=160x90", "secs=0.5", "depth", "mask"] {
        assert_eq!(f.word(w), Ok(true));
    }
    let opts = BuildOpts { strip: Some(dir.join("strip.png")), frames: Some(f), ..Default::default() };
    let src = format!("{FAN}camera 0 at 0.8 0.7 1 look 0 0.5 0\ncamera 1 at -0.8 0.7 1 look 0 0.5 0 fov=30\n");
    let r = wisply_forge::build("fan.forge", &src, &opts);
    assert!(r.ok && r.diags.is_empty(), "{:?}", r.diags);
    let (_, w, h) = png(&dir.join("strip.png"));
    assert_eq!((w, h), (6 * 320 + 7 * 4, 180 + 8));
    let film: Vec<Vec<u8>> = (1..=4)
        .map(|i| {
            let (b, w, h) = png(&dir.join(format!("film/{i:04}.png")));
            assert_eq!((w, h), (160, 90));
            assert_eq!(png(&dir.join(format!("film/depth/{i:04}.png"))).1, 160);
            assert_eq!(png(&dir.join(format!("film/mask/{i:04}.png"))).2, 90);
            b
        })
        .collect();
    assert!(!dir.join("film/0005.png").exists());
    assert!(film.windows(2).all(|p| p[0] != p[1]), "two frames are the same");
    // the same film again is the same to the byte
    let again = wisply_forge::build("fan.forge", &src, &opts);
    assert!(again.ok && film[2] == png(&dir.join("film/0003.png")).0);
    let _ = std::fs::remove_dir_all(&dir);
}
