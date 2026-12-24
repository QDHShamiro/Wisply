//! A reload that takes nothing from the cache, for the engines whose cache no debugger can switch off.

use wry::WebView;

#[cfg(target_os = "macos")]
pub fn reload(view: &WebView) -> wry::Result<()> {
    use wry::WebViewExtMacOS;

    let _ = unsafe { view.webview().reloadFromOrigin() };
    Ok(())
}

#[cfg(target_os = "linux")]
pub fn reload(view: &WebView) -> wry::Result<()> {
    use webkit2gtk::WebViewExt;
    use wry::WebViewExtUnix;

    view.webview().reload_bypass_cache();
    Ok(())
}

#[cfg(windows)]
pub fn reload(view: &WebView) -> wry::Result<()> {
    view.reload()
}
