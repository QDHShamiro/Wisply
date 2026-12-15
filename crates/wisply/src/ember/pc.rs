//! What this PC has for a local model: RAM, the graphics card and its memory, and free disk space.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::daemon::local::sys;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gpu {
    Cuda,
    Vulkan,
    Metal,
    Cpu,
}

impl Gpu {
    pub fn parse(word: &str) -> Option<Gpu> {
        match word.to_ascii_lowercase().as_str() {
            "cuda" | "nvidia" => Some(Gpu::Cuda),
            "vulkan" | "amd" | "intel" => Some(Gpu::Vulkan),
            "metal" => Some(Gpu::Metal),
            "cpu" | "none" => Some(Gpu::Cpu),
            _ => None,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Gpu::Cuda => "CUDA",
            Gpu::Vulkan => "Vulkan",
            Gpu::Metal => "Metal",
            Gpu::Cpu => "CPU only",
        }
    }
}

/// Graphics memory below this is shared memory of a chip in the processor: the CPU build is faster there.
const MIN_VRAM_MB: u64 = 3_000;

#[derive(Clone, Debug)]
pub struct Pc {
    pub os: &'static str,
    pub arch: &'static str,
    pub ram_mb: u64,
    pub gpu: Gpu,
    pub gpu_name: String,
    pub vram_mb: u64,
}

impl Pc {
    pub fn line(&self) -> String {
        let card = if self.gpu_name.is_empty() {
            "no graphics card in use".to_string()
        } else if self.vram_mb > 0 {
            format!("{} ({} GB)", self.gpu_name, gb(self.vram_mb))
        } else {
            self.gpu_name.clone()
        };
        format!("{} GB RAM, {card}, llama.cpp {}", gb(self.ram_mb), self.gpu.label())
    }
}

pub fn gb(mb: u64) -> String {
    let tenths = (mb * 10 + 512) / 1024;
    if tenths.is_multiple_of(10) { format!("{}", tenths / 10) } else { format!("{}.{}", tenths / 10, tenths % 10) }
}

pub fn detect() -> Pc {
    let os = match std::env::consts::OS {
        "windows" => "windows",
        "macos" => "macos",
        "linux" => "linux",
        _ => "other",
    };
    let arch = std::env::consts::ARCH;
    let (gpu, gpu_name, vram_mb) = if os == "macos" {
        let apple = arch == "aarch64";
        (
            if apple { Gpu::Metal } else { Gpu::Cpu },
            if apple { "Apple GPU (shared RAM)".into() } else { String::new() },
            0,
        )
    } else if let Some((name, vram)) = nvidia() {
        (Gpu::Cuda, name, vram)
    } else {
        match other_gpu() {
            Some((name, vram)) if vram >= MIN_VRAM_MB => (Gpu::Vulkan, name, vram),
            _ => (Gpu::Cpu, String::new(), 0),
        }
    };
    Pc { os, arch, ram_mb: sys::total_mb(), gpu, gpu_name, vram_mb }
}

