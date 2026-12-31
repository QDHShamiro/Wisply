use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use sha2::{Digest, Sha256};

use super::Kind;
use super::state;

const LLAMA: &str = "https://github.com/ggml-org/llama.cpp/releases/download/b12676";
const WHISPER: &str = "https://github.com/ggml-org/whisper.cpp/releases/download/b5907";
const QWEN: &str = "https://huggingface.co/unsloth/Qwen3.5-0.8B-GGUF/resolve/6ab461498e2023f6e3c1baea90a8f0fe38ab64d0";
const EMBED: &str =
    "https://huggingface.co/hotchpotch/bekko-embedding-v1-a25m-GGUF/resolve/e66a79ccc629ecce20a9c54c55bf3d5a8d7a4b13";
const RERANK: &str =
    "https://huggingface.co/mradermacher/Qwen3-Reranker-0.6B-GGUF/resolve/6727da811d2cc45b078b744bffaaab122a0691da";
/// The model for the names of buttons and links, trained for Wisply on top of the one for the notes.
const WORDS: &str = "https://github.com/QDHShamiro/Wisply/releases/download/words-1";
const SMALL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/5359861c739e955e79d9a303bcbc70fb988958b1";
/// Limit for one request's whole body, not for a pause in it: a slow line hits it on a big model, and the download
/// then goes on where it broke off.
const RECV_TIMEOUT_S: u64 = 90;
/// Tries in a row that bring no new byte before a download gives up.
const STALLS: u64 = 3;
const STEP_PERCENT: u64 = 20;
const CHUNK: usize = 1 << 16;
const MB: u64 = 1 << 20;
/// The answer of a download that was told to stop; its part stays and the next one goes on from there.
pub const HELD: &str = "stopped, goes on later";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Form {
    Archive,
    File,
}

#[derive(Clone, Debug)]
pub struct Item {
    pub part: Kind,
    pub form: Form,
    pub name: String,
    pub url: String,
    pub sha256: &'static str,
    pub size: u64,
    pub dest: &'static str,
}

fn item(part: Kind, form: Form, name: &str, url: String, sha256: &'static str, size: u64, dest: &'static str) -> Item {
    Item { part, form, name: name.to_string(), url, sha256, size, dest }
}

fn llama_archive() -> Option<Item> {
    let (file, sha256, size) = if cfg!(windows) {
        (
            "llama-b12676-bin-win-cpu-x64.zip",
            "fdf78a3924fe92ccfb24af58544a6dccbc1feeb0587e77fca9ec3bef6737086c",
            25_216_675,
        )
    } else if cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        (
            "llama-b12676-bin-macos-arm64.tar.gz",
            "a222d1ba06a3f0215fa7d22f372af6ba74c5b4cfca5f6b2aa6974c7b63017b59",
            16_820_228,
        )
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        (
            "llama-b12676-bin-ubuntu-x64.tar.gz",
            "c65369a8574d096d90c593fef0e77a1ba2abfdfa7e7e9426bbf8939781ef8a07",
            23_378_348,
        )
    } else {
        return None;
    };
    Some(item(Kind::Llm, Form::Archive, "llama.cpp b12676", format!("{LLAMA}/{file}"), sha256, size, "bin/llama"))
}

/// The Vulkan build of the same llama.cpp release runs the re-sorting model on the graphics card. It is optional:
/// without it, or when it fails to start, the CPU build runs. The search model stays on the processor: a question takes
/// 26 ms there and 15 on a GTX 1060, and the card costs 150 MB of RAM more and room a game wants.
pub fn gpu_archive() -> Option<Item> {
    if !cfg!(windows) || !vulkan_loader() {
        return None;
    }
    Some(item(
        Kind::Rerank,
        Form::Archive,
        "llama.cpp b12676 Vulkan",
        format!("{LLAMA}/llama-b12676-bin-win-vulkan-x64.zip"),
        "4a0732dd3b68ea1d7346fde885253a315c0c5eb7279da897d936892e0f709108",
        39_065_358,
        "bin/llama-gpu",
    ))
}

