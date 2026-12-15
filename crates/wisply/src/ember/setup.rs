//! `wisply ember setup`: finds the PC, picks the model that fits its RAM, loads the pinned llama.cpp build and the
//! model (checked by sha256, going on after a break, waiting while a game runs) and points Ember at them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use wisply_core::Fail;

use super::catalog::{self, Build, Model};
use super::fetch::{self, Want};
use super::pc::{self, Gpu, Pc, gb};
use super::{Record, daemon, daemon_config};
use crate::daemon::config;

/// Disk room left over after the setup.
const SPARE_MB: u64 = 2_000;
/// Download plus unpacked files of a llama.cpp build, as a multiple of the download.
const BUILD_ROOM: u64 = 4;
/// Context for a model file that is not in the catalog.
const OWN_CTX: u64 = 32_768;
const MB: u64 = 1 << 20;
const SERVER_EXE: &str = if cfg!(windows) { "llama-server.exe" } else { "llama-server" };
const READY: &str = ".ember-ready";

#[derive(Default)]
struct Opts {
    yes: bool,
    no_test: bool,
    model: Option<String>,
    server: Option<String>,
    dir: Option<PathBuf>,
    gpu: Option<Gpu>,
}

fn opts(args: &[String]) -> Result<Opts, Fail> {
    let mut o = Opts::default();
    let mut it = args.iter();
    while let Some(arg) = it.next() {
        let mut value = || {
            it.next()
                .filter(|v| !v.starts_with("--"))
                .cloned()
                .ok_or_else(|| Fail::hint(format!("{arg} needs a value"), "wisply ember help"))
        };
        match arg.as_str() {
            "--yes" => o.yes = true,
            "--no-test" => o.no_test = true,
            "--model" => o.model = Some(value()?),
            "--server" => o.server = Some(value()?),
            "--dir" => o.dir = Some(PathBuf::from(value()?)),
            "--gpu" => {
                let word = value()?;
                let gpu = Gpu::parse(&word).ok_or_else(|| {
                    Fail::hint(
                        format!("--gpu takes cuda, vulkan, metal or cpu, not {word}"),
                        "wisply ember setup --gpu cpu",
                    )
                })?;
                o.gpu = Some(gpu);
            }
            _ => return Err(Fail::hint(format!("setup does not know {arg}"), "wisply ember help")),
        }
    }
    Ok(o)
}

/// What setup takes from the disk or loads.
struct Plan {
    pc: Pc,
    /// The llama.cpp build to load, when no `server` is given.
    build: Option<&'static Build>,
    server: Option<PathBuf>,
    /// The model of the catalog; `file` is set when the model is on the disk already.
    model: Option<&'static Model>,
    file: Option<PathBuf>,
    ram_mb: u64,
    ctx: u64,
    dir: PathBuf,
}

pub fn run(home: &Path, args: &[String]) -> Result<String, Fail> {
    let o = opts(args)?;
    let plan = plan(home, &o)?;
    let shown = show(&plan, home);
    if !o.yes {
        let again: Vec<String> =
            args.iter().map(|a| if a.contains(' ') { format!("\"{a}\"") } else { a.clone() }).collect();
        return Ok(format!("{shown}\nstart -> wisply ember setup --yes {}", again.join(" ")).trim_end().to_string());
    }
    println!("{shown}");
    let mut say = |line: String| println!("{line}");
    let rec = install(home, &plan, &mut say)
        .map_err(|e| Fail::hint(e, "wisply ember setup --yes (goes on where it stopped)"))?;
    let mut out = vec![point(home, &plan, &rec)?];
    if o.no_test {
        return Ok(out.join("\n"));
    }
    let playing = crate::daemon::game::running();
    if playing.is_empty() {
        println!("speed test: loads the model once, about a minute");
        out.push(daemon(home, "ember-test").unwrap_or_else(|f| f.text()));
    } else {
        out.push(format!("speed test later, {playing} runs -> wisply ember test"));
    }
    Ok(out.join("\n"))
}

