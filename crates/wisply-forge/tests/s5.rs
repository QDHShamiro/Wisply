//! Creatures, measured with code of its own: closed bodies, the game budget, a valid rig, clips
//! whose planted feet do not slide, repeatable output and hostile input.
use std::collections::HashMap;
use wisply_forge::cine::gait::Figure;
use wisply_forge::creature::{self, Creature, CreatureSpec, KINDS};
use wisply_forge::math::{Aabb, V3, v3};
use wisply_forge::mesh::{Mesh, closed_tris};

const GAME: usize = creature::GAME_TRIS;

fn make(kind: &str, budget: Option<usize>) -> Creature {
    let spec = CreatureSpec { kind: kind.into(), name: kind.into(), ..Default::default() };
    let mut warns = Vec::new();
    let c = creature::build(&spec, budget, &mut warns).unwrap();
    assert!(warns.is_empty(), "{kind}: {warns:?}");
    c
}

/// Edges that are not shared by exactly two triangles, after welding equal places.
fn open_edges(m: &Mesh) -> usize {
    let mut place: HashMap<[u32; 3], u32> = HashMap::new();
    let weld: Vec<u32> = m
        .pos
        .iter()
        .map(|p| {
            let n = place.len() as u32;
            *place.entry([p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]).or_insert(n)
        })
        .collect();
    let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
    for t in m.idx.as_chunks::<3>().0 {
        for k in 0..3 {
            let (a, b) = (weld[t[k] as usize], weld[t[(k + 1) % 3] as usize]);
            *edges.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    edges.values().filter(|n| **n != 2).count()
}

/// Each kind is built once and every check looks at it: on a slow machine one takes half a minute.
macro_rules! each_kind {
    ($($kind:ident)*) => {
        mod each_kind {
            $(#[test]
            fn $kind() {
                let c = super::make(stringify!($kind), Some(super::GAME));
                super::whole(stringify!($kind), &c);
                super::feet(stringify!($kind), &c);
            })*
        }
        #[test]
        fn no_kind_is_left_out() {
            assert_eq!([$(stringify!($kind)),*], KINDS);
        }
    };
}
each_kind!(trex raptor longneck horse dragon dog cat cow bird triceratops stegosaurus);

/// Closed, within the budget, as long as asked, with a proper rig.
fn whole(kind: &str, c: &Creature) {
    for p in &c.pieces {
        assert!(p.mesh.pos.iter().all(|v| v.len().is_finite()), "{kind}: {} has NaN", p.what);
        let closed = closed_tris(&p.mesh.pos, p.mesh.idx.as_chunks::<3>().0.iter().copied());
        assert!(closed, "{kind}: {} not closed", p.what);
    }
    let body = &c.pieces[0].mesh;
    assert_eq!(open_edges(body), 0, "{kind}: body");
    let tris: usize = c.pieces.iter().map(|p| p.mesh.idx.len() / 3).sum();
    assert!(tris <= 12_000, "{kind}: {tris} triangles");
    let low = Aabb::from_points(&body.pos).min.y;
    assert!(low.abs() < 0.05 * c.length, "{kind}: floats {low}");
    let all: Vec<V3> = c.pieces.iter().flat_map(|p| p.mesh.pos.clone()).collect();
    let long = Aabb::from_points(&all).size().z;
    assert!((long - c.length).abs() < 0.15 * c.length, "{kind}: length {long} vs {}", c.length);
    assert!(c.tex.is_some(), "{kind}: no texture");
    let bones = &c.skin.bones;
    assert!(bones.len() > 20, "{kind}: {} bones", bones.len());
    for (i, b) in bones.iter().enumerate() {
        assert!(b.parent.is_none_or(|p| p < i), "{kind}: bone {} before its parent", b.name);
        assert_eq!(bones.iter().filter(|o| o.name == b.name).count(), 1, "{kind}: {} twice", b.name);
    }
    let points = c.pieces.iter().map(|p| p.mesh.pos.len()).sum::<usize>();
    assert_eq!((c.skin.ref_pos.len(), c.skin.ref_w.len()), (points, points));
    for w in &c.skin.ref_w {
        let sum: f32 = w.iter().map(|x| x.1).sum();
        assert!((sum - 1.0).abs() < 1e-3, "{kind}: weights sum to {sum}");
        assert!(w.iter().all(|x| x.1 >= 0.0 && (x.0 as usize) < bones.len()), "{kind}: bad weight");
    }
}

/// Where every bone head is at key `k`: walk the chain from the root.
fn pose(c: &Creature, clip: &wisply_forge::anim::Clip, k: usize) -> Vec<V3> {
    let turn = |q: [f32; 4], p: V3| {
        let u = v3(q[0], q[1], q[2]);
        p + u.cross(u.cross(p) + p * q[3]) * 2.0
    };
    let times = |a: [f32; 4], b: [f32; 4]| {
        let (u, v) = (v3(a[0], a[1], a[2]), v3(b[0], b[1], b[2]));
        let x = v * a[3] + u * b[3] + u.cross(v);
        [x.x, x.y, x.z, a[3] * b[3] - u.dot(v)]
    };
    let mut world: Vec<([f32; 4], V3)> = Vec::new();
    for b in &c.skin.bones {
        let track = clip.tracks.iter().find(|t| t.bone == b.name);
        let local = track.map_or([0.0, 0.0, 0.0, 1.0], |t| t.rot[k]);
        let rest = b.head - b.parent.map_or(V3::ZERO, |p| c.skin.bones[p].head);
        let offset = track.and_then(|t| t.pos.as_ref()).map_or(rest, |p| p[k]);
        world.push(match b.parent {
            Some(p) => (times(world[p].0, local), world[p].1 + turn(world[p].0, offset)),
            None => (local, offset),
        });
    }
    world.into_iter().map(|w| w.1).collect()
}

/// Planted feet move back at one speed.
fn feet(kind: &str, c: &Creature) {
    let clips = creature::clips::clips(&c.skin);
    let names: Vec<&str> = clips.iter().map(|c| c.name).collect();
    assert_eq!(&names[..3], ["Idle", "Walk", "Run"], "{kind}");
    assert_eq!(names.contains(&"Fly"), kind == "dragon", "{kind}: {names:?}");
    let walk = &clips[1];
    let bone = |n: &str| c.skin.bones.iter().position(|b| b.name == n);
    let hip = c.skin.bones[bone("Hips").unwrap()].head.y;
    let mut speeds = Vec::new();
    for name in ["LeftToes", "RightToes", "LeftFingers", "RightFingers"] {
        let Some(i) = bone(name) else { continue };
        let rest = c.skin.bones[i].head;
        // arms that do not reach the ground are not feet
        if rest.y > 0.3 * hip {
            continue;
        }
        let at: Vec<V3> = (0..walk.times.len()).map(|k| pose(c, walk, k)[i]).collect();
        let mut down = 0;
        for k in 1..at.len() {
            // tight: the first key of a swing is already a few millimetres up and may be slower
            let low = |p: V3| (p.y - rest.y).abs() < 0.001 * hip;
            let dz = at[k].z - at[k - 1].z;
            if low(at[k]) && low(at[k - 1]) && dz < 0.0 {
                speeds.push(-dz / (walk.times[k] - walk.times[k - 1]));
                down += 1;
            }
        }
        assert!(down > walk.times.len() / 3, "{kind}: {name} is planted for only {down} keys");
    }
    let mean = speeds.iter().sum::<f32>() / speeds.len() as f32;
    let worst = speeds.iter().map(|s| (s - mean).abs() / mean).fold(0.0f32, f32::max);
    assert!(worst < 0.04, "{kind}: foot speed varies by {:.1} %", worst * 100.0);
}

#[test]
fn the_same_line_gives_the_same_bytes_on_one_thread() {
    let shot = |c: &Creature| {
        let pos: Vec<u32> =
            c.pieces.iter().flat_map(|p| p.mesh.pos.iter()).flat_map(|p| [p.x, p.y, p.z]).map(f32::to_bits).collect();
        (pos, c.tex.as_ref().map(|t| t.1.clone()), c.nrm.clone())
    };
    let one = rayon::ThreadPoolBuilder::new().num_threads(1).build().unwrap();
    let (a, b) = (make("horse", Some(GAME)), one.install(|| make("horse", Some(GAME))));
    assert!(shot(&a) == shot(&b));
}

#[test]
fn hostile_numbers_still_give_a_closed_animal() {
    // every number gets another bad value, in two mixtures: one build takes twenty seconds on a slow machine
    for shift in [0, 2] {
        let bad = |i: usize| [f32::NAN, -5.0, 1e30, 0.0, f32::INFINITY][(i + shift) % 5];
        let spec = CreatureSpec {
            kind: "raptor".into(),
            length: bad(0),
            neck: bad(1),
            tail: bad(2),
            leg: bad(3),
            bulk: bad(4),
            snout: bad(0),
            jaw: bad(1),
            horns: Some(bad(2)),
            crest: Some(bad(3)),
            wings: Some(bad(4)),
            ..Default::default()
        };
        let c = creature::build(&spec, Some(GAME), &mut Vec::new()).unwrap();
        assert_eq!(open_edges(&c.pieces[0].mesh), 0, "{shift}");
        assert!(c.pieces.iter().all(|p| p.mesh.pos.iter().all(|v| v.len() < 1e5)), "{shift}");
    }
}

#[test]
fn far_levels_of_detail_stay_closed() {
    for kind in ["raptor", "horse"] {
        let c = make(kind, Some(GAME / 4));
        assert_eq!(open_edges(&c.pieces[0].mesh), 0, "{kind}");
    }
}

fn scene(src: &str) -> (Option<wisply_forge::pipeline::Model>, Vec<String>) {
    let opts = wisply_forge::pipeline::BuildOpts::default();
    let (b, diags) = wisply_forge::extras::build_seeded("t.forge", src, &opts, 0);
    (b.map(|b| b.model), diags.iter().map(|d| d.to_string()).collect())
}

#[test]
fn a_joint_on_a_creature_bone_is_one_more_clip() {
    let src = "creature dog\njoint jaw hinge to=20 clip=Open\njoint tail spin by=8*sin(360*t) clip=Wag\n";
    let (m, diags) = scene(src);
    assert!(diags.is_empty(), "{diags:?}");
    let m = m.unwrap();
    let skin = m.nodes.iter().find_map(|n| n.skin.clone()).unwrap();
    let clips = creature::joints::clips(&m, &skin);
    let clip = |n: &str| clips.iter().find(|c| c.name == n).unwrap_or_else(|| panic!("no clip {n}"));
    let angle = |q: &[f32; 4]| 2.0 * q[3].abs().min(1.0).acos().to_degrees();
    let widest = |n: &str, bone: &str| {
        let t = clip(n).tracks.iter().find(|t| t.bone == bone).unwrap_or_else(|| panic!("{n}: no {bone}"));
        t.rot.iter().map(angle).fold(0.0, f32::max)
    };
    assert!((widest("Open", "Jaw") - 20.0).abs() < 0.5, "{}", widest("Open", "Jaw"));
    // the wag is spread over the tail: the bones together bend 8 degrees
    let tail = clip("Wag").tracks.len() as f32;
    assert!(tail > 1.0 && (widest("Wag", "Tail1") * tail - 8.0).abs() < 0.5);
    let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
    let json = wisply_forge::export::glb::read(&wisply_forge::export::glb::write(&m, &none)).unwrap().json.unwrap();
    let names: Vec<&str> = json.get("animations").unwrap().arr().iter().map(|a| a.get("name").unwrap().str()).collect();
    for n in ["Idle", "Walk", "Run", "Open", "Wag"] {
        assert!(names.contains(&n), "{n} missing in {names:?}");
    }
    // a film turns the jaw on top of the breathing
    let node = m.nodes.iter().position(|n| n.skin.is_some()).unwrap();
    let jaw = skin.bones.iter().position(|b| b.name == "Jaw").unwrap();
    let figure = Figure::new(&m, node, V3 { x: 0.0, y: 0.0, z: 1.0 }, None).unwrap();
    let mut plain = m.clone();
    plain.motion = None;
    let still = Figure::new(&plain, node, V3 { x: 0.0, y: 0.0, z: 1.0 }, None).unwrap();
    let most = (0..20).map(|i| {
        let t = i as f32 * 0.1;
        let (a, b) = (figure.at(&m, t, 4.0, 0.0, None)[jaw].q, still.at(&plain, t, 4.0, 0.0, None)[jaw].q);
        (0..4).map(|k| (a[k] - b[k]).abs()).fold(0.0, f32::max)
    });
    assert!(most.fold(0.0, f32::max) > 0.05, "the jaw stays shut in the film");
}

#[test]
fn a_joint_named_like_a_built_in_clip_only_warns() {
    let (m, diags) = scene("creature dog\njoint walk hinge to=10\n");
    assert!(m.is_some(), "{diags:?}");
    assert!(diags.len() == 1 && diags[0].contains("warn") && diags[0].contains("own clip Walk"), "{diags:?}");
    // the same for a line that asks for the name on a bone: the built-in clip stays
    let (m, diags) = scene("creature dog\njoint jaw hinge to=20 clip=Walk\n");
    assert!(m.is_some(), "{diags:?}");
    assert!(diags.len() == 1 && diags[0].contains("warn") && diags[0].contains("own clip Walk"), "{diags:?}");
    let (_, diags) = scene("creature dog\njoint wheel spin\n");
    assert!(diags.iter().any(|d| d.contains("wheel: not a part")), "{diags:?}");
}

/// Places of the vertices that hang mostly on a bone whose name `pick` accepts.
fn skin_of(c: &Creature, pick: impl Fn(&str) -> bool) -> Vec<V3> {
    let on = |w: &[(u16, f32); 4]| pick(&c.skin.bones[w[0].0 as usize].name);
    c.skin.ref_pos.iter().zip(&c.skin.ref_w).filter(|(_, w)| on(w)).map(|(p, _)| *p).collect()
}

fn span(points: &[V3], axis: impl Fn(&V3) -> f32) -> f32 {
    let (lo, hi) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(axis(p)), hi.max(axis(p))));
    (hi - lo).max(0.0)
}

