//! How much of the PC a build may take: half the cores and a low priority, the lowest while a
//! game or a film fills the screen.

/// Threads of the running build (half the cores after [`gentle`]).
pub fn threads() -> usize {
    rayon::current_num_threads()
}

/// Called once by the program before it builds (`RAYON_NUM_THREADS` sets another thread count).
pub fn gentle() {
    if std::env::var_os("RAYON_NUM_THREADS").is_none() {
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let _ = rayon::ThreadPoolBuilder::new().num_threads(cores.div_ceil(2)).build_global();
    }
    lower();
}

#[cfg(windows)]
fn lower() {
    use windows_sys::Win32::System::Threading::{
        BELOW_NORMAL_PRIORITY_CLASS, GetCurrentProcess, IDLE_PRIORITY_CLASS, SetPriorityClass,
    };
    let class = if screen_is_full() { IDLE_PRIORITY_CLASS } else { BELOW_NORMAL_PRIORITY_CLASS };
    // SAFETY: the pseudo handle of this process is always valid
    unsafe { SetPriorityClass(GetCurrentProcess(), class) };
}

/// Does the window in front cover its whole monitor (game, film)?
#[cfg(windows)]
fn screen_is_full() -> bool {
    use windows_sys::Win32::Foundation::RECT;
    use windows_sys::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowRect};
    const NONE: RECT = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut w = NONE;
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, rcMonitor: NONE, rcWork: NONE, dwFlags: 0 };
    // SAFETY: both structs live here, have the size they claim, and a window that is gone only
    // makes the calls return 0
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null()
            || GetWindowRect(front, &mut w) == 0
            || GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &mut m) == 0
        {
            return false;
        }
    }
    let s = m.rcMonitor;
    w.left <= s.left && w.top <= s.top && w.right >= s.right && w.bottom >= s.bottom
}

#[cfg(unix)]
fn lower() {
    unsafe extern "C" {
        fn nice(add: std::ffi::c_int) -> std::ffi::c_int;
    }
    // SAFETY: plain libc call without pointers
    unsafe { nice(10) };
}

#[cfg(not(any(windows, unix)))]
fn lower() {}
