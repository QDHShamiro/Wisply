//! A picture of a screen for the overlay, which draws on it. It stays in memory and only the own page can load it, once.

use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{
    BITMAPINFO, BITMAPINFOHEADER, BitBlt, CAPTUREBLT, CreateCompatibleBitmap, CreateCompatibleDC, DIB_RGB_COLORS,
    DeleteDC, DeleteObject, GetDC, GetDIBits, ReleaseDC, SRCCOPY, SelectObject,
};

pub const PATH: &str = "/shot.bmp";
const FILE_HEAD: usize = 14;
const HEAD: usize = FILE_HEAD + size_of::<BITMAPINFOHEADER>();
/// So long a window that was just hidden may still be on the screen.
const GONE: Duration = Duration::from_millis(60);

static LAST: Mutex<Option<Vec<u8>>> = Mutex::new(None);

fn head(w: i32, h: i32) -> Vec<u8> {
    let pixels = w as u32 * h as u32 * 4;
    let mut out = Vec::with_capacity(HEAD + pixels as usize);
    out.extend(b"BM");
    for n in [HEAD as u32 + pixels, 0, HEAD as u32, size_of::<BITMAPINFOHEADER>() as u32, w as u32, (-h) as u32] {
        out.extend(n.to_le_bytes());
    }
    out.extend([1, 0, 32, 0]);
    out.resize(HEAD, 0);
    out
}

/// Takes the picture of this part of the desktop, for the next look at `PATH`.
pub fn take(area: RECT) -> bool {
    let (w, h) = (area.right - area.left, area.bottom - area.top);
    if w <= 0 || h <= 0 {
        return false;
    }
    let _ = unsafe { DwmFlush() };
    thread::sleep(GONE);
    let mut file = head(w, h);
    file.resize(HEAD + w as usize * h as usize * 4, 0);
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    };
    let done = unsafe {
        let screen = GetDC(None);
        let dc = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.into());
        let copied = BitBlt(dc, 0, 0, w, h, Some(screen), area.left, area.top, SRCCOPY | CAPTUREBLT).is_ok();
        SelectObject(dc, old);
        let to = file[HEAD..].as_mut_ptr().cast();
        let read = GetDIBits(dc, bmp, 0, h as u32, Some(to), &raw mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(dc);
        ReleaseDC(None, screen);
        copied && read == h
    };
    if done {
        *LAST.lock().unwrap_or_else(|e| e.into_inner()) = Some(file);
    }
    done
}

pub fn last() -> Option<Vec<u8>> {
    LAST.lock().unwrap_or_else(|e| e.into_inner()).take()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_makes_a_picture_that_stands_upright() {
        let mut file = head(2, 2);
        assert_eq!(file.len(), HEAD);
        file.extend([1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0]);
        let img = image::load_from_memory_with_format(&file, image::ImageFormat::Bmp).unwrap().into_rgb8();
        assert_eq!((img.dimensions(), img.get_pixel(0, 0).0, img.get_pixel(1, 1).0), ((2, 2), [3, 2, 1], [12, 11, 10]));
    }

    #[test]
    fn a_picture_of_nothing_is_none() {
        assert!(!take(RECT::default()));
    }

    #[test]
    #[ignore = "needs a screen that is on"]
    fn the_screen_is_not_black() {
        assert!(take(RECT { left: 0, top: 0, right: 640, bottom: 480 }));
        assert!(last().is_some_and(|f| f[HEAD..].iter().any(|&b| b > 8)));
        assert!(last().is_none());
    }
}