/// A graphics driver with Vulkan puts its loader into System32.
fn vulkan_loader() -> bool {
    std::env::var_os("SystemRoot").is_some_and(|r| Path::new(&r).join("System32").join("vulkan-1.dll").is_file())
}

/// The server of the graphics card build, when it is there in full (its pin matches).
pub fn gpu_exe(home: &Path) -> Option<PathBuf> {
    gpu_archive().and_then(|it| pinned_exe(&state::dir(home).join(it.dest), it.sha256))
}

const VOSK: &str = "https://github.com/alphacep/vosk-api/releases/download/v0.3.45/vosk-win64-0.3.45.zip";
const VOSK_MODELS: &str = "https://alphacephei.com/vosk/models";

fn talk(lang: &str) -> Option<[Item; 2]> {
    if !cfg!(all(windows, target_arch = "x86_64")) {
        return None;
    }
    let (file, sha256, size, dest) = if lang == "de" {
        (
            "vosk-model-small-de-0.15.zip",
            "b7e53c90b1f0a38456f4cd62b366ecd58803cd97cd42b06438e2c131713d5e43",
            46_499_967,
            "models/talk-de",
        )
    } else {
        (
            "vosk-model-small-en-us-0.15.zip",
            "30f26242c4eb449f948e42cb302dd7a686cb29a3423a8367f99ff41780942498",
            41_205_931,
            "models/talk-en",
        )
    };
    let lib = "f1dcc9cca460630f81ea8f71794f69c80bed6556d2a4e6237b5785e1d2dff34b";
    Some([
        item(Kind::Asr, Form::Archive, "Vosk 0.3.45", VOSK.to_string(), lib, 14_882_445, "bin/vosk"),
        item(Kind::Asr, Form::Archive, file, format!("{VOSK_MODELS}/{file}"), sha256, size, dest),
    ])
}

pub fn talk_files(home: &Path, lang: &str) -> Option<(PathBuf, PathBuf)> {
    let [lib, model] = talk(lang)?;
    if !have(home, &lib) || !have(home, &model) {
        return None;
    }
    let root = state::dir(home);
    let dll = find(&root.join(lib.dest), "libvosk.dll", 2)?;
    let dir = fs::read_dir(root.join(model.dest)).ok()?.flatten().map(|e| e.path()).find(|p| p.is_dir())?;
    Some((dll, dir))
}

pub fn get_talk(home: &Path, lang: &str, say: &mut dyn FnMut(String)) -> Result<(), String> {
    let items = talk(lang).ok_or("spoken orders on this PC need Windows on x64")?;
    let _alone = super::fill::lock(home)?;
    load(home, &items, say, &|| true)
}

/// Bytes still to load for the words that show while the user talks.
#[cfg(windows)]
pub fn talk_missing(home: &Path, lang: &str) -> u64 {
    talk(lang).map_or(0, |all| all.iter().filter(|i| !have(home, i)).map(|i| i.size).sum())
}

/// Bytes of the downloads that are not finished yet.
#[cfg(windows)]
pub fn loaded(home: &Path) -> u64 {
    let Ok(all) = fs::read_dir(state::dir(home).join("dl")) else { return 0 };
    // Windows lists the old size of a file that is still written, so each one is asked itself.
    all.flatten().filter_map(|e| fs::metadata(e.path()).ok()).filter(fs::Metadata::is_file).map(|m| m.len()).sum()
}

fn pinned_exe(root: &Path, sha: &str) -> Option<PathBuf> {
    if pinned(root, sha) { find(root, server_name(Kind::Embed), 2) } else { None }
}

fn whisper_archive() -> Option<Item> {
    let (file, sha256, size) = if cfg!(windows) {
        ("whisper-bin-x64.zip", "ecca07b277d943e9b9f4712856a144b857271a6b333104e511e1988e80db582b", 9_168_428)
    } else if cfg!(all(target_os = "linux", target_arch = "x86_64")) {
        (
            "whisper-bin-ubuntu-x64.tar.gz",
            "a6199027fe5b4239c84171d2bca4c0ff44ec86a515494d5a39b237b212d429bd",
            10_413_708,
        )
    } else {
        return None;
    };
    Some(item(Kind::Asr, Form::Archive, "whisper.cpp b5907", format!("{WHISPER}/{file}"), sha256, size, "bin/whisper"))
}

