//! The small card that lies on top of everything: its place, its keys and its start with Windows. What it shows is the
//! page `overlay.html`.

use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use serde_json::{Value, json};
use tao::event_loop::EventLoopProxy;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW,
    MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, UnregisterHotKey,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, GWL_EXSTYLE, GWL_STYLE, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, HWND_TOPMOST, IsWindowVisible, MONITORINFOF_PRIMARY, MSG, PostMessageW, RegisterWindowMessageW,
    SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetForegroundWindow, SetWindowLongPtrW,
    SetWindowPos, ShowWindow, WM_HOTKEY, WS_CAPTION, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, HSTRING, w};
use wry::WebView;

use super::{Ev, OVERLAY, link, shot};

pub const TITLE: &str = "Wisply overlay";
const HOTKEY: i32 = 1;
/// So far the card stays from the edge of the screen, and so close it snaps in.
const MARGIN: i32 = 12;
const SNAP: i32 = 48;
const FRONT_EVERY: Duration = Duration::from_secs(1);
const DPI: f64 = 96.0;
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Clone, Debug, PartialEq)]
struct Spot {
    screen: String,
    right: bool,
    bottom: bool,
    x: i32,
    y: i32,
}

impl Spot {
    fn usual() -> Self {
        Self { screen: String::new(), right: true, bottom: false, x: MARGIN, y: MARGIN }
    }

    fn read(v: &Value) -> Option<Self> {
        let number = |k: &str| v[k].as_f64().map(|n| n as i32);
        Some(Self {
            screen: v["screen"].as_str()?.into(),
            right: v["right"].as_bool()?,
            bottom: v["bottom"].as_bool()?,
            x: number("x")?,
            y: number("y")?,
        })
    }

    fn write(&self) -> String {
        json!({"screen": self.screen, "right": self.right, "bottom": self.bottom, "x": self.x, "y": self.y}).to_string()
    }
}

#[derive(Clone, Copy)]
struct Area {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl From<RECT> for Area {
    fn from(r: RECT) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

impl From<Area> for RECT {
    fn from(a: Area) -> Self {
        Self { left: a.left, top: a.top, right: a.right, bottom: a.bottom }
    }
}

/// Where a card of this size stands, all of it on the screen.
fn place(area: Area, spot: &Spot, (w, h): (i32, i32), scale: f64) -> (i32, i32) {
    let px = |n: i32| (f64::from(n) * scale).round() as i32;
    let x = if spot.right { area.right - w - px(spot.x) } else { area.left + px(spot.x) };
    let y = if spot.bottom { area.bottom - h - px(spot.y) } else { area.top + px(spot.y) };
    (x.min(area.right - w).max(area.left), y.min(area.bottom - h).max(area.top))
}

/// The spot of a card that was let go here. It belongs to the sides it is closest to, so that it grows away from them.
fn spot_at(area: Area, card: Area, scale: f64, screen: String) -> Spot {
    let side = |low: i32, high: i32| {
        let far = high < low;
        let gap = (f64::from(low.min(high).max(0)) / scale).round() as i32;
        (far, if gap < SNAP { MARGIN } else { gap })
    };
    let (right, x) = side(card.left - area.left, area.right - card.right);
    let (bottom, y) = side(card.top - area.top, area.bottom - card.bottom);
    Spot { screen, right, bottom, x, y }
}

struct Screen {
    name: String,
    first: bool,
    all: Area,
    free: Area,
    scale: f64,
}

fn screen(monitor: HMONITOR) -> Option<Screen> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    unsafe { GetMonitorInfoW(monitor, (&raw mut info).cast::<MONITORINFO>()) }.ok().ok()?;
    let (mut dpi, mut same) = (DPI as u32, 0);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &raw mut dpi, &raw mut same) };
    let end = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
    Some(Screen {
        name: String::from_utf16_lossy(&info.szDevice[..end]),
        first: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        all: info.monitorInfo.rcMonitor.into(),
        free: info.monitorInfo.rcWork.into(),
        scale: f64::from(dpi) / DPI,
    })
}

unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> BOOL {
    if let Some(s) = screen(monitor) {
        unsafe { &mut *(out.0 as *mut Vec<Screen>) }.push(s);
    }
    BOOL::from(true)
}

fn screens() -> Vec<Screen> {
    let mut all: Vec<Screen> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&raw mut all as isize)) };
    all
}

/// The screen with this name, or the main one while it is not plugged in.
fn screen_named(name: &str) -> Option<Screen> {
    let mut all = screens();
    let at = all.iter().position(|s| s.name == name).or_else(|| all.iter().position(|s| s.first))?;
    Some(all.swap_remove(at))
}

