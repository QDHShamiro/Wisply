//! `js` on a page whose policy refuses `eval` (macOS, Linux). The engine takes code from outside the page, as the body
//! of an async function: the policy has no say there. Without `eval` nothing hands back the value of the last
//! statement, so the body is tried in several readings until one of them parses.

#[cfg(not(windows))]
use wry::WebView;

/// What page/driver.js says when the page refuses `eval`.
pub const REFUSED: &str = "__strict";
/// What the engine names a body it cannot read. Errors of the code itself are caught in the page and never say it.
pub const UNREAD: &str = "SyntaxError";
const CUTS: usize = 40;

/// Whether the code ends in a `return` of its own. The rest of a function carries the bracket that closes it.
fn hands_back(text: &str) -> bool {
    let even = |s: &str, open: char, close: char| s.matches(open).count() == s.matches(close).count();
    let starts = std::iter::once(0).chain(text.match_indices([';', '\n']).map(|(at, _)| at + 1));
    starts.map(|at| text[at..].trim_start()).any(|tail| {
        let own =
            tail.strip_prefix("return").is_some_and(|r| !r.starts_with(|c: char| c.is_alphanumeric() || c == '_'));
        own && even(tail, '{', '}') && even(tail, '(', ')')
    })
}

/// The readings of `code`, best first. Where the last statement begins nothing tells: the code is cut from the end
/// until the rest reads as a value, as extension/gecko.js does.
pub fn readings(code: &str) -> Vec<String> {
    let text = code.trim_end_matches(|c: char| c == ';' || c.is_whitespace());
    if hands_back(text) {
        return vec![code.to_string()];
    }
    let mut all = vec![format!("return ({text}\n)")];
    let mut at = text.len();
    for _ in 0..CUTS {
        let Some(cut) = text[..at].rfind([';', '\n']) else { break };
        at = cut;
        let (head, tail) = text.split_at(cut + 1);
        let goes_on = head.ends_with('\n') && tail.trim_start().starts_with(['-', '+', '(', '[', '/', '`']);
        if !tail.trim().is_empty() && !goes_on {
            all.push(format!("{head}return ({tail}\n)"));
        }
    }
    all.push(text.to_string());
    all
}

/// The script that runs one reading. The page's own driver posts the answer under `id`.
pub fn script(id: &str, code: &str, reading: &str) -> String {
    let (id, code) = (serde_json::json!(id), serde_json::json!(code));
    format!("window.__wjs({id}, {code}, async () => {{\n{reading}\n}});")
}

/// From the word that names the fault on: engines put a file and a line in front of it.
pub fn fault(said: &str) -> &str {
    let line = said.find(UNREAD).map_or(said, |at| &said[at..]);
    line.lines().next().unwrap_or("")
}

/// Runs `body` in the page's own world. `failed` hears why the engine could not; the answer itself comes by itself.
#[cfg(target_os = "linux")]
pub fn run(view: &WebView, body: &str, failed: impl FnOnce(String) + 'static) {
    use webkit2gtk::{WebViewExt, gio};
    use wry::WebViewExtUnix;

    view.webview().call_async_javascript_function(body, None, None, None, gio::Cancellable::NONE, move |got| {
        if let Err(e) = got {
            failed(e.to_string());
        }
    });
}

#[cfg(target_os = "macos")]
pub fn run(view: &WebView, body: &str, failed: impl FnOnce(String) + 'static) {
    use std::cell::Cell;

    use block2::RcBlock;
    use objc2::MainThreadMarker;
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSError, NSString};
    use objc2_web_kit::WKContentWorld;
    use wry::WebViewExtMacOS;

    let Some(mtm) = MainThreadMarker::new() else { return failed("not on the main thread".into()) };
    let failed = Cell::new(Some(failed));
    let done = RcBlock::new(move |_: *mut AnyObject, error: *mut NSError| {
        let Some(error) = (unsafe { error.as_ref() }) else { return };
        let Some(failed) = failed.take() else { return };
        // The description only says that something was thrown, what it was is in the details.
        let thrown = error.userInfo().objectForKey(&NSString::from_str("WKJavaScriptExceptionMessage"));
        let thrown = thrown.and_then(|o| o.downcast::<NSString>().ok());
        failed(thrown.map_or_else(|| error.localizedDescription().to_string(), |s| s.to_string()));
    });
    unsafe {
        view.webview().callAsyncJavaScript_arguments_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(body),
            None,
            None,
            &WKContentWorld::pageWorld(mtm),
            Some(&done),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::{fault, readings, script};

    #[test]
    fn the_last_statement_is_found_from_the_end() {
        assert_eq!(readings("a.b;"), ["return (a.b\n)", "a.b"]);
        assert_eq!(
            readings("const v = 2; v * 3"),
            ["return (const v = 2; v * 3\n)", "const v = 2;return ( v * 3\n)", "const v = 2; v * 3"]
        );
        assert_eq!(readings("f\n(1)"), ["return (f\n(1)\n)", "f\n(1)"]);
        assert_eq!(readings("return 1; 2"), ["return 1; 2"]);
        assert_eq!(readings("const a = 1;\nreturn { a };"), ["const a = 1;\nreturn { a };"]);
        assert_eq!(readings("(() => { return 5 })()")[0], "return ((() => { return 5 })()\n)");
        assert_eq!(
            readings("const f = () => {\n  return 5\n}\nf()")[1],
            "const f = () => {\n  return 5\n}\nreturn (f()\n)"
        );
    }

    #[test]
    fn code_and_id_travel_quoted() {
        assert_eq!(
            script("a-1", "\"x\"", "return (1\n)"),
            "window.__wjs(\"a-1\", \"\\\"x\\\"\", async () => {\nreturn (1\n)\n});"
        );
    }

    #[test]
    fn a_fault_starts_at_its_name() {
        assert_eq!(fault("user-script:2: SyntaxError: Unexpected token"), "SyntaxError: Unexpected token");
        assert_eq!(fault("page gone\nmore"), "page gone");
    }
}
