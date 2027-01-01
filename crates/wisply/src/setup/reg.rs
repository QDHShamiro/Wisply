use std::ffi::c_void;
use std::io;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, LPARAM, WPARAM};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WRITE, REG_EXPAND_SZ, REG_OPTION_NON_VOLATILE, REG_SZ,
    REG_VALUE_TYPE, RRF_RT_REG_SZ, RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW,
    RegQueryValueExW, RegSetValueExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};
use windows::core::{HSTRING, PCWSTR, w};

use super::place::{HOST_NAME, gecko_host_json, host_json};
use crate::browsers;
use wisply_pc::notify::{APP, LINK};

const BROADCAST_MS: u32 = 2000;

struct Key(HKEY);

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn create(path: &str) -> io::Result<Key> {
    let mut key = HKEY::default();
    let path = HSTRING::from(path);
    unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            &path,
            None,
            None,
            REG_OPTION_NON_VOLATILE,
            KEY_READ | KEY_WRITE,
            None,
            &raw mut key,
            None,
        )
    }
    .ok()
    .map_err(io::Error::other)?;
    Ok(Key(key))
}

fn wide(text: &str) -> Vec<u8> {
    text.encode_utf16().chain(std::iter::once(0)).flat_map(u16::to_le_bytes).collect()
}

fn set(key: &Key, name: PCWSTR, kind: REG_VALUE_TYPE, text: &str) -> io::Result<()> {
    unsafe { RegSetValueExW(key.0, name, None, kind, Some(&wide(text))) }.ok().map_err(io::Error::other)
}

fn get(key: &Key, name: PCWSTR) -> io::Result<Option<(String, REG_VALUE_TYPE)>> {
    let mut kind = REG_VALUE_TYPE::default();
    let mut size = 0u32;
    let first = unsafe { RegQueryValueExW(key.0, name, None, Some(&raw mut kind), None, Some(&raw mut size)) };
    if first == ERROR_FILE_NOT_FOUND {
        return Ok(None);
    }
    first.ok().map_err(io::Error::other)?;
    let mut buf = vec![0u8; size as usize];
    unsafe { RegQueryValueExW(key.0, name, None, Some(&raw mut kind), Some(buf.as_mut_ptr()), Some(&raw mut size)) }
        .ok()
        .map_err(io::Error::other)?;
    let units: Vec<u16> = buf[..size as usize].as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    let text = String::from_utf16_lossy(&units).trim_end_matches('\0').to_string();
    Ok(Some((text, kind)))
}

fn host_key(base: &str) -> String {
    format!(r"{base}\NativeMessagingHosts\{HOST_NAME}")
}

/// Every registry base once, and whether Firefox reads it (Software\Mozilla and the forks' keys).
fn bases() -> Vec<(&'static str, bool)> {
    let mut all: Vec<(&str, bool)> =
        browsers::all().iter().flat_map(|b| b.hosts.iter().map(|h| (*h, b.gecko()))).collect();
    all.sort_unstable();
    all.dedup_by_key(|(base, _)| *base);
    all
}

pub fn register(home: &Path, _installed: &[&str]) -> Vec<&'static str> {
    let chromium = host_json(home).display().to_string();
    let firefox = gecko_host_json(home).display().to_string();
    let done: Vec<&str> = bases()
        .into_iter()
        .filter(|(base, gecko)| {
            let target = if *gecko { &firefox } else { &chromium };
            create(&host_key(base)).and_then(|k| set(&k, PCWSTR::null(), REG_SZ, target)).is_ok()
        })
        .map(|(base, _)| base)
        .collect();
    browsers::all().iter().filter(|b| b.hosts.iter().any(|h| done.contains(h))).map(|b| b.name).collect()
}

const ICON: &[u8] = include_bytes!("../../../wisply-ui/icons/256.png");
const APPS: &str = r"Software\Classes\AppUserModelId";
const CLASSES: &str = r"Software\Classes";

