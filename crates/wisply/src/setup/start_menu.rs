//! The "Wisply" entry in the Start menu: press the Windows key, type Wisply, and the window opens.

use std::path::{Path, PathBuf};

use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IPersistFile,
};
use windows::Win32::UI::Shell::{FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink};
use windows::core::{HSTRING, Interface, Result, w};

fn entry() -> Result<PathBuf> {
    let raw = unsafe { SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)? };
    let dir = unsafe { raw.to_string() };
    unsafe { CoTaskMemFree(Some(raw.as_ptr().cast())) };
    Ok(PathBuf::from(dir?).join("Wisply.lnk"))
}

fn write(link: &Path, app: &Path) -> Result<()> {
    unsafe {
        // Already started in another mode is fine too: the shortcut needs any COM at all.
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        shell.SetPath(&HSTRING::from(app))?;
        if let Some(dir) = app.parent() {
            shell.SetWorkingDirectory(&HSTRING::from(dir))?;
        }
        shell.SetIconLocation(&HSTRING::from(app), 0)?;
        shell.SetDescription(w!("Projects, notes, to-dos, the graph and what every AI session does"))?;
        shell.cast::<IPersistFile>()?.Save(&HSTRING::from(link), true)
    }
}

/// Writes the entry for the window at `app`; true when there was none before.
pub fn add(app: &Path) -> Result<bool> {
    let link = entry()?;
    let new = !link.is_file();
    write(&link, app).map(|()| new)
}

pub fn remove() -> bool {
    entry().is_ok_and(|link| std::fs::remove_file(link).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::STGM_READ;

    #[test]
    fn the_entry_starts_the_window() {
        let dir = std::env::temp_dir().join(format!("wisply-start-menu-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (link, app) = (dir.join("Wisply.lnk"), dir.join("wisply-ui.exe"));
        std::fs::write(&app, "").unwrap();
        write(&link, &app).unwrap();
        let mut found = [0u16; 512];
        unsafe {
            let shell: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shell.cast::<IPersistFile>().unwrap().Load(&HSTRING::from(link.as_path()), STGM_READ).unwrap();
            shell.GetPath(&mut found, std::ptr::null_mut(), 0).unwrap();
        }
        let end = found.iter().position(|c| *c == 0).unwrap();
        let path = PathBuf::from(String::from_utf16_lossy(&found[..end]));
        assert_eq!(std::fs::canonicalize(path).unwrap(), std::fs::canonicalize(&app).unwrap());
        assert!(entry().unwrap().ends_with("Programs/Wisply.lnk"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