fn plan(home: &Path, o: &Opts) -> Result<Plan, Fail> {
    let mut pc = pc::detect();
    if let Some(gpu) = o.gpu {
        pc.gpu = gpu;
    }
    let (build, server) = match &o.server {
        Some(path) => {
            let exe = server_in(Path::new(path)).ok_or_else(|| {
                Fail::hint(format!("no {SERVER_EXE} at {path}"), "wisply ember setup --server <path>")
            })?;
            (None, Some(exe))
        }
        None => {
            let build = catalog::build_for(&pc).ok_or_else(|| {
                Fail::hint(
                    format!("llama.cpp has no ready build for {} {} with {}", pc.os, pc.arch, pc.gpu.label()),
                    "build llama.cpp yourself, then wisply ember setup --server <path to llama-server>",
                )
            })?;
            (Some(build), None)
        }
    };
    let (model, file) = pick_model(&pc, o.model.as_deref())?;
    let (ram_mb, ctx) = match (model, &file) {
        (Some(m), _) => (m.ram_mb(), m.ctx),
        (None, Some(f)) => (catalog::start_mb(own_size(f)), OWN_CTX),
        (None, None) => return Err(Fail::new("no model was picked")),
    };
    if ram_mb > pc.ram_mb {
        return Err(Fail::hint(
            format!("the model needs {} GB RAM free to start, this PC has {} GB in all", gb(ram_mb), gb(pc.ram_mb)),
            "wisply ember setup (picks the one that fits)",
        ));
    }
    let need = |dir: &Path| need_mb(dir, build, model.filter(|_| file.is_none()));
    let dir = choose_dir(home, o.dir.as_deref(), need)?;
    Ok(Plan { pc, build, server, model, file, ram_mb, ctx, dir })
}

fn pick_model(pc: &Pc, want: Option<&str>) -> Result<(Option<&'static Model>, Option<PathBuf>), Fail> {
    let Some(want) = want else {
        let smallest = catalog::MODELS.last().map_or(0, Model::fits_mb);
        let best = catalog::pick(pc.ram_mb).ok_or_else(|| {
            Fail::new(format!("Ember needs at least {} GB RAM, this PC has {} GB", gb(smallest), gb(pc.ram_mb)))
        })?;
        return Ok((Some(best), None));
    };
    if let Some(m) = catalog::model(want) {
        return Ok((Some(m), None));
    }
    let path = PathBuf::from(want);
    if !path.is_file() {
        let ids: Vec<&str> = catalog::MODELS.iter().map(|m| m.id).collect();
        return Err(Fail::hint(
            format!("{want} is no model file and none of {}", ids.join(", ")),
            "wisply ember setup --model qwen35-9b",
        ));
    }
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    Ok((catalog::by_file(&name).filter(|m| parts_there(m, &path)), Some(path)))
}

/// A model of the catalog on the disk: every part lies next to the first and has its size.
fn parts_there(m: &Model, first: &Path) -> bool {
    let dir = first.parent().unwrap_or(Path::new("."));
    m.files.iter().all(|a| fs::metadata(dir.join(a.name())).is_ok_and(|meta| meta.len() == a.size))
}

/// The size of an own model file, with all its parts when it is split (`name-00001-of-00003.gguf`).
fn own_size(first: &Path) -> u64 {
    let name = first.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let single = || fs::metadata(first).map_or(0, |m| m.len());
    let (Some(at), Some(dir)) = (name.find("-00001-of-"), first.parent()) else { return single() };
    let stem = &name[..at];
    let parts = fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        n.starts_with(stem) && n.contains("-of-") && n.ends_with(".gguf")
    });
    parts.filter_map(|e| e.metadata().ok()).map(|m| m.len()).sum()
}

fn slug(gpu: Gpu) -> &'static str {
    match gpu {
        Gpu::Cuda => "cuda",
        Gpu::Vulkan => "vulkan",
        Gpu::Metal => "metal",
        Gpu::Cpu => "cpu",
    }
}

fn build_dir(dir: &Path, b: &Build) -> PathBuf {
    dir.join("llama.cpp").join(format!("{}-{}", catalog::LLAMA_TAG, slug(b.gpu)))
}

fn model_dir(dir: &Path, m: &Model) -> PathBuf {
    dir.join("models").join(m.id)
}

fn build_ready(dir: &Path, b: &Build) -> Option<PathBuf> {
    let at = build_dir(dir, b);
    let tag = fs::read_to_string(at.join(READY)).ok()?;
    (tag.trim() == catalog::LLAMA_TAG).then(|| server_in(&at)).flatten()
}