/// Tells Windows who the messages are from and what a click on one opens.
pub fn register_messages(home: &Path) -> io::Result<()> {
    let icon = home.join("icon.png");
    std::fs::write(&icon, ICON)?;
    let app = create(&format!(r"{APPS}\{APP}"))?;
    set(&app, w!("DisplayName"), REG_SZ, "Wisply")?;
    set(&app, w!("IconUri"), REG_SZ, &icon.display().to_string())?;
    let link = create(&format!(r"{CLASSES}\{LINK}"))?;
    set(&link, PCWSTR::null(), REG_SZ, "URL:Wisply")?;
    set(&link, w!("URL Protocol"), REG_SZ, "")?;
    let window = home.join("bin").join("wisply-ui.exe");
    let command = create(&format!(r"{CLASSES}\{LINK}\shell\open\command"))?;
    set(&command, PCWSTR::null(), REG_SZ, &format!("\"{}\" \"%1\"", window.display()))
}

pub fn unregister() {
    for part in [r"\shell\open\command", r"\shell\open", r"\shell", ""] {
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{CLASSES}\{LINK}{part}"))) };
    }
    let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(format!(r"{APPS}\{APP}"))) };
    for (base, _) in bases() {
        let full = HSTRING::from(host_key(base));
        let _ = unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &full) };
    }
}

fn read(root: HKEY, path: &str, name: &str) -> Option<String> {
    let mut size = 0u32;
    let (path, name) = (HSTRING::from(path), HSTRING::from(name));
    let ask = |buf: Option<*mut c_void>, size: &mut u32| unsafe {
        RegGetValueW(root, &path, &name, RRF_RT_REG_SZ, None, buf, Some(size))
    };
    ask(None, &mut size).ok().ok()?;
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    ask(Some(buf.as_mut_ptr().cast()), &mut size).ok().ok()?;
    let text = String::from_utf16_lossy(&buf).trim_end_matches('\0').trim().trim_matches('"').to_string();
    (!text.is_empty()).then_some(text)
}

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Starts `line` at every sign-in of this user (`Some`), or removes the entry (`None`, fine when there is none).
pub fn run_entry(name: &str, line: Option<&str>) -> io::Result<()> {
    let key = create(RUN_KEY)?;
    let name = HSTRING::from(name);
    match line {
        Some(line) => set(&key, PCWSTR(name.as_ptr()), REG_SZ, line),
        None => match unsafe { RegDeleteValueW(key.0, &name) } {
            e if e == ERROR_FILE_NOT_FOUND => Ok(()),
            e => e.ok().map_err(io::Error::other),
        },
    }
}

/// The region the user picked in Windows, like `de-DE`.
pub fn locale() -> Option<String> {
    read(HKEY_CURRENT_USER, r"Control Panel\International", "LocaleName")
}

const OPERA_KEY: &str = r"Software\Opera Software";
const APP_PATHS: &str = r"Software\Microsoft\Windows\CurrentVersion\App Paths";

pub fn browser_path(name: &str) -> Option<PathBuf> {
    let last = |value: &str| read(HKEY_CURRENT_USER, OPERA_KEY, value).map(|dir| PathBuf::from(dir).join("opera.exe"));
    match name {
        "opera" => return last("Last Stable Install Path"),
        "opera-gx" => return last("Last Opera GX Stable Install Path"),
        _ => {}
    }
    let file = browsers::get(name)?.exes.first()?.rsplit('\\').next()?;
    [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE]
        .into_iter()
        .filter_map(|root| read(root, &format!(r"{APP_PATHS}\{file}"), ""))
        .map(PathBuf::from)
        .find(|path| browsers::from_exe(&path.to_string_lossy()) == Some(name))
}

pub fn path_has(path: &str, dir: &Path) -> bool {
    let want = dir.display().to_string().trim_end_matches('\\').to_lowercase();
    path.split(';').any(|p| p.trim_end_matches('\\').to_lowercase() == want)
}

