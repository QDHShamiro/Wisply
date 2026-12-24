//! `wisply-forge prove`: will a built model print, stand and carry a load. Every number is an
//! estimate from the mesh, not a certificate.

pub mod chol;
pub mod fem;
pub mod heat;
pub mod mech;
pub mod print;
pub mod report;
pub mod solid;
pub mod stand;
pub mod stress;
pub mod voxel;

use std::path::PathBuf;

use crate::diag::Diag;
use crate::pipeline::Model;

use self::solid::{P3, Solid};
use self::stress::Load;

pub const USAGE: &str =
    "usage: wisply-forge prove file.forge [--print [fdm|resin] bed=220,220,250 nozzle=0.4 mat=pla] [--stand]
                          [--load \"PART 50N [at x,y,z] [down|up|left|right|front|back|x,y,z]\" fix=PART|bottom|back ...]
                          [--heat out.png] [infill=20] [--json]
         without a switch: print check (models up to 0.5 m) and standing; a load needs --load";

const MAX_LOADS: usize = 16;

#[derive(Clone, Debug)]
pub struct Args {
    pub file: String,
    pub print: bool,
    pub stand: bool,
    pub options: print::Options,
    pub loads: Vec<Load>,
    pub fix: String,
    pub mat: Option<mech::Mech>,
    pub heat: Option<PathBuf>,
    pub json: bool,
    pub cells: usize,
}

fn number(key: &str, v: &str, lo: f64, hi: f64) -> Result<f64, String> {
    v.parse::<f64>()
        .ok()
        .filter(|x| (lo..=hi).contains(x))
        .ok_or_else(|| format!("{key}={v}: needs a number {lo}..{hi}"))
}

fn triple(v: &str) -> Option<P3> {
    let p: Vec<f64> = v.split(',').map(|x| x.trim().parse::<f64>().unwrap_or(f64::NAN)).collect();
    (p.len() == 3 && p.iter().all(|x| x.abs() <= 1e5)).then(|| [p[0], p[1], p[2]])
}

fn direction(word: &str) -> Option<P3> {
    let d = match word {
        "down" | "-y" => [0.0, -1.0, 0.0],
        "up" | "+y" => [0.0, 1.0, 0.0],
        "left" | "-x" => [-1.0, 0.0, 0.0],
        "right" | "+x" => [1.0, 0.0, 0.0],
        "back" | "-z" => [0.0, 0.0, -1.0],
        "front" | "+z" => [0.0, 0.0, 1.0],
        _ => triple(word).filter(|d| solid::len(*d) > 1e-9)?,
    };
    Some(solid::unit(d))
}

/// `"PART 50N [at x,y,z] [dir]"`
pub fn parse_load(text: &str) -> Result<Load, String> {
    let how = "write --load \"PART 50N\" (also 5kg, at 0,0.5,0, down|left|front|1,0,0)";
    let words: Vec<&str> = text.split_whitespace().collect();
    let (Some(part), Some(force)) = (words.first(), words.get(1)) else {
        return Err(format!("load '{text}' needs a part and a force; {how}"));
    };
    let (digits, factor) = if let Some(n) = force.strip_suffix("kN") {
        (n, 1000.0)
    } else if let Some(n) = force.strip_suffix("kg") {
        (n, 9.81)
    } else {
        (force.strip_suffix('N').unwrap_or(force), 1.0)
    };
    let newtons = digits.parse::<f64>().ok().map(|n| n * factor).filter(|n| *n > 0.0 && *n <= 1e9);
    let Some(newtons) = newtons else {
        return Err(format!("force '{force}' must be above 0 and at most 1e9 N; {how}"));
    };
    let mut load = Load { part: part.to_string(), newtons, at: None, dir: [0.0, -1.0, 0.0] };
    let mut i = 2;
    while i < words.len() {
        if words[i] == "at" {
            // x,y,z or three words
            let one = words.get(i + 1).and_then(|w| triple(w));
            let three = words.get(i + 1..i + 4).and_then(|w| triple(&w.join(",")));
            let Some(p) = one.or(three) else { return Err(format!("'at' needs x,y,z; {how}")) };
            load.at = Some(p);
            i += if one.is_some() { 2 } else { 4 };
            continue;
        }
        let Some(d) = direction(words[i]) else { return Err(format!("'{}' is not a direction; {how}", words[i])) };
        load.dir = d;
        i += 1;
    }
    Ok(load)
}

pub fn parse_args(args: &[String]) -> Result<Args, String> {
    let mut a = Args {
        file: String::new(),
        print: false,
        stand: false,
        options: print::Options::default(),
        loads: Vec::new(),
        fix: "bottom".into(),
        mat: None,
        heat: None,
        json: false,
        cells: stress::DEFAULT_CELLS,
    };
    let mut i = 0;
    while i < args.len() {
        let w = args[i].as_str();
        match w {
            "--print" => {
                a.print = true;
                if let Some(kind @ ("fdm" | "resin")) = args.get(i + 1).map(String::as_str) {
                    a.options.resin = kind == "resin";
                    i += 1;
                }
            }
            "--stand" => a.stand = true,
            "--json" => a.json = true,
            "--load" => {
                let Some(text) = args.get(i + 1) else { return Err("--load needs \"PART 50N\"".into()) };
                if a.loads.len() >= MAX_LOADS {
                    return Err(format!("at most {MAX_LOADS} loads"));
                }
                a.loads.push(parse_load(text)?);
                i += 1;
            }
            "--heat" => {
                let Some(out) = args.get(i + 1).filter(|p| p.ends_with(".png")) else {
                    return Err("--heat needs an output .png".into());
                };
                a.heat = Some(PathBuf::from(out));
                i += 1;
            }
            _ if w.starts_with("--") => return Err(format!("unknown option '{w}'")),
            _ => match w.split_once('=') {
                Some(("bed", v)) => {
                    a.options.bed = triple(v)
                        .filter(|b| b.iter().all(|x| (1.0..=1e5).contains(x)))
                        .ok_or("bed= needs width,depth,height in mm, e.g. bed=220,220,250")?;
                }
                Some(("nozzle", v)) => a.options.nozzle = number("nozzle", v, 0.05, 5.0)?,
                Some(("infill", v)) => {
                    a.options.infill = number("infill", v.trim_end_matches('%'), 0.0, 100.0)? / 100.0;
                }
                Some(("cells", v)) => a.cells = number("cells", v, 500.0, 60_000.0)? as usize,
                Some(("mat", v)) => {
                    a.mat = Some(mech::by_name(v).ok_or_else(|| {
                        format!("mat={v}: unknown; try pla, petg, abs, resin, plywood, pine, oak, steel, aluminium")
                    })?);
                }
                Some(("fix", v)) => a.fix = v.to_string(),
                _ if a.file.is_empty() => a.file = w.to_string(),
                _ => return Err(format!("unexpected '{w}'")),
            },
        }
        i += 1;
    }
    if a.file.is_empty() {
        return Err("which file?".into());
    }
    if a.heat.is_some() && a.loads.is_empty() {
        return Err("--heat shows the stress under a load: add --load \"PART 50N\"".into());
    }
    Ok(a)
}

/// The scene as built, without the micro bevel on sharp edges: it would move the tipping
/// edge and thin the walls by less than it helps any picture here.
pub fn load_model(file: &str, text: &str) -> Result<Model, Vec<Diag>> {
    let parsed = crate::lang::parse(file, text, &crate::pipeline::loader, false);
    let mut diags = parsed.diags;
    if diags.iter().any(Diag::is_error) {
        return Err(diags);
    }
    let model = crate::pipeline::mesh_scene_lod(&parsed.scene, &mut diags, 0.999);
    if diags.iter().any(Diag::is_error) {
        return Err(diags);
    }
    Ok(model)
}

/// Run the checks that were asked for. `Err`: one or more lines to print, nothing was computed.
pub fn examine(model: &Model, a: &Args) -> Result<report::Report, String> {
    let file: std::sync::Arc<str> = a.file.as_str().into();
    let error = |msg: String, hint: String| Diag::error(&file, 0, 0, msg, hint).to_string();
    let solid = Solid::new(model);
    if solid.tri.is_empty() {
        return Err(error("the model is empty".into(), "add a solid part".into()));
    }
    if solid.tri.len() > 3_000_000 {
        return Err(error(
            "more than 3 million triangles".into(),
            "lower the detail or prove one model at a time".into(),
        ));
    }
    let extent = solid.bounds.size().max_elem() as f64;
    if !(1e-4..=1e4).contains(&extent) {
        return Err(error(format!("the model is {extent:.3e} m long"), "sizes are metres: 0.1 mm to 10 km".into()));
    }
    let plain = !a.print && !a.stand && a.loads.is_empty();
    let mut r = report::Report { name: model.name.clone(), ..Default::default() };
    let mut options = a.options.clone();
    if let Some(m) = a.mat {
        options.density = m.rho;
    } else if options.resin {
        options.density = mech::by_name("resin").map_or(1150.0, |m| m.rho);
    }
    if a.print || (plain && extent <= 0.5) {
        r.print = Some(print::run(model, &solid, &options));
        r.options = options.clone();
    } else if plain {
        r.skipped.push(format!("print check skipped: {} m long, ask with --print", heat::short(extent)));
    }
    if a.stand || plain {
        let mechs: Vec<f64> = model.mats.iter().map(|m| a.mat.unwrap_or_else(|| mech::of(m)).rho).collect();
        let mass = stand::mass(&solid, |t| mechs.get(solid.mat[t as usize] as usize).copied().unwrap_or(1000.0));
        r.stand = stand::run(&solid, mass);
    }
    if !a.loads.is_empty() {
        let setup = stress::Setup {
            loads: a.loads.clone(),
            fix: a.fix.clone(),
            mat: a.mat,
            infill: options.infill,
            nozzle: options.nozzle / 1000.0,
            cells: a.cells,
        };
        let s = stress::run(model, &solid, &setup).map_err(|(m, h)| error(m, h))?;
        if let Some(out) = &a.heat {
            let img = heat::render(&solid, &s, &s.arrows);
            crate::tex::write_png(out, &img.rgb, img.w, img.h, 3)
                .map_err(|e| error(format!("cannot write {}: {e}", out.display()), "check the folder".into()))?;
            r.heat = Some(out.display().to_string());
        }
        r.stress = Some(s);
        r.shift = solid::p3(model.shift);
    } else if plain {
        r.skipped.push("stress: add --load \"PART 50N\" fix=bottom".into());
    }
    Ok(r)
}

/// The `prove` command: what to print and whether it worked.
pub fn command(args: &[String]) -> (String, u8) {
    let a = match parse_args(args) {
        Ok(a) => a,
        Err(e) => return (format!("{e}\n{USAGE}\n"), 2),
    };
    let text = match std::fs::read_to_string(&a.file) {
        Ok(t) => t,
        Err(e) => return (format!("{}:1:1: error: cannot read file: {e} | hint: check the path\n", a.file), 1),
    };
    crate::load::gentle();
    let model = match load_model(&a.file, &text) {
        Ok(m) => m,
        Err(diags) => return (diags.iter().take(20).map(|d| format!("{d}\n")).collect(), 1),
    };
    match examine(&model, &a) {
        Ok(r) => (if a.json { r.json() } else { r.text() }, 0),
        Err(e) => (format!("{e}\n"), 1),
    }
}
