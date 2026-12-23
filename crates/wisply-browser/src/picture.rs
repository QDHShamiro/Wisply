//! A picture of a page where no debugger takes it (macOS, Linux): the engine draws the page itself, seen or not.

#[cfg(not(windows))]
use wry::WebView;

/// Left, top, width and height of a part of the view, in page pixels.
pub type Area = [f64; 4];

/// The part of `area` that is in view. None when nothing of it is.
pub fn within([x, y, w, h]: Area, (view_w, view_h): (f64, f64)) -> Option<Area> {
    let (left, top) = (x.max(0.0), y.max(0.0));
    let (wide, high) = ((x + w).min(view_w) - left, (y + h).min(view_h) - top);
    (wide >= 1.0 && high >= 1.0).then_some([left, top, wide, high])
}

/// Where `area` of a page in Safari is in a picture of its whole window that is `wide` pixels wide. `size` is the page's
/// width and height, then the window's. The page fills the window from the lower right corner: the toolbar is above it,
/// perhaps the sidebar left of it.
#[cfg(any(target_os = "macos", test))]
pub fn cut([inner_w, inner_h, outer_w, outer_h]: [f64; 4], wide: f64, area: Option<Area>) -> Area {
    let zoom = zoom(inner_w, outer_w);
    let scale = wide / outer_w.max(1.0);
    let [x, y, w, h] = area.unwrap_or([0.0, 0.0, inner_w, inner_h]).map(|v| v * zoom);
    let (left, top) = (outer_w - inner_w * zoom, outer_h - inner_h * zoom);
    [left + x, top + y, w, h].map(|v| (v * scale).round().max(0.0))
}

/// How far the user enlarged the page. Safari does not say it, but it has only these steps.
#[cfg(any(target_os = "macos", test))]
fn zoom(inner_w: f64, outer_w: f64) -> f64 {
    const STEPS: [f64; 10] = [0.5, 0.75, 0.85, 1.15, 1.25, 1.5, 1.75, 2.0, 2.5, 3.0];
    let is = outer_w / inner_w.max(1.0);
    STEPS.into_iter().find(|step| (is - step).abs() < step * 0.003).unwrap_or(1.0)
}

/// The width of a PNG picture, from its first bytes.
#[cfg(any(target_os = "macos", test))]
pub fn png_width(png: &[u8]) -> Option<f64> {
    let side = png.starts_with(b"\x89PNG").then(|| png.get(16..20))??;
    side.try_into().ok().map(|bytes| f64::from(u32::from_be_bytes(bytes)))
}

#[cfg(target_os = "linux")]
pub fn take(view: &WebView, area: Option<Area>, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
    use cairo::{Content, Context, Surface};
    use webkit2gtk::{SnapshotOptions, SnapshotRegion, WebViewExt, gio};
    use wry::WebViewExtUnix;

    fn cut(page: Surface, area: Option<Area>) -> Result<Surface, cairo::Error> {
        let Some([x, y, w, h]) = area else { return Ok(page) };
        let part = page.create_similar(Content::ColorAlpha, w.ceil() as i32, h.ceil() as i32)?;
        let pen = Context::new(&part)?;
        pen.set_source_surface(&page, -x, -y)?;
        pen.paint()?;
        Ok(part)
    }

    view.webview().snapshot(SnapshotRegion::Visible, SnapshotOptions::NONE, gio::Cancellable::NONE, move |got| {
        done(got.map_err(|e| e.to_string()).and_then(|page| {
            let mut png = Vec::new();
            cut(page, area).map_err(|e| e.to_string())?.write_to_png(&mut png).map_err(|e| e.to_string())?;
            Ok(png)
        }));
    });
}

#[cfg(target_os = "macos")]
pub fn take(view: &WebView, area: Option<Area>, done: impl FnOnce(Result<Vec<u8>, String>) + 'static) {
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage};
    use objc2_foundation::{NSDictionary, NSError, NSPoint, NSRect, NSSize};
    use objc2_web_kit::WKSnapshotConfiguration;
    use wry::WebViewExtMacOS;

    let Some(mtm) = MainThreadMarker::new() else { return done(Err("not on the main thread".into())) };
    let how = unsafe { WKSnapshotConfiguration::new(mtm) };
    if let Some([x, y, w, h]) = area {
        unsafe { how.setRect(NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))) };
    }
    let done = Cell::new(Some(done));
    let got = RcBlock::new(move |image: *mut NSImage, error: *mut NSError| {
        let Some(done) = done.take() else { return };
        let jpeg = unsafe { image.as_ref() }
            .and_then(NSImage::TIFFRepresentation)
            .and_then(|tiff| NSBitmapImageRep::imageRepWithData(&tiff))
            .and_then(|rep| unsafe {
                rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new())
            });
        done(jpeg.map(|data| data.to_vec()).ok_or_else(|| {
            unsafe { error.as_ref() }.map_or("no picture".into(), |e| e.localizedDescription().to_string())
        }));
    });
    unsafe { view.webview().takeSnapshotWithConfiguration_completionHandler(Some(&how), &got) };
}

#[cfg(test)]
mod tests {
    use super::{cut, png_width, within};

    #[test]
    fn the_page_is_cut_out_of_the_picture_of_its_window() {
        let size = [1280.0, 800.0, 1280.0, 892.0];
        assert_eq!(cut(size, 2560.0, None), [0.0, 184.0, 2560.0, 1600.0]);
        assert_eq!(cut(size, 1280.0, Some([10.0, 20.0, 30.0, 40.0])), [10.0, 112.0, 30.0, 40.0]);
        // The sidebar takes 200 pixels on the left.
        assert_eq!(cut([1080.0, 800.0, 1280.0, 892.0], 1280.0, None), [200.0, 92.0, 1080.0, 800.0]);
        // The user reads at 125 %.
        assert_eq!(cut([1024.0, 640.0, 1280.0, 892.0], 1280.0, None), [0.0, 92.0, 1280.0, 800.0]);
    }

    #[test]
    fn a_picture_says_how_wide_it_is() {
        let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
        png.extend([0, 0, 5, 0, 0, 0, 3, 32]);
        assert_eq!(png_width(&png), Some(1280.0));
        assert_eq!(png_width(b"no picture"), None);
        assert_eq!(png_width(b"\x89PNG"), None);
    }

    #[test]
    fn only_what_is_in_view_gets_into_the_picture() {
        let view = (1280.0, 800.0);
        assert_eq!(within([10.0, 20.0, 30.0, 40.0], view), Some([10.0, 20.0, 30.0, 40.0]));
        assert_eq!(within([-10.0, 700.0, 2000.0, 400.0], view), Some([0.0, 700.0, 1280.0, 100.0]));
        assert_eq!(within([0.0, 900.0, 50.0, 50.0], view), None);
        assert_eq!(within([5.0, 5.0, 0.0, 9.0], view), None);
    }
}
