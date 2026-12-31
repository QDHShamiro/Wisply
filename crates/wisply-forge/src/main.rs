//! `wisply-forge` command line: build, check, info, stdin, mats.

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

/// What `help` says before the options: enough for an AI that has nothing but this program.
const START: &str = "wisply-forge (or `wisply forge`): 3D models, animations and films from short text. First model:
  1. wisply-forge grammar                  the language on one page (`grammar human`, `motion` ...: one chapter)
  2. write x.forge
  3. wisply-forge build x.forge -o x.glb --png x.png
  4. open x.png and look, then send only the changed blocks on stdin: wisply-forge patch x.forge -o x.glb
";

const USAGE: &str =
    "usage: wisply-forge build file.forge [-o out.glb|fbx|obj|stl|3mf|step|html ...] [--png out.png] [--check] [--json]
                          [--lod N] [--collider [hull|box]] [--variants N] [--fit out.png] [--quality game|photo] [--bake [res]]
                          [--strip out.png] [--sheet out.html] [--frames dir [fps=24] [size=1280x720] [secs=S] [depth] [mask]]
                          [--film out.mp4] [draft|good|best] [at=S]
         --lod N        N detail levels per part (part_LOD0, part_LOD1 ...; each half the detail)
         --collider     a convex UCX_<part> collision mesh per part (box: a bounding box)
         --variants N   N builds with seed 1..N (name_01.glb ...) + contact sheet name_variants.png
         --fit out.png  per `photo` line: photo | model seen from the fitted photo camera | overlap
         --quality      game (few triangles, rigged people with Idle/Walk/Run, --lod 3 + --bake 1024 by default)
                        or photo (fine detail, 2048 photo textures)
         --bake [res]   lightmap UV2 + baked ambient occlusion (res x res, default 1024; GLB uv2 AO, FBX + _ao.png;
                        --bake 0 = off)
         --strip        six frames of every `joint` clip next to each other
         --sheet        a building guide to print: drawings with sizes, parts, cut list, steps
         --frames dir   the film as 0001.png ... (all clips, the `camera` lines; depth/ and mask/ on request)
       wisply-forge check file.forge
       wisply-forge stdin [-o ...] [--png ...] [--json]   (source on stdin)
       wisply-forge patch file.forge [--with change.forge] [-o ...] [--png ...]
                (only the changed blocks on stdin: part, def, let of the same name are replaced, `drop NAME` removes)
       wisply-forge info file.glb|step|stl|3mf|obj
       wisply-forge doctor file.glb|obj|stl|3mf [--fix -o out.glb|fbx]   (scale, holes, normals, UVs, materials ...)
       wisply-forge find WORDS [--png]   (models built before, German or English; place one: use NAME at x y z)
       wisply-forge prove file.forge [--print] [--stand] [--load \"PART 50N\" fix=bottom] [--heat out.png] [--json]
       wisply-forge grammar [human|creature|motion|rooms|photo|export|prove] | mats | morphs";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{START}\n{USAGE}");
        return ExitCode::from(2);
    };
    match cmd.as_str() {
        "build" | "stdin" | "check" | "patch" => run_build(cmd, &args[1..]),
        "info" => match args.get(1) {
            Some(f) => match wisply_forge::info(std::path::Path::new(f)) {
                Ok(s) => {
                    println!("{s}");
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    println!("{f}: error: {e}");
                    ExitCode::from(1)
                }
            },
            None => {
                eprintln!("{USAGE}");
                ExitCode::from(2)
            }
        },
        "prove" => {
            let (text, code) = wisply_forge::prove::command(&args[1..]);
            print!("{text}");
            ExitCode::from(code)
        }
        "cutout" => cutout(&args[1..]),
        "find" => find(&args[1..]),
        "doctor" => doctor(&args[1..]),
        "grammar" => match wisply_forge::grammar::text(&args[1..]) {
            Ok(t) => {
                print!("{t}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("grammar: {e}");
                ExitCode::from(2)
            }
        },
        "mats" => {
            for p in wisply_forge::material::PRESETS {
                println!("{} - {}", p.name, p.desc);
            }
            println!("plain: mat #rrggbb | mat red rough=0.6 metal=0 | custom: mat \"albedo.png\" normal=\"n.png\"");
            println!("params: tint=#hex scale=2 wear=0.3 rough= metal= emit= tex=1024");
            ExitCode::SUCCESS
        }
        "morphs" => {
            // the `morph <name> <-1..1>` names a `human` takes
            println!("{}", wisply_forge::human::morph_names().join(" "));
            ExitCode::SUCCESS
        }
        "-h" | "--help" | "help" => {
            println!("{START}\n{USAGE}");
            ExitCode::SUCCESS
        }
        "-V" | "--version" | "version" => {
            println!("wisply-forge {}", env!("CARGO_PKG_VERSION"));
            ExitCode::SUCCESS
        }
        _ => {
            if cmd.ends_with(".forge") {
                return run_build("build", &args);
            }
            eprintln!("unknown command '{cmd}'\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// `find stuhl [--png]`: the models of the library that fit, one line each.
fn find(args: &[String]) -> ExitCode {
    let png = args.iter().any(|a| a == "--png");
    if png {
        wisply_forge::load::gentle();
        wisply_forge::store::open();
    }
    let words: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--png").collect();
    let (text, found) = wisply_forge::library::find(&words.join(" "), png);
    print!("{text}");
    wisply_forge::store::finish();
    if found { ExitCode::SUCCESS } else { ExitCode::from(1) }
}

/// `doctor file [--fix] [-o out]`: what breaks the file in a game engine; `--fix` writes it clean.
fn doctor(args: &[String]) -> ExitCode {
    let Some(f) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    let fix = args.iter().any(|a| a == "--fix");
    let out = args.iter().position(|a| a == "-o").and_then(|i| args.get(i + 1)).map(PathBuf::from);
    let out = out.or_else(|| fix.then(|| PathBuf::from(f).with_extension("fixed.glb")));
    match wisply_forge::import::doctor_cmd(std::path::Path::new(f), out.as_deref()) {
        Ok((text, clean)) => {
            print!("{text}");
            if clean { ExitCode::SUCCESS } else { ExitCode::from(1) }
        }
        Err(e) => {
            println!("{f}: error: {e}");
            ExitCode::from(1)
        }
    }
}

/// `cutout photo.jpg out.png [size]`: the square object frame a `photo` line uses (mask as alpha).
fn cutout(args: &[String]) -> ExitCode {
    let (Some(src), Some(out)) = (args.first(), args.get(1)) else {
        eprintln!("usage: wisply-forge cutout photo.jpg out.png [size]");
        return ExitCode::from(2);
    };
    let n = args.get(2).and_then(|s| s.parse::<usize>().ok()).unwrap_or(512).clamp(32, 4096);
    match wisply_forge::photo::frame(std::path::Path::new(src), None, n) {
        Ok(f) => {
            let cover = f.mask.iter().filter(|&&b| b).count() as f32 / (n * n) as f32;
            let mut rgb = f.orig;
            if args.iter().any(|a| a == "--mask") {
                for (i, m) in f.mask.iter().enumerate() {
                    if !m {
                        rgb[i * 3..i * 3 + 3].copy_from_slice(&[255, 0, 255]);
                    }
                }
            }
            if let Err(e) = wisply_forge::tex::write_png(std::path::Path::new(out), &rgb, n, n, 3) {
                println!("{out}: error: {e}");
                return ExitCode::from(1);
            }
            println!("ok cutout {n}x{n} object={:.0}%", cover * 100.0);
            ExitCode::SUCCESS
        }
        Err(e) => {
            println!("{src}: error: {e}");
            ExitCode::from(1)
        }
    }
}

/// `patch file.forge`: the changed blocks from `--with` or stdin go into the file, which is written back.
fn patch(file: &str, old: &str, with: Option<&str>, quiet: bool) -> Result<String, String> {
    let change = match with {
        Some(p) => std::fs::read_to_string(p).map_err(|e| format!("cannot read {p}: {e}"))?,
        None => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s).map_err(|e| format!("cannot read stdin: {e}"))?;
            s
        }
    };
    let (new, did) = wisply_forge::patch::apply(old, &change)?;
    if new != old {
        // first next to the file, then in its place: a full disk never leaves half a model
        let tmp = format!("{file}.new");
        std::fs::write(&tmp, &new)
            .and_then(|()| std::fs::rename(&tmp, file))
            .map_err(|e| format!("cannot write the file: {e}"))?;
    }
    if !quiet {
        println!("{did}");
    }
    Ok(new)
}

fn run_build(cmd: &str, args: &[String]) -> ExitCode {
    let t0 = Instant::now();
    let mut opts = wisply_forge::BuildOpts::default();
    let mut file: Option<String> = None;
    let mut json = false;
    let mut check = cmd == "check";
    let mut png_auto = false;
    let mut with: Option<String> = None;
    let (mut bake_set, mut lod_set) = (false, false);
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        match a {
            "-o" | "--out" => {
                i += 1;
                while i < args.len() && !args[i].starts_with('-') {
                    opts.outs.push(PathBuf::from(&args[i]));
                    i += 1;
                }
                continue;
            }
            "--png" => match args.get(i + 1) {
                Some(p) if !p.starts_with('-') && p.ends_with(".png") => {
                    opts.png = Some(PathBuf::from(p));
                    i += 1;
                }
                _ => png_auto = true,
            },
            "--lod" | "--variants" => {
                let n = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()).filter(|n| (1..=50).contains(n));
                let Some(n) = n else {
                    eprintln!("{a} needs a number 1..50, e.g. {a} 3\n{USAGE}");
                    return ExitCode::from(2);
                };
                if a == "--lod" {
                    opts.lod = n;
                    lod_set = true;
                } else {
                    opts.variants = n;
                }
                i += 1;
            }
            "--collider" => {
                let kind = args.get(i + 1).and_then(|s| wisply_forge::collider::Collider::parse(s));
                if kind.is_some() {
                    i += 1;
                }
                opts.collider = Some(kind.unwrap_or_default());
            }
            "--strip" => match args.get(i + 1) {
                Some(p) if p.ends_with(".png") => {
                    opts.strip = Some(PathBuf::from(p));
                    i += 1;
                }
                _ => {
                    eprintln!("--strip needs an output .png\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "--with" if cmd == "patch" => {
                i += 1;
                with = args.get(i).cloned();
            }
            "--sheet" => match args.get(i + 1) {
                Some(p) if p.ends_with(".html") => {
                    opts.sheet = Some(PathBuf::from(p));
                    i += 1;
                }
                _ => {
                    eprintln!("--sheet needs an output .html\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "--frames" | "--film" => {
                let film = a == "--film";
                let Some(path) = args.get(i + 1).filter(|d| !d.starts_with('-') && !d.contains('=')) else {
                    eprintln!("{a} needs a {}\n{USAGE}", if film { "file .mp4" } else { "folder" });
                    return ExitCode::from(2);
                };
                let mut f = opts.frames.take().unwrap_or_else(|| wisply_forge::film::Frames::new(""));
                if film {
                    f.film = Some(PathBuf::from(path));
                } else {
                    f.dir = PathBuf::from(path);
                }
                i += 1;
                while let Some(w) = args.get(i + 1) {
                    match f.word(w) {
                        Ok(true) => i += 1,
                        Ok(false) => break,
                        Err(e) => {
                            eprintln!("{a}: {e}\n{USAGE}");
                            return ExitCode::from(2);
                        }
                    }
                }
                opts.frames = Some(f);
            }
            "--fit" => match args.get(i + 1) {
                Some(p) if p.ends_with(".png") => {
                    opts.fit = Some(PathBuf::from(p));
                    i += 1;
                }
                _ => {
                    eprintln!("--fit needs an output .png\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "--quality" => match args.get(i + 1).and_then(|s| wisply_forge::pipeline::Quality::parse(s)) {
                Some(q) => {
                    opts.quality = q;
                    i += 1;
                }
                None => {
                    eprintln!("--quality needs game or photo\n{USAGE}");
                    return ExitCode::from(2);
                }
            },
            "--bake" => {
                opts.bake = 1024;
                bake_set = true;
                if let Some(n) = args.get(i + 1).and_then(|s| s.parse::<u32>().ok()) {
                    if n != 0 && !(64..=8192).contains(&n) {
                        eprintln!("--bake needs a size 64..8192 (0 = off), e.g. --bake 2048\n{USAGE}");
                        return ExitCode::from(2);
                    }
                    opts.bake = n;
                    i += 1;
                }
            }
            "--check" => check = true,
            "-h" | "--help" => {
                println!("{START}\n{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--json" => json = true,
            _ if a.starts_with('-') => {
                eprintln!("unknown option '{a}'\n{USAGE}");
                return ExitCode::from(2);
            }
            _ => {
                if file.is_none() && (cmd != "stdin" || a.ends_with(".forge")) {
                    file = Some(a.to_string());
                } else {
                    opts.outs.push(PathBuf::from(a));
                }
            }
        }
        i += 1;
    }
    if opts.quality == wisply_forge::pipeline::Quality::Game && cmd != "check" {
        // game: ready for Unity without extra flags (`--bake 0` / `--lod 1` turn these off)
        if !bake_set {
            opts.bake = 1024;
        }
        if !lod_set {
            opts.lod = 3;
        }
    }
    let (name, text) = if cmd == "stdin" {
        let mut s = String::new();
        if std::io::stdin().read_to_string(&mut s).is_err() {
            println!("stdin: error: cannot read stdin");
            return ExitCode::from(1);
        }
        (file.unwrap_or_else(|| "stdin.forge".into()), s)
    } else {
        let Some(f) = file else {
            eprintln!("{USAGE}");
            return ExitCode::from(2);
        };
        match std::fs::read_to_string(&f) {
            Ok(t) if cmd == "patch" => match patch(&f, &t, with.as_deref(), json) {
                Ok(new) => (f, new),
                Err(e) => {
                    println!("{f}:1:1: error: {e}");
                    return ExitCode::from(1);
                }
            },
            Ok(t) => (f, t),
            Err(e) => {
                println!("{f}:1:1: error: cannot read file: {e} | hint: check the path");
                return ExitCode::from(1);
            }
        }
    };
    if png_auto {
        opts.png = Some(PathBuf::from(&name).with_extension("png"));
    }
    if !check {
        wisply_forge::load::gentle();
        wisply_forge::store::open();
    }
    let res = if check { wisply_forge::check(&name, &text) } else { wisply_forge::build(&name, &text, &opts) };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if json {
        println!("{}", res.json(ms));
    } else {
        print!("{}", res.text(ms));
    }
    wisply_forge::library::keep(&name, &text, &res);
    wisply_forge::store::finish();
    if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}