/// `llama-server` itself, or the first one in a folder (release archives put it one or two levels down).
fn server_in(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    let mut todo = vec![(path.to_path_buf(), 0)];
    while let Some((dir, depth)) = todo.pop() {
        let exe = dir.join(SERVER_EXE);
        if exe.is_file() {
            return Some(exe);
        }
        if depth < 3 {
            let subdirs = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir());
            todo.extend(subdirs.map(|p| (p, depth + 1)));
        }
    }
    None
}

/// Bytes still to load into `dest`: nothing once it is there, less when a part is loaded already.
fn left(dest: &Path, size: u64) -> u64 {
    if fs::metadata(dest).is_ok_and(|m| m.len() == size) {
        return 0;
    }
    size - fs::metadata(fetch::part_of(dest)).map_or(0, |m| m.len().min(size))
}

/// Disk room in MB setup needs in `dir`; 0 when everything is there.
fn need_mb(dir: &Path, build: Option<&Build>, model: Option<&Model>) -> u64 {
    let mut bytes = build.filter(|b| build_ready(dir, b).is_none()).map_or(0, |b| b.size() * BUILD_ROOM);
    if let Some(m) = model {
        bytes += m.files.iter().map(|a| left(&model_dir(dir, m).join(a.name()), a.size)).sum::<u64>();
    }
    if bytes == 0 { 0 } else { bytes / MB + SPARE_MB }
}

/// `--dir`, else the folder of the last setup, else the Wisply folder, else the fixed disk with the most room.
fn choose_dir(home: &Path, want: Option<&Path>, need: impl Fn(&Path) -> u64) -> Result<PathBuf, Fail> {
    let mut places: Vec<PathBuf> = Vec::new();
    match want {
        Some(dir) => places.push(dir.to_path_buf()),
        None => {
            places.extend(Record::read(home).map(|r| r.dir).filter(|d| !d.as_os_str().is_empty()));
            places.push(home.join("ember"));
            let mut disks: Vec<(u64, PathBuf)> =
                pc::disks().into_iter().filter_map(|root| Some((pc::free_disk_mb(&root)?, root))).collect();
            disks.sort_by_key(|d| std::cmp::Reverse(d.0));
            places.extend(disks.into_iter().map(|(_, root)| root.join("Wisply").join("ember")));
        }
    }
    let fits = |dir: &PathBuf| {
        let n = need(dir);
        n == 0 || pc::free_disk_mb(dir).is_some_and(|free| free >= n)
    };
    if let Some(dir) = places.iter().find(|d| fits(d)) {
        return Ok(dir.clone());
    }
    let first = places.first().map_or(0, |d| need(d));
    Err(Fail::hint(
        format!("no disk has the {} GB free that Ember needs", gb(first)),
        "wisply ember setup --dir <folder>",
    ))
}

fn show(p: &Plan, home: &Path) -> String {
    let server = match (&p.server, p.build) {
        (Some(exe), _) => format!("takes {}", exe.display()),
        (None, Some(b)) if build_ready(&p.dir, b).is_some() => {
            format!("llama.cpp {} {}, is there", catalog::LLAMA_TAG, b.gpu.label())
        }
        (None, Some(b)) => {
            format!("llama.cpp {} {}, loads {} GB", catalog::LLAMA_TAG, b.gpu.label(), gb(b.size() / MB))
        }
        (None, None) => String::new(),
    };
    let model = match (p.model, &p.file) {
        (Some(m), Some(f)) => format!("{}, takes {}", m.label, f.display()),
        (None, Some(f)) => format!("own model, takes {}", f.display()),
        (Some(m), None) => {
            let todo: u64 = m.files.iter().map(|a| left(&model_dir(&p.dir, m).join(a.name()), a.size)).sum();
            if todo == 0 {
                format!("{}, is there", m.label)
            } else {
                format!("{}, loads {} GB", m.label, gb(todo / MB))
            }
        }
        (None, None) => String::new(),
    };
    let free = pc::free_disk_mb(&p.dir).map_or(String::new(), |mb| format!(" ({} GB free)", gb(mb)));
    let auto =
        if config::on(&config::load(home), "auto") { "" } else { ", Wisply Auto on (Claude Code goes through Wisply)" };
    let tight =
        if p.model.is_some_and(|m| m.fits_mb() > p.pc.ram_mb) { " (tight: close big apps while it runs)" } else { "" };
    [
        "ember setup:".to_string(),
        format!("  PC: {}", p.pc.line()),
        format!("  server: {server}"),
        format!("  model: {model}"),
        format!("  starts with {} GB RAM free{tight}, context {} tokens", gb(p.ram_mb), p.ctx),
        format!("  folder: {}{free}", p.dir.display()),
        format!("  then: Ember on{auto}, \"Ember\" in /model, stand-in when the Claude limit is full"),
    ]
    .join("\n")
}

