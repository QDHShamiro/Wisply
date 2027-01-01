//! Types into the terminal this process sits in, as if the user did: the words from the phone or the window.

use std::io;

#[cfg(windows)]
pub fn keys(text: &str, enter: bool) -> io::Result<()> {
    use std::time::Duration;
    /// A text and Enter that come at the same time read as a line break.
    const REST: Duration = Duration::from_millis(150);
    const ENTER: &str = "\r";

    let console = std::fs::OpenOptions::new().read(true).write(true).open("CONIN$")?;
    win::write(&console, text)?;
    if enter {
        std::thread::sleep(REST);
        win::write(&console, ENTER)?;
    }
    Ok(())
}

#[cfg(unix)]
pub fn keys(_: &str, _: bool) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}

#[cfg(windows)]
mod win {
    use std::ffi::c_void;
    use std::fs::File;
    use std::io;
    use std::os::windows::io::AsRawHandle;

    const KEY: u16 = 1;
    const CTRL: u32 = 8;
    /// The input of a console takes a limited number of keys at once.
    const PART: usize = 1000;

    /// A key event in the form of the console.
    #[repr(C)]
    struct Event {
        kind: u16,
        down: i32,
        times: u16,
        key: u16,
        scan: u16,
        letter: u16,
        held: u32,
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn WriteConsoleInputW(console: *mut c_void, events: *const Event, count: u32, written: *mut u32) -> i32;
    }

    fn event(letter: u16) -> Event {
        let (key, scan, held) = match letter {
            0x0d => (0x0d, 0x1c, 0),
            0x1b => (0x1b, 0x01, 0),
            // A new line is Ctrl+J.
            0x0a => (0x4a, 0x24, CTRL),
            _ => (0, 0, 0),
        };
        Event { kind: KEY, down: 1, times: 1, key, scan, letter, held }
    }

    pub fn write(console: &File, text: &str) -> io::Result<()> {
        let events: Vec<Event> = text.encode_utf16().map(event).collect();
        for part in events.chunks(PART) {
            let (count, mut written) = (part.len() as u32, 0);
            let done = unsafe { WriteConsoleInputW(console.as_raw_handle(), part.as_ptr(), count, &raw mut written) };
            if done == 0 {
                return Err(io::Error::last_os_error());
            }
            if written < count {
                return Err(io::ErrorKind::WriteZero.into());
            }
        }
        Ok(())
    }
}
