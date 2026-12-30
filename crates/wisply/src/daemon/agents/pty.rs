//! A hidden Windows pseudoconsole around one program. Claude Code takes text for a running session only from a
//! terminal (`claude attach <id>`), so this is the one way to write to it.

use std::ffi::{OsString, c_void};
use std::fs::File;
use std::iter::once;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;

use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateProcessW, DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT,
    InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST, PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE,
    PROCESS_INFORMATION, STARTF_USESTDHANDLES, STARTUPINFOEXW, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject,
};
use windows::core::{HRESULT, PCWSTR, PWSTR, Result};

const CLOSE_MS: u32 = 2000;

/// Columns and rows, laid out like the COORD of Windows.
#[repr(C)]
#[derive(Clone, Copy)]
struct Coord(i16, i16);

// By hand: the Console feature of the `windows` crate makes it rebuild with over 2.5 GB of memory.
#[link(name = "kernel32")]
unsafe extern "system" {
    fn CreatePseudoConsole(size: Coord, input: HANDLE, output: HANDLE, flags: u32, con: *mut isize) -> HRESULT;
    fn ResizePseudoConsole(con: isize, size: Coord) -> HRESULT;
    fn ClosePseudoConsole(con: isize);
}

pub struct Pty {
    con: isize,
    process: OwnedHandle,
    pub input: File,
}

fn raw(h: &impl AsRawHandle) -> HANDLE {
    HANDLE(h.as_raw_handle())
}

fn block(env: impl Iterator<Item = (OsString, OsString)>) -> Vec<u16> {
    let mut out: Vec<u16> = Vec::new();
    for (k, v) in env {
        out.extend(k.encode_wide().chain(once(u16::from(b'='))).chain(v.encode_wide()).chain(once(0)));
    }
    out.push(0);
    out
}

fn start(con: isize, line: &str, dir: &Path, env: &[u16]) -> Result<OwnedHandle> {
    let mut line: Vec<u16> = line.encode_utf16().chain(once(0)).collect();
    let dir: Vec<u16> = dir.as_os_str().encode_wide().chain(once(0)).collect();
    let mut size = 0usize;
    let mut made = PROCESS_INFORMATION::default();
    unsafe {
        // The first call only tells the size, by failing.
        let _ = InitializeProcThreadAttributeList(None, 1, None, &raw mut size);
        let mut room = vec![0u8; size];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        InitializeProcThreadAttributeList(Some(list), 1, None, &raw mut size)?;
        let mut info = STARTUPINFOEXW { lpAttributeList: list, ..Default::default() };
        info.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        // Empty standard handles: otherwise the child writes to the daemon's log instead of its console.
        info.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        let done = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
            Some(con as *const c_void),
            size_of::<isize>(),
            None,
            None,
        )
        .and_then(|()| {
            CreateProcessW(
                None,
                Some(PWSTR(line.as_mut_ptr())),
                None,
                None,
                false,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_UNICODE_ENVIRONMENT,
                Some(env.as_ptr().cast()),
                PCWSTR(dir.as_ptr()),
                &raw const info.StartupInfo,
                &raw mut made,
            )
        });
        DeleteProcThreadAttributeList(list);
        done?;
        drop(OwnedHandle::from_raw_handle(made.hThread.0));
        Ok(OwnedHandle::from_raw_handle(made.hProcess.0))
    }
}

/// The program and what it prints.
pub fn spawn(
    line: &str,
    dir: &Path,
    size: (i16, i16),
    env: impl Iterator<Item = (OsString, OsString)>,
) -> Result<(Pty, File)> {
    let (in_read, in_write) = std::io::pipe()?;
    let (out_read, out_write) = std::io::pipe()?;
    let mut con = 0;
    unsafe { CreatePseudoConsole(Coord(size.0, size.1), raw(&in_read), raw(&out_write), 0, &raw mut con).ok()? };
    match start(con, line, dir, &block(env)) {
        Ok(process) => Ok((
            Pty { con, process, input: File::from(OwnedHandle::from(in_write)) },
            File::from(OwnedHandle::from(out_read)),
        )),
        Err(e) => {
            drop(out_read);
            unsafe { ClosePseudoConsole(con) };
            Err(e)
        }
    }
}

impl Pty {
    pub fn resize(&self, size: (i16, i16)) {
        let _ = unsafe { ResizePseudoConsole(self.con, Coord(size.0, size.1)) };
    }

    /// If the program has ended. The console stays open behind it, so its output never does.
    pub fn over(&self) -> bool {
        unsafe { WaitForSingleObject(raw(&self.process), 0) == WAIT_OBJECT_0 }
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        unsafe {
            ClosePseudoConsole(self.con);
            WaitForSingleObject(raw(&self.process), CLOSE_MS);
            let _ = TerminateProcess(raw(&self.process), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};

    use super::*;

    #[test]
    fn a_program_in_the_hidden_console_reads_and_prints() {
        let (mut pty, mut out) =
            spawn("cmd.exe /q /k prompt $G", &std::env::temp_dir(), (80, 25), std::env::vars_os()).unwrap();
        pty.input.write_all(b"set /a 6*7\r").unwrap();
        let reader = std::thread::spawn(move || {
            let (mut all, mut buf) = (Vec::new(), [0u8; 4096]);
            while let Ok(n @ 1..) = out.read(&mut buf) {
                all.extend_from_slice(&buf[..n]);
                if all.windows(2).any(|w| w == b"42") {
                    break;
                }
            }
            String::from_utf8_lossy(&all).to_string()
        });
        let t0 = std::time::Instant::now();
        while !reader.is_finished() && t0.elapsed() < std::time::Duration::from_secs(20) {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        pty.resize((100, 30));
        drop(pty);
        let said = reader.join().unwrap();
        assert!(said.contains("42"), "{said}");
    }
}