fn install(home: &Path, p: &Plan, say: &mut dyn FnMut(String)) -> Result<Record, String> {
    let pause = config::text(&config::load(home), "local_game") != "allow";
    let before = Record::read(home).map(|r| r.loaded).unwrap_or_default();
    let mut loaded = Vec::new();
    // A folder counts as loaded by setup when setup made it, now or the last time.
    let mut mine = |folder: PathBuf| {
        if !folder.exists() || before.contains(&folder) {
            loaded.push(folder);
        }
    };
    let server = match (&p.server, p.build) {
        (Some(exe), _) => exe.clone(),
        (None, Some(b)) => {
            mine(build_dir(&p.dir, b));
            load_build(&p.dir, b, pause, say)?
        }
        (None, None) => return Err("no llama.cpp build was picked".into()),
    };
    let model = match (&p.file, p.model) {
        (Some(file), _) => file.clone(),
        (None, Some(m)) => {
            mine(model_dir(&p.dir, m));
            for a in m.files {
                let want =
                    Want { url: m.url(a), dest: model_dir(&p.dir, m).join(a.name()), size: a.size, sha256: a.sha256 };
                fetch::get(&want, pause, say)?;
            }
            model_dir(&p.dir, m).join(m.files[0].name())
        }
        (None, None) => return Err("no model was picked".into()),
    };
    let rec = Record {
        pick: p.model.filter(|_| p.file.is_none()).map_or(String::new(), |m| m.id.to_string()),
        tag: p.build.map_or(String::new(), |_| catalog::LLAMA_TAG.to_string()),
        dir: p.dir.clone(),
        model,
        server,
        loaded,
    };
    rec.write(home)?;
    Ok(rec)
}

/// Loads the build's archives, unpacks them (the runtime files of CUDA next to `llama-server`) and drops the archives.
fn load_build(dir: &Path, b: &Build, pause: bool, say: &mut dyn FnMut(String)) -> Result<PathBuf, String> {
    if let Some(exe) = build_ready(dir, b) {
        return Ok(exe);
    }
    let dl = dir.join("dl");
    let mut archives = Vec::new();
    for a in b.assets {
        let dest = dl.join(a.name());
        fetch::get(&Want { url: b.url(a), dest: dest.clone(), size: a.size, sha256: a.sha256 }, pause, say)?;
        archives.push(dest);
    }
    let target = build_dir(dir, b);
    let _ = fs::remove_dir_all(&target);
    fs::create_dir_all(&target).map_err(|e| format!("cannot create {} ({e})", target.display()))?;
    unpack_into(&archives[0], &target)?;
    let exe = server_in(&target).ok_or_else(|| format!("{SERVER_EXE} is not in {}", b.assets[0].name()))?;
    let beside = exe.parent().unwrap_or(&target).to_path_buf();
    for archive in &archives[1..] {
        unpack_into(archive, &beside)?;
    }
    fs::write(target.join(READY), catalog::LLAMA_TAG)
        .map_err(|e| format!("cannot write {} ({e})", target.display()))?;
    for archive in &archives {
        let _ = fs::remove_file(archive);
        let _ = fs::remove_file(fetch::mark_of(archive));
    }
    let _ = fs::remove_dir(&dl);
    say(format!("llama.cpp {} is ready", catalog::LLAMA_TAG));
    Ok(exe)
}

fn unpack_into(archive: &Path, dest: &Path) -> Result<(), String> {
    let out = Command::new(crate::daemon::local::get::tar_exe())
        .arg("-xf")
        .arg(archive)
        .arg("-C")
        .arg(dest)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("cannot run tar ({e})"))?;
    if out.status.success() {
        return Ok(());
    }
    Err(format!(
        "tar failed on {}: {}",
        archive.display(),
        String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")
    ))
}

