//! People: the triangle budget, no skin through the clothes in rest and in motion, poses,
//! proportions, morph targets and repeatable output.
use wisply_forge::anim::{self, Clip};
use wisply_forge::export::{TexFiles, fbx, glb};
use wisply_forge::human::{self, GAME_TRIS, HumanSpec, Person, Skin};
use wisply_forge::math::V3;
use wisply_forge::mesh::Mesh;
use wisply_forge::pipeline;

/// man, woman, old man, school child, dark skin, suit
fn people() -> Vec<(&'static str, HumanSpec)> {
    let d = HumanSpec::default;
    let s = |x: &str| x.to_string();
    vec![
        ("man", HumanSpec { height: 1.82, beard: s("stubble"), top: s("shirt"), ..d() }),
        ("woman", HumanSpec { height: 1.68, male: 0.0, hair: s("long"), top: s("jacket"), shoes: s("boot"), ..d() }),
        ("old", HumanSpec { height: 1.66, age: 78.0, weight: 0.65, top: s("longsleeve"), glasses: s("clear"), ..d() }),
        (
            "child",
            HumanSpec { height: 1.3, male: 0.0, age: 8.0, hair: s("ponytail"), bag: Some([0.1, 0.3, 0.6]), ..d() },
        ),
        ("dark", HumanSpec { male: 0.0, mix: [1.0, 0.0, 0.0], hair: s("curly"), bottom: s("longskirt"), ..d() }),
        ("suit", HumanSpec { height: 1.8, age: 46.0, top: s("jacket"), tie: Some([0.3, 0.05, 0.08]), ..d() }),
    ]
}

fn build(spec: &HumanSpec) -> Option<Person> {
    let mut warns = Vec::new();
    match human::build(spec, Some(GAME_TRIS), &mut warns) {
        Ok(p) => {
            assert!(warns.is_empty(), "{warns:?}");
            Some(p)
        }
        // a checkout without the body asset
        Err(e) if e.contains("human.bin") => None,
        Err(e) => panic!("{e}"),
    }
}

fn tris(p: &Person) -> usize {
    p.pieces.iter().map(|x| x.mesh.tri_count()).sum()
}

#[test]
fn six_people_fit_the_game_budget_with_valid_weights() {
    for (name, spec) in people() {
        let t = std::time::Instant::now();
        let Some(p) = build(&spec) else { return };
        println!("{name}: {} tris, {:.1} s", tris(&p), t.elapsed().as_secs_f32());
        assert!(tris(&p) <= GAME_TRIS, "{name}: {} tris", tris(&p));
        for piece in &p.pieces {
            assert!(piece.mesh.pos.iter().all(|q| q.x.is_finite() && q.y.is_finite() && q.z.is_finite()), "{name}");
            for w in p.skin.weights_for(&piece.mesh.pos) {
                let sum: f32 = w.iter().map(|x| x.1).sum();
                assert!((sum - 1.0).abs() < 1e-3, "{name} {}: weight sum {sum}", piece.what);
                assert!(w.iter().all(|x| (x.0 as usize) < p.skin.bones.len() && x.1 >= 0.0), "{name}");
            }
        }
    }
}

/// Linear blend skinning of one key of a clip, the way an engine plays it.
fn deform(skin: &Skin, clip: &Clip, key: usize, pts: &[V3]) -> Vec<V3> {
    let n = skin.bones.len();
    let mut rot = vec![[0.0, 0.0, 0.0, 1.0]; n];
    let mut at = vec![V3::ZERO; n];
    // bones come parent first
    for (i, b) in skin.bones.iter().enumerate() {
        let track = clip.tracks.iter().find(|t| t.bone == b.name);
        let local = track.map_or([0.0, 0.0, 0.0, 1.0], |t| t.rot[key]);
        let rest = b.head - b.parent.map_or(V3::ZERO, |p| skin.bones[p].head);
        let t = track.and_then(|t| t.pos.as_ref()).map_or(rest, |p| p[key]);
        match b.parent {
            Some(p) => {
                at[i] = at[p] + anim::rotate(rot[p], t);
                rot[i] = anim::mul(rot[p], local);
            }
            None => {
                at[i] = t;
                rot[i] = local;
            }
        }
    }
    pts.iter()
        .zip(skin.weights_for(pts))
        .map(|(&q, w)| {
            w.iter().fold(V3::ZERO, |s, &(b, k)| {
                let b = b as usize;
                s + (at[b] + anim::rotate(rot[b], q - skin.bones[b].head)) * k
            })
        })
        .collect()
}

