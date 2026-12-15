//! What `wisply ember setup` may download: one llama.cpp build per kind of PC and the models by size, each pinned to
//! a release or a commit and checked by sha256. The RAM of the PC decides which model fits; a graphics card makes it
//! faster, `--fit` of llama.cpp spreads the model over graphics memory and RAM by itself.

use super::pc::{Gpu, Pc};

pub const LLAMA_TAG: &str = "b13171";
const LLAMA: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b13171";
/// RAM a model needs on top of its file to start: context, buffers and the server itself.
pub const WORK_MB: u64 = 3_000;
/// RAM left for Windows and the apps that are open while the model runs.
pub const OTHERS_MB: u64 = 4_000;
const MB: u64 = 1 << 20;

pub struct Asset {
    /// The file name in a release, or the path inside a Hugging Face repo.
    pub path: &'static str,
    pub size: u64,
    pub sha256: &'static str,
}

impl Asset {
    pub fn name(&self) -> &'static str {
        self.path.rsplit('/').next().unwrap_or(self.path)
    }
}

const fn asset(path: &'static str, size: u64, sha256: &'static str) -> Asset {
    Asset { path, size, sha256 }
}

pub struct Build {
    pub os: &'static str,
    pub gpu: Gpu,
    pub assets: &'static [Asset],
}

impl Build {
    pub fn url(&self, a: &Asset) -> String {
        format!("{LLAMA}/{}", a.path)
    }

    pub fn size(&self) -> u64 {
        self.assets.iter().map(|a| a.size).sum()
    }
}

/// CUDA 12 still runs on older NVIDIA cards (CUDA 13 dropped them), Vulkan on AMD and Intel cards.
pub const BUILDS: &[Build] = &[
    Build {
        os: "windows",
        gpu: Gpu::Cuda,
        assets: &[
            asset(
                "llama-b13171-bin-win-cuda-12.4-x64.zip",
                377_856_069,
                "eeb76673d161f9711eccc069628d922ed2e21447f9204908a8b51c48bf07207b",
            ),
            asset(
                "cudart-llama-bin-win-cuda-12.4-x64.zip",
                391_443_627,
                "8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6",
            ),
        ],
    },
    Build {
        os: "windows",
        gpu: Gpu::Vulkan,
        assets: &[asset(
            "llama-b13171-bin-win-vulkan-x64.zip",
            39_010_051,
            "71436f810fce3195ce5f90603184cc14da31f5401c60d1624ef8c723ff74a0cd",
        )],
    },
    Build {
        os: "windows",
        gpu: Gpu::Cpu,
        assets: &[asset(
            "llama-b13171-bin-win-cpu-x64.zip",
            25_741_203,
            "5d91f747a77f5418ba825ec7f6b7a51c31fdbada720a51ad6ba3c3982525fbef",
        )],
    },
    Build {
        os: "macos",
        gpu: Gpu::Metal,
        assets: &[asset(
            "llama-b13171-bin-macos-arm64.tar.gz",
            17_281_988,
            "2aabc6be47f7287c30c734c6af2118a765b8e1db17bde84af3a34c134561d84b",
        )],
    },
    Build {
        os: "linux",
        gpu: Gpu::Cuda,
        assets: &[
            asset(
                "llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz",
                231_041_958,
                "cf3216ad10c759152cefae78fd99ed06c3463a0fbe0ca90d03acf237cf666742",
            ),
            asset(
                "cudart-llama-b13171-bin-ubuntu-cuda-12.8-x64.tar.gz",
                594_373_580,
                "ae71fc04fd352174d58f64280ffec8fef0b082e78abab54cf32b711581878699",
            ),
        ],
    },
    Build {
        os: "linux",
        gpu: Gpu::Vulkan,
        assets: &[asset(
            "llama-b13171-bin-ubuntu-vulkan-x64.tar.gz",
            36_947_787,
            "40233e459624654c2d05cc4e43df51c3072be4ac255e3d83e69380fe1a2708b0",
        )],
    },
    Build {
        os: "linux",
        gpu: Gpu::Cpu,
        assets: &[asset(
            "llama-b13171-bin-ubuntu-x64.tar.gz",
            23_947_989,
            "9dfd06783e12d2d03db426fa77497f380acea847b8b3ce1c24b9d6b11b401e9b",
        )],
    },
];