/// Points Ember at the files and turns it on: in `/model`, and as the stand-in when the Claude limit is full.
fn point(home: &Path, p: &Plan, rec: &Record) -> Result<String, Fail> {
    let cfg = config::load(home);
    let path = |p: &Path| p.display().to_string();
    let mut keys = vec![
        ("ember_server", path(&rec.server)),
        ("ember_model", path(&rec.model)),
        ("ember_ram_mb", p.ram_mb.to_string()),
        ("fallback_local_ctx", p.ctx.to_string()),
    ];
    if config::text(&cfg, "ember_args").trim().is_empty() {
        keys.push(("ember_args", catalog::ARGS.to_string()));
    }
    for (key, value) in keys {
        config::command(home, &[key.to_string(), value])?;
    }
    if !config::on(&cfg, "auto") {
        // Through the daemon: it runs the Weiche that Claude Code then talks to.
        daemon_config(home, "auto", "on")?;
    }
    config::command(home, &["ember".to_string(), "on".to_string()])?;
    let name = p.model.map_or("own model", |m| m.label);
    Ok(format!("ember: ready, {name} on {}; pick \"Ember\" in /model (restart Claude Code once)", p.pc.gpu.label()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("ember-setup-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn flags_are_read_and_unknown_ones_refused() {
        let args: Vec<String> =
            ["--yes", "--model", "qwen35-9b", "--gpu", "vulkan", "--no-test"].map(String::from).into();
        let o = opts(&args).unwrap();
        assert!(o.yes && o.no_test && o.gpu == Some(Gpu::Vulkan) && o.model.as_deref() == Some("qwen35-9b"));
        assert!(opts(&["--yess".to_string()]).is_err());
        assert!(opts(&["--model".to_string()]).is_err(), "a flag needs its value");
        assert!(opts(&["--model".to_string(), "--yes".to_string()]).is_err(), "a flag is no value");
        assert!(opts(&["--gpu".to_string(), "rtx".to_string()]).is_err());
    }

    #[test]
    fn the_server_is_found_in_the_unpacked_folder() {
        let dir = scratch("server");
        let deep = dir.join("build").join("bin");
        fs::create_dir_all(&deep).unwrap();
        fs::write(deep.join(SERVER_EXE), b"x").unwrap();
        assert_eq!(server_in(&dir), Some(deep.join(SERVER_EXE)));
        assert_eq!(server_in(&deep.join(SERVER_EXE)), Some(deep.join(SERVER_EXE)), "a file is taken as it is");
        assert_eq!(server_in(&dir.join("nothing")), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_is_loaded_already_needs_no_room() {
        let dir = scratch("room");
        let m = catalog::model("qwen35-4b").unwrap();
        let full = need_mb(&dir, None, Some(m));
        assert_eq!(full, m.size() / MB + SPARE_MB);
        let file = model_dir(&dir, m).join(m.files[0].name());
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(fetch::part_of(&file), vec![0u8; 3 * MB as usize]).unwrap();
        assert_eq!(need_mb(&dir, None, Some(m)), full - 3, "a loaded part counts");
        assert_eq!(need_mb(&dir, None, None), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_split_own_model_counts_all_parts() {
        let dir = scratch("split");
        for (i, len) in [(1, 300), (2, 200)] {
            fs::write(dir.join(format!("big-0000{i}-of-00002.gguf")), vec![0u8; len]).unwrap();
        }
        fs::write(dir.join("other.gguf"), vec![0u8; 999]).unwrap();
        assert_eq!(own_size(&dir.join("big-00001-of-00002.gguf")), 500);
        assert_eq!(own_size(&dir.join("other.gguf")), 999);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_build_counts_as_ready_only_with_its_mark_and_server() {
        let dir = scratch("ready");
        let b = &catalog::BUILDS[0];
        let at = build_dir(&dir, b);
        fs::create_dir_all(&at).unwrap();
        fs::write(at.join(SERVER_EXE), b"x").unwrap();
        assert_eq!(build_ready(&dir, b), None, "no mark: an unpack that broke off");
        fs::write(at.join(READY), "b1").unwrap();
        assert_eq!(build_ready(&dir, b), None, "an older build");
        fs::write(at.join(READY), catalog::LLAMA_TAG).unwrap();
        assert_eq!(build_ready(&dir, b), Some(at.join(SERVER_EXE)));
        let _ = fs::remove_dir_all(&dir);
    }
}
