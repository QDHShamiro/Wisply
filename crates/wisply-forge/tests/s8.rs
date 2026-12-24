//! `prove` end to end: every number against a formula or a count by hand.

use std::time::Instant;

use wisply_forge::prove::{self, report::Report};

fn try_examine(source: &str, flags: &[&str]) -> Result<Report, String> {
    let mut args = vec!["t.forge".to_string()];
    args.extend(flags.iter().map(|s| s.to_string()));
    let a = prove::parse_args(&args)?;
    let model = prove::load_model(&a.file, source).map_err(|d| d.iter().map(|d| d.to_string()).collect::<String>())?;
    prove::examine(&model, &a)
}

fn examine(source: &str, flags: &[&str]) -> Report {
    try_examine(source, flags).unwrap_or_else(|e| panic!("{e}"))
}

fn part(body: &str) -> String {
    format!("model t\npart p mat=pine\n{body}\n")
}

#[test]
fn a_box_tips_at_its_half_width_over_half_height() {
    let r = examine(&part("  box 0.2 0.5 0.1 at 0 0.25 0"), &["--stand"]);
    let s = r.stand.expect("stand");
    let want = (0.1f64 / 0.5).atan().to_degrees();
    let mass = 0.2 * 0.5 * 0.1 * 500.0;
    let push = mass * 9.81 * 0.05 / 0.5;
    println!(
        "tip {:.3} deg (formula {want:.3}), mass {:.3} kg, push {:.3} N (formula {push:.3})",
        s.angle, s.mass, s.push
    );
    assert!((s.angle - want).abs() < 0.5);
    assert!((s.mass / mass - 1.0).abs() < 0.01);
    assert!((s.push / push - 1.0).abs() < 0.02);
    assert!(s.towards == "front" || s.towards == "back");
}

#[test]
fn a_top_heavy_model_falls() {
    let body = "  box 0.04 0.4 0.04 at 0 0.2 0\n  box 0.4 0.04 0.04 at 0.2 0.42 0";
    let r = examine(&part(body), &["--stand"]);
    let s = r.stand.clone().expect("stand");
    assert!(s.margin < 0.0 && s.towards == "right", "{s:?}");
    assert!(r.text().contains("falls right"), "{}", r.text());
}

#[test]
fn a_tube_wall_is_measured() {
    for wall in [0.0012, 0.003] {
        let r = examine(&part(&format!("  tube 0.02 {wall} 0.05 at 0 0.025 0")), &["--print"]);
        let p = r.print.expect("print");
        let got = p.wall.as_ref().map_or(0.0, |w| w.0);
        println!("tube wall {:.3} mm, built {:.3} mm", got, wall * 1000.0);
        assert!((got - wall * 1000.0).abs() < 0.1);
        assert_eq!(p.open_edges, 0);
        assert!(p.floating.is_empty(), "{:?}", p.floating);
    }
}

#[test]
fn a_wall_too_thin_to_print_names_part_place_and_fix() {
    let r = examine(&part("  box 0.04 0.03 0.0005 at 0 0.015 0"), &["--print"]);
    let text = r.text();
    assert!(text.contains("wall 0.5 mm, p at") && text.contains("make it 0.8 mm or more"), "{text}");
}

#[test]
fn the_overhang_of_a_t_is_its_bar_without_the_stem() {
    let body = "  box 0.02 0.06 0.02 at 0 0.03 0\n  box 0.1 0.02 0.02 at 0 0.07 0";
    let r = examine(&part(body), &["--print"]);
    let p = r.print.expect("print");
    let want = 100.0 * 20.0 - 20.0 * 20.0;
    println!("overhang {:.1} mm2, formula {want}; best: '{}' {:.1} mm2", p.overhang, p.turn, p.turned_overhang);
    assert!((p.overhang / want - 1.0).abs() < 0.05);
    // laid flat nothing hangs, and that is lower than standing on the bar
    assert!(p.turn.ends_with("about x") && p.turn.contains("90 "), "{}", p.turn);
    assert!(p.turned_overhang < 1.0);
    assert!(p.floating.is_empty());
}

