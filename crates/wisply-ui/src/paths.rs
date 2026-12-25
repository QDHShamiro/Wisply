//! Where files dropped or pasted into the page lie on the disk. The page only sees their names, WebView2 knows more.

use tao::event_loop::EventLoopProxy;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2File, ICoreWebView2WebMessageReceivedEventArgs, ICoreWebView2WebMessageReceivedEventArgs2,
};
use webview2_com::{WebMessageReceivedEventHandler, take_pwstr};
use windows::core::{Interface, PWSTR, Result};
use wry::{WebView, WebViewExtWindows};

use super::Ev;

const WORD: &str = "paths ";

fn asked(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Option<u64> {
    let mut text = PWSTR::null();
    unsafe { args.TryGetWebMessageAsString(&mut text) }.ok()?;
    take_pwstr(text).strip_prefix(WORD)?.parse().ok()
}

fn paths(args: &ICoreWebView2WebMessageReceivedEventArgs) -> Result<Vec<String>> {
    unsafe {
        let files = args.cast::<ICoreWebView2WebMessageReceivedEventArgs2>()?.AdditionalObjects()?;
        let mut count = 0;
        files.Count(&mut count)?;
        let path = |i| {
            let mut path = PWSTR::null();
            files.GetValueAtIndex(i)?.cast::<ICoreWebView2File>()?.Path(&mut path)?;
            Ok::<_, windows::core::Error>(take_pwstr(path))
        };
        Ok((0..count).map(|i| path(i).unwrap_or_default()).collect())
    }
}

/// Answers a `paths <id>` message with the paths of the files that came with it, `""` for one without a place.
pub fn listen(webview: &WebView, proxy: EventLoopProxy<Ev>) {
    let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
        if let Some(args) = args
            && let Some(id) = asked(&args)
        {
            let list = serde_json::to_string(&paths(&args).unwrap_or_default()).unwrap_or_default();
            let _ = proxy.send_event(Ev::Reply(id, 0, list));
        }
        Ok(())
    }));
    let mut token = 0;
    let _ = unsafe { webview.webview().add_WebMessageReceived(&handler, &mut token) };
}
