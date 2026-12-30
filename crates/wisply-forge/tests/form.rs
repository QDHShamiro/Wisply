//! What an AI writes a little wrong: it comes out right, or one line says what to change. The moves are
//! read back from the finished GLB.
use wisply_forge::export::glb;
use wisply_forge::export::json::J;
use wisply_forge::pipeline::{BuildOpts, Model};

fn build(src: &str) -> (Model, Vec<String>) {
    let (b, diags) = wisply_forge::extras::build_seeded("t.forge", src, &BuildOpts::default(), 0);
    let mut diags: Vec<String> = diags.iter().map(|d| d.to_string()).collect();
    let b = b.unwrap_or_else(|| panic!("{diags:?}\n{src}"));
    // what was repaired stands in the notes
    diags.extend(b.notes);
    (b.model, diags)
}

/// Most a node turns (degrees) and the axis of that turn, and its place at that time less the first one.
#[derive(Debug, Default, Clone, Copy)]
struct Moved {
    deg: f64,
    axis: [f64; 3],
    way: [f64; 3],
}

fn moved(m: &Model, node: &str) -> Moved {
    let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
    let file = glb::write(m, &none);
    let j = glb::read(&file).unwrap().json.unwrap();
    let json_len = u32::from_le_bytes(file[12..16].try_into().unwrap()) as usize;
    let bin = &file[28 + json_len..];
    let list = |key: &str| j.get(key).map(|v| v.arr()).unwrap_or(&[]);
    let floats = |acc: usize, n: usize| -> Vec<Vec<f64>> {
        let a = &list("accessors")[acc];
        let v = &list("bufferViews")[a.get("bufferView").unwrap().num() as usize];
        let at = v.get("byteOffset").map_or(0.0, |x| x.num()) as usize;
        let count = a.get("count").unwrap().num() as usize;
        let one = |i: usize| f32::from_le_bytes(bin[at + i * 4..at + i * 4 + 4].try_into().unwrap()) as f64;
        (0..count).map(|k| (0..n).map(|i| one(k * n + i)).collect()).collect()
    };
    let mut out = Moved::default();
    for anim in list("animations") {
        for c in anim.get("channels").unwrap().arr() {
            let to = c.get("target").unwrap();
            if list("nodes")[to.get("node").unwrap().num() as usize].get("name").unwrap().str() != node {
                continue;
            }
            let s = &anim.get("samplers").unwrap().arr()[c.get("sampler").unwrap().num() as usize];
            let out_acc = s.get("output").unwrap().num() as usize;
            if to.get("path").unwrap().str() == "rotation" {
                let keys = floats(out_acc, 4);
                let a = &keys[0];
                for q in &keys {
                    // q times the first one turned back
                    let (x1, y1, z1, w1) = (q[0], q[1], q[2], q[3]);
                    let (x2, y2, z2, w2) = (-a[0], -a[1], -a[2], a[3]);
                    let v = [
                        w1 * x2 + x1 * w2 + y1 * z2 - z1 * y2,
                        w1 * y2 - x1 * z2 + y1 * w2 + z1 * x2,
                        w1 * z2 + x1 * y2 - y1 * x2 + z1 * w2,
                    ];
                    let w = w1 * w2 - x1 * x2 - y1 * y2 - z1 * z2;
                    let len = v.iter().map(|c| c * c).sum::<f64>().sqrt();
                    let deg = 2.0 * len.atan2(w.abs()).to_degrees();
                    if deg > out.deg + 0.01 {
                        let sign = if w >= 0.0 { 1.0 } else { -1.0 };
                        (out.deg, out.axis) = (deg, v.map(|c| sign * c / len));
                    }
                }
            } else {
                let keys = floats(out_acc, 3);
                let far = |p: &Vec<f64>| (0..3).map(|k| (p[k] - keys[0][k]).powi(2)).sum::<f64>();
                let p = keys.iter().max_by(|a, b| far(a).total_cmp(&far(b))).unwrap();
                out.way = [p[0] - keys[0][0], p[1] - keys[0][1], p[2] - keys[0][2]];
            }
        }
    }
    out
}

/// The node turns by `deg` around `axis` (with its sign).
fn turns(m: &Model, node: &str, deg: f64, axis: [f64; 3]) {
    let got = moved(m, node);
    let along: f64 = (0..3).map(|k| got.axis[k] * axis[k]).sum();
    assert!((got.deg - deg).abs() < 2.0 && along > 0.99, "{node}: want {deg} around {axis:?}, got {got:?}");
}