fn bone_at(c: &Creature, name: &str) -> V3 {
    c.skin.bones.iter().find(|b| b.name == name).unwrap_or_else(|| panic!("no bone {name}")).head
}

/// Measured from the finished mesh, so that leg, head and ear shapes cannot drift.
#[test]
fn dog_and_cat_keep_their_proportions() {
    for (kind, leg, head, ear) in
        [("dog", 0.08..0.15, 0.33..0.48, 0.3..0.6), ("cat", 0.08..0.17, 0.3..0.52, 0.22..0.55)]
    {
        let c = make(kind, Some(GAME));
        let withers = skin_of(&c, |n| n == "Chest").iter().fold(0.0, |m: f32, p| m.max(p.y));
        let (elbow, wrist) = (bone_at(&c, "LeftForearm"), bone_at(&c, "LeftHand"));
        let mid = (elbow.y + wrist.y) * 0.5;
        let slab: Vec<V3> =
            skin_of(&c, |n| n == "LeftForearm").into_iter().filter(|p| (p.y - mid).abs() < 0.05 * withers).collect();
        let width = span(&slab, |p| p.x) / withers;
        assert!(leg.contains(&width), "{kind}: foreleg {width:.3} of the shoulder height");

        let face = skin_of(&c, |n| n == "Head" || n == "Jaw");
        let poll = bone_at(&c, "Head");
        let length = face.iter().fold(0.0, |m: f32, p| m.max(p.z - poll.z));
        let share = length / withers;
        assert!(head.contains(&share), "{kind}: head {share:.3} of the shoulder height");

        let pinna = skin_of(&c, |n| n == "EarLeft");
        let top = pinna.iter().fold(f32::MIN, |m, p| m.max(p.y));
        let foot = pinna.iter().fold(f32::MAX, |m, p| m.min(p.y));
        let tall = (top - bone_at(&c, "EarLeft").y) / length;
        assert!(ear.contains(&tall), "{kind}: ear {tall:.3} of the head length");
        // a triangle: far narrower near the tip than at its widest (the root itself is sunk into the head)
        let third = (top - foot) / 3.0;
        let slice = |from: f32, to: f32| -> f32 {
            let part: Vec<V3> = pinna.iter().copied().filter(|p| p.y >= from && p.y <= to).collect();
            span(&part, |p| p.x)
        };
        let base = slice(foot, foot + third).max(slice(foot + third, top - third));
        let tip = slice(top - third, top);
        assert!(tip < 0.75 * base, "{kind}: ear tip {tip:.3} against base {base:.3}");
    }
}