fn output(exe: &str, args: &[&str]) -> Option<String> {
    let mut cmd = Command::new(exe);
    cmd.args(args).stdin(Stdio::null()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    let out = cmd.output().ok().filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The NVIDIA card with the most memory, from `nvidia-smi` (it comes with the driver).
fn nvidia() -> Option<(String, u64)> {
    let text = output("nvidia-smi", &["--query-gpu=name,memory.total", "--format=csv,noheader,nounits"])?;
    parse_nvidia(&text)
}

pub fn parse_nvidia(text: &str) -> Option<(String, u64)> {
    text.lines()
        .filter_map(|line| {
            let (name, mem) = line.rsplit_once(',')?;
            Some((name.trim().to_string(), mem.trim().parse::<u64>().ok()?))
        })
        .max_by_key(|(_, mem)| *mem)
}

#[cfg(windows)]
fn other_gpu() -> Option<(String, u64)> {
    const DISPLAY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    parse_reg(&output("reg", &["query", DISPLAY, "/s"])?)
}

/// Reads `reg query /s` of the display adapters: `DriverDesc` and `HardwareInformation.qwMemorySize` per adapter.
pub fn parse_reg(text: &str) -> Option<(String, u64)> {
    let mut found: Vec<(String, u64)> = Vec::new();
    let (mut name, mut mem) = (String::new(), 0u64);
    for line in text.lines() {
        if line.starts_with("HKEY_") {
            if mem > 0 {
                found.push((std::mem::take(&mut name), mem));
            }
            (name, mem) = (String::new(), 0);
            continue;
        }
        let parts: Vec<&str> = line.split_whitespace().collect();
        match parts.as_slice() {
            ["DriverDesc", "REG_SZ", rest @ ..] => name = rest.join(" "),
            ["HardwareInformation.qwMemorySize", "REG_QWORD", value] => {
                mem = u64::from_str_radix(value.trim_start_matches("0x"), 16).unwrap_or(0) >> 20;
            }
            _ => {}
        }
    }
    if mem > 0 {
        found.push((name, mem));
    }
    found.into_iter().max_by_key(|(_, mem)| *mem)
}

#[cfg(target_os = "linux")]
fn other_gpu() -> Option<(String, u64)> {
    let cards = std::fs::read_dir("/sys/class/drm").ok()?;
    cards
        .flatten()
        .filter_map(|card| {
            let bytes = std::fs::read_to_string(card.path().join("device/mem_info_vram_total")).ok()?;
            Some(("AMD graphics card".to_string(), bytes.trim().parse::<u64>().ok()? >> 20))
        })
        .max_by_key(|(_, mem)| *mem)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn other_gpu() -> Option<(String, u64)> {
    None
}

/// Free space in MB on the disk that holds `dir` (or its nearest existing parent).
pub fn free_disk_mb(dir: &Path) -> Option<u64> {
    let mut at = dir;
    while !at.exists() {
        at = at.parent()?;
    }
    disk::free_mb(at)
}

/// Fixed disks to put the model on, for when the home disk is too full.
pub fn disks() -> Vec<PathBuf> {
    disk::roots()
}

#[cfg(windows)]
mod disk {
    use std::os::windows::ffi::OsStrExt;
    use std::path::{Path, PathBuf};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetDiskFreeSpaceExW(dir: *const u16, free: *mut u64, total: *mut u64, all_free: *mut u64) -> i32;
        fn GetLogicalDrives() -> u32;
        fn GetDriveTypeW(root: *const u16) -> u32;
    }

    const FIXED: u32 = 3;

    fn wide(path: &Path) -> Vec<u16> {
        path.as_os_str().encode_wide().chain(std::iter::once(0)).collect()
    }

    pub fn free_mb(dir: &Path) -> Option<u64> {
        let (mut free, mut total, mut all) = (0u64, 0u64, 0u64);
        let ok = unsafe { GetDiskFreeSpaceExW(wide(dir).as_ptr(), &raw mut free, &raw mut total, &raw mut all) };
        (ok != 0).then_some(free >> 20)
    }

    pub fn roots() -> Vec<PathBuf> {
        let mask = unsafe { GetLogicalDrives() };
        (0..26u8)
            .filter(|i| mask & (1 << i) != 0)
            .map(|i| PathBuf::from(format!("{}:\\", char::from(b'A' + i))))
            .filter(|root| unsafe { GetDriveTypeW(wide(root).as_ptr()) } == FIXED)
            .collect()
    }
}

#[cfg(not(windows))]
mod disk {
    use std::path::{Path, PathBuf};

    pub fn free_mb(dir: &Path) -> Option<u64> {
        let text = super::output("df", &["-Pk", &dir.to_string_lossy()])?;
        let kb: u64 = text.lines().nth(1)?.split_whitespace().nth(3)?.parse().ok()?;
        Some(kb >> 10)
    }

    pub fn roots() -> Vec<PathBuf> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_biggest_nvidia_card_is_taken() {
        let text = "NVIDIA GeForce GTX 1060 6GB, 6144\nNVIDIA GeForce RTX 3090, 24576\n";
        assert_eq!(parse_nvidia(text), Some(("NVIDIA GeForce RTX 3090".into(), 24_576)));
        assert_eq!(parse_nvidia(""), None);
    }

    #[test]
    fn the_registry_gives_name_and_memory_of_the_card() {
        let text = "\nHKEY_LOCAL_MACHINE\\SYSTEM\\X\\0000\n    DriverDesc    REG_SZ    Intel(R) UHD Graphics 630\n    HardwareInformation.qwMemorySize    REG_QWORD    0x40000000\n\nHKEY_LOCAL_MACHINE\\SYSTEM\\X\\0001\n    DriverDesc    REG_SZ    AMD Radeon RX 7800 XT\n    HardwareInformation.qwMemorySize    REG_QWORD    0x400000000\n";
        assert_eq!(parse_reg(text), Some(("AMD Radeon RX 7800 XT".into(), 16_384)));
    }

    #[test]
    fn sizes_read_as_gigabytes() {
        assert_eq!(gb(32_768), "32");
        assert_eq!(gb(6_144), "6");
        assert_eq!(gb(16_909), "16.5");
    }
}