/// The PATH with this folder first, or without it.
fn led(path: &str, dir: &Path, lead: bool) -> String {
    let first = lead.then(|| dir.display().to_string());
    let others = path.split(';').filter(|p| !p.is_empty() && !path_has(p, dir)).map(String::from);
    first.into_iter().chain(others).collect::<Vec<_>>().join(";")
}

/// Puts this folder first on the PATH of the user. The one of the whole PC still comes before it.
pub fn lead_path(dir: &Path) -> io::Result<()> {
    change_path(|cur| Some(led(cur, dir, true))).map(|_| ())
}

pub fn leave_path(dir: &Path) -> io::Result<()> {
    change_path(|cur| path_has(cur, dir).then(|| led(cur, dir, false))).map(|_| ())
}

pub fn add_to_path(exe: &Path) -> io::Result<Option<PathBuf>> {
    let Some(dir) = exe.parent() else { return Ok(None) };
    let add = |cur: &str| {
        let parts = cur.split(';').filter(|p| !p.is_empty()).map(String::from);
        (!path_has(cur, dir)).then(|| parts.chain([dir.display().to_string()]).collect::<Vec<_>>().join(";"))
    };
    Ok(change_path(add)?.then(|| dir.to_path_buf()))
}

/// Writes the PATH of the user anew and tells the running programs, if `to` makes another one out of it.
fn change_path(to: impl FnOnce(&str) -> Option<String>) -> io::Result<bool> {
    let key = create("Environment")?;
    let (cur, kind) = get(&key, w!("Path"))?.unwrap_or((String::new(), REG_EXPAND_SZ));
    let Some(path) = to(&cur).filter(|path| *path != cur) else { return Ok(false) };
    set(&key, w!("Path"), kind, &path)?;
    let env = w!("Environment");
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            WPARAM(0),
            LPARAM(env.as_ptr() as isize),
            SMTO_ABORTIFHUNG,
            BROADCAST_MS,
            None,
        )
    };
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn path_entries_match_without_case_or_trailing_slash() {
        let dir = Path::new(r"C:\Users\x\.wisply\bin");
        assert!(path_has(r"C:\Windows;c:\users\X\.wisply\bin\;D:\y", dir));
        assert!(!path_has(r"C:\Windows;C:\Users\x\.wisply\bin2", dir));
        assert_eq!(wide("A"), vec![65, 0, 0, 0]);
        let (before, lead) = (r"%X%\npm;C:\y", r"C:\Users\x\.wisply\bin;%X%\npm;C:\y");
        assert_eq!(led(before, dir, true), lead);
        assert_eq!(led(&format!(r"{before};c:\users\x\.wisply\bin\"), dir, true), lead, "only once, and first");
        assert_eq!((led(lead, dir, true), led(lead, dir, false)), (lead.to_string(), before.to_string()));
    }

    #[test]
    fn every_browser_gets_a_host_key_and_shared_keys_are_written_once() {
        let all = bases();
        for base in [r"Software\Google\Chrome", r"Software\Vivaldi", r"Software\Microsoft\Edge", r"Software\Chromium"] {
            assert_eq!(all.iter().filter(|b| b.0 == base).count(), 1, "{base}");
        }
        assert_eq!(
            all.iter().filter(|b| b.0 == r"Software\Mozilla").collect::<Vec<_>>(),
            [&(r"Software\Mozilla", true)]
        );
        assert!(all.contains(&(r"Software\Google\Chrome", false)));
        assert_eq!(host_key(r"Software\Vivaldi"), format!(r"Software\Vivaldi\NativeMessagingHosts\{HOST_NAME}"));
        assert_eq!(browser_path("no-such-browser"), None);
        assert!(read(HKEY_CURRENT_USER, "Environment", "Path").is_none_or(|p| !p.is_empty()));
    }
}