#[test]
fn a_loose_piece_is_found() {
    let body = "  box 0.03 0.01 0.03 at 0 0.005 0\n  box 0.01 0.01 0.01 at 0 0.03 0";
    let p = examine(&part(body), &["--print"]).print.expect("print");
    assert_eq!(p.floating.len(), 1);
    // 10 mm cube centred 30 mm up: its underside hangs at 25 mm
    assert!((p.floating[0].0 - 25.0).abs() < 0.1, "{:?}", p.floating);
    // a cross of two planks touches without sharing a corner, a hollow box has an inner skin
    for whole in [
        "  box 0.06 0.01 0.01 at 0 0.005 0\n  box 0.01 0.01 0.06 at 0 0.015 0",
        "  box 0.04 0.04 0.04 at 0 0.02 0\n  - box 0.03 0.03 0.03 at 0 0.02 0",
        "  box 0.04 0.04 0.04 at 0 0.02 0\n  sphere 0.005 at 0 0.02 0",
    ] {
        let p = examine(&part(whole), &["--print"]).print.expect("print");
        assert!(p.floating.is_empty(), "{whole}: {:?}", p.floating);
    }
}

#[test]
fn bed_volume_and_filament() {
    let p = examine(&part("  box 0.02 0.03 0.04 at 0 0.015 0"), &["--print", "mat=pla", "infill=100"])
        .print
        .expect("print");
    assert!((p.volume - 24.0).abs() < 0.2, "{}", p.volume);
    assert!((p.grams - 24.0 * 1.24).abs() < 0.3, "{}", p.grams);
    let metres = 24e-6 / (std::f64::consts::PI * 0.000875f64.powi(2));
    assert!((p.metres / metres - 1.0).abs() < 0.02, "{}", p.metres);
    let big = examine(&part("  box 0.4 0.05 0.05 at 0 0.025 0"), &["--print"]);
    assert!(!big.print.as_ref().unwrap().fits);
    assert!(big.text().contains("does not fit the bed"), "{}", big.text());
    // a long stick stands up to fit
    let tall = examine(&part("  box 0.24 0.02 0.02 at 0 0.01 0"), &["--print"]).print.unwrap();
    assert!(tall.fits && tall.turn.contains("about z"), "{}", tall.turn);
}

#[test]
fn moving_parts_that_nearly_touch_are_reported() {
    let source = "model t\npart base mat=plastic\n  box 0.02 0.01 0.02 at 0 0.005 0\n\
                  part lid mat=plastic\n  box 0.02 0.005 0.02 at 0 0.0126 0\njoint lid hinge at=left to=90\n";
    let r = examine(source, &["--print"]);
    let gap = r.print.as_ref().unwrap().gap.clone().expect("gap");
    println!("gap {:.3} mm", gap.0);
    assert!((gap.0 - 0.1).abs() < 0.03, "{gap:?}");
    assert!(r.text().contains("gap 0.1 mm between lid and base"), "{}", r.text());
}

/// A steel bar held at its left end.
const BAR: &str = "model bar\npart beam mat=steel_brushed\n  box 0.2 0.02 0.02 at 0.1 0.01 0\n";

#[test]
fn a_loaded_bar_bends_like_a_beam() {
    let e = 200e9;
    let i = 0.02f64.powi(4) / 12.0;
    let end = examine(BAR, &["--load", "beam 100N at 0.2,0.02,0", "fix=left"]).stress.expect("stress");
    let want = 100.0 * 0.2f64.powi(3) / (3.0 * e * i);
    println!(
        "point load: {:.4} mm (formula {:.4}), {:.2} MPa, safety {:.1}, {} cells",
        end.deflection * 1e3,
        want * 1e3,
        end.max_vm / 1e6,
        end.safety,
        end.cells
    );
    assert!((end.deflection / want - 1.0).abs() < 0.10);
    let spread = examine(BAR, &["--load", "beam 100N", "fix=left"]).stress.expect("stress");
    let want = 100.0 * 0.2f64.powi(3) / (8.0 * e * i);
    println!("spread load: {:.4} mm (formula {:.4})", spread.deflection * 1e3, want * 1e3);
    assert!((spread.deflection / want - 1.0).abs() < 0.10);
    // peak stress away from the wall: between the value a tenth along and the one at the wall
    let wall = 100.0 * 0.2 * 0.01 / i;
    assert!(end.max_vm > wall * 0.85 && end.max_vm < wall * 1.15, "{} {wall}", end.max_vm);
    assert!((end.safety - end.strength / end.max_vm).abs() < 1e-6);
}

