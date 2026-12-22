//! Every process with its counters from one system call. Opening some 400 processes for the same numbers cost 47 ms
//! a look, this costs 4.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::windows::{FILETIME_PER_MS, Owned, QUERY_LIMITED, image_path};
use crate::model::Proc;

const PROCESS_INFORMATION: i32 = 5;
const TOO_SMALL: i32 = 0xC000_0004_u32 as i32;
const TRIES: usize = 4;
const ROOM: usize = 1 << 20;
const SPARE: usize = 1 << 16;
/// The game check and the sample of one tick share a look.
const SHARED: Duration = Duration::from_millis(250);

#[repr(C)]
struct Info {
    next: u32,
    _threads: u32,
    _private: i64,
    _faults: [u32; 2],
    _cycles: u64,
    created: u64,
    user: u64,
    kernel: u64,
    name_bytes: u16,
    _name_room: u16,
    name: *const u16,
    _base: i32,
    pid: usize,
    ppid: usize,
    _handles: [u32; 2],
    _key: usize,
    _virtual: [usize; 2],
    _page_faults: u32,
    _peak: usize,
    working: usize,
    _pools: [usize; 4],
    _pagefile: [usize; 3],
    _ops: [u64; 3],
    read: u64,
    written: u64,
    _other: u64,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQuerySystemInformation(class: i32, buf: *mut u64, bytes: u32, need: *mut u32) -> i32;
}

#[derive(Default)]
struct Table {
    at: Option<Instant>,
    procs: Vec<Proc>,
    /// By process and start time; None for one we may not open, which keeps its counters at 0.
    paths: HashMap<(u32, u64), Option<String>>,
}

static TABLE: Mutex<Option<Table>> = Mutex::new(None);

fn with<T>(f: impl FnOnce(&[Proc]) -> T) -> T {
    let mut slot = TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let table = slot.get_or_insert_default();
    if table.at.is_none_or(|t| t.elapsed() >= SHARED) {
        table.look();
    }
    f(&table.procs)
}

pub fn read() -> Vec<Proc> {
    with(<[Proc]>::to_vec)
}

/// The path of the first process that `hit` accepts.
pub fn find(hit: impl Fn(&str) -> bool) -> Option<String> {
    with(|procs| procs.iter().map(|p| &p.exe).find(|p| !p.is_empty() && hit(p)).cloned())
}

/// The raw list, in 8-byte steps because its rows are aligned to 8.
fn raw() -> Option<Vec<u64>> {
    let mut room = ROOM;
    for _ in 0..TRIES {
        let mut buf = vec![0u64; room / size_of::<u64>()];
        let mut need = 0;
        match unsafe { NtQuerySystemInformation(PROCESS_INFORMATION, buf.as_mut_ptr(), room as u32, &mut need) } {
            0 => return Some(buf),
            TOO_SMALL => room = (need as usize + SPARE).next_multiple_of(size_of::<u64>()),
            _ => return None,
        }
    }
    None
}

impl Table {
    fn look(&mut self) {
        let mut paths = HashMap::with_capacity(self.paths.len());
        self.procs.clear();
        self.at = Some(Instant::now());
        let Some(buf) = raw() else { return };
        let bytes = buf.len() * size_of::<u64>();
        let mut at = 0;
        while at + size_of::<Info>() <= bytes {
            // The system wrote this row, and its name points into the same buffer, which lives until the end.
            let row = unsafe { &*buf.as_ptr().cast::<u8>().add(at).cast::<Info>() };
            let pid = row.pid as u32;
            let mut p = Proc { pid, ppid: row.ppid as u32, name: name(row), ..Proc::default() };
            if pid != 0 {
                let key = (pid, row.created);
                let path =
                    self.paths.remove(&key).unwrap_or_else(|| Owned::open(QUERY_LIMITED, pid).map(|h| image_path(&h)));
                if let Some(path) = &path {
                    p.exe.clone_from(path);
                    p.cpu_ms = (row.kernel + row.user) / FILETIME_PER_MS;
                    p.rss = row.working as u64;
                    p.io = row.read + row.written;
                }
                paths.insert(key, path);
            }
            self.procs.push(p);
            if row.next == 0 {
                break;
            }
            at += row.next as usize;
        }
        self.paths = paths;
    }
}

fn name(row: &Info) -> String {
    if row.name.is_null() || row.name_bytes == 0 {
        return "[System Process]".into();
    }
    let units = usize::from(row.name_bytes) / size_of::<u16>();
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(row.name, units) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn this_process_is_listed_with_its_numbers_and_parent() {
        let mut spin = 0u64;
        let end = Instant::now() + Duration::from_millis(60);
        while Instant::now() < end {
            spin = std::hint::black_box(spin.wrapping_add(1));
        }
        std::thread::sleep(SHARED);
        let me = std::process::id();
        let procs = read();
        let mine = procs.iter().find(|p| p.pid == me).expect("own process");
        let exe = std::env::current_exe().expect("own path");
        assert_eq!(mine.exe.to_lowercase(), exe.to_string_lossy().to_lowercase());
        assert_eq!(mine.name.to_lowercase(), exe.file_name().unwrap().to_string_lossy().to_lowercase());
        assert!(mine.cpu_ms >= 15, "{} ms", mine.cpu_ms);
        assert!(mine.rss > 1 << 20 && mine.rss < 1 << 32, "{} bytes", mine.rss);
        assert!(mine.ppid != 0 && mine.ppid != me);
        assert!(procs.iter().filter(|p| p.pid == me).count() == 1 && procs.len() > 5);
        assert_eq!(
            find(|p| p.eq_ignore_ascii_case(&mine.exe)).map(|p| p.to_lowercase()),
            Some(mine.exe.to_lowercase())
        );
        assert_eq!(find(|_| false), None);
    }

    #[test]
    fn a_child_that_ended_leaves_the_table() {
        let mut child = std::process::Command::new("cmd")
            .args(["/d", "/c", "set /p x="])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let listed = |pid| {
            std::thread::sleep(SHARED);
            read().iter().any(|p| p.pid == pid && p.ppid == std::process::id())
        };
        let seen = listed(child.id());
        drop(child.stdin.take());
        let _ = child.wait();
        assert!(seen);
        assert!(!listed(child.id()));
    }
}
