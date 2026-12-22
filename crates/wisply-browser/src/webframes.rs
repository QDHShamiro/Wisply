//! Frames on macOS and Linux. WebKit gives the host no way into a frame of another site, so every frame runs a
//! script in a world of its own (`js/frame.js`) that asks the host for work and gets it as the reply.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;

use serde_json::Value;
use wry::WebView;

use crate::page::{Browser, lock};

const HANDLER: &str = "wframe";
const WORLD: &str = "wisply";
const FRAME_JS: &str = include_str!("../js/frame.js");

/// A question a frame is waiting on. It is always answered, at the latest when dropped: empty means "ask again".
struct Reply {
    to: native::To,
    text: String,
}

impl Drop for Reply {
    fn drop(&mut self) {
        self.to.send(&self.text);
    }
}

thread_local! {
    static WAITING: RefCell<HashMap<(u32, String), Reply>> = RefCell::default();
}

fn script(tab: u32) -> String {
    let bundle = crate::bundle(tab);
    format!(
        "(()=>{{const load=()=>{{window.__wframe=1;window.ipc={{postMessage(){{}}}};\n{bundle}\n}};\n{FRAME_JS}\n}})()"
    )
}

/// What a frame said: that it is free for work, or the result of its last one.
fn heard(b: &Browser, tab: u32, body: &str, reply: Reply) {
    let msg: Value = serde_json::from_str(body).unwrap_or_default();
    let Some(frame) = msg.get("poll").and_then(Value::as_str) else {
        if msg.get("w").is_some() {
            b.on_ipc(tab, body);
        }
        return;
    };
    let Some(t) = b.tab(tab) else { return };
    let mut known = lock(&t.children);
    if !known.iter().any(|k| k == frame) {
        known.push(frame.to_string());
    }
    drop(known);
    let old = WAITING.with(|w| w.borrow_mut().insert((tab, frame.to_string()), reply));
    drop(old);
}

/// Hands `cmd` to a waiting frame. False when that frame is not waiting, which means it is gone.
pub fn give(tab: u32, frame: &str, cmd: String) -> bool {
    let Some(mut reply) = WAITING.with(|w| w.borrow_mut().remove(&(tab, frame.to_string()))) else { return false };
    reply.text = cmd;
    true
}

/// Lets go of the frames of one tab, or of all.
pub fn forget(tab: Option<u32>) {
    let gone: Vec<Reply> = WAITING.with(|w| {
        let mut waiting = w.borrow_mut();
        let keys: Vec<(u32, String)> = waiting.keys().filter(|k| tab.is_none_or(|t| k.0 == t)).cloned().collect();
        keys.iter().filter_map(|k| waiting.remove(k)).collect()
    });
    drop(gone);
}

pub fn install(view: &WebView, browser: &Arc<Browser>, tab: u32) {
    native::install(view, browser, tab);
}

#[cfg(target_os = "macos")]
mod native {
    use std::sync::Arc;

    use block2::{DynBlock, RcBlock};
    use objc2::rc::Retained;
    use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
    use objc2::{DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send};
    use objc2_foundation::NSString;
    use objc2_web_kit::{
        WKContentWorld, WKScriptMessage, WKScriptMessageHandlerWithReply, WKUserContentController, WKUserScript,
        WKUserScriptInjectionTime,
    };
    use wry::{WebView, WebViewExtMacOS};

    use super::{HANDLER, Reply, WORLD};
    use crate::page::Browser;

    type Block = DynBlock<dyn Fn(*mut AnyObject, *mut NSString)>;

    pub struct To(RcBlock<dyn Fn(*mut AnyObject, *mut NSString)>);

    impl To {
        pub fn send(&self, text: &str) {
            let text = NSString::from_str(text);
            let value: *mut AnyObject = Retained::as_ptr(&text).cast_mut().cast();
            self.0.call((value, std::ptr::null_mut()));
        }
    }

    struct Ivars {
        browser: Arc<Browser>,
        tab: u32,
    }