const BRACKET: &str = "model bracket\npart bracket mat=plastic\n  box 0.006 0.1 0.04 at 0.003 0.05 0\n\
                       \x20 box 0.08 0.006 0.04 at 0.04 0.097 0\n  - cyl 0.004 0.05 at 0.06 0.097 0\n";

#[test]
fn a_bracket_solves_exactly_and_the_same_every_time() {
    let flags = ["--load", "bracket 30N at 0.07,0.1,0", "fix=left"];
    // the time is printed, not asserted: it depends on what else the PC is doing
    let start = Instant::now();
    let first = examine(BRACKET, &flags);
    let seconds = start.elapsed().as_secs_f64();
    let s = first.stress.as_ref().expect("stress");
    println!("bracket {seconds:.2} s, {} cells, residual {:.1e}", s.cells, s.residual);
    println!("{}", first.text());
    assert!(s.residual < 1e-6);
    assert_eq!(first.json(), examine(BRACKET, &flags).json());
}

#[test]
fn heat_picture_is_written_and_repeats() {
    let dir = std::env::temp_dir().join(format!("forge-s8-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = |n: &str| dir.join(n).to_string_lossy().into_owned();
    let (a, b) = (out("a.png"), out("b.png"));
    for p in [&a, &b] {
        examine(BAR, &["--load", "beam 100N", "fix=left", "--heat", p]);
    }
    let (a, b) = (std::fs::read(a).unwrap(), std::fs::read(b).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(a.len() > 3000 && a == b);
}

#[test]
fn plain_prove_runs_what_makes_sense() {
    let small = examine(&part("  box 0.02 0.02 0.02 at 0 0.01 0"), &[]);
    assert!(small.print.is_some() && small.stand.is_some() && small.stress.is_none());
    let lines = small.text().lines().count();
    assert!((3..=6).contains(&lines), "{}", small.text());
    assert_eq!(small.text().matches("estimate").count(), 1);
    let big = examine(&part("  box 1 1 1 at 0 0.5 0"), &[]);
    assert!(big.print.is_none() && big.stand.is_some(), "{}", big.text());
}

#[test]
fn wrong_input_is_a_line_not_a_crash() {
    let cube = part("  box 0.02 0.02 0.02 at 0 0.01 0");
    for flags in [
        &["--load", "nobody 10N"][..],
        &["--load", "p -5N"],
        &["--load", "p NaNN"],
        &["--load", "p 1e99N"],
        &["--load", "p 10N sideways"],
        &["--load", "p 10N at 1,2"],
        &["--load", "p"],
        &["--load", "p 10N", "fix=nothing"],
        &["--load", "p 10N", "fix=p"],
        &["--heat", "x.png"],
        &["--print", "bed=0,0,0"],
        &["--print", "nozzle=NaN"],
        &["mat=unobtainium"],
        &["cells=1000000000"],
        &["--wat"],
    ] {
        let e = try_examine(&cube, flags).map(|r| r.text()).expect_err(&format!("{flags:?}"));
        assert!(!e.is_empty());
    }
}

#[test]
fn broken_tiny_and_huge_models_do_not_panic() {
    let all = ["--print", "--stand"];
    for body in [
        "  plane 0.05 0.05",
        "  plane 0.05 0.05 at 0 0.02 0\n  box 0.01 0.01 0.01",
        "  box 0.000001 0.000001 0.000001",
        "  box 0.00012 0.00012 0.00012",
        "  box 5000 5000 5000",
        "  box 3000 0.001 0.001",
        "  box 0 0 0",
        "  sphere 0.02\n  - sphere 0.03",
    ] {
        let source = part(body);
        for flags in [&all[..], &["--load", "p 5N"]] {
            match try_examine(&source, flags) {
                Ok(r) => assert!(!r.text().is_empty()),
                Err(e) => assert!(e.contains("error"), "{body}: {e}"),
            }
        }
    }
    assert!(try_examine("model t\n", &[]).is_err());
}

#[test]
fn the_shelf_example_can_be_proved() {
    let source = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/shelf.forge")).unwrap();
    let start = Instant::now();
    let r = examine(&source, &["--stand", "--load", "frame 300N", "fix=bottom"]);
    println!("shelf {:.2} s\n{}", start.elapsed().as_secs_f64(), r.text());
    let s = r.stress.expect("stress");
    assert!(s.residual < 1e-6 && s.deflection > 0.0 && s.deflection < 0.05);
}