pub fn table() -> Vec<Item> {
    let qwen = item(
        Kind::Llm,
        Form::File,
        "Qwen3.5-0.8B Q4_K_M",
        format!("{QWEN}/{}", model_file(Kind::Llm)),
        "bd258782e35f7f458f8aced1adc053e6e92e89bc735ba3be89d38a06121dc517",
        532_517_120,
        "models",
    );
    let small = item(
        Kind::Asr,
        Form::File,
        "whisper small q5_1",
        format!("{SMALL}/{}", model_file(Kind::Asr)),
        "ae85e4a935d7a567bd102fe55afc16bb595bdb618e11b2fc7591bc08120411bb",
        190_085_487,
        "models",
    );
    let embed = item(
        Kind::Embed,
        Form::File,
        "bekko-embedding-v1-a25m Q8_0",
        format!("{EMBED}/{}", model_file(Kind::Embed)),
        "f905325002c0ac60729f0abefaf5ea515a8e233f74fe07445ec2a613b5694795",
        137_000_384,
        "models",
    );
    let names = item(
        Kind::Names,
        Form::File,
        "Wisply words 1 Q8_0",
        format!("{WORDS}/{}", model_file(Kind::Names)),
        "5963bfb8b9a26b5ee570f57781d5c23638e10f20316d8c83816c5500bf875e29",
        137_000_384,
        "models",
    );
    let rerank = item(
        Kind::Rerank,
        Form::File,
        "Qwen3-Reranker-0.6B Q8_0",
        format!("{RERANK}/{}", model_file(Kind::Rerank)),
        "c525a7449243f690a7062e6377d6cf5adbb289354bd4316312367cd20e187ab7",
        639_150_752,
        "models",
    );
    [llama_archive(), Some(qwen), whisper_archive(), Some(small), Some(embed), Some(names), Some(rerank)]
        .into_iter()
        .flatten()
        .collect()
}

pub fn model_file(kind: Kind) -> &'static str {
    match kind {
        Kind::Llm => "Qwen3.5-0.8B-Q4_K_M.gguf",
        Kind::Asr => "ggml-small-q5_1.bin",
        Kind::Embed => wisply_memory::OWN_READER,
        Kind::Rerank => "Qwen3-Reranker-0.6B.Q8_0.gguf",
        Kind::Names => "wisply-words-1-Q8_0.gguf",
    }
}

pub fn server_name(kind: Kind) -> &'static str {
    match (kind, cfg!(windows)) {
        (Kind::Llm | Kind::Embed | Kind::Rerank | Kind::Names, true) => "llama-server.exe",
        (Kind::Llm | Kind::Embed | Kind::Rerank | Kind::Names, false) => "llama-server",
        (Kind::Asr, true) => "whisper-server.exe",
        (Kind::Asr, false) => "whisper-server",
    }
}

pub fn bin_dir(home: &Path, kind: Kind) -> PathBuf {
    state::dir(home).join(match kind {
        Kind::Llm | Kind::Embed | Kind::Rerank | Kind::Names => "bin/llama",
        Kind::Asr => "bin/whisper",
    })
}

pub fn model_path(home: &Path, kind: Kind) -> PathBuf {
    state::dir(home).join("models").join(model_file(kind))
}

fn find(dir: &Path, name: &str, depth: u32) -> Option<PathBuf> {
    let mut subs = Vec::new();
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let path = entry.path();
        if path.is_file() && path.file_name().is_some_and(|n| n == name) {
            return Some(path);
        }
        if path.is_dir() {
            subs.push(path);
        }
    }
    if depth == 0 {
        return None;
    }
    subs.iter().find_map(|d| find(d, name, depth - 1))
}

fn in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path).map(|d| d.join(name)).find(|p| p.is_file())
}

