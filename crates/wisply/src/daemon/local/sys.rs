use std::fs::OpenOptions;
use std::path::Path;
use std::process::{Child, Command, Stdio};

use super::plan::Prio;

pub fn spawn(exe: &Path, args: &[String], dir: &Path, log: &Path, prio: Prio) -> Option<u32> {
    let out = OpenOptions::new().create(true).append(true).open(log).ok()?;
    let err = out.try_clone().ok()?;
    let mut cmd = launcher(exe, prio);
    cmd.args(args).current_dir(dir).stdin(Stdio::null()).stdout(out).stderr(err);
    flags(&mut cmd, prio);
    cmd.spawn().ok().map(|child| child.id())
}

#[cfg(windows)]
fn launcher(exe: &Path, _prio: Prio) -> Command {
    Command::new(exe)
}

#[cfg(not(windows))]
fn launcher(exe: &Path, prio: Prio) -> Command {
    if prio == Prio::Normal {
        return Command::new(exe);
    }
    let mut cmd = Command::new("nice");
    cmd.arg("-n").arg("10").arg(exe);
    cmd
}

#[cfg(windows)]
fn flags(cmd: &mut Command, prio: Prio) {
    use std::os::windows::process::CommandExt;
    const NO_WINDOW: u32 = 0x0800_0000;
    const BELOW_NORMAL: u32 = 0x0000_4000;
    const IDLE: u32 = 0x0000_0040;
    let class = match prio {
        Prio::Normal => 0,
        Prio::Low => BELOW_NORMAL,
        Prio::Idle => IDLE,
    };
    cmd.creation_flags(NO_WINDOW | class);
}

#[cfg(not(windows))]
fn flags(_cmd: &mut Command, _prio: Prio) {}

#[cfg(windows)]
mod imp {
    use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle, RawHandle};
    use std::process::Child;
    use std::ptr::null;

    const QUERY_LIMITED: u32 = 0x1000;
    const TERMINATE: u32 = 0x0001;
    const STILL_ACTIVE: u32 = 259;
    const PATH_UNITS: usize = 1024;

    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        peak: usize,
        working: usize,
        rest: [usize; 6],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
        fn CloseHandle(handle: RawHandle) -> i32;
        fn TerminateProcess(process: RawHandle, code: u32) -> i32;
        fn GetExitCodeProcess(process: RawHandle, code: *mut u32) -> i32;
        fn K32GetProcessMemoryInfo(process: RawHandle, counters: *mut Counters, size: u32) -> i32;
        fn GetProcessTimes(process: RawHandle, start: *mut u64, end: *mut u64, kernel: *mut u64, user: *mut u64)
        -> i32;
        fn QueryFullProcessImageNameW(process: RawHandle, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
        fn CreateJobObjectW(security: *const u8, name: *const u16) -> RawHandle;
        fn AssignProcessToJobObject(job: RawHandle, process: RawHandle) -> i32;
        fn TerminateJobObject(job: RawHandle, code: u32) -> i32;
    }

    pub struct Group(OwnedHandle);

    impl Group {
        /// Closing it ends nothing: an update of Wisply that was started from inside has to live on.
        pub fn of(child: &Child) -> Option<Group> {
            let job = unsafe { CreateJobObjectW(null(), null()) };
            if job.is_null() {
                return None;
            }
            let job = unsafe { OwnedHandle::from_raw_handle(job) };
            let ok = unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } != 0;
            ok.then_some(Group(job))
        }

        pub fn end(&self) {
            unsafe { TerminateJobObject(self.0.as_raw_handle(), 1) };
        }
    }

    pub fn alive(pid: u32) -> bool {
        let process = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
        if process.is_null() {
            return false;
        }
        let mut code = 0u32;
        let ok = unsafe { GetExitCodeProcess(process, &raw mut code) } != 0 && code == STILL_ACTIVE;
        unsafe { CloseHandle(process) };
        ok
    }

    /// When it started, in the units Claude Code notes as `procStart`: a number used again is another process.
    pub fn started(pid: u32) -> Option<u64> {
        let process = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
        if process.is_null() {
            return None;
        }
        let (mut start, mut end, mut kernel, mut user) = (0u64, 0u64, 0u64, 0u64);
        let ok = unsafe { GetProcessTimes(process, &raw mut start, &raw mut end, &raw mut kernel, &raw mut user) } != 0;
        unsafe { CloseHandle(process) };
        ok.then_some(start)
    }

    pub fn kill(pid: u32) {
        let process = unsafe { OpenProcess(TERMINATE, 0, pid) };
        if !process.is_null() {
            unsafe {
                TerminateProcess(process, 1);
                CloseHandle(process);
            }
        }
    }

    pub fn rss_mb(pid: u32) -> Option<u64> {
        let process = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
        if process.is_null() {
            return None;
        }
        let mut counters = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
        let ok = unsafe { K32GetProcessMemoryInfo(process, &raw mut counters, counters.size) } != 0;
        unsafe { CloseHandle(process) };
        ok.then_some((counters.working as u64) >> 20)
    }

    #[repr(C)]
    struct MemoryStatus {
        length: u32,
        load: u32,
        total: u64,
        rest: [u64; 6],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalMemoryStatusEx(status: *mut MemoryStatus) -> i32;
    }

    fn memory() -> Option<MemoryStatus> {
        let mut status = MemoryStatus { length: size_of::<MemoryStatus>() as u32, load: 0, total: 0, rest: [0; 6] };
        let ok = unsafe { GlobalMemoryStatusEx(&raw mut status) } != 0;
        ok.then_some(status)
    }

    pub fn total_mb() -> u64 {
        memory().map_or(0, |status| status.total >> 20)
    }

    pub fn free_mb() -> Option<u64> {
        memory().map(|status| status.rest[0] >> 20)
    }

    pub fn image(pid: u32) -> Option<String> {
        let process = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
        if process.is_null() {
            return None;
        }
        let mut buf = [0u16; PATH_UNITS];
        let mut size = PATH_UNITS as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &raw mut size) } != 0;
        unsafe { CloseHandle(process) };
        ok.then(|| String::from_utf16_lossy(&buf[..(size as usize).min(PATH_UNITS)]))
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::{Child, Command, Stdio};

    unsafe extern "C" {
        #[link_name = "kill"]
        fn signal(pid: i32, sig: i32) -> i32;
    }

    pub struct Group(i32);

    impl Group {
        pub fn of(child: &Child) -> Option<Group> {
            i32::try_from(child.id()).ok().map(Group)
        }

        pub fn end(&self) {
            unsafe { signal(-self.0, 9) };
        }
    }

    fn ps(field: &str, pid: u32) -> Option<String> {
        let mut cmd = Command::new("ps");
        cmd.args(["-o", field, "-p", &pid.to_string()]).stderr(Stdio::null());
        // A date has to read the same whoever asks.
        if field == "lstart=" {
            cmd.env("LC_ALL", "C").env("TZ", "UTC");
        }
        let out = cmd.output().ok()?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !text.is_empty()).then_some(text)
    }

    pub fn alive(pid: u32) -> bool {
        // One that has ended stays in the list until its parent has asked how.
        ps("stat=", pid).is_some_and(|s| !s.starts_with('Z'))
    }

    #[cfg(target_os = "linux")]
    pub fn started(pid: u32) -> Option<u64> {
        const START: usize = 19;
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // The name in brackets can hold blanks and brackets itself.
        stat.rsplit_once(')')?.1.split_whitespace().nth(START)?.parse().ok()
    }

    /// Only good to compare: the time as text, made a number.
    #[cfg(not(target_os = "linux"))]
    pub fn started(pid: u32) -> Option<u64> {
        let at = ps("lstart=", pid)?;
        Some(at.bytes().fold(1u64, |sum, b| sum.wrapping_mul(31).wrapping_add(b.into())))
    }

    pub fn kill(pid: u32) {
        let _ = Command::new("kill").arg(pid.to_string()).stderr(Stdio::null()).status();
    }

    pub fn rss_mb(pid: u32) -> Option<u64> {
        ps("rss=", pid)?.parse::<u64>().ok().map(|kb| kb >> 10)
    }

    pub fn image(pid: u32) -> Option<String> {
        ps("args=", pid)
    }

    fn meminfo(what: &str) -> Option<u64> {
        let text = std::fs::read_to_string("/proc/meminfo").ok()?;
        let line = text.lines().find(|l| l.starts_with(what))?;
        line.split_whitespace().nth(1)?.parse::<u64>().ok().map(|kb| kb >> 10)
    }

    pub fn free_mb() -> Option<u64> {
        meminfo("MemAvailable:")
    }

    pub fn total_mb() -> u64 {
        meminfo("MemTotal:")
            .or_else(|| {
                let out = Command::new("sysctl").args(["-n", "hw.memsize"]).stderr(Stdio::null()).output().ok()?;
                String::from_utf8_lossy(&out.stdout).trim().parse::<u64>().ok().map(|b| b >> 20)
            })
            .unwrap_or(0)
    }
}

