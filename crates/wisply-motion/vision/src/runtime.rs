//! ONNX Runtime for the models tract cannot run fast enough: installed on
//! request into `<WISPLY_MOTION_HOME>/runtime`, every file checked against a
//! pinned size and SHA-256 each time before it is loaded.
//!
//! On Windows it comes with DirectML, which works on any DirectX 12 graphics
//! card. The two libraries are read straight out of Microsoft's NuGet
//! packages (HTTP ranges), 15 MB instead of 215 MB.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use anyhow::{Context, Result, anyhow, bail};
use ort::environment::Environment;

use crate::models::sha256_hex;

/// One file inside a zip package on a server.
struct Part {
    url: &'static str,
    file: &'static str,
    /// Where its deflated bytes start in the package, and how many.
    start: u64,
    packed: u64,
    size: usize,
    sha256: &'static str,
}

const ORT: &str = "https://api.nuget.org/v3-flatcontainer/microsoft.ml.onnxruntime.directml/1.24.4/microsoft.ml.onnxruntime.directml.1.24.4.nupkg";
const DML: &str =
    "https://api.nuget.org/v3-flatcontainer/microsoft.ai.directml/1.15.4/microsoft.ai.directml.1.15.4.nupkg";

const WINDOWS: &[Part] = &[
    Part {
        url: DML,
        file: "DirectML.dll",
        start: 142_873_434,
        packed: 9_332_741,
        size: 18_527_776,
        sha256: "9c9e6d822561c6c41b90e6994b3e8857cf1d66dbfb1e0c4c799c7c89b4e92da1",
    },
    Part {
        url: ORT,
        file: "onnxruntime.dll",
        start: 6_342_542,
        packed: 6_039_111,
        size: 17_328_152,
        sha256: "e7eedec6a6f26dc39dc948276a75ef6d2bee3fff944d874ceed0bbd3b97bff40",
    },
    Part {
        url: ORT,
        file: "onnxruntime.LICENSE.txt",
        start: 167_666,
        packed: 637,
        size: 1_094,
        sha256: "c250d6278f0b47a6439fb7592b08b58a55eb9f535aa49a1db63211c3f982b674",
    },
    Part {
        url: ORT,
        file: "onnxruntime.ThirdPartyNotices.txt",
        start: 12_394_929,
        packed: 31_400,
        size: 331_175,
        sha256: "fb0af774b4d7cffc5b9d046f2aaeade2f37df2f80abf8033c95dfffcc77a8866",
    },
    Part {
        url: DML,
        file: "DirectML.LICENSE.txt",
        start: 105_183_262,
        packed: 4_246,
        size: 10_439,
        sha256: "a05138e3a085ff60a44881eedfa58dccb03ecc1d7b1f6ae888418e8c2fec4b8d",
    },
    Part {
        url: DML,
        file: "DirectML.ThirdPartyNotices.txt",
        start: 51_634_847,
        packed: 1_703,
        size: 4_577,
        sha256: "2c95795c13ff48a58b6ed916f37901c23d964b5d9d601af422f17ad2172e7950",
    },
];

/// A release archive for Linux or macOS.
struct Archive {
    url: &'static str,
    sha256: &'static str,
    bytes: u64,
    /// The library inside it.
    lib: &'static str,
}

const LINUX: Archive = Archive {
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-linux-x64-1.31.1.tgz",
    sha256: "c849e36a1ef3e22d4ff217b9d1ce4a3cf5b9467b975610913ae959ad5b16bdc9",
    bytes: 11_413_655,
    lib: "onnxruntime-linux-x64-1.31.1/lib/libonnxruntime.so.1.31.1",
};
const MACOS: Archive = Archive {
    url: "https://github.com/microsoft/onnxruntime/releases/download/v1.31.1/onnxruntime-osx-arm64-1.31.1.tgz",
    sha256: "2e1344a1926ee50eb25b38153cb6992c3567515aef0e677a1a520a1798896d6f",
    bytes: 36_936_435,
    lib: "onnxruntime-osx-arm64-1.31.1/lib/libonnxruntime.1.31.1.dylib",
};

/// The archive for this system, when it is not Windows.
fn archive() -> Result<&'static Archive> {
    if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        Ok(&LINUX)
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        Ok(&MACOS)
    } else {
        bail!("there is no ONNX Runtime build for this system: use the people model (`setup cutout`), it needs none")
    }
}

/// What [`install`] did.
#[derive(Debug)]
pub struct Installed {
    pub folder: PathBuf,
    pub version: &'static str,
    pub licence: &'static str,
    pub downloaded: bool,
}

const ON_WINDOWS: bool = cfg!(all(windows, target_arch = "x86_64"));
const VERSION: &str = if ON_WINDOWS { "1.24.4-directml" } else { "1.31.1" };

fn dir() -> Result<PathBuf> {
    Ok(motion_media::fetch::home()
        .context("no home folder: set WISPLY_MOTION_HOME")?
        .join("runtime")
        .join(format!("onnxruntime-{VERSION}")))
}