pub fn server_exe(home: &Path, kind: Kind) -> Option<PathBuf> {
    find(&bin_dir(home, kind), server_name(kind), 2).or_else(|| in_path(server_name(kind)))
}

fn pinned(dir: &Path, sha: &str) -> bool {
    fs::read_to_string(dir.join(".pin")).is_ok_and(|t| t.trim() == sha)
}

fn have(home: &Path, it: &Item) -> bool {
    let root = state::dir(home).join(it.dest);
    match it.form {
        Form::Archive => pinned(&root, it.sha256),
        Form::File => model_path(home, it.part).metadata().is_ok_and(|m| m.len() == it.size),
    }
}

pub fn installed(home: &Path, kind: Kind) -> bool {
    let wanted: Vec<Item> = table().into_iter().filter(|i| i.part == kind).collect();
    !wanted.is_empty() && wanted.iter().all(|i| have(home, i)) && server_exe(home, kind).is_some()
}

pub fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path).map_err(|e| format!("cannot read {} ({e})", path.display()))?;
    let mut digest = Sha256::new();
    let mut buf = vec![0u8; CHUNK];
    loop {
        let n = file.read(&mut buf).map_err(|e| format!("cannot read {} ({e})", path.display()))?;
        if n == 0 {
            break;
        }
        digest.update(&buf[..n]);
    }
    Ok(digest.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

pub fn seal(part: &Path, done: &Path, want: &str) -> Result<(), String> {
    let got = hash_file(part)?;
    if got != want {
        let _ = fs::remove_file(part);
        return Err(format!(
            "sha256 mismatch for {} (got {}, want {}), file deleted",
            done.display(),
            &got[..12],
            &want[..12]
        ));
    }
    fs::rename(part, done).map_err(|e| format!("cannot move {} ({e})", done.display()))
}

/// One download into `part`. A broken-off download, from this run or an earlier one, goes on where it stopped through
/// a range request; the sha256 check after it catches a part that does not fit.
fn fetch(
    url: &str,
    part: &Path,
    size: u64,
    name: &str,
    say: &mut dyn FnMut(String),
    go: &dyn Fn() -> bool,
) -> Result<(), String> {
    let agent: ureq::Agent =
        ureq::Agent::config_builder().timeout_recv_body(Some(Duration::from_secs(RECV_TIMEOUT_S))).build().into();
    let got = fs::metadata(part).map_or(0, |m| m.len());
    let got = if size > 0 && got <= size { got } else { 0 };
    let mut f = Fetch { url, part, size, name, got, next: next_step(got, size), go };
    if got > 0 {
        say(format!("local: {name} goes on at {} MB", got / MB));
    }
    let (mut stalls, mut buf) = (0, vec![0u8; CHUNK]);
    loop {
        if size > 0 && f.got >= size {
            return Ok(());
        }
        let before = f.got;
        let res = f.once(&agent, &mut buf, say);
        if res.as_ref().is_err_and(|why| why == HELD) {
            return res;
        }
        if size == 0 {
            return res;
        }
        if f.got > before {
            stalls = 0;
            continue;
        }
        stalls += 1;
        if stalls >= STALLS {
            return Err(res.err().unwrap_or_else(|| format!("download of {name} stopped at {} MB", f.got / MB)));
        }
        thread::sleep(Duration::from_secs(stalls));
    }
}

/// The next progress step above `got`, in percent.
fn next_step(got: u64, size: u64) -> u64 {
    (got * 100 / size.max(1)) / STEP_PERCENT * STEP_PERCENT + STEP_PERCENT
}

struct Fetch<'a> {
    url: &'a str,
    part: &'a Path,
    size: u64,
    name: &'a str,
    got: u64,
    next: u64,
    go: &'a dyn Fn() -> bool,
}

