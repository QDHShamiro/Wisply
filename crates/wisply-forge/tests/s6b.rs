//! Film features, run through the program: hostile lines end in a clean error, a picture comes out
//! byte for byte the same, loops close, and a scene without them is left alone.

use std::path::{Path, PathBuf};
use std::process::Command;

const EXE: &str = env!("CARGO_BIN_EXE_wisply-forge");

fn folder(name: &str) -> PathBuf {
    let d = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("s6b_{name}"));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("temp folder");
    d
}

/// Run `build` on `src` in `dir`; success and everything printed.
fn run(dir: &Path, src: &str, args: &[&str]) -> (bool, String) {
    std::fs::write(dir.join("t.forge"), src).expect("write scene");
    let out = Command::new(EXE)
        .current_dir(dir)
        .env("FORGE_HOME", dir.join("store"))
        .args(["build", "t.forge"])
        .args(args)
        .output()
        .expect("start wisply-forge");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    (out.status.success(), text)
}

fn rgb(path: &Path) -> Vec<u8> {
    wisply_forge::tex::read_png_rgba(path).expect("png").2
}

/// Mean difference of two pictures, in grey steps.
fn apart(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    a.iter().zip(b).map(|(a, b)| f64::from(a.abs_diff(*b))).sum::<f64>() / a.len() as f64
}

const POOL: &str = "env noon
part post mat=oak
  box 0.3 1 0.3 at 0 0.5 0
water 4 4 at 0 0.2 0 wave=0.06 len=1
camera 0 at 2 1.6 3 look 0 0.3 0
";

#[test]
fn bad_film_lines_end_in_one_clear_error() {
    let dir = folder("hostile");
    for line in [
        "water",
        "water -1 2",
        "water 1e30 2",
        "water sqrt(-1) 2",
        "water 4 4 wave=-3",
        "water 4 4 lenght=2",
        "water 4 4 color=sparkly",
        "waterfall 1",
        "waterfall 1 100000",
        "river path=0,0,0",
        "river path=0,0,0,1e9,0,0",
        "shot 1 secs=0",
        "shot 1 secs=100000",
        "focus",
        "focus 1,2",
        "plant",
        "plant cactus 1",
        "plant grass 1",
        "plant tree 1000",
        "plant ivy -1 2",
        "crag 1 1",
        "crag 1 1e9 1",
        "emit",
        "emit steam at 0 0 0",
        "emit snow n=100000000",
        "fog -1",
        "clouds cover=7",
        "travel nobody path=0,0,0,1,1,1",
        "ride ghost on box",
        "fur nobody",
        "fur box len=50",
    ] {
        let (ok, text) = run(&dir, &format!("box 1 1 1\n{line}\n"), &["--check"]);
        assert!(!ok, "accepted: {line}\n{text}");
        assert!(text.contains("error") && !text.contains("panicked"), "{line}\n{text}");
        assert!(text.lines().any(|l| l.starts_with("2:")), "no line number for: {line}\n{text}");
    }
}

#[test]
fn too_many_waters_and_frames_are_refused() {
    let dir = folder("caps");
    let many = "water 1 1\n".repeat(40);
    let (ok, text) = run(&dir, &many, &["--check"]);
    assert!(!ok && text.contains("more than"), "{text}");
    let (ok, text) = run(&dir, POOL, &["--frames", "f", "secs=100000"]);
    assert!(!ok && text.contains("frames"), "{text}");
}

#[test]
fn a_frame_comes_out_the_same_twice() {
    let dir = folder("same");
    for out in ["a", "b"] {
        let (ok, text) = run(&dir, POOL, &["--frames", out, "size=160x90", "secs=2", "at=0.5", "draft"]);
        assert!(ok, "{text}");
    }
    let (a, b) = (std::fs::read(dir.join("a/0013.png")).unwrap(), std::fs::read(dir.join("b/0013.png")).unwrap());
    assert_eq!(a, b);
}

