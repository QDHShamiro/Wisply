//! The store and the model library through the real program, each test with its own `FORGE_HOME`:
//! a second build is the same file and computes nothing, a changed part is the only one made anew,
//! damaged files do no harm, and a built model is found and placed again.
use std::path::{Path, PathBuf};
use std::process::Command;

struct Home {
    dir: PathBuf,
}

struct Run {
    ok: bool,
    out: String,
    hits: u32,
    misses: u32,
}

impl Home {
    fn new(name: &str) -> Home {
        let dir = std::env::temp_dir().join(format!("forge_store_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("work")).unwrap();
        Home { dir }
    }
    fn path(&self, rel: &str) -> PathBuf {
        self.dir.join(rel)
    }
    fn write(&self, rel: &str, text: &str) {
        let p = self.path(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }
    fn run_with(&self, args: &[&str], env: &[(&str, &str)]) -> Run {
        let o = Command::new(env!("CARGO_BIN_EXE_wisply-forge"))
            .args(args)
            .current_dir(self.path("work"))
            .env("FORGE_HOME", self.path("home"))
            .env("FORGE_PROF", "1")
            .env("FORGE_CACHE_MIN_MS", "0")
            .env_remove("FORGE_CACHE_MB")
            .envs(env.iter().copied())
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&o.stderr).to_string();
        let num = |k: &str| {
            err.lines()
                .find(|l| l.starts_with("store "))
                .and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix(k)?.parse().ok()))
                .unwrap_or(0)
        };
        Run {
            ok: o.status.success(),
            out: String::from_utf8_lossy(&o.stdout).replace('\\', "/"),
            hits: num("hits="),
            misses: num("misses="),
        }
    }
    fn run(&self, args: &[&str]) -> Run {
        self.run_with(args, &[])
    }
    fn build(&self, file: &str, out: &str) -> Run {
        let r = self.run(&["build", file, "-o", out]);
        assert!(r.ok, "{file}: {}", r.out);
        r
    }
    fn bytes(&self, rel: &str) -> Vec<u8> {
        std::fs::read(self.path(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }
    fn cached(&self) -> Vec<PathBuf> {
        let Ok(rd) = std::fs::read_dir(self.path("home/cache")) else { return Vec::new() };
        rd.flatten().map(|e| e.path()).collect()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `size=0.4x0.9x0.4` of an ok line
fn size(out: &str) -> [f32; 3] {
    let s = out.split("size=").nth(1).unwrap_or_else(|| panic!("{out}")).split_whitespace().next().unwrap();
    let v: Vec<f32> = s.split('x').map(|x| x.trim_end_matches('m').parse().unwrap()).collect();
    v.try_into().unwrap()
}

fn tris(out: &str) -> usize {
    out.split("tris=").nth(1).unwrap().split_whitespace().next().unwrap().parse().unwrap()
}

// two slow blended parts and a quick one
const HEAD: &str = "part head mat=skin ~0.03\n  sphere 0.11 at 0 0.3 0\n  sphere 0.05 at 0 0.27 0.1\n";
const BODY: &str = "part body mat=oak ~0.04\n  box 0.2 0.2 0.12 at 0 0.1 0 round 0.02\n  sphere 0.09 at 0 0.2 0\n";
const FOOT: &str = "part foot mat=steel_brushed\n  box 0.3 0.02 0.3 at 0 0 0\n";

#[test]
fn a_second_build_is_the_same_file_and_computes_nothing() {
    let h = Home::new("twice");
    h.write("work/doll.forge", &format!("{HEAD}{BODY}{FOOT}"));
    let args = |glb: &'static str, fbx: &'static str, png: &'static str| {
        ["build", "doll.forge", "-o", glb, fbx, "--png", png, "--bake", "128"]
    };
    // without any store first: the truth both others have to meet
    let plain = h.run_with(&args("c.glb", "c.fbx", "c.png"), &[("FORGE_CACHE_MB", "0")]);
    assert!(plain.ok && h.cached().is_empty(), "{}", plain.out);
    let first = h.run(&args("a.glb", "a.fbx", "a.png"));
    assert!(first.ok && first.hits == 0 && first.misses > 0, "{} {}", first.hits, first.misses);
    let second = h.run(&args("b.glb", "b.fbx", "b.png"));
    assert!(second.ok && second.hits > 0, "{}", second.out);
    for ext in ["glb", "png"] {
        let c = h.bytes(&format!("work/c.{ext}"));
        assert!(c == h.bytes(&format!("work/a.{ext}")), "first {ext} differs from a build without a store");
        assert!(c == h.bytes(&format!("work/b.{ext}")), "second {ext} differs");
    }
    assert_eq!((second.hits, second.misses), (first.misses, 0));
}

#[test]
fn only_the_changed_part_is_made_anew() {
    let h = Home::new("one");
    h.write("work/doll.forge", &format!("{HEAD}{BODY}{FOOT}"));
    h.build("doll.forge", "a.stl");
    let again = h.build("doll.forge", "a.stl");
    assert_eq!((again.hits, again.misses), (2, 0), "two slow parts, no textures in an stl");
    h.write("work/doll.forge", &format!("{}{BODY}{FOOT}", HEAD.replace("0.05 at", "0.045 at")));
    let changed = h.build("doll.forge", "b.stl");
    assert_eq!((changed.hits, changed.misses), (1, 1));
    // another colour, name or place in the file is the same shape
    let moved = format!("# comment\n{}{}{FOOT}", BODY.replace("oak", "pine"), HEAD.replace("part head", "part face"));
    h.write("work/doll.forge", &moved);
    let same = h.build("doll.forge", "c.stl");
    assert_eq!((same.hits, same.misses), (2, 0));
}

#[test]
fn damaged_entries_do_no_harm() {
    let h = Home::new("broken");
    h.write("work/doll.forge", &format!("{HEAD}{BODY}{FOOT}"));
    h.build("doll.forge", "a.glb");
    let files = h.cached();
    assert!(!files.is_empty());
    for (i, f) in files.iter().enumerate() {
        let mut b = std::fs::read(f).unwrap();
        match i % 3 {
            0 => b.truncate(b.len() / 2),
            1 => {
                let k = b.len() - 1;
                b[k] ^= 0x40;
            }
            _ => b.clear(),
        }
        std::fs::write(f, b).unwrap();
    }
    let r = h.build("doll.forge", "b.glb");
    assert_eq!(r.hits, 0);
    assert!(h.bytes("work/a.glb") == h.bytes("work/b.glb"));
    // and they are replaced by good ones
    assert!(h.build("doll.forge", "c.glb").hits > 0);
}

#[test]
fn the_store_stays_under_its_limit() {
    let h = Home::new("limit");
    for k in 0..6 {
        h.write("work/doll.forge", &HEAD.replace("0.11 at", &format!("0.{} at", 11 + k)));
        let r = h.run_with(&["build", "doll.forge", "-o", "a.glb"], &[("FORGE_CACHE_MB", "1")]);
        assert!(r.ok, "{}", r.out);
        let sum: u64 = h.cached().iter().filter_map(|p| p.metadata().ok()).map(|m| m.len()).sum();
        assert!(sum <= 1 << 20, "{sum} bytes after build {k}");
    }
    let off = Home::new("off");
    off.write("work/doll.forge", HEAD);
    assert!(off.run_with(&["build", "doll.forge", "-o", "a.glb"], &[("FORGE_HOME", "off")]).ok);
    assert!(!off.path("home").exists());
}

const CHAIR: &str = "model garden_chair\npart seat mat=oak\n  box 0.4 0.04 0.4 at 0 0.55 0 round 0.01\npart legs mat=oak\n  box 0.04 0.44 0.04 at 0.16 0.32 0.16 mirror xz\n";

#[test]
fn a_built_model_is_found_and_placed_again() {
    let h = Home::new("library");
    h.write("work/a.forge", CHAIR);
    let chair = h.build("a.forge", "a.glb");
    for q in ["stuhl", "Stühle", "chair", "garden chair"] {
        let f = h.run(&["find", q]);
        assert!(f.ok && f.out.starts_with("garden_chair ") && f.out.contains("parts: seat legs"), "{q}: {}", f.out);
    }
    let none = h.run(&["find", "rakete"]);
    assert!(!none.ok && none.out.contains("no model for 'rakete' (1 kept)"), "{}", none.out);
    let png = h.run(&["find", "stuhl", "--png"]);
    assert!(png.out.contains("png: ") && h.path("home/models/garden_chair.png").exists(), "{}", png.out);

    // three chairs from another folder, one twice as big: on the ground, side by side
    h.write("work/other/cafe.forge", "use \"garden_chair\" rep 2 1 0 0\nuse \"garden_chair\" at 3 0 0 scale 2\n");
    let cafe = h.build("other/cafe.forge", "cafe.glb");
    assert_eq!(tris(&cafe.out), 3 * tris(&chair.out));
    let ([cw, ch, _], [w, hh, _]) = (size(&chair.out), size(&cafe.out));
    assert!((hh - 2.0 * ch).abs() < 2e-3, "{hh} for a chair of {ch}");
    assert!((w - (3.0 + cw / 2.0 + cw)).abs() < 2e-3, "{w} for a chair of {cw}");
    let glb = String::from_utf8_lossy(&h.bytes("work/cafe.glb")).to_string();
    for n in ["\"garden_chair_seat\"", "\"garden_chair_2_legs\"", "\"garden_chair_3_seat\""] {
        assert!(glb.contains(n), "{n}");
    }

    // a new version takes the name, the old text stays
    h.write("work/a.forge", &CHAIR.replace("0.4 at 0 0.55", "0.42 at 0 0.55"));
    h.build("a.forge", "a.glb");
    let old: Vec<_> = std::fs::read_dir(h.path("home/models/old")).unwrap().flatten().collect();
    assert_eq!(old.len(), 1);
    assert_eq!(std::fs::read_to_string(old[0].path()).unwrap(), CHAIR);
    // building it once more changes nothing
    let stamp = |p: &Path| p.metadata().unwrap().modified().unwrap();
    let kept = h.path("home/models/garden_chair.forge");
    let before = stamp(&kept);
    h.build("a.forge", "a.glb");
    assert_eq!(before, stamp(&kept));
}

#[test]
fn pictures_of_a_used_model_are_found_from_its_own_folder() {
    let h = Home::new("pictures");
    for (dir, c) in [("one", [200u8, 30, 30]), ("two", [30, 30, 200])] {
        let px: Vec<u8> = c.iter().copied().cycle().take(16 * 16 * 3).collect();
        std::fs::create_dir_all(h.path(&format!("work/{dir}"))).unwrap();
        wisply_forge::tex::write_png(&h.path(&format!("work/{dir}/skin.png")), &px, 16, 16, 3).unwrap();
        h.write(&format!("work/{dir}/tile_{dir}.forge"), "part tile\n  box 0.2 0.02 0.2 mat \"skin.png\"\n");
    }
    let text = "use \"one/tile_one\" at 0 0 0\nuse \"two/tile_two\" at 0.5 0 0\n";
    h.write("work/floor.forge", text);
    let r = h.build("floor.forge", "floor.glb");
    assert!(!r.out.contains("cannot read") && r.out.contains("mats=2"), "{}", r.out);
}

#[test]
fn hostile_and_wrong_uses_are_errors() {
    let h = Home::new("wrong");
    let fails = |name: &str, text: &str, want: &str| {
        h.write(&format!("work/{name}.forge"), text);
        let r = h.run(&["build", &format!("{name}.forge"), "-o", "x.glb"]);
        assert!(!r.ok && r.out.contains(want), "{name}: {}", r.out);
    };
    h.write("work/a.forge", CHAIR);
    h.build("a.forge", "a.glb");
    fails("typo", "use \"garden_chiar\" at 1 0 0\n", "did you mean use \"garden_chair\"?");
    fails("none", "use \"spaceship\" at 1 0 0\n", "no model named 'spaceship'");
    fails("self", "part a\n  box 1 1 1\nuse \"self\" at 2 0 0\n", "uses itself");
    h.write("work/ping.forge", "part a\n  box 1 1 1\nuse \"pong\" at 2 0 0\n");
    fails("pong", "part a\n  box 1 1 1\nuse \"ping\" at 2 0 0\n", "uses itself");
    fails(
        "many",
        "use \"garden_chair\" rep 1000 1 0 0\nuse \"garden_chair\" rep 1000 1 0 0 at 0 0 5\nuse \"garden_chair\" at 0 0 9\n",
        "more than 4000 parts",
    );
    h.write("work/empty.forge", "let a = 1\n");
    fails("hollow", "use \"empty\" at 0 0 0\n", "no shapes in the model");
    h.write("work/bad.forge", "part a\n  box 1 1 1\nuse \"nothing\" at 0 0 0\n");
    fails("broken", "use \"bad\" at 0 0 0\n", "bad.forge:");
}