/// `Ctrl+Alt+O` as Windows wants it.
fn keys(text: &str) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut mods = MOD_NOREPEAT;
    let mut parts: Vec<&str> = text.split('+').collect();
    let key = parts.pop()?;
    for part in parts {
        mods |= match part {
            "Ctrl" => MOD_CONTROL,
            "Alt" => MOD_ALT,
            "Shift" => MOD_SHIFT,
            "Win" => MOD_WIN,
            _ => return None,
        };
    }
    let code = match key.as_bytes() {
        [c] if c.is_ascii_uppercase() || c.is_ascii_digit() => u32::from(*c),
        [b'F', rest @ ..] if !rest.is_empty() => {
            0x6F + key[1..].parse::<u32>().ok().filter(|n| (1..=24).contains(n))?
        }
        _ => return None,
    };
    Some((mods, code))
}

fn auto(on: Option<&str>) -> (i32, String) {
    let (key, name) = (HSTRING::from(RUN_KEY), HSTRING::from(TITLE));
    let done = match on {
        Some("on") => {
            let Ok(me) = std::env::current_exe() else { return (1, "err: where this program lies is unknown".into()) };
            let line = HSTRING::from(format!("\"{}\" {OVERLAY}", me.display()));
            let bytes = (line.len() as u32 + 1) * 2;
            unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_SZ.0, Some(line.as_ptr().cast()), bytes) }.ok()
        }
        Some(_) => {
            let _ = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name) };
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = done {
        return (1, format!("err: {}", e.message()));
    }
    let is = unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_SZ, None, None, None) }.is_ok();
    (0, if is { "on" } else { "off" }.into())
}

/// Shows a session in the big window, the bare window without one.
fn open(id: &str) -> (i32, String) {
    let page = format!("{}agents/{id}", link::LINK);
    if link::page(&page).is_none() {
        return (2, "err: bad session id".into());
    }
    let Ok(me) = std::env::current_exe() else { return (1, "err: where this program lies is unknown".into()) };
    let done = Command::new(me.with_file_name("wisply-ui.exe")).arg(page).creation_flags(CREATE_NO_WINDOW).spawn();
    done.map_or_else(|e| (1, format!("err: {e}")), |_| (0, String::new()))
}

/// If a game or a film fills the screen this window is on.
fn full_screen(card: HWND) -> bool {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() || front == card {
        return false;
    }
    let on = unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) };
    if on != unsafe { MonitorFromWindow(card, MONITOR_DEFAULTTONEAREST) } {
        return false;
    }
    let mut class = [0u16; 16];
    let len = unsafe { GetClassNameW(front, &mut class) } as usize;
    if ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..len]).as_str()) {
        return false;
    }
    let bare = unsafe { GetWindowLongPtrW(front, GWL_STYLE) } as u32 & WS_CAPTION.0 != WS_CAPTION.0;
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(front, &raw mut r) };
    bare && screen(on).is_some_and(|s| {
        r.left <= s.all.left && r.top <= s.all.top && r.right >= s.all.right && r.bottom >= s.all.bottom
    })
}

fn word() -> u32 {
    unsafe { RegisterWindowMessageW(w!("WisplyOverlay")) }
}

/// Brings back the card that runs already, so that a second start shows it.
pub fn running() -> bool {
    let Ok(hwnd) = (unsafe { FindWindowW(None, &HSTRING::from(TITLE)) }) else { return false };
    unsafe { PostMessageW(Some(hwnd), word(), WPARAM(0), LPARAM(0)) }.is_ok()
}

/// Shows the card, also when it does not run yet.
pub fn start() -> (i32, String) {
    if running() {
        return (0, String::new());
    }
    let done =
        std::env::current_exe().and_then(|me| Command::new(me).arg(OVERLAY).creation_flags(CREATE_NO_WINDOW).spawn());
    done.map_or_else(|e| (1, format!("err: {e}")), |_| (0, String::new()))
}