/// The build for this PC: macOS only on Apple chips, Windows and Linux only on x64.
pub fn build_for(pc: &Pc) -> Option<&'static Build> {
    let arch_ok = if pc.os == "macos" { pc.arch == "aarch64" } else { pc.arch == "x86_64" };
    arch_ok.then(|| BUILDS.iter().find(|b| b.os == pc.os && b.gpu == pc.gpu)).flatten()
}

pub struct Model {
    pub id: &'static str,
    pub label: &'static str,
    repo: &'static str,
    commit: &'static str,
    pub files: &'static [Asset],
    /// Context in tokens; Claude Code alone needs about 20k of it.
    pub ctx: u64,
}

impl Model {
    pub fn url(&self, a: &Asset) -> String {
        format!("https://huggingface.co/{}/resolve/{}/{}", self.repo, self.commit, a.path)
    }

    pub fn size(&self) -> u64 {
        self.files.iter().map(|a| a.size).sum()
    }

    /// Free RAM it needs to start.
    pub fn ram_mb(&self) -> u64 {
        start_mb(self.size())
    }

    /// RAM a PC needs in all so the model runs next to the usual apps.
    pub fn fits_mb(&self) -> u64 {
        self.ram_mb() + OTHERS_MB
    }
}

/// Free RAM a model file of `bytes` needs to start, rounded up to whole GB steps of 1000 MB.
pub fn start_mb(bytes: u64) -> u64 {
    (bytes / MB + WORK_MB).div_ceil(1_000) * 1_000
}

/// Best first: the first one that fits the RAM is the pick.
pub const MODELS: &[Model] = &[
    Model {
        id: "qwen4-35b",
        label: "Qwen4 35B-A3B",
        repo: "unsloth/Qwen4-35B-A3B-GGUF",
        commit: "3260a77d6f04ad2a5b227b1915b6a1d148140fad",
        files: &[
            asset(
                "UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf",
                20_516_282_464,
                "9ac1d6d207656af457571f7acd06896f0af1a71c40cd14ea1c99d2c1d2bd1832",
            ),
            asset(
                "UD-IQ4_XS/Qwen4-35B-A3B-UD-IQ4_XS-00002-of-00002.gguf",
                11_520_258_240,
                "419b93856e79a6f2338160d98d3b6b75042c57786af92c3010405b7b808dc4b4",
            ),
        ],
        ctx: 65_536,
    },
    Model {
        id: "qwen36-35b",
        label: "Qwen3.6 35B-A3B",
        repo: "unsloth/Qwen3.6-35B-A3B-GGUF",
        commit: "a483e9e6cbd595906af30beda3187c2663a1118c",
        files: &[asset(
            "Qwen3.6-35B-A3B-UD-IQ4_XS.gguf",
            17_730_509_792,
            "649d7508507b84638732c4f52c24c8b15843c6dca2f3ff793ae07c14a67ebbb3",
        )],
        ctx: 65_536,
    },
    Model {
        id: "gemma4-26b",
        label: "Gemma 4 26B-A4B",
        repo: "unsloth/gemma-4-26B-A4B-it-GGUF",
        commit: "c099eb48e663fd284577b04978a94ffccb261841",
        files: &[asset(
            "gemma-4-26B-A4B-it-UD-IQ4_XS.gguf",
            13_597_177_568,
            "babd1e389d386352f71600765d37390f7dc993fbfad6725caccf996ffe34aecf",
        )],
        ctx: 65_536,
    },
    Model {
        id: "qwen35-9b",
        label: "Qwen3.5 9B",
        repo: "unsloth/Qwen3.5-9B-GGUF",
        commit: "3885219b6810b007914f3a7950a8d1b469d598a5",
        files: &[asset(
            "Qwen3.5-9B-UD-Q4_K_XL.gguf",
            5_966_095_584,
            "6f5d30666c2d8ae16a306e616d95341dcf3cc46810df84d7e6f5a7d1e4c1b293",
        )],
        ctx: 65_536,
    },
    Model {
        id: "qwen35-4b",
        label: "Qwen3.5 4B",
        repo: "unsloth/Qwen3.5-4B-GGUF",
        commit: "e87f176479d0855a907a41277aca2f8ee7a09523",
        files: &[asset(
            "Qwen3.5-4B-UD-Q4_K_XL.gguf",
            2_912_109_728,
            "b252c5610a42ca82d20fe2a12813e9d069eed89292907e26c783eeb0bc961bc7",
        )],
        ctx: 32_768,
    },
];

