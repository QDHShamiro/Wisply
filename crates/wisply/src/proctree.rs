#[cfg(windows)]
mod sys {
    use std::ffi::c_void;
    use std::path::Path;

    type RawHandle = *mut c_void;

    const SNAP_PROCESS: u32 = 2;
    const QUERY_LIMITED: u32 = 0x1000;
    const NAME_UNITS: usize = 260;
    const PATH_UNITS: usize = 1024;
    const CLIMB: usize = 6;
    // The browser starts the small program, and that one starts the full one: neither of them is the browser.
    const WRAPPERS: &[&str] = &["cmd.exe", "conhost.exe", "wisply.exe", "wisply-full.exe"];

    #[repr(C)]
    struct Entry {
        size: u32,
        usage: u32,
        pid: u32,
        heap: usize,
        module: u32,
        threads: u32,
        parent: u32,
        priority: i32,
        flags: u32,
        file: [u16; NAME_UNITS],
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn CreateToolhelp32Snapshot(flags: u32, pid: u32) -> RawHandle;
        fn Process32FirstW(snap: RawHandle, entry: *mut Entry) -> i32;
        fn Process32NextW(snap: RawHandle, entry: *mut Entry) -> i32;
        fn OpenProcess(access: u32, inherit: i32, pid: u32) -> RawHandle;
        fn QueryFullProcessImageNameW(process: RawHandle, flags: u32, buf: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: RawHandle) -> i32;
    }

    pub struct Proc {
        pub pid: u32,
        pub parent: u32,
        pub file: String,
    }

    pub fn list() -> Vec<Proc> {
        let snap = unsafe { CreateToolhelp32Snapshot(SNAP_PROCESS, 0) };
        if snap.is_null() || snap as isize == -1 {
            return Vec::new();
        }
        let mut entry: Entry = unsafe { std::mem::zeroed() };
        entry.size = size_of::<Entry>() as u32;
        let mut out = Vec::new();
        let mut more = unsafe { Process32FirstW(snap, &raw mut entry) } != 0;
        while more {
            let len = entry.file.iter().position(|u| *u == 0).unwrap_or(NAME_UNITS);
            out.push(Proc {
                pid: entry.pid,
                parent: entry.parent,
                file: String::from_utf16_lossy(&entry.file[..len]).to_lowercase(),
            });
            more = unsafe { Process32NextW(snap, &raw mut entry) } != 0;
        }
        unsafe { CloseHandle(snap) };
        out
    }

    pub fn path(pid: u32) -> String {
        let process = unsafe { OpenProcess(QUERY_LIMITED, 0, pid) };
        if process.is_null() {
            return String::new();
        }
        let mut buf = [0u16; PATH_UNITS];
        let mut size = PATH_UNITS as u32;
        let ok = unsafe { QueryFullProcessImageNameW(process, 0, buf.as_mut_ptr(), &raw mut size) };
        unsafe { CloseHandle(process) };
        if ok == 0 { String::new() } else { String::from_utf16_lossy(&buf[..(size as usize).min(PATH_UNITS)]) }
    }

    pub fn starter_of(procs: &[Proc], me: u32) -> Option<&Proc> {
        let own = procs.iter().find(|p| p.pid == me)?;
        let mut at = own;
        for _ in 0..CLIMB {
            let up = procs.iter().find(|p| p.pid == at.parent && p.pid != at.pid)?;
            if up.file != own.file && !WRAPPERS.contains(&up.file.as_str()) {
                return Some(up);
            }
            at = up;
        }
        None
    }

    pub fn starter() -> String {
        let procs = list();
        starter_of(&procs, std::process::id())
            .map(|p| {
                let full = path(p.pid);
                if full.is_empty() { p.file.clone() } else { full }
            })
            .unwrap_or_default()
    }

    pub fn runs_under(dir: &Path, file: &str) -> bool {
        let want = dir.to_string_lossy().to_lowercase();
        list().iter().filter(|p| p.file == file).any(|p| counts(&path(p.pid).to_lowercase(), &want))
    }

    /// A process whose path can't be read (it is starting or ending) counts, so nothing is stopped by mistake.
    fn counts(full: &str, want: &str) -> bool {
        full.is_empty() || full.starts_with(want)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        fn p(pid: u32, parent: u32, file: &str) -> Proc {
            Proc { pid, parent, file: file.into() }
        }

        #[test]
        fn the_starter_is_the_first_program_above_the_shell() {
            let procs = [
                p(1, 0, "explorer.exe"),
                p(10, 1, "opera.exe"),
                p(11, 10, "cmd.exe"),
                p(12, 11, "wisply-full.exe"),
                p(13, 12, "wisply-full.exe"),
                p(14, 1, "vivaldi.exe"),
                p(16, 14, "wisply.exe"),
                p(15, 16, "wisply-full.exe"),
                p(20, 20, "loop.exe"),
            ];
            assert_eq!(starter_of(&procs, 12).map(|x| x.pid), Some(10));
            assert_eq!(starter_of(&procs, 15).map(|x| x.pid), Some(14));
            assert_eq!(starter_of(&procs, 13).map(|x| x.pid), Some(10));
            assert_eq!(starter_of(&procs, 10).map(|x| x.pid), Some(1));
            assert!(starter_of(&procs, 1).is_none());
            assert!(starter_of(&procs, 20).is_none());
            assert!(starter_of(&procs, 99).is_none());
        }

        #[test]
        fn this_test_runs_and_has_a_starter() {
            let me = std::env::current_exe().unwrap();
            let file = me.file_name().unwrap().to_string_lossy().to_lowercase();
            assert!(runs_under(me.parent().unwrap(), &file));
            assert!(!starter().is_empty());
        }

        // Pure, because test runners start and end processes of this name all the time.
        #[test]
        fn only_programs_in_that_folder_or_unreadable_ones_count() {
            let want = r"q:\no\such\folder";
            assert!(counts(r"q:\no\such\folder\wisply.exe", want));
            assert!(counts("", want));
            assert!(!counts(r"c:\users\me\.wisply\bin\wisply.exe", want));
        }
    }
}

#[cfg(windows)]
pub use sys::{Proc, list, runs_under, starter};

#[cfg(target_os = "linux")]
pub fn starter() -> String {
    let parent = std::os::unix::process::parent_id();
    std::fs::read_link(format!("/proc/{parent}/exe")).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(all(unix, not(target_os = "linux")))]
pub fn starter() -> String {
    use std::process::{Command, Stdio};
    let parent = std::os::unix::process::parent_id().to_string();
    Command::new("ps")
        .args(["-o", "comm=", "-p", &parent])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default()
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn this_test_has_a_starter() {
        assert!(!super::starter().is_empty());
    }
}
