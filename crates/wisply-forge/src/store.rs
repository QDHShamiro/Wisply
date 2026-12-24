//! What was computed once is kept: meshed parts, textures, figures, light maps and previews lie in
//! `~/.wisply/forge/cache` and are read back when exactly the same input comes again. Only the
//! program opens the store ([`open`]); the library alone always computes.
//!
//! An entry is named by a 128-bit key over its whole input plus the program itself, so a new
//! version or a changed number never meets an old entry. A file that is missing, cut off or
//! altered counts as "not there". Outputs are written by the same code either way, so a build from
//! the store is byte for byte the build without it.

use std::fmt::{self, Debug, Write as _};
use std::hash::{DefaultHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant, SystemTime};

pub mod items;
pub mod pack;

pub use pack::{Pack, Reader};

const MAGIC: &[u8; 4] = b"WFK1";
const HEAD: usize = 20;
/// larger single entries are neither written nor read
const MAX_FILE: u64 = 64 << 20;
/// results that were faster than this (ms) are not worth a file (`FORGE_CACHE_MIN_MS`)
const WORTH: u64 = 3;
const DAY: Duration = Duration::from_secs(24 * 3600);

struct Store {
    dir: PathBuf,
    /// most bytes all entries may take together
    limit: u64,
    worth: Duration,
    salt: String,
    wrote: AtomicBool,
    hits: AtomicU32,
    misses: AtomicU32,
}

static STORE: OnceLock<Option<Store>> = OnceLock::new();

/// Forge's own folder: `FORGE_HOME` or `~/.wisply/forge`.
pub fn root() -> Option<PathBuf> {
    match std::env::var_os("FORGE_HOME").filter(|h| !h.is_empty() && h != "off") {
        Some(h) => Some(PathBuf::from(h)),
        None => {
            let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
            Some(Path::new(&home).join(".wisply").join("forge"))
        }
    }
}

/// `FORGE_HOME=off`: nothing is kept, neither results nor models.
pub fn off() -> bool {
    std::env::var_os("FORGE_HOME").is_some_and(|h| h == "off")
}

/// Use the store from now on (`FORGE_CACHE_MB=0` switches only the results off).
pub fn open() {
    STORE.get_or_init(|| {
        let num = |k: &str, or: u64| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(or);
        let mb = num("FORGE_CACHE_MB", 256);
        if off() || mb == 0 {
            return None;
        }
        let dir = root()?.join("cache");
        std::fs::create_dir_all(&dir).ok()?;
        // the program is part of every key: another build may compute something else
        let mut salt = format!("{} {}", env!("CARGO_PKG_VERSION"), std::env::consts::ARCH);
        let exe = std::env::current_exe().and_then(std::fs::metadata).ok()?;
        let _ = write!(salt, " {}", stamp(&exe));
        for v in ["FORGE_SLAB", "FORGE_NOSLAB"] {
            let _ = write!(salt, " {:?}", std::env::var_os(v));
        }
        Some(Store {
            dir,
            limit: mb.min(1 << 20) << 20,
            worth: Duration::from_millis(num("FORGE_CACHE_MIN_MS", WORTH)),
            salt,
            wrote: AtomicBool::new(false),
            hits: AtomicU32::new(0),
            misses: AtomicU32::new(0),
        })
    });
}

fn store() -> Option<&'static Store> {
    STORE.get().and_then(|s| s.as_ref())
}

/// Length and change time of a file, as a part of a key.
pub fn stamp(m: &std::fs::Metadata) -> String {
    let t = m.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).unwrap_or_default();
    format!("{}@{}", m.len(), t.as_nanos())
}

/// Everything a result depends on, hashed to 128 bits.
pub struct Key {
    a: DefaultHasher,
    b: DefaultHasher,
}

