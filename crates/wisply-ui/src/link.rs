//! What a click on a message of Wisply opens: `wisply-open:agents/<id>`. Any web page can send such a link too, so it
//! only ever names a session to show.

pub const LINK: &str = "wisply-open:";
const ID_MAX: usize = 64;

fn known(page: &str) -> bool {
    let id =
        |id: &str| !id.is_empty() && id.len() <= ID_MAX && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');
    page == "agents" || page.strip_prefix("agents/").is_some_and(id)
}

pub fn page(arg: &str) -> Option<&str> {
    arg.strip_prefix(LINK).map(|p| p.trim_end_matches('/')).filter(|p| known(p))
}

#[cfg(windows)]
pub use sys::{hand_over, taken};

#[cfg(windows)]
mod sys {
    use std::path::PathBuf;

    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::DataExchange::{GlobalAddAtomW, GlobalDeleteAtom, GlobalGetAtomNameW};
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindowVisible, MSG, PostMessageW,
        RegisterWindowMessageW, SW_RESTORE, SetForegroundWindow, ShowWindow,
    };
    use windows::core::{BOOL, HSTRING, PWSTR, w};

    use super::known;

    const PATH_MAX: usize = 1024;

    struct Search {
        me: PathBuf,
        found: Option<HWND>,
    }

    fn exe_of(hwnd: HWND) -> Option<PathBuf> {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, Some(&raw mut pid)) };
        if pid == std::process::id() {
            return None;
        }
        let mut buf = [0u16; PATH_MAX];
        let mut len = buf.len() as u32;
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let done = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &raw mut len);
            let _ = windows::Win32::Foundation::CloseHandle(process);
            done.ok()?;
        }
        Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
    }

    unsafe extern "system" fn look(hwnd: HWND, data: LPARAM) -> BOOL {
        let search = unsafe { &mut *(data.0 as *mut Search) };
        let mut title = [0u16; 16];
        let len = unsafe { GetWindowTextW(hwnd, &mut title) } as usize;
        let ours =
            String::from_utf16_lossy(&title[..len]) == crate::TITLE && unsafe { IsWindowVisible(hwnd) }.as_bool();
        if ours && exe_of(hwnd).is_some_and(|exe| exe == search.me) {
            search.found = Some(hwnd);
        }
        BOOL::from(search.found.is_none())
    }

    fn word() -> u32 {
        unsafe { RegisterWindowMessageW(w!("WisplyOpen")) }
    }

    /// Shows the page in the window that is open already.
    pub fn hand_over(page: &str, quiet: bool) -> bool {
        let Ok(me) = std::env::current_exe() else { return false };
        let mut search = Search { me, found: None };
        let _ = unsafe { EnumWindows(Some(look), LPARAM(&raw mut search as isize)) };
        let Some(hwnd) = search.found else { return false };
        let atom = unsafe { GlobalAddAtomW(&HSTRING::from(page)) };
        if atom == 0 {
            return false;
        }
        if unsafe { PostMessageW(Some(hwnd), word(), WPARAM(atom as usize), LPARAM(0)) }.is_err() {
            unsafe { GlobalDeleteAtom(atom) };
            return false;
        }
        if !quiet {
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
        }
        true
    }

    /// The page another start of the window hands over with this message.
    pub fn taken(msg: *const std::ffi::c_void) -> Option<String> {
        let msg = unsafe { msg.cast::<MSG>().as_ref() }?;
        if msg.message != word() {
            return None;
        }
        let atom = u16::try_from(msg.wParam.0).ok()?;
        let mut buf = [0u16; 128];
        let len = unsafe { GlobalGetAtomNameW(atom, &mut buf) } as usize;
        unsafe { GlobalDeleteAtom(atom) };
        Some(String::from_utf16_lossy(&buf[..len])).filter(|p| known(p))
    }
}

#[cfg(test)]
mod tests {
    use super::page;

    #[test]
    fn a_link_names_a_session_and_nothing_else() {
        assert_eq!(page("wisply-open:agents/1a2b3c4d"), Some("agents/1a2b3c4d"));
        assert_eq!(page("wisply-open:agents/"), Some("agents"));
        for bad in [
            "agents/1",
            "wisply-open:",
            "wisply-open:settings",
            "wisply-open:agents/a/b",
            "wisply-open:agents/a\"b",
            "wisply-open://agents",
        ] {
            assert_eq!(page(bad), None, "{bad}");
        }
        assert_eq!(page(&format!("wisply-open:agents/{}", "a".repeat(65))), None);
    }
}