#[test]
fn a_water_loop_has_no_jump() {
    let dir = folder("loop");
    let (ok, text) = run(&dir, POOL, &["--frames", "f", "size=160x90", "secs=1", "fps=8", "draft"]);
    assert!(ok, "{text}");
    let frames: Vec<Vec<u8>> = (1..=8).map(|i| rgb(&dir.join(format!("f/{i:04}.png")))).collect();
    let steps: Vec<f64> = frames.windows(2).map(|w| apart(&w[0], &w[1])).collect();
    let widest = steps.iter().copied().fold(0.0, f64::max);
    let seam = apart(&frames[7], &frames[0]);
    assert!(widest > 0.0, "the water does not move");
    assert!(seam <= widest * 1.25, "jump at the seam: {seam} against {steps:?}");
}

#[test]
fn frames_that_are_there_are_kept() {
    let dir = folder("resume");
    let args = ["--frames", "f", "size=160x90", "secs=1", "fps=4", "draft"];
    let (ok, text) = run(&dir, POOL, &args);
    assert!(ok, "{text}");
    std::fs::remove_file(dir.join("f/0003.png")).unwrap();
    let (ok, text) = run(&dir, POOL, &args);
    assert!(ok && text.contains("3 kept"), "{text}");
    // another picture must not reuse them
    let (ok, text) = run(&dir, &POOL.replace("wave=0.06", "wave=0.1"), &args);
    assert!(ok && !text.contains("kept"), "{text}");
}

#[test]
fn a_scene_with_water_still_exports() {
    let dir = folder("export");
    let (ok, text) = run(&dir, POOL, &["-o", "t.glb"]);
    assert!(ok, "{text}");
    let glb = std::fs::read(dir.join("t.glb")).unwrap();
    assert!(glb.windows(5).any(|w| w == b"water"), "the water is missing in the file");
}

/// Triangles the report of a build names.
fn tris(dir: &Path, src: &str) -> usize {
    let (ok, text) = run(dir, src, &["-o", "count.stl"]);
    assert!(ok, "{text}");
    let rest = text.split("tris=").nth(1).expect("tris");
    rest.split_whitespace().next().unwrap().parse().expect("a number")
}

#[test]
fn every_plant_is_built_and_a_second_one_costs_the_same() {
    let dir = folder("plants");
    for kind in ["grass 1 1", "bush 0.4", "fern 0.4", "flowers 1 0.5", "tree 2", "ivy 1 1.5"] {
        let one = tris(&dir, &format!("plant {kind} at 0 0 0\n"));
        let two = tris(&dir, &format!("plant {kind} at 0 0 0\nplant {kind} at 4 0 0\n"));
        assert!(one > 100 && one < 200_000, "{kind}: {one}");
        assert_eq!(two, 2 * one, "{kind}");
    }
    let rock = tris(&dir, "crag 1 2 1 at 0 0 0\n");
    assert!(rock > 1000 && rock < 60_000, "{rock}");
}

#[test]
fn the_same_plant_line_gives_the_same_file() {
    let dir = folder("plantsame");
    let src = "plant tree 2 at 0 0 0 seed=7\ncrag 1 1 1 at 2 0 0\n";
    for out in ["a.glb", "b.glb"] {
        let (ok, text) = run(&dir, src, &["-o", out]);
        assert!(ok, "{text}");
    }
    assert_eq!(std::fs::read(dir.join("a.glb")).unwrap(), std::fs::read(dir.join("b.glb")).unwrap());
}

const AIR: &str = "env noon
part post mat=oak
  box 0.3 1 0.3 at 0 0.5 0
camera 0 at 2 1.6 3 look 0 0.5 0
";