fn nodes(m: &Model) -> Vec<J> {
    let none = (0..m.mats.len()).map(|_| None).collect::<Vec<_>>();
    let j = glb::read(&glb::write(m, &none)).unwrap().json.unwrap();
    j.get("nodes").unwrap().arr().to_vec()
}

fn hangs_on(m: &Model, child: &str, parent: &str) -> bool {
    let all = nodes(m);
    let name = |i: usize| all[i].get("name").map_or("", |n| n.str());
    let up = (0..all.len()).find(|&i| name(i) == parent).unwrap();
    all[up].get("children").is_some_and(|c| c.arr().iter().any(|k| name(k.num() as usize) == child))
}

/// Where the node turns.
fn pivot(m: &Model, node: &str) -> Vec<f64> {
    let all = nodes(m);
    let n = all.iter().find(|n| n.get("name").is_some_and(|x| x.str() == node)).unwrap();
    n.get("translation").map_or(vec![0.0; 3], |t| t.arr().iter().map(|v| v.num()).collect())
}

fn says(diags: &[String], what: &str) {
    assert!(diags.iter().any(|d| d.contains(what)), "no '{what}' in {diags:?}");
}

const X: [f64; 3] = [1.0, 0.0, 0.0];
const BACK_X: [f64; 3] = [-1.0, 0.0, 0.0];
const Y: [f64; 3] = [0.0, 1.0, 0.0];
const DOWN: [f64; 3] = [0.0, -1.0, 0.0];

const CHEST: &str = "model chest
part base mat=oak
  box 0.6 0.3 0.4 on 0
  - box 0.54 0.3 0.34 on 0.03
part lid mat=oak_old
  box 0.6 0.04 0.4 on 0.3
";

#[test]
fn a_lid_without_an_axis_lifts_at_the_back() {
    let (m, _) = build(&format!("{CHEST}joint lid hinge at=back to=100\n"));
    turns(&m, "lid", 100.0, BACK_X);
    let (m, _) = build(&format!("{CHEST}joint lid hinge to=90\n"));
    turns(&m, "lid", 90.0, BACK_X);
}

#[test]
fn a_lid_that_opens_into_its_box_opens_the_other_way() {
    let (m, d) = build(&format!("{CHEST}joint lid hinge axis=x at=back to=110\n"));
    turns(&m, "lid", 110.0, BACK_X);
    says(&d, "lid opens the other way");
}

#[test]
fn the_later_of_two_lines_for_one_hinge_counts() {
    let (m, d) = build(&format!("{CHEST}joint lid hinge to=90\njoint lid hinge axis=x at=back to=-80\n"));
    turns(&m, "lid", 80.0, BACK_X);
    says(&d, "not the one of line");
}

#[test]
fn a_point_in_the_air_goes_to_the_edge() {
    let (m, d) = build(
        "model locker
part body mat=steel
  box 0.4 1.6 0.4 on 0
  - box 0.36 1.56 0.4 at 0 0.02 on 0.02
part door mat=car_paint
  box 0.36 1.56 0.02 at 0 0.2 on 0.02
joint door hinge at=1.5,0,0.2 to=90
",
    );
    says(&d, "at= was");
    // turned as written the door would swing into the locker: it opens to the front
    turns(&m, "door", 90.0, DOWN);
    says(&d, "opens the other way");
    // the left edge stays where it is
    let got = moved(&m, "door");
    assert!(got.way[0].abs() < 0.2 && got.way[2].abs() < 0.2, "{got:?}");
}

#[test]
fn one_name_for_two_doors_moves_both() {
    let (m, d) = build(
        "model cupboard
part frame mat=oak
  box 0.8 1.0 0.4 on 0
  - box 0.74 0.94 0.4 at 0 0.03 on 0.03
part doors mat=oak_old
  box 0.37 0.94 0.03 at 0.185 0.215 on 0.03 mirror x
joint doors hinge to=100
",
    );
    says(&d, "doors is now");
    let (a, b) = (moved(&m, "doors"), moved(&m, "doors_2"));
    assert!((a.deg - 100.0).abs() < 2.0 && (b.deg - 100.0).abs() < 2.0 && a.axis[1] * b.axis[1] < -0.9, "{a:?} {b:?}");
    // each hangs on its outer edge, 37 cm from the middle, and swings out to the front
    for (n, x) in [("doors", 0.37), ("doors_2", -0.37)] {
        let at = pivot(&m, n);
        assert!((at[0] - x).abs() < 0.01, "{n} hangs at {at:?}");
        turns(&m, n, 100.0, if x > 0.0 { Y } else { DOWN });
    }
}

