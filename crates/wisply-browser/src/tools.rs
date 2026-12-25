//! The PDF of a page and the cookie jar where no debugger does them (macOS, Linux): the engine's own calls, each
//! answering from its callback. A copied cookie is read the same way on every system.

#[cfg(not(windows))]
use std::path::PathBuf;

use serde_json::Value;
#[cfg(not(windows))]
use wry::WebView;

/// How long a copied session cookie lasts, so a login survives the browser's idle exit.
const COOKIE_KEEP_SECS: i64 = 14 * 24 * 60 * 60;

/// What the engine is asked to do.
#[cfg(not(windows))]
pub enum Job {
    Pdf { landscape: bool, background: bool },
    Cookies { url: String },
    Import(Vec<Value>),
}

#[cfg(not(windows))]
pub type Done = Box<dyn FnOnce(Result<Value, String>) + Send>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Same {
    Lax,
    Strict,
    None,
}

/// A cookie as another browser hands it over.
#[derive(Debug, PartialEq)]
pub struct Row {
    pub name: String,
    pub value: String,
    /// With a leading dot it also goes to subdomains.
    pub domain: String,
    pub path: String,
    pub secure: bool,
    pub http_only: bool,
    pub same_site: Same,
    /// Seconds since 1970.
    pub until: i64,
}

pub fn row(v: &Value, now: i64) -> Option<Row> {
    let text = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let flag = |k: &str| v.get(k).and_then(Value::as_bool).unwrap_or(false);
    if text("name").is_empty() || text("domain").is_empty() {
        return Option::None;
    }
    // A host-only cookie must not broaden to subdomains, so drop any leading dot.
    let domain = if flag("hostOnly") { text("domain").trim_start_matches('.').to_string() } else { text("domain") };
    // A session cookie (no expiry) stays past the browser's idle exit, so a copied login does not vanish.
    let until = v.get("expirationDate").and_then(Value::as_f64).map_or(now + COOKIE_KEEP_SECS, |t| t as i64);
    Some(Row {
        name: text("name"),
        value: text("value"),
        domain,
        path: if text("path").is_empty() { "/".to_string() } else { text("path") },
        secure: flag("secure"),
        http_only: flag("httpOnly"),
        same_site: match text("sameSite").as_str() {
            "strict" => Same::Strict,
            "no_restriction" => Same::None,
            _ => Same::Lax,
        },
        until,
    })
}

pub fn now() -> i64 {
    (crate::page::now_ms() / 1000) as i64
}

#[cfg(not(windows))]
fn rows(list: &[Value]) -> Vec<Row> {
    let now = now();
    list.iter().filter_map(|v| row(v, now)).collect()
}

/// A cookie in the words of the debugger, which the Windows engine speaks.
#[cfg(not(windows))]
fn shown(c: Row, session: bool) -> Value {
    let same = match c.same_site {
        Same::Lax => "Lax",
        Same::Strict => "Strict",
        Same::None => "None",
    };
    serde_json::json!({"name": c.name, "value": c.value, "domain": c.domain, "path": c.path, "secure": c.secure,
        "httpOnly": c.http_only, "sameSite": same, "session": session,
        "expires": if session { -1 } else { c.until }})
}

/// Whether a request for `url` carries the cookie. WebKitGTK answers this itself, WKWebView only hands out all.
#[cfg(any(target_os = "macos", test))]
fn goes_to(domain: &str, path: &str, secure: bool, url: &str) -> bool {
    let (scheme, rest) = url.split_once("://").unwrap_or(("", url));
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (authority, tail) = rest.split_at(end);
    let authority = authority.rsplit('@').next().unwrap_or("");
    let host = match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or(""),
        Option::None => authority.split(':').next().unwrap_or(""),
    }
    .to_ascii_lowercase();
    let asked = tail.split(['?', '#']).next().filter(|p| !p.is_empty()).unwrap_or("/");
    let domain = domain.to_ascii_lowercase();
    let on_host = match domain.strip_prefix('.') {
        Some(base) => host == base || host.ends_with(&domain),
        Option::None => host == domain,
    };
    let on_path = asked.strip_prefix(path).is_some_and(|r| r.is_empty() || path.ends_with('/') || r.starts_with('/'));
    let local = host == "localhost" || host == "::1" || host.starts_with("127.");
    on_host && on_path && (!secure || scheme.eq_ignore_ascii_case("https") || local)
}

/// The file the engine printed, as base64. The file goes away.
#[cfg(not(windows))]
fn printed(file: &std::path::Path) -> Result<Value, String> {
    use base64::Engine;
    let bytes = std::fs::read(file);
    let _ = std::fs::remove_file(file);
    match bytes {
        Ok(b) if b.starts_with(b"%PDF") => Ok(base64::engine::general_purpose::STANDARD.encode(b).into()),
        _ => Err("the engine wrote no PDF -> try: wisply shot".into()),
    }
}