pub fn model(id: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.id == id)
}

/// The best model whose RAM need fits this PC.
pub fn pick(ram_mb: u64) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.fits_mb() <= ram_mb)
}

/// The catalog model a GGUF file belongs to, by its file name (the first part of a split model).
pub fn by_file(name: &str) -> Option<&'static Model> {
    MODELS.iter().find(|m| m.files.first().is_some_and(|f| f.name().eq_ignore_ascii_case(name)))
}

/// Server options for every model: one request at a time (Claude Code sends one), and reuse of the cached
/// prompt when only a part of it changed.
pub const ARGS: &str = "-np 1 --cache-reuse 256";

#[cfg(test)]
mod tests {
    use super::*;

    fn pc(os: &'static str, arch: &'static str, gpu: Gpu) -> Pc {
        Pc { os, arch, ram_mb: 32_768, gpu, gpu_name: String::new(), vram_mb: 0 }
    }

    #[test]
    fn every_download_is_pinned_with_a_full_hash_and_a_fixed_version() {
        let hex = |s: &str| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit());
        for b in BUILDS {
            for a in b.assets {
                assert!(hex(a.sha256) && a.size > 0, "{}", a.path);
                assert!(b.url(a).contains("/download/b13171/"), "{}", a.path);
            }
        }
        for m in MODELS {
            assert_eq!(m.commit.len(), 40, "{} must point to a commit", m.id);
            for a in m.files {
                assert!(hex(a.sha256) && a.size > 0 && a.path.ends_with(".gguf"), "{}", a.path);
                assert!(!m.url(a).contains("/main/"), "{}", a.path);
            }
        }
    }

    #[test]
    fn the_ram_decides_the_model() {
        assert_eq!(pick(32_768).map(|m| m.id), Some("qwen36-35b"), "a 32 GB PC gets the 35B model");
        assert_eq!(pick(65_536).map(|m| m.id), Some("qwen4-35b"));
        assert_eq!(pick(16_384).map(|m| m.id), Some("qwen35-9b"));
        assert_eq!(pick(10_000).map(|m| m.id), Some("qwen35-4b"));
        assert!(pick(8_192).is_none(), "8 GB is too little for any of them");
        assert_eq!(model("qwen36-35b").map(Model::ram_mb), Some(20_000), "the 20 GB start rule of the first PC");
    }

    #[test]
    fn the_build_follows_the_system_and_the_graphics_card() {
        let name = |p: &Pc| build_for(p).map(|b| b.assets[0].path);
        assert_eq!(name(&pc("windows", "x86_64", Gpu::Cuda)), Some("llama-b13171-bin-win-cuda-12.4-x64.zip"));
        assert_eq!(name(&pc("windows", "x86_64", Gpu::Vulkan)), Some("llama-b13171-bin-win-vulkan-x64.zip"));
        assert_eq!(name(&pc("linux", "x86_64", Gpu::Cpu)), Some("llama-b13171-bin-ubuntu-x64.tar.gz"));
        assert_eq!(name(&pc("macos", "aarch64", Gpu::Metal)), Some("llama-b13171-bin-macos-arm64.tar.gz"));
        assert!(name(&pc("macos", "x86_64", Gpu::Cpu)).is_none());
        assert!(name(&pc("windows", "aarch64", Gpu::Cpu)).is_none());
    }

    #[test]
    fn split_models_are_known_by_their_first_part() {
        assert_eq!(by_file("Qwen4-35B-A3B-UD-IQ4_XS-00001-of-00002.gguf").map(|m| m.id), Some("qwen4-35b"));
        assert_eq!(by_file("qwen3.6-35b-a3b-ud-iq4_xs.gguf").map(|m| m.id), Some("qwen36-35b"));
        assert!(by_file("other.gguf").is_none());
    }
}