#[test]
fn a_joint_moves_every_copy_of_a_for_row() {
    let (m, d) = build(
        "model dresser
part frame mat=oak
  box 0.6 0.7 0.4 on 0
  - box 0.54 0.18 0.4 at 0 0.03 on 0.05 rep 3 0 0.21 0
for i=0..2
  part drawer mat=oak_old
    box 0.53 0.17 0.36 at 0 0.02 on 0.055+i*0.21
joint drawer slide to=0.25
",
    );
    says(&d, "joint drawer also moves drawer_2 drawer_3");
    for n in ["drawer", "drawer_2", "drawer_3"] {
        assert!((moved(&m, n).way[2] - 0.25).abs() < 1e-3, "{n}: {:?}", moved(&m, n));
    }
}

#[test]
fn a_joint_behind_a_row_in_a_def_moves_the_row_of_its_own_call() {
    let chest = |to: &str| {
        format!(
            "model chests
def chest(x, out)
  part frame mat=oak
    box 0.6 0.5 0.02 at x 0 -0.2 on 0
  for i=0..1
    part drawer mat=oak_old
      box 0.53 0.17 0.36 at x 0 0.02 on 0.055+i*0.21
  joint drawer slide to={to}
chest -0.5 0.1
chest 0.5 0.2
"
        )
    };
    let (m, _) = build(&chest("out"));
    for (n, way) in [("drawer", 0.1), ("drawer_2", 0.1), ("drawer_3", 0.2), ("drawer_4", 0.2)] {
        assert!((moved(&m, n).way[2] - way).abs() < 1e-3, "{n}: {:?}", moved(&m, n));
    }
}

#[test]
fn a_joint_inside_a_for_moves_the_part_just_made() {
    let (m, _) = build(
        "model steps
part frame mat=oak
  box 0.6 0.7 0.02 at 0 0 -0.2 on 0
for i=1..3
  part drawer mat=oak_old
    box 0.53 0.17 0.36 at 0 0.02 on i*0.21
  joint drawer slide to=i*0.1
",
    );
    for (n, way) in [("drawer", 0.1), ("drawer_2", 0.2), ("drawer_3", 0.3)] {
        assert!((moved(&m, n).way[2] - way).abs() < 1e-3, "{n}: {:?}", moved(&m, n));
    }
}

#[test]
fn the_name_of_a_def_means_its_part() {
    let (m, d) = build(
        "model cabinet
def flap(y)
  part panel mat=oak_old
    box 0.5 0.3 0.02 at 0 y 0.21
part body mat=oak
  box 0.54 0.7 0.4 on 0
  - box 0.5 0.66 0.4 at 0 0.02 on 0.02
flap 0.4
joint flap hinge at=bottom to=90
",
    );
    says(&d, "flap means panel");
    turns(&m, "panel", 90.0, X);
}

#[test]
fn values_without_their_key_are_understood() {
    let (m, _) = build(
        "model room_set
part frame mat=oak
  box 0.9 2.0 0.06 on 0
  - box 0.8 1.95 0.1 on 0
part door mat=oak_old
  box 0.8 1.94 0.04 on 0.005
part fan mat=steel
  box 0.3 0.04 0.01 at 0 2.2 0
  box 0.04 0.3 0.01 at 0 2.2 0
joint door hinge 90
joint fan spin z 3
",
    );
    turns(&m, "door", 90.0, Y);
    assert!(moved(&m, "fan").deg > 90.0);
    let (m, _) = build(&format!("{CHEST}joint hinge lid back to=100\n"));
    turns(&m, "lid", 100.0, BACK_X);
}

#[test]
fn wheels_written_as_one_part_turn_each_on_their_own_axle() {
    let (m, d) = build(
        "model cart
part bed mat=oak
  box 0.6 0.1 1.0 on 0.15
part wheels mat=black_plastic
  cyl 0.12 0.05 axis=x at 0.33 0.12 0.35 mirror xz
joint wheels spin turns=2
",
    );
    says(&d, "wheels is now");
    // two axles: the pair on each may stay one part
    for n in ["wheels", "wheels_2"] {
        let got = moved(&m, n);
        assert!(got.deg > 90.0 && got.axis[0].abs() > 0.99 && got.way.iter().all(|w| w.abs() < 1e-3), "{n}: {got:?}");
    }
}