/// Downloads the runtime unless a checked copy is there.
pub fn install(force: bool) -> Result<Installed> {
    let dir = dir()?;
    let mut downloaded = false;
    if ON_WINDOWS {
        for p in WINDOWS {
            let file = dir.join(p.file);
            if force || check(&file, p.size as u64, p.sha256).is_err() {
                fetch_part(p, &file)?;
                downloaded = true;
            }
        }
    } else {
        let a = archive()?;
        let tgz = dir.join("onnxruntime.tgz");
        if force || check(&tgz, a.bytes, a.sha256).is_err() || !dir.join(a.lib).is_file() {
            motion_media::fetch::download(a.url, &tgz, a.bytes + (1 << 20))?;
            if let Err(e) = check(&tgz, a.bytes, a.sha256) {
                let _ = std::fs::remove_file(&tgz);
                bail!("download of {} rejected and deleted: {e:#}", a.url);
            }
            let ok = std::process::Command::new("tar")
                .arg("-xzf")
                .arg(&tgz)
                .arg("-C")
                .arg(&dir)
                .status()
                .context("cannot run tar, which unpacking ONNX Runtime needs")?
                .success();
            if !ok || !dir.join(a.lib).is_file() {
                bail!("cannot unpack {}", tgz.display());
            }
            downloaded = true;
        }
    }
    Ok(Installed {
        folder: dir,
        version: VERSION,
        licence: if ON_WINDOWS { "ONNX Runtime: MIT; DirectML: Microsoft licence, for use on Windows" } else { "MIT" },
        downloaded,
    })
}

/// Fetches one packed file, unpacks and checks it, then moves it in place.
fn fetch_part(p: &Part, file: &Path) -> Result<()> {
    let packed = file.with_extension("packed");
    motion_media::fetch::download_part(p.url, &packed, p.start, p.packed)?;
    let raw = std::fs::read(&packed)?;
    let _ = std::fs::remove_file(&packed);
    let data = inflate(&raw, p.size).with_context(|| format!("{} from {}", p.file, p.url))?;
    if data.len() != p.size || sha256_hex(&data) != p.sha256 {
        bail!("download of {} from {} rejected: it does not match its pinned checksum", p.file, p.url);
    }
    std::fs::write(file, data).with_context(|| format!("cannot write {}", file.display()))
}

/// Unpacks a deflated zip member, never more than `size` + 1 bytes.
fn inflate(raw: &[u8], size: usize) -> Result<Vec<u8>> {
    use std::io::Read;
    let mut out = Vec::with_capacity(size);
    flate2::read::DeflateDecoder::new(raw).take(size as u64 + 1).read_to_end(&mut out).context("cannot unpack")?;
    Ok(out)
}

fn check(file: &Path, bytes: u64, sha256: &str) -> Result<()> {
    let data = std::fs::read(file).with_context(|| format!("{} is not installed", file.display()))?;
    if data.len() as u64 != bytes || sha256_hex(&data) != sha256 {
        bail!("{} is damaged or replaced", file.display());
    }
    Ok(())
}

/// The checked library, or an error that names the setup command.
fn library() -> Result<PathBuf> {
    let dir = dir()?;
    let lib = if ON_WINDOWS {
        for p in WINDOWS.iter().filter(|p| p.file.ends_with(".dll")) {
            check(&dir.join(p.file), p.size as u64, p.sha256)?;
        }
        dir.join("onnxruntime.dll")
    } else {
        let a = archive()?;
        check(&dir.join("onnxruntime.tgz"), a.bytes, a.sha256)?;
        dir.join(a.lib)
    };
    if !lib.is_file() {
        bail!("{} is not installed", lib.display());
    }
    Ok(lib)
}

/// True when the runtime is there and unchanged.
pub fn is_installed() -> bool {
    library().is_ok()
}

/// Loads ONNX Runtime once per process.
pub fn environment() -> Result<Environment> {
    static DONE: OnceLock<Result<Environment, String>> = OnceLock::new();
    DONE.get_or_init(|| load().map_err(|e| format!("{e:#}"))).clone().map_err(|e| anyhow!("{e}"))
}

fn load() -> Result<Environment> {
    let lib = library().context("run `wisply motion setup objects` (240 MB once)")?;
    if ON_WINDOWS {
        // Windows has its own, older DirectML.dll; loading ours first by its
        // full path makes ONNX Runtime use it.
        ort::util::preload_dylib(lib.with_file_name("DirectML.dll"))
            .map_err(|e| anyhow!("cannot load DirectML.dll: {e}"))?;
    }
    let env = ort::init_from(&lib)
        .map_err(|e| anyhow!("cannot load {}: {e}", lib.display()))?
        .with_name("wisply-motion")
        .build()
        .map_err(|e| anyhow!("cannot start ONNX Runtime: {e}"))?;
    // Its errors come back as results; it need not print them as well.
    env.set_log_level(ort::logging::LogLevel::Fatal);
    Ok(env)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_are_pinned_and_inflate_is_bounded() {
        for p in WINDOWS {
            assert!(p.url.starts_with("https://api.nuget.org/"), "{}", p.file);
            assert_eq!(p.sha256.len(), 64, "{}", p.file);
            assert!(p.packed > 0 && p.packed < p.size as u64, "{}", p.file);
        }
        use std::io::Write;
        let mut z = flate2::write::DeflateEncoder::new(Vec::new(), Default::default());
        z.write_all(&[7u8; 5000]).unwrap();
        let raw = z.finish().unwrap();
        assert_eq!(inflate(&raw, 5000).unwrap(), vec![7u8; 5000]);
        // A bigger member than promised stops right after the limit.
        assert_eq!(inflate(&raw, 100).unwrap().len(), 101);
    }
}