fn normals(m: &Mesh, pos: &[V3]) -> Vec<V3> {
    let mut n = vec![V3::ZERO; pos.len()];
    for t in m.idx.as_chunks::<3>().0 {
        let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize);
        let f = (pos[b] - pos[a]).cross(pos[c] - pos[a]);
        for i in [a, b, c] {
            n[i] += f;
        }
    }
    n.into_iter().map(|v| v.norm()).collect()
}

/// The ray from `o` along `d` (unit) meets the triangle within `far`.
fn hit(o: V3, d: V3, t: &[V3; 3], far: f32) -> bool {
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1e-12 {
        return false;
    }
    let s = o - t[0];
    let u = s.dot(p) / det;
    let q = s.cross(e1);
    let v = d.dot(q) / det;
    let k = e2.dot(q) / det;
    u >= 0.0 && v >= 0.0 && u + v <= 1.0 && k > 1e-5 && k < far
}

/// Visible skin vertices that have cloth just beneath them: that cloth is hidden by the skin.
fn poking(p: &Person, clip: Option<(&Clip, usize)>) -> (usize, usize) {
    const REACH: f32 = 0.012;
    let posed = |m: &Mesh| match clip {
        Some((c, k)) => deform(&p.skin, c, k, &m.pos),
        None => m.pos.clone(),
    };
    let cloth = ["top", "bottom", "coat", "skirt", "gown", "shoes", "inner"];
    let mut tri: Vec<[V3; 3]> = Vec::new();
    for piece in p.pieces.iter().filter(|x| cloth.contains(&x.what)) {
        let pos = posed(&piece.mesh);
        tri.extend(piece.mesh.idx.as_chunks::<3>().0.iter().map(|t| [0, 1, 2].map(|k| pos[t[k] as usize])));
    }
    let (mut bad, mut all) = (0, 0);
    for piece in p.pieces.iter().filter(|x| x.what == "skin") {
        let pos = posed(&piece.mesh);
        // hands are never dressed: a finger brushing a thigh is not skin coming through
        let hand: Vec<bool> = (p.skin.weights_for(&piece.mesh.pos).iter())
            .map(|w| {
                let top = w.iter().fold((0, 0.0), |m, x| if x.1 > m.1 { *x } else { m });
                p.skin.bones[top.0 as usize].name.contains("Hand")
            })
            .collect();
        for ((q, n), hand) in pos.iter().zip(normals(&piece.mesh, &pos)).zip(hand) {
            all += 1;
            if hand {
                continue;
            }
            let near = tri.iter().filter(|t| (t[0] - *q).len() < 0.12);
            bad += usize::from(near.into_iter().any(|t| hit(*q, n * -1.0, t, REACH)));
        }
    }
    (bad, all)
}

#[test]
fn no_skin_through_the_clothes_at_rest_and_in_motion() {
    for (name, spec) in people() {
        let Some(p) = build(&spec) else { return };
        let (bad, all) = poking(&p, None);
        println!("{name} rest: {bad}/{all}");
        assert!(bad * 200 <= all, "{name} rest: {bad} of {all} skin vertices over cloth");
        for clip in anim::human_clips(&p.skin) {
            let mut worst = 0;
            for key in [0, 6, 12, 18] {
                worst = worst.max(poking(&p, Some((&clip, key))).0);
            }
            println!("{name} {}: {worst}/{all}", clip.name);
            assert!(worst * 50 <= all, "{name} {}: {worst} of {all} skin vertices over cloth", clip.name);
        }
    }
}

