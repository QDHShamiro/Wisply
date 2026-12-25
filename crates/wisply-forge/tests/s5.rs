//! Creatures, measured with code of its own: closed bodies, the game budget, a valid rig, clips
//! whose planted feet do not slide, repeatable output and hostile input.
use std::collections::HashMap;
use wisply_forge::creature::{self, Creature, CreatureSpec, KINDS};
use wisply_forge::math::{Aabb, V3, v3};
use wisply_forge::mesh::{Mesh, closed_tris};

const GAME: usize = 14_000;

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
    assert!(tris <= 15_000, "{kind}: {tris} triangles");
    let low = Aabb::from_points(&body.pos).min.y;
    assert!(low.abs() < 0.05 * c.length, "{kind}: floats {low}");
    let all: Vec<V3> = body.pos.clone();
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