    define_class!(
        // SAFETY: NSObject asks nothing of subclasses, and this one has no Drop of its own.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "WisplyFrameHandler"]
        #[ivars = Ivars]
        struct Handler;

        unsafe impl NSObjectProtocol for Handler {}

        unsafe impl WKScriptMessageHandlerWithReply for Handler {
            #[unsafe(method(userContentController:didReceiveScriptMessage:replyHandler:))]
            fn got(&self, _: &WKUserContentController, message: &WKScriptMessage, reply: &Block) {
                let body = unsafe { message.body() };
                let body = body.downcast::<NSString>().map(|s| s.to_string()).unwrap_or_default();
                let reply = Reply { to: To(reply.copy()), text: String::new() };
                super::heard(&self.ivars().browser, self.ivars().tab, &body, reply);
            }
        }
    );

    pub fn install(view: &WebView, browser: &Arc<Browser>, tab: u32) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let manager = view.manager();
        let handler = Handler::alloc(mtm).set_ivars(Ivars { browser: Arc::clone(browser), tab });
        let handler: Retained<Handler> = unsafe { msg_send![super(handler), init] };
        let source = NSString::from_str(&super::script(tab));
        unsafe {
            let world = WKContentWorld::worldWithName(&NSString::from_str(WORLD), mtm);
            manager.addScriptMessageHandlerWithReply_contentWorld_name(
                ProtocolObject::from_ref(&*handler),
                &world,
                &NSString::from_str(HANDLER),
            );
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(mtm),
                &source,
                WKUserScriptInjectionTime::AtDocumentStart,
                false,
                &world,
            );
            manager.addUserScript(&script);
        }
    }
}

#[cfg(not(target_os = "macos"))]
mod native {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::Arc;

    use webkit2gtk::glib::translate::ToGlibPtr;
    use webkit2gtk::{
        UserContentInjectedFrames, UserContentManagerExt, UserScript, UserScriptInjectionTime, WebViewExt, ffi, glib,
    };
    use wry::{WebView, WebViewExtUnix};

    use super::{HANDLER, Reply, WORLD};
    use crate::page::Browser;

    // The crate has no binding for the signal below; these are the three calls it needs from JavaScriptCore,
    // which WebKitGTK already links.
    unsafe extern "C" {
        fn jsc_context_new() -> *mut c_void;
        fn jsc_value_new_string(context: *mut c_void, string: *const c_char) -> *mut c_void;
        fn jsc_value_to_string(value: *mut c_void) -> *mut c_char;
    }

    pub struct To(*mut ffi::WebKitScriptMessageReply);

    impl To {
        pub fn send(&self, text: &str) {
            let text = CString::new(text).unwrap_or_default();
            unsafe {
                let context = jsc_context_new();
                let value = jsc_value_new_string(context, text.as_ptr());
                ffi::webkit_script_message_reply_return_value(self.0, value.cast());
                glib::gobject_ffi::g_object_unref(value.cast());
                glib::gobject_ffi::g_object_unref(context.cast());
                ffi::webkit_script_message_reply_unref(self.0);
            }
        }
    }

    struct Heard {
        browser: Arc<Browser>,
        tab: u32,
    }

    unsafe extern "C" fn got(
        _: *mut ffi::WebKitUserContentManager,
        value: *mut c_void,
        reply: *mut ffi::WebKitScriptMessageReply,
        data: *mut Heard,
    ) -> glib::ffi::gboolean {
        unsafe {
            let text = jsc_value_to_string(value);
            let body = CStr::from_ptr(text).to_string_lossy().into_owned();
            glib::ffi::g_free(text.cast());
            ffi::webkit_script_message_reply_ref(reply);
            let reply = Reply { to: To(reply), text: String::new() };
            super::heard(&(*data).browser, (*data).tab, &body, reply);
        }
        glib::ffi::GTRUE
    }

    pub fn install(view: &WebView, browser: &Arc<Browser>, tab: u32) {
        let Some(manager) = view.webview().user_content_manager() else { return };
        let raw: *mut ffi::WebKitUserContentManager = manager.to_glib_none().0;
        let data = Box::into_raw(Box::new(Heard { browser: Arc::clone(browser), tab }));
        unsafe {
            let callback = std::mem::transmute::<*const (), unsafe extern "C" fn()>(got as *const ());
            glib::signal::connect_raw(
                raw.cast(),
                c"script-message-with-reply-received::wframe".as_ptr(),
                Some(callback),
                data,
            );
        }
        manager.register_script_message_handler_with_reply(HANDLER, WORLD);
        manager.add_script(&UserScript::for_world(
            &super::script(tab),
            UserContentInjectedFrames::AllFrames,
            UserScriptInjectionTime::Start,
            WORLD,
            &[],
            &[],
        ));
    }
}