/// What a message of Windows means for the card.
pub fn heard(msg: *const std::ffi::c_void) -> Option<Ev> {
    let msg = unsafe { msg.cast::<MSG>().as_ref() }?;
    if msg.message == WM_HOTKEY {
        return Some(Ev::Toggle);
    }
    (msg.message == word()).then_some(Ev::Show)
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// Looks again and again if a full screen game came to the front or went.
pub fn watch(proxy: EventLoopProxy<Ev>) {
    thread::spawn(move || {
        loop {
            thread::sleep(FRONT_EVERY);
            if !BUSY.swap(true, Ordering::Relaxed) && proxy.send_event(Ev::Front).is_err() {
                return;
            }
        }
    });
}

pub struct Card {
    hwnd: HWND,
    spot: Spot,
    size: (f64, f64),
    on: bool,
    placed: bool,
    under_games: bool,
    covered: bool,
    grab: Option<(POINT, RECT)>,
    /// The screen that lies as a picture below the pens of the page. The window fills it then.
    shot: Option<Area>,
}

impl Card {
    pub fn new(hwnd: isize) -> Self {
        Self {
            hwnd: HWND(hwnd as *mut _),
            spot: Spot::usual(),
            size: (0.0, 0.0),
            on: true,
            placed: false,
            under_games: false,
            covered: false,
            grab: None,
            shot: None,
        }
    }

    fn rect(&self) -> RECT {
        let mut r = RECT::default();
        let _ = unsafe { GetWindowRect(self.hwnd, &raw mut r) };
        r
    }

    /// Puts the card where it belongs, also after a screen went or changed.
    pub fn settle(&self) {
        if let Some(a) = self.shot {
            let (w, h) = (a.right - a.left, a.bottom - a.top);
            let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), a.left, a.top, w, h, SWP_NOACTIVATE) };
            return;
        }
        if self.grab.is_some() || self.size.0 < 1.0 {
            return;
        }
        let Some(s) = screen_named(&self.spot.screen) else { return };
        let size = ((self.size.0 * s.scale).ceil() as i32, (self.size.1 * s.scale).ceil() as i32);
        let (x, y) = place(s.free, &self.spot, size, s.scale);
        let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, size.0, size.1, SWP_NOACTIVATE) };
    }

    /// Shows or hides the window as it should be right now.
    fn turn(&self, view: &WebView) {
        let show = self.on && self.placed && !self.covered;
        if show == unsafe { IsWindowVisible(self.hwnd) }.as_bool() {
            return;
        }
        if show {
            // The window library asks for a button in the taskbar, and that wish wins over the tool window.
            unsafe {
                let style = GetWindowLongPtrW(self.hwnd, GWL_EXSTYLE) & !(WS_EX_APPWINDOW.0 as isize);
                SetWindowLongPtrW(self.hwnd, GWL_EXSTYLE, style | WS_EX_TOOLWINDOW.0 as isize);
            }
        }
        let _ = view.set_visible(show);
        let _ = unsafe { ShowWindow(self.hwnd, if show { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        if show {
            self.settle();
            let _ = view.evaluate_script("window.dispatchEvent(new Event('shown'))");
        }
    }

    pub fn show(&mut self, on: bool, view: &WebView) {
        self.on = on;
        self.turn(view);
    }

    pub fn toggle(&mut self, view: &WebView) {
        self.show(!self.on, view);
    }

    pub fn front(&mut self, view: &WebView) {
        BUSY.store(false, Ordering::Relaxed);
        if self.shot.is_some() {
            return;
        }
        let full = full_screen(self.hwnd);
        self.covered = full && self.under_games;
        self.turn(view);
        if full && !self.covered {
            // A game in full screen lies on top as well, whoever asks last wins.
            let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
            let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
        }
    }

    fn drag(&self) {
        let Some((from, start)) = self.grab else { return };
        let mut now = POINT::default();
        if unsafe { GetCursorPos(&raw mut now) }.is_ok() {
            let (x, y) = (start.left + now.x - from.x, start.top + now.y - from.y);
            let _ = unsafe { SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOACTIVATE | SWP_NOSIZE) };
        }
    }

    fn drop(&mut self) -> Option<String> {
        self.drag();
        self.grab.take()?;
        let r = self.rect();
        let middle = POINT { x: i32::midpoint(r.left, r.right), y: i32::midpoint(r.top, r.bottom) };
        let s = screen(unsafe { MonitorFromPoint(middle, MONITOR_DEFAULTTONEAREST) })?;
        self.spot = spot_at(s.free, r.into(), s.scale, s.name);
        self.settle();
        Some(self.spot.write())
    }

    /// Takes a picture of the screen without the card, or of the next screen, and lays the window over it.
    fn shoot(&mut self, next: bool, view: &WebView) -> (i32, String) {
        let all = screens();
        let on = screen(unsafe { MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST) });
        let at = all.iter().position(|s| on.as_ref().is_some_and(|o| o.name == s.name)).unwrap_or(0);
        let Some(s) = all.get((at + usize::from(next)) % all.len().max(1)) else {
            return (1, "err: no screen was found".into());
        };
        let _ = unsafe { ShowWindow(self.hwnd, SW_HIDE) };
        let done = shot::take(s.all.into());
        if done {
            self.shot = Some(s.all);
        }
        self.settle();
        let _ = unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
        if !done {
            return (1, "err: Windows gave no picture of the screen".into());
        }
        let _ = unsafe { SetForegroundWindow(self.hwnd) };
        let _ = view.focus();
        (0, all.len().to_string())
    }

    /// The keys belong to the thread of the window, so only the event loop may set them.
    fn keys(text: &str) -> (i32, String) {
        let _ = unsafe { UnregisterHotKey(None, HOTKEY) };
        if text.is_empty() {
            return (0, String::new());
        }
        let Some((mods, key)) = keys(text) else { return (2, "err: these keys do not work here".into()) };
        match unsafe { RegisterHotKey(None, HOTKEY, mods, key) } {
            Ok(()) => (0, text.into()),
            Err(_) => (1, format!("err: another program uses {text} already")),
        }
    }

    pub fn run(&mut self, argv: &[String], view: &WebView) -> (i32, String) {
        let arg = argv.get(2).map(String::as_str);
        let fine = || (0, String::new());
        match argv.get(1).map_or("", String::as_str) {
            "place" => {
                let v: Value = arg.and_then(|a| serde_json::from_str(a).ok()).unwrap_or_default();
                let (Some(w), Some(h)) = (v["w"].as_f64(), v["h"].as_f64()) else {
                    return (2, "err: a place needs a size".into());
                };
                self.size = (w, h);
                self.shot = None;
                self.spot = Spot::read(&v["spot"]).unwrap_or_else(Spot::usual);
                self.settle();
                self.placed = true;
                self.turn(view);
                fine()
            }
            "grab" => {
                let mut at = POINT::default();
                if unsafe { GetCursorPos(&raw mut at) }.is_ok() {
                    self.grab = Some((at, self.rect()));
                }
                fine()
            }
            "move" => {
                self.drag();
                fine()
            }
            "drop" => self.drop().map_or_else(|| (1, "err: nothing was held".into()), |spot| (0, spot)),
            "hide" => {
                self.show(false, view);
                fine()
            }
            "games" => {
                self.under_games = arg == Some("under");
                fine()
            }
            "shot" => self.shoot(arg == Some("next"), view),
            "keys" => Self::keys(arg.unwrap_or_default()),
            "auto" => auto(arg),
            "open" => open(arg.unwrap_or_default()),
            _ => (2, "err: the overlay does not know this".into()),
        }
    }
}