impl Key {
    pub fn new(kind: &str, salt: &str) -> Key {
        let mut k = Key { a: DefaultHasher::new(), b: DefaultHasher::new() };
        k.b.write_u8(0x5a);
        k.bytes(kind.as_bytes());
        k.bytes(salt.as_bytes());
        k
    }
    fn raw(&mut self, b: &[u8]) {
        self.a.write(b);
        self.b.write(b);
    }
    /// Bytes with their length, so two fields never run into each other.
    pub fn bytes(&mut self, b: &[u8]) {
        self.raw(&(b.len() as u64).to_le_bytes());
        self.raw(b);
    }
    /// Any value by its `Debug` text (floats print so that every value has its own text).
    pub fn dbg(&mut self, v: &(impl Debug + ?Sized)) {
        let _ = write!(self, "{v:?}");
        self.raw(&[0xff]);
    }
    /// Many 4-byte numbers.
    pub fn words(&mut self, n: usize, it: impl Iterator<Item = [u8; 4]>) {
        self.raw(&(n as u64).to_le_bytes());
        let mut buf = Vec::with_capacity(4096);
        for w in it {
            buf.extend_from_slice(&w);
            if buf.len() >= 4096 {
                self.raw(&buf);
                buf.clear();
            }
        }
        self.raw(&buf);
    }
    pub fn hex(&self) -> String {
        format!("{:016x}{:016x}", self.a.finish(), self.b.finish())
    }
}

impl fmt::Write for Key {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.raw(s.as_bytes());
        Ok(())
    }
}

/// The name of an entry (`kind-<32 hex digits>`), None without a store.
pub fn id(kind: &str, fill: impl FnOnce(&mut Key)) -> Option<String> {
    let s = store()?;
    let mut k = Key::new(kind, &s.salt);
    fill(&mut k);
    Some(format!("{kind}-{}", k.hex()))
}

/// Read an entry back.
pub fn load<T: Pack>(id: &str) -> Option<T> {
    let s = store()?;
    let got = read(&s.dir.join(format!("{id}.bin"))).and_then(|b| {
        let mut r = Reader::new(&b[HEAD..]);
        T::get(&mut r).filter(|_| r.done())
    });
    if got.is_some() { &s.hits } else { &s.misses }.fetch_add(1, Relaxed);
    got
}

/// Keep a result that took since `t0` (short ones are not worth it).
pub fn save(id: &str, t0: Instant, put: impl FnOnce(&mut Vec<u8>)) {
    let Some(s) = store() else { return };
    if t0.elapsed() < s.worth {
        return;
    }
    let mut b = vec![0u8; HEAD];
    put(&mut b);
    let sum = checksum(&b[HEAD..]);
    let len = (b.len() - HEAD) as u64;
    b[..4].copy_from_slice(MAGIC);
    b[4..12].copy_from_slice(&len.to_le_bytes());
    b[12..20].copy_from_slice(&sum.to_le_bytes());
    if b.len() as u64 <= MAX_FILE.min(s.limit) && write_whole(&s.dir.join(format!("{id}.bin")), &b).is_ok() {
        s.wrote.store(true, Relaxed);
    }
}

/// Write a file so that nobody ever sees half of it.
pub fn write_whole(p: &Path, b: &[u8]) -> std::io::Result<()> {
    static N: AtomicU32 = AtomicU32::new(0);
    let tmp = p.with_extension(format!("{}-{}.tmp", std::process::id(), N.fetch_add(1, Relaxed)));
    let done = std::fs::write(&tmp, b).and_then(|()| std::fs::rename(&tmp, p));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

fn checksum(b: &[u8]) -> u64 {
    let mut h = DefaultHasher::new();
    h.write(b);
    h.finish()
}

fn read(p: &Path) -> Option<Vec<u8>> {
    let m = std::fs::metadata(p).ok()?;
    if !m.is_file() || m.len() < HEAD as u64 || m.len() > MAX_FILE {
        return None;
    }
    let b = std::fs::read(p).ok()?;
    let num = |i: usize| Some(u64::from_le_bytes(b.get(i..i + 8)?.try_into().ok()?));
    if b.get(..4)? != MAGIC || num(4)? != (b.len() - HEAD) as u64 || num(12)? != checksum(&b[HEAD..]) {
        return None;
    }
    // used entries stay: the oldest go first when the store is full
    let old = m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|age| age > DAY);
    if old && let Ok(f) = std::fs::OpenOptions::new().write(true).open(p) {
        let _ = f.set_modified(SystemTime::now());
    }
    Some(b)
}

/// End of a run: keep the store under its limit (only after something was written).
pub fn finish() {
    let Some(s) = store() else { return };
    if s.wrote.load(Relaxed) {
        sweep(&s.dir, s.limit);
    }
    if std::env::var_os("FORGE_PROF").is_some() {
        eprintln!("store hits={} misses={}", s.hits.load(Relaxed), s.misses.load(Relaxed));
    }
}