#[test]
fn a_wheel_does_not_turn_like_a_turntable() {
    let (m, d) = build(
        "model scooter
part deck mat=steel
  box 0.15 0.03 0.8 on 0.1
part wheel_front mat=black_plastic
  cyl 0.1 0.04 axis=x at 0 0.1 0.46
joint wheel_front spin axis=y turns=2
",
    );
    says(&d, "spins around x");
    let got = moved(&m, "wheel_front");
    assert!(got.axis[0].abs() > 0.99, "{got:?}");
}

#[test]
fn a_short_name_and_a_handle_follow_the_door() {
    let (m, d) = build(
        "model shed
part wall mat=oak
  box 2.0 2.0 0.1 on 0
  - box 0.8 1.8 0.2 at 0 0 on 0
part door_panel mat=oak_old
  box 0.79 1.78 0.04 on 0.01
part handle mat=brass
  box 0.03 0.12 0.04 at 0.3 1.0 0.04
joint door hinge to=90
",
    );
    says(&d, "door means door_panel");
    says(&d, "handle moves with door_panel");
    // a thin wall is no body to swing into: the written sign stays
    turns(&m, "door_panel", 90.0, Y);
    // the handle needs no move of its own, it hangs on the door
    assert_eq!(moved(&m, "handle").deg, 0.0);
    assert!(hangs_on(&m, "handle", "door_panel"));
}

#[test]
fn trim_named_after_a_moving_part_goes_with_it() {
    let (m, d) = build(&format!(
        "{CHEST}part lid_bands mat=iron\n  box 0.04 0.05 0.41 on 0.3 rep 2 0.4 0 0\npart lid_stay mat=iron\n  box 0.02 0.3 0.02 at 0.31 0 0 on 0\njoint lid hinge to=90\n"
    ));
    says(&d, "lid_bands moves with lid");
    assert!(hangs_on(&m, "lid_bands", "lid"));
    assert!(!hangs_on(&m, "lid_stay", "lid"));
    // two doors: each pane goes with its own
    let (m, _) = build(
        "model cupboard
part frame mat=oak
  box 0.8 1.0 0.4 on 0
  - box 0.74 0.94 0.4 at 0 0.03 on 0.03
for s=-1,1
  part door mat=oak_old
    box 0.36 0.94 0.03 at s*0.185 0.215 on 0.03
  part door_panel mat=oak
    box 0.2 0.6 0.01 at s*0.185 0.234 on 0.2
joint door hinge to=100
",
    );
    assert!(hangs_on(&m, "door_panel", "door") && hangs_on(&m, "door_panel_2", "door_2"));
}

#[test]
fn a_drawer_slides_out_and_not_further_in() {
    let (m, d) = build(
        "model sideboard
part body mat=oak
  box 0.8 0.5 0.45 on 0
  - box 0.74 0.18 0.45 at 0 0.03 on 0.27
part drawer mat=oak_old
  box 0.73 0.17 0.42 at 0 0.02 on 0.275
joint drawer slide to=-0.3
",
    );
    says(&d, "slides out");
    assert!((moved(&m, "drawer").way[2] - 0.3).abs() < 1e-3);
}

#[test]
fn a_mailbox_flap_folds_down_and_a_lamp_head_still_turns() {
    let (m, _) = build(
        "model mailbox
part post mat=oak
  box 0.1 1.0 0.1 on 0
part shell mat=car_paint
  box 0.3 0.2 0.45 on 1.0
  - box 0.27 0.17 0.43 at 0 0.02 on 1.015
part flap mat=car_paint
  box 0.3 0.2 0.02 at 0 0.235 on 1.0
joint flap hinge at=bottom to=95
",
    );
    turns(&m, "flap", 95.0, X);
    let (m, _) = build(
        "model lamp
part base mat=steel
  cyl 0.12 0.03 on 0
part arm mat=steel
  cyl 0.012 0.35 on 0.03
part head mat=car_paint
  cone 0.08 0.03 0.1 at 0 0 0.05 on 0.35 rot 60 0 0
joint arm hinge at=bottom axis=x to=30
joint head hinge axis=y to=40
",
    );
    turns(&m, "arm", 30.0, X);
    turns(&m, "head", 40.0, Y);
}

#[test]
fn a_joint_that_moves_nothing_is_told() {
    let (_, d) = build(&format!("{CHEST}joint lid hinge to=0\n"));
    says(&d, "moves nothing");
}

fn size(m: &Model) -> [f32; 3] {
    m.bounds.size().arr()
}

