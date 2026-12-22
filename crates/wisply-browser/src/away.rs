//! A page nobody should see still needs a size, or nothing on it is in view and no click hits. GTK gives a hidden
//! window none. So a hidden page lives in a window that is laid out and drawn but never reaches the screen.

use gtk::prelude::*;
use tao::platform::unix::WindowExtUnix;
use tao::window::Window;
use wry::{WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};

pub struct Away(gtk::OffscreenWindow);

impl Away {
    pub fn build(builder: WebViewBuilder, window: &Window, shown: bool) -> wry::Result<(WebView, Away)> {
        let away = Away(gtk::OffscreenWindow::new());
        away.0.set_default_size(crate::SIZE.0 as i32, crate::SIZE.1 as i32);
        let webview = if shown {
            builder.build_gtk(window.default_vbox().ok_or(wry::Error::MessageSender)?)?
        } else {
            builder.build_gtk(&away.0)?
        };
        away.0.show_all();
        Ok((webview, away))
    }

    /// Moves the page into the window people see, or back.
    pub fn place(&self, webview: &WebView, window: &Window, shown: bool) {
        let Some(vbox) = window.default_vbox() else { return };
        let home: &gtk::Container = if shown { vbox.upcast_ref() } else { self.0.upcast_ref() };
        if webview.webview().parent().as_ref() != Some(home.upcast_ref::<gtk::Widget>()) {
            let _ = webview.reparent(home);
        }
        home.show_all();
    }

    pub fn resize(&self, w: f64, h: f64) {
        self.0.set_default_size(w as i32, h as i32);
        self.0.queue_resize();
    }

    /// A page at rest is not drawn, but keeps its size.
    pub fn rest(&self, on: bool) {
        self.0.set_visible(!on);
    }
}

impl Drop for Away {
    fn drop(&mut self) {
        // SAFETY: GTK keeps a window until it is destroyed, and nothing else holds this one.
        unsafe { self.0.destroy() };
    }
}