#[cfg(target_os = "linux")]
pub fn run(view: &WebView, job: Job, file: PathBuf, done: Done) {
    use std::cell::Cell;
    use std::rc::Rc;

    use gtk::{PageOrientation, PageSetup, PrintSettings, glib};
    use webkit2gtk::{
        CookieManagerExt, PrintOperation, PrintOperationExt, SettingsExt, WebViewExt, WebsiteDataManagerExt, gio,
    };
    use wry::WebViewExtUnix;

    let page = view.webview();
    let jar = || WebViewExt::website_data_manager(&page).and_then(|m| m.cookie_manager());
    let no_jar = || "the engine has no cookie jar".to_string();
    match job {
        Job::Pdf { landscape, background } => {
            if let Some(settings) = WebViewExt::settings(&page) {
                settings.set_print_backgrounds(background);
            }
            let Ok(uri) = glib::filename_to_uri(&file, Option::None) else {
                return done(Err("no place for the PDF".into()));
            };
            let how = PrintSettings::new();
            // GTK finds its file printer by the translated name.
            how.set_printer(&glib::dgettext(Some("gtk30"), "Print to File"));
            how.set("output-file-format", Some("pdf"));
            how.set("output-uri", Some(&uri));
            let turn = if landscape { PageOrientation::Landscape } else { PageOrientation::Portrait };
            how.set_orientation(turn);
            let paper = PageSetup::new();
            paper.set_orientation(turn);
            let print = PrintOperation::new(&page);
            print.set_print_settings(&how);
            print.set_page_setup(&paper);
            let done = Rc::new(Cell::new(Some(done)));
            let (failed, made) = (Rc::clone(&done), file.clone());
            print.connect_failed(move |_, e| {
                if let Some(done) = failed.take() {
                    let _ = std::fs::remove_file(&file);
                    done(Err(format!("no PDF of the page: {e}")));
                }
            });
            print.connect_finished(move |_| {
                if let Some(done) = done.take() {
                    done(printed(&made));
                }
            });
            print.print();
        }
        Job::Cookies { url } => {
            let Some(jar) = jar() else { return done(Err(no_jar())) };
            jar.cookies(&url, gio::Cancellable::NONE, move |got| {
                done(got.map_err(|e| e.to_string()).map(|list| {
                    list.into_iter()
                        .map(|mut c| {
                            let text = |t: Option<glib::GString>| t.map(|t| t.to_string()).unwrap_or_default();
                            let until = c.expires().map(|t| t.to_unix());
                            let row = Row {
                                name: text(c.name()),
                                value: text(c.value()),
                                domain: text(c.domain()),
                                path: text(c.path()),
                                secure: c.is_secure(),
                                http_only: c.is_http_only(),
                                same_site: match c.same_site_policy() {
                                    soup::SameSitePolicy::Strict => Same::Strict,
                                    soup::SameSitePolicy::Lax => Same::Lax,
                                    _ => Same::None,
                                },
                                until: until.unwrap_or(0),
                            };
                            shown(row, until.is_none())
                        })
                        .collect()
                }));
            });
        }
        Job::Import(list) => {
            let Some(jar) = jar() else { return done(Err(no_jar())) };
            let rows = rows(&list);
            if rows.is_empty() {
                return done(Ok(0.into()));
            }
            // Cookies left to answer, cookies the jar took.
            let left = Rc::new(Cell::new((rows.len(), 0usize)));
            let done = Rc::new(Cell::new(Some(done)));
            for c in rows {
                let mut cookie = soup::Cookie::new(&c.name, &c.value, &c.domain, &c.path, -1);
                if let Ok(until) = glib::DateTime::from_unix_utc(c.until) {
                    cookie.set_expires(&until);
                }
                cookie.set_secure(c.secure);
                cookie.set_http_only(c.http_only);
                cookie.set_same_site_policy(match c.same_site {
                    Same::Lax => soup::SameSitePolicy::Lax,
                    Same::Strict => soup::SameSitePolicy::Strict,
                    Same::None => soup::SameSitePolicy::None,
                });
                let (left, done) = (Rc::clone(&left), Rc::clone(&done));
                jar.add_cookie(&mut cookie, gio::Cancellable::NONE, move |got| {
                    let (open, took) = left.get();
                    let (open, took) = (open - 1, took + usize::from(got.is_ok()));
                    left.set((open, took));
                    if open == 0
                        && let Some(done) = done.take()
                    {
                        done(Ok(took.into()));
                    }
                });
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub fn run(view: &WebView, job: Job, file: PathBuf, done: Done) {
    mac::run(view, job, file, done);
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::path::PathBuf;
    use std::ptr::NonNull;
    use std::rc::Rc;
    use std::sync::Mutex;

    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::AnyObject;
    use objc2::{AnyThread, DefinedClass, define_class, msg_send, sel};
    use objc2_app_kit::{
        NSPaperOrientation, NSPrintInfo, NSPrintJobSavingURL, NSPrintSaveJob, NSPrintingPaginationMode,
    };
    use objc2_foundation::{
        NSArray, NSDate, NSDictionary, NSHTTPCookie, NSHTTPCookieDomain, NSHTTPCookieExpires, NSHTTPCookieName,
        NSHTTPCookiePath, NSHTTPCookieSecure, NSHTTPCookieValue, NSObject, NSObjectProtocol, NSString, NSURL,
        ns_string,
    };
    use serde_json::Value;
    use wry::{WebView, WebViewExtMacOS};

    use super::{Done, Job, Row, Same, goes_to, printed, rows, shown};

    const MARGIN: f64 = 28.0;

    type Ran = Box<dyn FnOnce(bool) + Send>;

    define_class!(
        // SAFETY: NSObject asks nothing of a subclass, and this one has no Drop.
        #[unsafe(super(NSObject))]
        #[name = "WisplyPrinted"]
        #[ivars = Mutex<Option<Ran>>]
        struct Printed;

        impl Printed {
            #[unsafe(method(printOperationDidRun:success:contextInfo:))]
            fn ran(&self, _operation: &AnyObject, success: bool, _context: *mut c_void) {
                if let Some(done) = crate::page::lock(self.ivars()).take() {
                    done(success);
                }
            }
        }

        unsafe impl NSObjectProtocol for Printed {}
    );

    thread_local! {
        /// The print operation does not keep the one it reports to.
        static REPORT: RefCell<Option<Retained<Printed>>> = const { RefCell::new(None) };
    }

    fn print(view: &WebView, landscape: bool, background: bool, file: PathBuf, done: Done) {
        let Some(path) = file.to_str() else { return done(Err("no place for the PDF".into())) };
        let page = view.webview();
        let window = view.ns_window();
        let preferences = unsafe { page.configuration().preferences() };
        if preferences.respondsToSelector(sel!(setShouldPrintBackgrounds:)) {
            unsafe { preferences.setShouldPrintBackgrounds(background) };
        }
        let info = NSPrintInfo::new();
        info.setJobDisposition(unsafe { NSPrintSaveJob });
        let url = NSURL::fileURLWithPath(&NSString::from_str(path));
        unsafe { info.dictionary().insert(NSPrintJobSavingURL, &url) };
        info.setOrientation(if landscape { NSPaperOrientation::Landscape } else { NSPaperOrientation::Portrait });
        info.setTopMargin(MARGIN);
        info.setBottomMargin(MARGIN);
        info.setLeftMargin(MARGIN);
        info.setRightMargin(MARGIN);
        info.setHorizontalPagination(NSPrintingPaginationMode::Fit);
        info.setVerticalPagination(NSPrintingPaginationMode::Automatic);
        info.setVerticallyCentered(false);
        let job = unsafe { page.printOperationWithPrintInfo(&info) };
        job.setShowsPrintPanel(false);
        job.setShowsProgressPanel(false);
        job.setCanSpawnSeparateThread(true);
        // WebKit's printing view comes without a size.
        if let Some(sheet) = job.view() {
            sheet.setFrame(page.bounds());
        }
        let ran: Ran = Box::new(move |ok| {
            done(if ok {
                printed(&file)
            } else {
                Err("the engine could not print the page -> try: wisply shot".into())
            });
        });
        let report = Printed::alloc().set_ivars(Mutex::new(Some(ran)));
        let report: Retained<Printed> = unsafe { msg_send![super(report), init] };
        // Run for the window, which needs not be seen: `runOperation` would block the event loop and print nothing.
        unsafe {
            job.runOperationModalForWindow_delegate_didRunSelector_contextInfo(
                &window,
                Some(&report),
                Some(sel!(printOperationDidRun:success:contextInfo:)),
                std::ptr::null_mut(),
            );
        }
        REPORT.with(|r| r.replace(Some(report)));
    }

    fn read(c: &NSHTTPCookie) -> Value {
        let until = c.expiresDate().map(|d| d.timeIntervalSince1970() as i64);
        let session = until.is_none();
        let same_site = match c.sameSitePolicy().map(|p| p.to_string().to_ascii_lowercase()).as_deref() {
            Some("strict") => Same::Strict,
            Some("lax") => Same::Lax,
            _ => Same::None,
        };
        let row = Row {
            name: c.name().to_string(),
            value: c.value().to_string(),
            domain: c.domain().to_string(),
            path: c.path().to_string(),
            secure: c.isSecure(),
            http_only: c.isHTTPOnly(),
            same_site,
            until: until.unwrap_or(0),
        };
        shown(row, session)
    }

    fn make(c: &Row) -> Option<Retained<NSHTTPCookie>> {
        let (name, value) = (NSString::from_str(&c.name), NSString::from_str(&c.value));
        let (domain, path) = (NSString::from_str(&c.domain), NSString::from_str(&c.path));
        let until = NSDate::dateWithTimeIntervalSince1970(c.until as f64);
        let yes = ns_string!("TRUE");
        let mut keys: Vec<&NSString> = unsafe {
            vec![NSHTTPCookieName, NSHTTPCookieValue, NSHTTPCookieDomain, NSHTTPCookiePath, NSHTTPCookieExpires]
        };
        let mut values: Vec<&AnyObject> = vec![&name, &value, &domain, &path, &until];
        // Any value at all means yes for these two, so they are only there when set.
        if c.secure {
            keys.push(unsafe { NSHTTPCookieSecure });
            values.push(yes);
        }
        if c.http_only {
            keys.push(ns_string!("HttpOnly"));
            values.push(yes);
        }
        if c.same_site != Same::None {
            keys.push(ns_string!("SameSite"));
            values.push(if c.same_site == Same::Strict { ns_string!("strict") } else { ns_string!("lax") });
        }
        let what = NSDictionary::from_slices(&keys, &values);
        unsafe { NSHTTPCookie::cookieWithProperties(&what) }
    }

    pub fn run(view: &WebView, job: Job, file: PathBuf, done: Done) {
        let jar = || unsafe { view.webview().configuration().websiteDataStore().httpCookieStore() };
        match job {
            Job::Pdf { landscape, background } => print(view, landscape, background, file, done),
            Job::Cookies { url } => {
                let done = Cell::new(Some(done));
                let got = RcBlock::new(move |all: NonNull<NSArray<NSHTTPCookie>>| {
                    let Some(done) = done.take() else { return };
                    let all = unsafe { all.as_ref() };
                    let list: Vec<Value> = all
                        .iter()
                        .filter(|c| goes_to(&c.domain().to_string(), &c.path().to_string(), c.isSecure(), &url))
                        .map(|c| read(&c))
                        .collect();
                    done(Ok(list.into()));
                });
                unsafe { jar().getAllCookies(&got) };
            }
            Job::Import(list) => {
                let made: Vec<_> = rows(&list).iter().filter_map(make).collect();
                if made.is_empty() {
                    return done(Ok(0.into()));
                }
                let (jar, count) = (jar(), made.len());
                let left = Rc::new(Cell::new(count));
                let done = Rc::new(Cell::new(Some(done)));
                for cookie in made {
                    let (left, done) = (Rc::clone(&left), Rc::clone(&done));
                    let set = RcBlock::new(move || {
                        left.set(left.get() - 1);
                        if left.get() == 0
                            && let Some(done) = done.take()
                        {
                            done(Ok(count.into()));
                        }
                    });
                    unsafe { jar.setCookie_completionHandler(&cookie, Some(&set)) };
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_copied_cookie_keeps_its_reach_and_flags() {
        let sent = json!({"name": "sid", "value": "v", "domain": ".a.de", "path": "", "httpOnly": true,
            "sameSite": "no_restriction"});
        let got = row(&sent, 100).expect("a cookie");
        assert_eq!((got.domain.as_str(), got.path.as_str(), got.until), (".a.de", "/", 100 + COOKIE_KEEP_SECS));
        assert!(got.http_only && !got.secure);
        assert_eq!(got.same_site, Same::None);
        let host = json!({"name": "s", "domain": ".a.de", "hostOnly": true, "expirationDate": 7.5});
        let got = row(&host, 100).expect("a cookie");
        assert_eq!((got.domain.as_str(), got.until, got.same_site), ("a.de", 7, Same::Lax));
        assert_eq!(row(&json!({"name": "s"}), 100), Option::None);
    }

    #[test]
    fn a_cookie_goes_where_a_browser_sends_it() {
        assert!(goes_to(".a.de", "/", false, "http://www.a.de:81/x"));
        assert!(goes_to(".a.de", "/", false, "http://a.de"));
        assert!(!goes_to(".a.de", "/", false, "http://ba.de/"));
        assert!(!goes_to("a.de", "/", false, "http://www.a.de/"));
        assert!(goes_to("a.de", "/p", false, "http://a.de/p/q?z"));
        assert!(!goes_to("a.de", "/p", false, "http://a.de/pq"));
        assert!(!goes_to("a.de", "/", true, "http://a.de/"));
        assert!(goes_to("a.de", "/", true, "https://u@a.de/")); // allow-secret
        assert!(goes_to("127.0.0.1", "/", true, "http://127.0.0.1:5000/"));
    }
}