#[test]
fn every_pose_stands_on_the_floor_with_the_same_skeleton() {
    for pose in ["stand", "sit", "wave", "walk", "run", "cross", "point", "kneel", "hold"] {
        let spec = HumanSpec { pose: pose.into(), ..Default::default() };
        let Some(p) = build(&spec) else { return };
        let low = p.pieces.iter().flat_map(|x| x.mesh.pos.iter().map(|q| q.y)).fold(f32::MAX, f32::min);
        let high = p.pieces.iter().flat_map(|x| x.mesh.pos.iter().map(|q| q.y)).fold(f32::MIN, f32::max);
        println!("{pose}: {low:.4} .. {high:.3}");
        assert!(low.abs() < 2e-3, "{pose}: lowest point {low}");
        assert!(high > 0.55 * spec.height && high < 1.4 * spec.height, "{pose}: top {high}");
        assert_eq!(p.skin.bones.len(), 53, "{pose}");
    }
}

#[test]
fn build_and_proportions_read_in_numbers() {
    let with = |morphs: &[(&str, f32)]| {
        let morphs = morphs.iter().map(|(n, w)| (n.to_string(), *w)).collect();
        build(&HumanSpec { morphs, ..Default::default() })
    };
    let head = |p: &Person, n: &str| p.skin.bones.iter().find(|b| b.name == n).unwrap().head;
    let (Some(narrow), Some(wide)) =
        (with(&[("measure-shoulder-dist", -1.0)]), with(&[("measure-shoulder-dist", 1.0)]))
    else {
        return;
    };
    let span = |p: &Person| (head(p, "LeftArm") - head(p, "RightArm")).len();
    println!("shoulders {:.3} .. {:.3} m", span(&narrow), span(&wide));
    assert!(span(&wide) - span(&narrow) > 0.04);
    let legs = ["measure-upperleg-height", "measure-lowerleg-height"];
    let short = with(&legs.map(|n| (n, -1.0))).unwrap();
    let long = with(&legs.map(|n| (n, 1.0))).unwrap();
    let hip = |p: &Person| head(p, "LeftUpLeg").y / p.height;
    println!("hip height {:.3} .. {:.3} of the body", hip(&short), hip(&long));
    assert!(hip(&long) - hip(&short) > 0.03);
}

#[test]
fn the_same_person_twice_is_the_same_bytes() {
    let src = "model m\nhuman a height=1.7 hair=curly mood=smile pose=wave build=athletic\n";
    let bytes = || {
        let (m, _) = pipeline::build_model("t.forge", src);
        m.map(|m| glb::write(&m, &(0..m.mats.len()).map(|_| None).collect::<Vec<_>>()))
    };
    let Some(a) = bytes() else { return };
    assert_eq!(Some(a), bytes());
}

#[test]
fn face_shapes_are_morph_targets_in_glb_and_fbx() {
    let (m, diags) = pipeline::build_model("t.forge", "model m\nhuman a height=1.7\n");
    let Some(m) = m else { return };
    assert!(diags.is_empty(), "{}", diags.len());
    let g = glb::write(&m, &(0..m.mats.len()).map(|_| None).collect::<Vec<_>>());
    let json_len = u32::from_le_bytes([g[12], g[13], g[14], g[15]]) as usize;
    let json = String::from_utf8_lossy(&g[20..20 + json_len]).into_owned();
    for shape in ["smile", "blink", "jawOpen", "vowelA", "vowelE", "vowelI", "vowelO", "vowelU"] {
        assert!(json.contains(&format!("\"{shape}\"")), "glb lacks {shape}");
    }
    assert!(json.contains("\"targets\""));
    glb::read(&g).unwrap();
    let f = fbx::write(&m, &vec![TexFiles::default(); m.mats.len()]);
    let has = |s: &str| f.windows(s.len()).any(|w| w == s.as_bytes());
    assert!(has("BlendShape") && has("BlendShapeChannel") && has("jawOpen"));
    fbx::read(&f).unwrap();
}

