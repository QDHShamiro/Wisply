//! Ads and trackers on macOS and Linux: WebKit has no per-request hook like WebView2, so the ad list goes in as
//! a compiled content rule list (the format Safari content blockers use).

use std::path::Path;

use wry::WebView;

const ID: &str = "wisply-ads";

fn off() -> bool {
    std::env::var_os("WISPLY_BROWSER_NOBLOCK").is_some()
}

#[cfg(target_os = "macos")]
pub fn block_ads(view: &WebView, _store: &Path) {
    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::{WKContentRuleList, WKContentRuleListStore};
    use wry::WebViewExtMacOS;

    if off() {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else { return };
    let manager = view.manager();
    let done = RcBlock::new(move |list: *mut WKContentRuleList, _error: *mut NSError| {
        if let Some(list) = unsafe { list.as_ref() } {
            unsafe { manager.addContentRuleList(list) };
        }
    });
    let (id, rules) = (NSString::from_str(ID), NSString::from_str(&crate::block::webkit_rules()));
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&id),
            Some(&rules),
            Some(&done),
        );
    }
}

#[cfg(target_os = "linux")]
pub fn block_ads(view: &WebView, store: &Path) {
    use std::ffi::CString;
    use std::ptr;

    use webkit2gtk::glib::translate::ToGlibPtr;
    use webkit2gtk::{WebViewExt, ffi, glib};
    use wry::WebViewExtUnix;

    if off() {
        return;
    }
    let Some(manager) = view.webview().user_content_manager() else { return };
    let (Ok(path), Ok(id)) = (CString::new(store.to_string_lossy().as_bytes()), CString::new(ID)) else { return };
    let rules = crate::block::webkit_rules();
    let manager: *mut ffi::WebKitUserContentManager = manager.to_glib_full();
    unsafe {
        let store = ffi::webkit_user_content_filter_store_new(path.as_ptr());
        let bytes = glib::ffi::g_bytes_new(rules.as_ptr().cast(), rules.len());
        ffi::webkit_user_content_filter_store_save(
            store,
            id.as_ptr(),
            bytes,
            ptr::null_mut(),
            Some(saved),
            manager.cast(),
        );
        glib::ffi::g_bytes_unref(bytes);
        glib::gobject_ffi::g_object_unref(store.cast());
    }
}

/// Puts the compiled list on the tab and lets go of the manager `block_ads` held for this.
#[cfg(target_os = "linux")]
unsafe extern "C" fn saved(
    source: *mut webkit2gtk::glib::gobject_ffi::GObject,
    result: *mut webkit2gtk::gio::ffi::GAsyncResult,
    data: webkit2gtk::glib::ffi::gpointer,
) {
    use webkit2gtk::{ffi, glib};

    let manager: *mut ffi::WebKitUserContentManager = data.cast();
    let mut error = std::ptr::null_mut();
    unsafe {
        let filter = ffi::webkit_user_content_filter_store_save_finish(source.cast(), result, &mut error);
        if !filter.is_null() {
            ffi::webkit_user_content_manager_add_filter(manager, filter);
            ffi::webkit_user_content_filter_unref(filter);
        }
        if !error.is_null() {
            glib::ffi::g_error_free(error);
        }
        glib::gobject_ffi::g_object_unref(manager.cast());
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
pub fn block_ads(_view: &WebView, _store: &Path) {
    let _ = (off(), ID);
}