impl Fetch<'_> {
    /// One request from byte `got` on, appended to the part; a server that ignores the range sends it all again.
    fn once(&mut self, agent: &ureq::Agent, buf: &mut [u8], say: &mut dyn FnMut(String)) -> Result<(), String> {
        let mut req = agent.get(self.url);
        if self.got > 0 {
            req = req.header("Range", format!("bytes={}-", self.got));
        }
        let mut resp = req.call().map_err(|e| format!("download of {} failed ({e})", self.name))?;
        let resumed = self.got > 0 && resp.status() == 206;
        if !resumed {
            self.got = 0;
            self.next = STEP_PERCENT;
        }
        let opened = if resumed { OpenOptions::new().append(true).open(self.part) } else { File::create(self.part) };
        let mut out = opened.map_err(|e| format!("cannot write {} ({e})", self.part.display()))?;
        let mut reader = resp.body_mut().with_config().limit(u64::MAX).reader();
        loop {
            let n = reader.read(buf).map_err(|e| format!("download of {} broke off ({e})", self.name))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| format!("cannot write {} ({e})", self.part.display()))?;
            self.got += n as u64;
            if !(self.go)() {
                return Err(HELD.to_string());
            }
            while self.size > 0 && self.got * 100 / self.size >= self.next && self.next < 100 {
                say(format!("local: {} {}% ({} MB)", self.name, self.next, self.got / MB));
                self.next += STEP_PERCENT;
            }
        }
        out.flush().map_err(|e| e.to_string())
    }
}

fn tar_exe() -> PathBuf {
    if cfg!(windows) {
        let root = std::env::var_os("SystemRoot").map_or_else(|| PathBuf::from("C:/Windows"), PathBuf::from);
        let sys = root.join("System32").join("tar.exe");
        if sys.is_file() {
            return sys;
        }
    }
    PathBuf::from("tar")
}

fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    let _ = fs::remove_dir_all(dest);
    fs::create_dir_all(dest).map_err(|e| format!("cannot create {} ({e})", dest.display()))?;
    let out = Command::new(tar_exe())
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
    let _ = fs::remove_dir_all(dest);
    Err(format!("tar failed: {}", String::from_utf8_lossy(&out.stderr).lines().last().unwrap_or("")))
}

fn install(home: &Path, it: &Item, say: &mut dyn FnMut(String), go: &dyn Fn() -> bool) -> Result<(), String> {
    let root = state::dir(home);
    let dl = root.join("dl");
    fs::create_dir_all(&dl).map_err(|e| format!("cannot create {} ({e})", dl.display()))?;
    let leaf = it.url.rsplit('/').next().unwrap_or("download");
    let (part, done) = (dl.join(format!("{leaf}.part")), dl.join(leaf));
    match it.form {
        Form::File => {
            let target = model_path(home, it.part);
            let _ = fs::create_dir_all(target.parent().unwrap_or(&root));
            fetch(&it.url, &part, it.size, &it.name, say, go)?;
            seal(&part, &done, it.sha256)?;
            fs::rename(&done, &target).map_err(|e| format!("cannot move {} ({e})", target.display()))
        }
        Form::Archive => {
            let dest = root.join(it.dest);
            fetch(&it.url, &part, it.size, &it.name, say, go)?;
            seal(&part, &done, it.sha256)?;
            let fresh = dest.with_extension("new");
            unpack(&done, &fresh)?;
            let _ = fs::remove_dir_all(&dest);
            fs::rename(&fresh, &dest).map_err(|e| format!("cannot move {} ({e})", dest.display()))?;
            let _ = fs::remove_file(&done);
            fs::write(dest.join(".pin"), it.sha256).map_err(|e| format!("cannot write the pin ({e})"))
        }
    }
}

fn verified(home: &Path, it: &Item) -> bool {
    match it.form {
        Form::File => have(home, it) && hash_file(&model_path(home, it.part)).is_ok_and(|h| h == it.sha256),
        Form::Archive => have(home, it),
    }
}

