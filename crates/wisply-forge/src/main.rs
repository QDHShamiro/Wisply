//! `wisply-forge` command line: build, check, info, stdin, mats.

use std::io::Read;
use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Instant;

const USAGE: &str =
    "usage: wisply-forge build file.forge [-o out.glb|fbx|obj|stl|3mf ...] [--png out.png] [--check] [--json]
       wisply-forge check file.forge
       wisply-forge stdin [-o ...] [--png ...] [--json]   (source on stdin)
       wisply-forge info file.glb
       wisply-forge mats";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(cmd) = args.first() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    match cmd.as_str() {
        "build" | "stdin" | "check" => run_build(cmd, &args[1..]),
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
        "mats" => {
            for p in wisply_forge::material::PRESETS {
                println!("{} - {}", p.name, p.desc);
            }
            println!("plain: mat #rrggbb | mat red rough=0.6 metal=0 | custom: mat \"albedo.png\" normal=\"n.png\"");
            println!("params: tint=#hex scale=2 wear=0.3 rough= metal= emit= tex=1024");
            ExitCode::SUCCESS
        }
        "-h" | "--help" | "help" => {
            println!("{USAGE}");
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

fn run_build(cmd: &str, args: &[String]) -> ExitCode {
    let t0 = Instant::now();
    let mut opts = wisply_forge::BuildOpts::default();
    let mut file: Option<String> = None;
    let mut json = false;
    let mut check = cmd == "check";
    let mut png_auto = false;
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
            "--check" => check = true,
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
    let res = if check { wisply_forge::check(&name, &text) } else { wisply_forge::build(&name, &text, &opts) };
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    if json {
        println!("{}", res.json(ms));
    } else {
        print!("{}", res.text(ms));
    }
    if res.ok { ExitCode::SUCCESS } else { ExitCode::from(1) }
}