/// A program and all it starts, to end also what outlives it. It has to be one that `alone` was called for.
pub struct Group(imp::Group);

impl Group {
    pub fn of(child: &Child) -> Option<Group> {
        imp::Group::of(child).map(Group)
    }

    pub fn end(&self) {
        self.0.end();
    }
}

pub fn alive(pid: u32) -> bool {
    pid > 0 && imp::alive(pid)
}

/// When a process started, or nothing where that is not known.
pub fn started(pid: u32) -> Option<u64> {
    imp::started(pid)
}

pub fn kill(pid: u32) {
    if pid > 0 {
        imp::kill(pid);
    }
}

pub fn rss_mb(pid: u32) -> Option<u64> {
    imp::rss_mb(pid)
}

fn norm(text: &str) -> String {
    text.replace('\\', "/").to_lowercase()
}

pub fn belongs(image: &str, root: &Path) -> bool {
    let root = norm(&root.display().to_string());
    !root.is_empty() && norm(image).contains(&root)
}

pub fn is_ours(pid: u32, root: &Path) -> bool {
    pid > 0 && imp::image(pid).is_some_and(|image| belongs(&image, root))
}

pub fn free_port() -> Option<u16> {
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).ok()?;
    listener.local_addr().ok().map(|a| a.port())
}

pub fn total_mb() -> u64 {
    imp::total_mb()
}

/// The memory programs can still have; `None` where the system does not say.
pub fn free_mb() -> Option<u64> {
    imp::free_mb()
}

pub fn cores() -> usize {
    std::thread::available_parallelism().map_or(2, usize::from)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_from_our_folder_count_as_ours() {
        let root = Path::new("C:/Users/x/.wisply/local/bin");
        assert!(belongs("C:\\Users\\X\\.wisply\\local\\bin\\llama\\llama-server.exe", root));
        assert!(!belongs("C:\\Program Files\\other\\llama-server.exe", root));
        assert!(!belongs("anything", Path::new("")));
        assert!(!is_ours(0, root));
    }

    #[test]
    fn our_own_process_is_alive_and_has_a_size() {
        let me = std::process::id();
        assert!(alive(me));
        assert!(rss_mb(me).is_some());
        assert!(!alive(0));
    }

    #[test]
    fn the_installed_ram_is_read() {
        assert!(total_mb() >= 256);
    }

    #[test]
    fn a_free_port_is_found() {
        assert!(free_port().is_some_and(|p| p > 0));
    }
}