fn is_size(m: &Model, want: [f32; 3]) {
    let got = size(m);
    assert!((0..3).all(|k| (got[k] - want[k]).abs() < want[k] * 0.02), "{got:?} for {want:?}");
}

#[test]
fn a_side_a_quarter_off_is_pressed_to_the_size_line() {
    // too high: boards and upright legs keep their shape when the height changes
    let (m, d) = build(
        "model table            # 1.2 w x 0.75 h x 0.7 d
part top mat=oak
  box 1.2 0.05 0.7 on 0.9
part legs mat=oak
  cyl 0.03 0.9 at 0.55 0 0.3 on 0 mirror xz
",
    );
    is_size(&m, [1.2, 0.75, 0.7]);
    says(&d, "size of line 1: stretched, h 0.95 -> 0.75");
    // too wide, all flat sides
    let (m, _) = build(
        "model shelf            # 0.8 w x 1.0 h x 0.3 d
part sides mat=oak
  box 0.02 1.0 0.3 at 0.47 0.5 0 mirror x
part boards mat=oak
  box 0.92 0.02 0.3 on 0 rep 3 0 0.49 0
",
    );
    is_size(&m, [0.8, 1.0, 0.3]);
}

#[test]
fn a_model_too_big_all_over_is_scaled_with_its_round_parts() {
    let (m, d) = build(
        "model lamp             # 0.2 w x 0.4 h x 0.2 d
part base mat=steel
  cyl 0.12 0.036 on 0
part rod mat=steel
  cyl 0.012 0.34 on 0.036
part globe mat=porcelain
  sphere 0.06 at 0 0.42 0
",
    );
    says(&d, "all scaled");
    is_size(&m, [0.2, 0.4, 0.2]);
}

#[test]
fn a_size_that_cannot_be_pressed_names_what_reaches_furthest() {
    // a round top made wider on one side only would be an oval
    let (m, d) = build(
        "model stool            # 0.3 w x 0.45 h x 0.4 d
part seat mat=oak
  cyl 0.2 0.04 on 0.41
part legs mat=oak
  cyl 0.02 0.41 at 0.1 0 0.1 on 0 mirror xz
",
    );
    assert!((size(&m)[0] - 0.4).abs() < 0.01, "{:?}", size(&m));
    says(&d, "x goes from -0.2 (seat) to 0.2 (seat): change these");
}

fn names(m: &Model) -> Vec<&str> {
    m.nodes.iter().map(|n| n.name.as_str()).collect()
}

#[test]
fn names_from_loops_and_defs_are_the_ones_read_in_the_text() {
    let (m, d) = build(
        "model stairs
for i=0..3
  part step{i} mat=oak
    box 0.3 0.05 0.3 at i*0.3 i*0.1 0
for k=0..2
  part post_k mat=oak
    box 0.05 0.4 0.05 at k*0.3 0.5 0.2
",
    );
    assert_eq!(names(&m), ["step", "step_2", "step_3", "step_4", "post", "post_2", "post_3"]);
    says(&d, "part step{i} is called step");
    let (m, _) = build(
        "model cart
def wheel(x)
  cyl 0.1 0.05 axis=x at x 0.1 0
wheel 0.3
wheel -0.3
part bed mat=oak
  box 0.55 0.04 0.3 on 0.12
",
    );
    assert_eq!(names(&m), ["wheel", "wheel_2", "bed"]);
}

#[test]
fn a_def_of_bare_shapes_that_a_joint_names_is_its_own_part() {
    let (m, _) = build(
        "model cart
def wheel(x)
  cyl 0.1 0.05 axis=x at x 0.1 0
part bed mat=oak
  box 0.55 0.04 0.3 on 0.2
wheel 0.3
wheel -0.3
joint wheel spin turns=1
",
    );
    for n in ["wheel", "wheel_2"] {
        assert!(moved(&m, n).deg > 90.0 && moved(&m, n).axis[0].abs() > 0.99, "{n}: {:?}", moved(&m, n));
    }
}

/// Lowest and highest corner of one node.
fn corners(m: &Model, node: &str) -> ([f32; 3], [f32; 3]) {
    let i = m.nodes.iter().position(|n| n.name == node).unwrap_or_else(|| panic!("no {node}"));
    let mut b = wisply_forge::math::Aabb::EMPTY;
    for p in m.corners(i) {
        b.add(p + m.nodes[i].pos);
    }
    (b.min.arr(), b.max.arr())
}