/// Loads the graphics card build; a failure only means the re-sorting model stays on the CPU.
fn gpu(home: &Path, say: &mut dyn FnMut(String), go: &dyn Fn() -> bool) -> Result<(), String> {
    let Some(it) = gpu_archive() else { return Ok(()) };
    let _ = fs::remove_file(gpu_off(home));
    if verified(home, &it) {
        say(format!("local: {} is there", it.name));
        return Ok(());
    }
    say(format!("local: loading {} ({} MB)", it.name, it.size / MB));
    match install(home, &it, say, go) {
        Ok(()) => {
            // A re-sorting model already running on the CPU keeps going until it is stopped; stop it so the
            // next search starts it on the graphics card instead of after the next idle stop or reboot.
            let _ = crate::client::ask(home, &["local-url", Kind::Rerank.label(), "stop"]);
            say(format!("local: {} ok, the re-sorting model runs on the graphics card", it.name));
        }
        Err(e) if e == HELD => return Err(e),
        Err(e) => say(format!("local: {} skipped ({e}), the re-sorting model runs on the CPU", it.name)),
    }
    Ok(())
}

/// Written when the graphics card build failed to start: for an hour the next starts go straight to the CPU build.
/// `wisply local get` removes it and tries again at once.
pub fn gpu_off(home: &Path) -> PathBuf {
    state::dir(home).join("gpu-off.txt")
}

/// The search by meaning is two small models: one for the notes, one for the names of buttons and links.
fn wanted_by(kind: Kind, it: &Item) -> bool {
    let llama =
        matches!(kind, Kind::Embed | Kind::Rerank | Kind::Names) && it.part == Kind::Llm && it.form == Form::Archive;
    it.part == kind || llama || (kind == Kind::Embed && it.part == Kind::Names)
}

/// What `wisply local get` loads without a name: everything but the re-sorting model, which makes every search
/// seconds slower and is only loaded by name.
fn wanted(only: Option<Kind>, it: &Item) -> bool {
    match only {
        Some(kind) => wanted_by(kind, it),
        None => it.part != Kind::Rerank,
    }
}

/// Whether there is a ready program and model of this kind for this system.
pub fn offered(kind: Kind) -> bool {
    in_path(server_name(kind)).is_some() || table().iter().any(|i| i.form == Form::Archive && wanted_by(kind, i))
}

/// Bytes still to load for one kind, with the build for the graphics card.
pub fn missing(home: &Path, kind: Kind) -> u64 {
    let gpu = gpu_archive().filter(|_| kind == Kind::Rerank);
    let all = table().into_iter().filter(|i| wanted_by(kind, i)).chain(gpu);
    all.filter(|i| !have(home, i)).map(|i| i.size).sum()
}

/// Only the re-sorting model uses the graphics card.
pub fn drop_gpu(home: &Path) {
    let _ = fs::remove_dir_all(state::dir(home).join("bin/llama-gpu"));
    let _ = fs::remove_file(gpu_off(home));
}

/// Deletes one model, and its programs when no other model needs them.
pub fn remove(home: &Path, kind: Kind) {
    let _ = fs::remove_file(model_path(home, kind));
    let users = [Kind::Llm, Kind::Embed, Kind::Rerank, Kind::Names];
    if kind == Kind::Asr || !users.into_iter().any(|k| model_path(home, k).is_file()) {
        let _ = fs::remove_dir_all(bin_dir(home, kind));
    }
    if !model_path(home, Kind::Rerank).is_file() {
        drop_gpu(home);
    }
    let _ = fs::remove_dir_all(state::dir(home).join("dl"));
}

fn load(home: &Path, items: &[Item], say: &mut dyn FnMut(String), go: &dyn Fn() -> bool) -> Result<(), String> {
    for it in items {
        if verified(home, it) {
            say(format!("local: {} is there", it.name));
            continue;
        }
        say(format!("local: loading {} ({} MB)", it.name, it.size / MB));
        install(home, it, say, go)?;
        say(format!("local: {} ok", it.name));
    }
    Ok(())
}

pub fn run(home: &Path, only: Option<Kind>, say: &mut dyn FnMut(String)) -> Result<(), String> {
    run_while(home, only, say, &|| true)
}