#[test]
fn hostile_options_give_one_warning_and_a_hint() {
    for bad in ["build=giant", "pose=fly", "mood=", "shoulders=nan", "leglength=1e999", "waist=x"] {
        let (m, diags) = pipeline::build_model("t.forge", &format!("model m\nhuman a height=1.7 {bad}\n"));
        assert!(!diags.is_empty(), "{bad}: silent");
        if let Some(m) = m {
            assert!(m.bounds.size().y < 3.0, "{bad}");
        }
    }
}

/// The front outline of a shoulder from the neck to the upper arm: where five rays from a point
/// under it leave the cloth.
fn shoulder_outline(p: &Person, side: &str, other: &str) -> Vec<(f32, f32)> {
    let joint = |n: String| p.skin.bones.iter().find(|b| b.name == n).map(|b| b.head).expect("bone");
    let (j, elbow) = (joint(format!("{side}Arm")), joint(format!("{side}ForeArm")));
    let out = (j.x - joint(format!("{other}Arm")).x).signum();
    let len = (elbow - j).len();
    let from = (-0.35 * len, -0.45 * len);
    [85.0f32, 65.0, 45.0, 25.0, 5.0]
        .iter()
        .map(|a| {
            let (dx, dy) = (a.to_radians().cos(), a.to_radians().sin());
            let mut far = 0.0f32;
            for piece in p.pieces.iter().filter(|x| matches!(x.what, "top" | "skin" | "inner")) {
                for t in piece.mesh.idx.as_chunks::<3>().0 {
                    for k in 0..3 {
                        let (a, b) = (piece.mesh.pos[t[k] as usize] - j, piece.mesh.pos[t[(k + 1) % 3] as usize] - j);
                        let (ax, bx) = (a.x * out, b.x * out);
                        let near = a.z.abs() < 0.45 * len && b.z.abs() < 0.45 * len && ax.hypot(a.y) < 1.2 * len;
                        let (ex, ey) = (bx - ax, b.y - a.y);
                        let det = dx * ey - dy * ex;
                        if !near || det.abs() < 1e-12 {
                            continue;
                        }
                        let (wx, wy) = (ax - from.0, a.y - from.1);
                        let (r, s) = ((wx * ey - wy * ex) / det, (wx * dy - wy * dx) / det);
                        if (-1e-4..=1.0001).contains(&s) {
                            far = far.max(r);
                        }
                    }
                }
            }
            (from.0 + far * dx, from.1 + far * dy)
        })
        .collect()
}

#[test]
fn hanging_shoulders_fall_in_one_curve() {
    let mut bad = Vec::new();
    for (name, mut spec) in people() {
        spec.pose = "stand".to_string();
        let Some(p) = build(&spec) else { return };
        for (side, other) in [("Left", "Right"), ("Right", "Left")] {
            let pts = shoulder_outline(&p, side, other);
            let dirs: Vec<f32> =
                pts.windows(2).map(|w| (w[1].1 - w[0].1).atan2(w[1].0 - w[0].0).to_degrees()).collect();
            let turns: Vec<f32> = dirs.windows(2).map(|w| (w[1] - w[0]).round()).collect();
            println!("{name} {side}: slopes {:?} turns {turns:?}", dirs.iter().map(|d| d.round()).collect::<Vec<_>>());
            // the outline turns by about 70 degrees in all: spread over the three corners that is 23 each, a
            // corner above the joint takes more than half of it alone
            if turns.iter().any(|t| t.abs() > 28.0) {
                bad.push(format!("{name} {side} {turns:?}"));
            }
        }
    }
    assert!(bad.is_empty(), "kinked shoulders: {bad:?}");
}