#[test]
fn a_brace_that_stops_short_grows_until_it_holds() {
    let (m, d) = build(
        "model frame
part posts mat=steel
  box 0.04 1 0.04 at 0.5 0 0 on 0 mirror x
part rail mat=steel
  box 1.04 0.04 0.04 on 1.0
part brace mat=steel
  box 1.2 0.03 0.03 at 0 0.5 0 rot 0 0 45
",
    );
    says(&d, "brace longer");
    let (lo, hi) = corners(&m, "brace");
    assert!(lo[0] <= -0.48 && hi[0] >= 0.48, "{lo:?} {hi:?}");
}

#[test]
fn a_lamp_head_that_opens_into_its_arm_is_turned_round() {
    let lamp = |r: &str| {
        format!(
            "model lamp
part base mat=steel
  cyl 0.1 0.03 on 0
part arm mat=steel
  cyl 0.012 0.4 on 0.03
  cyl 0.012 0.2 axis=z at 0 0.43 0.1
part head mat=car_paint
  cone {r} 0.1 at 0 0.43 0.24 rot -90 0 0
"
        )
    };
    let (m, d) = build(&lamp("0.03 0.09"));
    says(&d, "head turned round");
    // the wide end is in front now: the highest point of the head is there
    let i = m.nodes.iter().position(|n| n.name == "head").unwrap();
    let top = m.corners(i).map(|p| p + m.nodes[i].pos).max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    assert!(top.z > 0.24, "{top:?}");
    let (_, d) = build(&lamp("0.09 0.03"));
    assert!(!d.iter().any(|d| d.contains("turned round")), "{d:?}");
}

#[test]
fn a_screen_inside_its_case_comes_to_the_front() {
    let (m, d) = build(
        "model tv
part case mat=black_plastic
  box 0.6 0.45 0.4 on 0
part screen mat=glass
  box 0.45 0.32 0.02 at 0 0.23 0.15
",
    );
    says(&d, "screen 4.1 cm out of case");
    let ((_, a), (_, b)) = (corners(&m, "case"), corners(&m, "screen"));
    assert!(b[2] > a[2], "{a:?} {b:?}");
}

#[test]
fn boxes_that_meet_only_along_an_edge_are_told() {
    let steps = "model steps\npart a mat=oak\n  box 0.3 0.1 0.3 at 0 0 0 on 0\npart b mat=oak\n  box 0.3 0.1 0.3 at 0.3 0 0 on 0.1\n";
    says(&build(steps).1, "only along an edge");
    // one box deeper and they hold each other
    let held = build(&steps.replace("at 0.3 0 0", "at 0.28 0 0")).1;
    assert!(!held.iter().any(|d| d.contains("only along an edge")), "{held:?}");
}

#[test]
fn a_door_that_swings_into_its_cabinet_is_turned_round_and_a_room_door_is_not() {
    let cabinet = "model cupboard
part frame mat=oak
  box 0.8 1.0 0.4 on 0
  - box 0.74 0.94 0.4 at 0 0.03 on 0.03
part door mat=oak_old
  box 0.74 0.94 0.03 at 0 0.215 on 0.03
joint door hinge to=100
";
    let (m, d) = build(cabinet);
    turns(&m, "door", 100.0, DOWN);
    says(&d, "door opens the other way");
    let (m, d) = build(
        "model room
part wall mat=oak
  box 2.0 2.2 0.1 on 0
  - box 0.9 2.0 0.2 at 0 0 on 0
part door mat=oak_old
  box 0.88 1.98 0.04 on 0.005
joint door hinge to=100
",
    );
    turns(&m, "door", 100.0, Y);
    assert!(!d.iter().any(|d| d.contains("opens the other way")), "{d:?}");
}

#[test]
fn a_seat_between_two_moving_frames_that_stays_still_is_told() {
    let swing = "model swing
part base mat=oak
  box 1 0.05 0.5 on 0
part frame_a mat=steel
  box 0.04 0.5 0.04 at -0.3 0 0 on 0.5
part frame_b mat=steel
  box 0.04 0.5 0.04 at 0.3 0 0 on 0.5
part seat mat=oak
  box 0.56 0.03 0.3 on 0.5
joint frame_a hinge x to=30 at=top
joint frame_b hinge x to=30 at=top
";
    says(&build(swing).1, "seat stays still while frame_a and frame_b move");
    let held = build(&swing.replace("part seat mat=oak", "part seat mat=oak parent=frame_a")).1;
    assert!(!held.iter().any(|d| d.contains("stays still")), "{held:?}");
}