/// Loads as long as `go` says yes; a stopped download answers `HELD`.
pub fn run_while(
    home: &Path,
    only: Option<Kind>,
    say: &mut dyn FnMut(String),
    go: &dyn Fn() -> bool,
) -> Result<(), String> {
    let _alone = super::fill::lock(home)?;
    let items: Vec<Item> = table().into_iter().filter(|i| wanted(only, i)).collect();
    if items.is_empty() {
        return Err("no local programs for this system, install llama-server and whisper-server yourself".into());
    }
    // A server that still runs an older model must not answer for the new one.
    for kind in [Kind::Embed, Kind::Names].into_iter().filter(|k| !installed(home, *k)) {
        super::release(home, kind);
    }
    load(home, &items, say, go)?;
    if only == Some(Kind::Rerank) {
        gpu(home, say, go)?;
    }
    let missing: Vec<&str> = super::KINDS
        .into_iter()
        .filter(|k| only.map_or(*k != Kind::Rerank, |o| o == *k) && server_exe(home, *k).is_none())
        .map(Kind::label)
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!("{} server not found, on macOS: brew install llama.cpp whisper-cpp", missing.join(" and ")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_by_meaning_brings_the_model_for_names_along() {
        let of = |only| table().into_iter().filter(|i| wanted(only, i)).map(|i| (i.part, i.form)).collect::<Vec<_>>();
        let search = of(Some(Kind::Embed));
        assert!(search.contains(&(Kind::Embed, Form::File)) && search.contains(&(Kind::Names, Form::File)));
        assert!(!of(Some(Kind::Names)).contains(&(Kind::Embed, Form::File)), "the other way round is not needed");
        assert!(!of(Some(Kind::Llm)).contains(&(Kind::Names, Form::File)));
        assert_ne!(model_file(Kind::Embed), model_file(Kind::Names));
    }

    #[test]
    fn the_graphics_card_build_counts_only_with_its_pin() {
        let root = temp("gpu");
        let exe = root.join("llama-b12676").join(server_name(Kind::Embed));
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"x").unwrap();
        assert_eq!(pinned_exe(&root, "abc"), None, "a half unpacked build must not run");
        fs::write(root.join(".pin"), "abc").unwrap();
        assert_eq!(pinned_exe(&root, "abc"), Some(exe));
        assert_eq!(pinned_exe(&root, "other"), None, "an older pin means an older build");
        let _ = fs::remove_dir_all(&root);
    }

    fn temp(name: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!("wisply-local-get-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&p);
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[cfg(windows)]
    #[test]
    fn a_download_that_still_runs_counts_with_its_real_size() {
        let home = temp("loaded");
        assert_eq!(loaded(&home), 0);
        let dl = state::dir(&home).join("dl");
        fs::create_dir_all(&dl).unwrap();
        let mut part = File::create(dl.join("model.part")).unwrap();
        for _ in 0..3 {
            part.write_all(&[0; 5000]).unwrap();
        }
        assert_eq!(loaded(&home), 15_000);
        drop(part);
        let _ = fs::remove_dir_all(&home);
    }

    /// Serves `body` once cut off after `cut` bytes, then the rest for a range request; returns the request heads.
    fn flaky_server(body: &'static [u8], cut: usize) -> (String, thread::JoinHandle<Vec<String>>) {
        use std::io::BufRead;
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/model.bin", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            let mut heads = Vec::new();
            for _ in 0..2 {
                let (mut conn, _) = listener.accept().unwrap();
                let mut head = String::new();
                let mut lines = std::io::BufReader::new(conn.try_clone().unwrap());
                loop {
                    let mut line = String::new();
                    lines.read_line(&mut line).unwrap();
                    if line.trim().is_empty() {
                        break;
                    }
                    head.push_str(&line.to_ascii_lowercase());
                }
                let from = head.split("range: bytes=").nth(1).and_then(|r| r.split('-').next()?.parse().ok());
                let reply = match from {
                    Some(from) => {
                        let rest = &body[from..];
                        let top = format!(
                            "HTTP/1.1 206 Partial Content\r\nContent-Length: {}\r\nContent-Range: bytes {from}-{}/{}\r\n\r\n",
                            rest.len(),
                            body.len() - 1,
                            body.len()
                        );
                        [top.as_bytes(), rest].concat()
                    }
                    None => {
                        let top = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                        [top.as_bytes(), &body[..cut]].concat()
                    }
                };
                conn.write_all(&reply).unwrap();
                heads.push(head);
            }
            heads
        });
        (url, server)
    }

    #[test]
    fn a_broken_off_download_goes_on_where_it_stopped() {
        let dir = temp("resume");
        let part = dir.join("model.bin.part");
        let body: &'static [u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let (url, server) = flaky_server(body, 10);
        let mut said = Vec::new();
        fetch(&url, &part, body.len() as u64, "test model", &mut |s| said.push(s), &|| true).unwrap();
        let heads = server.join().unwrap();
        assert_eq!(fs::read(&part).unwrap(), body);
        assert!(!heads[0].contains("range:") && heads[1].contains("range: bytes=10-"), "{heads:?}");
        assert!(said.iter().any(|s| s.contains("100%") || s.contains("80%")), "{said:?}");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_download_told_to_stop_keeps_its_part() {
        let dir = temp("held");
        let part = dir.join("model.bin.part");
        let body: &'static [u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
        let (url, server) = flaky_server(body, 10);
        let size = body.len() as u64;
        let held = fetch(&url, &part, size, "test model", &mut |_| (), &|| false).unwrap_err();
        assert_eq!((held.as_str(), fs::read(&part).unwrap().as_slice()), (HELD, &body[..10]));
        fetch(&url, &part, size, "test model", &mut |_| (), &|| true).unwrap();
        assert!(server.join().unwrap()[1].contains("range: bytes=10-"));
        assert_eq!(fs::read(&part).unwrap(), body);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_wrong_hash_deletes_the_file_and_says_so() {
        let dir = temp("hash");
        let (part, done) = (dir.join("a.part"), dir.join("a.bin"));
        fs::write(&part, b"abc").unwrap();
        let want = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(hash_file(&part).unwrap(), want);
        let bad = "0".repeat(64);
        let err = seal(&part, &done, &bad).unwrap_err();
        assert!(err.contains("sha256 mismatch") && !part.exists() && !done.exists());
        fs::write(&part, b"abc").unwrap();
        seal(&part, &done, want).unwrap();
        assert!(done.is_file() && !part.exists());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_table_is_pinned_with_full_hashes_and_commit_urls() {
        for it in table().into_iter().chain(["de", "en"].into_iter().filter_map(talk).flatten()) {
            assert_eq!(it.sha256.len(), 64, "{}", it.name);
            assert!(it.sha256.chars().all(|c| c.is_ascii_hexdigit()));
            assert!(it.url.starts_with("https://"));
            assert!(!it.url.contains("/main/"), "{}", it.url);
            if it.form == Form::File {
                let commit = it.url.split("/resolve/").nth(1).is_some_and(|r| r.len() > 40);
                // The model for clicks is Wisply's own: it lies at a release that never changes.
                assert!(commit || it.url.starts_with("https://github.com/QDHShamiro/Wisply/releases/download/words-"));
            }
        }
        assert!(table().iter().any(|i| i.part == Kind::Llm && i.form == Form::File));
        assert!(table().iter().any(|i| i.part == Kind::Asr && i.form == Form::File));
    }

    #[test]
    fn programs_are_found_inside_the_unpacked_folder() {
        let home = temp("find");
        let inner = bin_dir(&home, Kind::Llm).join("llama-b12676");
        fs::create_dir_all(&inner).unwrap();
        fs::write(inner.join(server_name(Kind::Llm)), b"x").unwrap();
        assert!(server_exe(&home, Kind::Llm).is_some_and(|p| p.starts_with(&inner)));
        let _ = fs::remove_dir_all(&home);
    }

    #[test]
    fn installed_needs_the_pin_the_model_and_the_program() {
        let home = temp("installed");
        assert!(!installed(&home, Kind::Llm));
        let _ = fs::remove_dir_all(&home);
    }
}