/// Is this file name one of ours (`kind-<32 hex>.bin`, or `.tmp` of an unfinished write)?
fn ours(name: &str) -> bool {
    let Some((kind, rest)) = name.split_once('-') else { return false };
    let Some((hex, ext)) = rest.split_once('.') else { return false };
    !kind.is_empty()
        && kind.bytes().all(|c| c.is_ascii_lowercase())
        && hex.len() == 32
        && hex.bytes().all(|c| c.is_ascii_hexdigit())
        && (ext == "bin" || ext.ends_with(".tmp"))
}

/// Over `limit` bytes the entries unused for longest go, down to 80 %.
fn sweep(dir: &Path, limit: u64) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let now = SystemTime::now();
    let mut all = Vec::new();
    for e in rd.flatten() {
        let name = e.file_name();
        let Some(name) = name.to_str().filter(|n| ours(n)) else { continue };
        let Ok(m) = e.metadata() else { continue };
        let t = m.modified().unwrap_or(SystemTime::UNIX_EPOCH);
        if !name.ends_with(".tmp") {
            all.push((t, m.len(), e.path()));
        } else if now.duration_since(t).is_ok_and(|age| age > DAY) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    let mut sum: u64 = all.iter().map(|x| x.1).sum();
    if sum <= limit {
        return;
    }
    all.sort();
    for (_, len, p) in all {
        if sum <= limit / 5 * 4 {
            break;
        }
        if std::fs::remove_file(&p).is_ok() {
            sum -= len;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("forge_store_{name}_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn keys_tell_every_field_apart() {
        let k = |f: &dyn Fn(&mut Key)| {
            let mut k = Key::new("part", "salt");
            f(&mut k);
            k.hex()
        };
        assert_eq!(k(&|k| k.dbg(&1.5f32)), k(&|k| k.dbg(&1.5f32)));
        assert_ne!(k(&|k| k.dbg(&0.1f32)), k(&|k| k.dbg(&f32::from_bits(0.1f32.to_bits() + 1))));
        assert_ne!(k(&|k| k.dbg(&0.0f32)), k(&|k| k.dbg(&-0.0f32)));
        let two = |a: &'static [u8], b: &'static [u8]| {
            k(&move |k| {
                k.bytes(a);
                k.bytes(b);
            })
        };
        assert_ne!(two(b"ab", b"c"), two(b"a", b"bc"));
        assert_ne!(Key::new("part", "x").hex(), Key::new("part", "y").hex());
        assert_eq!(Key::new("part", "x").hex().len(), 32);
    }

    #[test]
    fn a_broken_file_is_not_there() {
        let d = tmp("broken");
        let p = d.join("a.bin");
        let body = [1u8, 2, 3, 4];
        let mut good = MAGIC.to_vec();
        good.extend(4u64.to_le_bytes());
        good.extend(checksum(&body).to_le_bytes());
        good.extend(body);
        std::fs::write(&p, &good).unwrap();
        assert_eq!(read(&p).unwrap(), good);
        for i in 0..good.len() {
            let mut bad = good.clone();
            bad[i] ^= 0x40;
            std::fs::write(&p, &bad).unwrap();
            assert!(read(&p).is_none(), "byte {i} changed");
            std::fs::write(&p, &good[..i]).unwrap();
            assert!(read(&p).is_none(), "cut at {i}");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_sweep_takes_the_oldest_and_only_our_files() {
        let d = tmp("sweep");
        let name = |i: u32| format!("part-{i:032x}.bin");
        for i in 0..10 {
            let p = d.join(name(i));
            std::fs::write(&p, vec![0u8; 1000]).unwrap();
            let t = SystemTime::now() - Duration::from_secs(1000 - i as u64 * 10);
            std::fs::OpenOptions::new().write(true).open(&p).unwrap().set_modified(t).unwrap();
        }
        std::fs::write(d.join("notes.bin"), vec![0u8; 50_000]).unwrap();
        sweep(&d, 10_000);
        assert!((0..10).all(|i| d.join(name(i)).exists()), "under the limit nothing goes");
        sweep(&d, 5_000);
        let left: Vec<u32> = (0..10).filter(|&i| d.join(name(i)).exists()).collect();
        assert_eq!(left, [6, 7, 8, 9]);
        assert!(d.join("notes.bin").exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