#[test]
fn a_breed_is_its_kind_with_other_measures() {
    use wisply_forge::creature::breeds::{BREEDS, breed_of};
    // every line of the table is understood, and no word names two animals
    let mut seen = std::collections::HashSet::new();
    for b in &BREEDS {
        assert!(KINDS.contains(&b.kind), "{:?}", b.names);
        for n in b.names {
            assert!(!KINDS.contains(n) && seen.insert(*n), "{n} twice");
            assert_eq!(breed_of(n).unwrap().names, b.names);
        }
    }
}

/// The breeds in four heaps: together they are too much for a slow machine.
fn breeds(heap: usize) {
    for b in wisply_forge::creature::breeds::BREEDS.iter().skip(heap).step_by(4) {
        let (m, diags) = scene(&format!("creature {}\n", b.names[0]));
        assert!(diags.is_empty(), "{:?}: {diags:?}", b.names);
        let size = m.unwrap().bounds.size();
        let long: f32 = b.line.split(' ').find_map(|o| o.strip_prefix("length=")).unwrap().parse().unwrap();
        assert!((size.z / long - 1.0).abs() < 0.2, "{:?} is {} m long, wanted {long}", b.names, size.z);
    }
}

#[test]
fn breeds_have_their_length_a() {
    breeds(0);
}

#[test]
fn breeds_have_their_length_b() {
    breeds(1);
}

#[test]
fn breeds_have_their_length_c() {
    breeds(2);
}

#[test]
fn breeds_have_their_length_d() {
    breeds(3);
}

#[test]
fn the_line_beats_the_breed_and_a_wrong_animal_is_an_error() {
    let long = |src: &str| {
        let (m, diags) = scene(src);
        assert!(diags.is_empty(), "{diags:?}");
        m.unwrap().bounds.size().z
    };
    let (own, half) = (long("creature lioness\n"), long("creature nala lioness length=1.25\n"));
    assert!((own / half - 2.0).abs() < 0.02, "{own} {half}");
    // it used to come out as a T-Rex, with an `ok`
    for (word, hint) in [("elephant", "from shapes"), ("wulf", "creature wolf")] {
        let (m, diags) = scene(&format!("creature {word} length=3\n"));
        assert!(m.is_none() && diags.len() == 1 && diags[0].contains(hint), "{diags:?}");
    }
}