#[test]
fn particles_and_fog_show_in_the_picture_and_loop() {
    let dir = folder("air");
    let shoot = |out: &str, src: &str| {
        let (ok, text) = run(&dir, src, &["--frames", out, "size=160x90", "secs=1", "fps=8", "draft"]);
        assert!(ok, "{text}");
        (1..=8).map(|i| rgb(&dir.join(format!("{out}/{i:04}.png")))).collect::<Vec<_>>()
    };
    let bare = shoot("bare", &format!("{AIR}focus 3 blur=0\n"));
    let snow = shoot("snow", &format!("{AIR}emit snow at 0 0 0 r=1 n=600 h=2 size=0.03\n"));
    assert!(apart(&bare[0], &snow[0]) > 0.2, "no snow to see");
    let steps: Vec<f64> = snow.windows(2).map(|w| apart(&w[0], &w[1])).collect();
    let widest = steps.iter().copied().fold(0.0, f64::max);
    assert!(apart(&snow[7], &snow[0]) <= widest * 1.3, "jump at the seam: {steps:?}");
    let fog = shoot("fog", &format!("{AIR}fog 0.6 color=#ffffff\n"));
    assert!(apart(&bare[0], &fog[0]) > 3.0, "no fog to see");
}

#[test]
fn shots_make_one_film_and_a_missing_ffmpeg_is_said() {
    let dir = folder("shots");
    let src = format!(
        "{AIR}shot near secs=0.5\ncamera 0 at 2 1.6 3 look 0 0.5 0\nshot far secs=0.5 fade=0.2\ncamera 0 at -2 1 2 look 0 0.5 0\n"
    );
    let (ok, text) = run(&dir, &src, &["--frames", "f", "size=160x90", "fps=8", "draft"]);
    assert!(ok, "{text}");
    assert!(dir.join("f/0008.png").exists() && !dir.join("f/0009.png").exists(), "{text}");
    // without the program there is a plain sentence, not a crash
    std::fs::write(dir.join("t.forge"), &src).unwrap();
    let out = Command::new(EXE)
        .current_dir(&dir)
        .env("FORGE_HOME", dir.join("store"))
        .env("PATH", "")
        .args(["build", "t.forge", "--film", "out.mp4", "size=160x90", "fps=4", "draft"])
        .output()
        .expect("start wisply-forge");
    let said = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    assert!(said.contains("ffmpeg") && !said.contains("panicked"), "{said}");
}

const CHROME: &str = "lathe \"poly 0,0 0.3,0 0.2,0.4 0.3,0.6 0,0.6\" mat=chrome seg=24
sphere 0.2 at 0.6 0.2 0 mat=chrome
camera 0 at 1.2 0.9 2.2 look 0.2 0.3 0
";

#[test]
fn a_film_with_an_env_line_shows_that_light() {
    let dir = folder("envfilm");
    let mut shots = Vec::new();
    for env in ["studio", "night"] {
        let src = format!("env {env}\n{CHROME}");
        let (ok, text) = run(&dir, &src, &["--frames", env, "size=160x90", "secs=1", "at=0.2"]);
        assert!(ok, "{text}");
        let frame = std::fs::read_dir(dir.join(env))
            .expect("frames")
            .filter_map(|e| e.ok().map(|e| e.path()))
            .find(|p| p.extension().is_some_and(|x| x == "png"))
            .expect("a frame");
        shots.push(rgb(&frame));
        let sheet = format!("{env}.png");
        let (ok, text) = run(&dir, &src, &["--strip", &sheet]);
        assert!(ok, "{text}");
    }
    let d = apart(&shots[0], &shots[1]);
    assert!(d > 8.0, "studio and night look alike: {d}");
}

#[test]
fn a_flooded_street_is_water_and_not_foam() {
    let dir = folder("street");
    let shot = |foam: &str, bed: &str| {
        let src = format!(
            "env noon\npart road mat=asphalt\n  box 12 0.3 12 at 0 {bed} 0\nwater 6 6 at 0 0.05 0 wave=0.01 len=1 {foam}\ncamera 0 at 0 1.6 4 look 0 0 0\n"
        );
        let (ok, text) = run(&dir, &src, &["--frames", "f", "size=160x90", "secs=0.04", "draft"]);
        assert!(ok, "{text}");
        rgb(&dir.join("f/0001.png"))
    };
    // seven centimetres of water on a flat road: the road is no shore
    let gap = apart(&shot("foam=0.15", "-0.17"), &shot("foam=0", "-0.17"));
    assert!(gap < 1.0, "foam over the whole street: {gap}");
}