/// The settings and what was looked at are shared with the big window, also when the card runs as a program of its own.
pub fn store() -> Option<PathBuf> {
    Some(std::env::current_exe().ok()?.with_file_name("wisply-ui.exe.WebView2"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Area = Area { left: 0, top: 0, right: 1920, bottom: 1040 };

    #[test]
    fn the_card_grows_away_from_its_corner_and_stays_on_the_screen() {
        let spot = Spot { right: true, bottom: true, ..Spot::usual() };
        assert_eq!(place(SCREEN, &spot, (300, 200), 1.0), (1608, 828));
        assert_eq!(place(SCREEN, &spot, (400, 600), 1.0), (1508, 428));
        assert_eq!(place(SCREEN, &spot, (300, 200), 1.5), (1602, 822));
        let lost = Spot { x: 5000, y: 5000, ..Spot::usual() };
        assert_eq!(place(SCREEN, &lost, (300, 200), 1.0), (0, 840));
        assert_eq!(place(SCREEN, &Spot::usual(), (300, 2000), 1.0).1, 0);
    }

    #[test]
    fn a_card_let_go_snaps_in_near_an_edge_and_comes_back_to_the_same_place() {
        let at = |x: i32, y: i32| {
            let card = Area { left: x, top: y, right: x + 300, bottom: y + 200 };
            let spot = spot_at(SCREEN, card, 1.0, "A".into());
            (place(SCREEN, &spot, (300, 200), 1.0), spot)
        };
        assert_eq!(at(20, 800), ((12, 828), Spot { screen: "A".into(), right: false, bottom: true, x: 12, y: 12 }));
        assert_eq!(at(700, 300).0, (700, 300));
        assert_eq!(at(1900, -50).0, (1608, 12));
    }

    #[test]
    fn a_spot_survives_the_page() {
        let spot = Spot { screen: r"\\.\DISPLAY2".into(), right: false, bottom: true, x: 12, y: 300 };
        assert_eq!(Spot::read(&serde_json::from_str(&spot.write()).unwrap()), Some(spot));
        assert_eq!(Spot::read(&Value::Null), None);
    }

    #[test]
    fn keys_are_read_as_the_page_writes_them() {
        assert_eq!(keys("Ctrl+Alt+O"), Some((MOD_NOREPEAT | MOD_CONTROL | MOD_ALT, 0x4F)));
        assert_eq!(keys("F9"), Some((MOD_NOREPEAT, 0x78)));
        for bad in ["", "Ctrl+", "Ctrl+o", "Hyper+A", "F25", "F0", "Ctrl+Enter"] {
            assert_eq!(keys(bad), None, "{bad}");
        }
    }
}
