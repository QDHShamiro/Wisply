#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg_attr(not(windows), allow(dead_code))]
mod block;
mod cmds;
mod host;
mod input;
mod login;
mod page;
#[cfg(windows)]
mod trim;
mod url;
mod vault;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::Ordering::SeqCst;

use tao::dpi::{LogicalPosition, LogicalSize};
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder, EventLoopWindowTarget};
use tao::window::{Window, WindowBuilder, WindowId};
use wry::{BackgroundThrottlingPolicy, NewWindowResponse, PageLoadEvent, WebContext, WebView, WebViewBuilder};

use page::{Browser, Ev, Hist};

const TITLE: &str = "Wisply Browser";
const HELP: &str = "the Wisply browser, started by wisply when a page is needed";
const SIZE: (f64, f64) = (1280.0, 800.0);
const AWAY: (f64, f64) = (-20000.0, -20000.0);
const SHOWN_AT: (f64, f64) = (80.0, 60.0);
const PAGE_BUNDLE: &str = concat!(
    include_str!("../../../extension/page.js"),
    "\n;",
    include_str!("../../../extension/page-media.js"),
    "\n;",
    include_str!("../../../extension/page-snap.js"),
    "\n;",
    include_str!("../../../extension/page-read.js"),
    "\n;",
    include_str!("../../../extension/page-act.js"),
    "\n;",
    include_str!("../js/driver.js"),
);
pub const DEFUDDLE: &str = include_str!("../../../extension/defuddle.js");
#[cfg(windows)]
const BROWSER_ARGS: &str = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,CalculateNativeWinOcclusion \
     --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --autoplay-policy=document-user-activation-required";

pub fn bundle(tab: u32) -> String {
    format!("window.__wtab=\"t{tab}\";\n{PAGE_BUNDLE}")
}

struct View {
    webview: WebView,
    window: Window,
}

struct Ui {
    browser: Arc<Browser>,
    context: WebContext,
    views: HashMap<u32, View>,
    downloads: PathBuf,
}

fn io_err(e: impl ToString) -> wry::Error {
    wry::Error::Io(std::io::Error::other(e.to_string()))
}

impl Ui {
    fn open(&mut self, id: u32, target: &EventLoopWindowTarget<Ev>) -> wry::Result<()> {
        let shown = self.browser.shown.load(SeqCst);
        let at = if shown { SHOWN_AT } else { AWAY };
        let builder = WindowBuilder::new()
            .with_title(TITLE)
            .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1))
            .with_position(LogicalPosition::new(at.0, at.1))
            .with_focused(false)
            .with_visible(cfg!(windows) || shown);
        #[cfg(windows)]
        let builder = {
            use tao::platform::windows::WindowBuilderExtWindows;
            builder.with_skip_taskbar(!shown)
        };
        let window = builder.build(target).map_err(io_err)?;
        let (ipc, load, title, fresh) = (
            Arc::clone(&self.browser),
            Arc::clone(&self.browser),
            Arc::clone(&self.browser),
            Arc::clone(&self.browser),
        );
        let (started, done, going) = (Arc::clone(&self.browser), Arc::clone(&self.browser), Arc::clone(&self.browser));
        let folder = self.downloads.clone();
        let builder = WebViewBuilder::new_with_web_context(&mut self.context)
            .with_initialization_script(bundle(id))
            .with_ipc_handler(move |req| ipc.on_ipc(id, req.body()))
            .with_navigation_handler(move |url| {
                going.on_load(id, true, url);
                true
            })
            .with_on_page_load_handler(move |ev, url| {
                if matches!(ev, PageLoadEvent::Finished) {
                    load.on_load(id, false, url);
                }
            })
            .with_document_title_changed_handler(move |text| title.on_title(id, text))
            .with_new_window_req_handler(move |url, _| {
                fresh.send(Ev::Load { tab: id, url });
                NewWindowResponse::Deny
            })
            .with_download_started_handler(move |from, path| {
                let name = path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "download".into());
                let _ = fs::create_dir_all(&folder);
                *path = folder.join(name);
                page::lock(&started.downloads).push(format!("started {} ({})", path.display(), url::short(&from, 60)));
                true
            })
            .with_download_completed_handler(move |_, path, ok| {
                let name = path.map(|p| p.display().to_string()).unwrap_or_default();
                let line = if ok { format!("done {name}") } else { format!("failed {name}") };
                page::lock(&done.downloads).push(line);
                if ok {
                    done.note(format!("download done: {name}"));
                }
            })
            .with_background_throttling(BackgroundThrottlingPolicy::Disabled)
            .with_focused(false)
            .with_url("about:blank");
        #[cfg(windows)]
        let builder = {
            use wry::WebViewBuilderExtWindows;
            let more = std::env::var("WISPLY_BROWSER_ARGS").unwrap_or_default();
            builder.with_additional_browser_args(format!("{BROWSER_ARGS} {more}").trim())
        };
        #[cfg(any(windows, target_os = "macos"))]
        let webview = builder.build(&window)?;
        #[cfg(not(any(windows, target_os = "macos")))]
        let webview = {
            use tao::platform::unix::WindowExtUnix;
            use wry::WebViewBuilderExtUnix;
            let vbox = window.default_vbox().ok_or(wry::Error::MessageSender)?;
            builder.build_gtk(vbox)?
        };
        let view = View { webview, window };
        #[cfg(windows)]
        engine::prepare(&view.webview, &self.browser, id, !shown);
        self.views.insert(id, view);
        Ok(())
    }

    fn show(&mut self, tab: Option<u32>) {
        self.browser.shown.store(true, SeqCst);
        let front = tab.or_else(|| self.browser.target().map(|t| t.id));
        for (id, view) in &self.views {
            #[cfg(windows)]
            if self.browser.tab(*id).is_some_and(|t| t.asleep.swap(false, SeqCst)) {
                engine::park(&view.webview, false);
            }
            place(view, true);
            if Some(*id) == front {
                view.window.set_focus();
            }
        }
    }

    fn hide(&mut self) {
        self.browser.shown.store(false, SeqCst);
        for view in self.views.values() {
            place(view, false);
        }
    }

    fn by_window(&self, id: WindowId) -> Option<u32> {
        self.views.iter().find(|(_, v)| v.window.id() == id).map(|(tab, _)| *tab)
    }

    fn handle(&mut self, ev: Ev, target: &EventLoopWindowTarget<Ev>, flow: &mut ControlFlow) {
        match ev {
            Ev::Eval { tab, js } => {
                if let Some(v) = self.views.get(&tab) {
                    let _ = v.webview.evaluate_script(&js);
                }
            }
            Ev::Load { tab, url } => {
                if let Some(v) = self.views.get(&tab) {
                    let _ = v.webview.load_url(&url);
                }
            }
            Ev::Hist { tab, kind } => {
                if let Some(v) = self.views.get(&tab) {
                    let _ = match kind {
                        Hist::Back => v.webview.evaluate_script("history.back()"),
                        Hist::Forward => v.webview.evaluate_script("history.forward()"),
                        Hist::Reload => v.webview.reload(),
                    };
                }
            }
            Ev::Cdp { tab, id, method, params } => match self.views.get(&tab) {
                #[cfg(windows)]
                Some(v) => engine::cdp(&v.webview, &self.browser, id, &method, &params),
                #[cfg(not(windows))]
                Some(_) => self.browser.fulfil(&id, Err(format!("{method} {params}: no debugger on this system"))),
                None => self.browser.fulfil(&id, Err("tab is gone -> try: wisply tabs".into())),
            },
            Ev::NewTab { id, reply } => {
                let _ = reply.try_send(self.open(id, target).map_err(|e| e.to_string()));
            }
            Ev::Close { tab } => {
                self.views.remove(&tab);
            }
            Ev::Park { tab, on } => {
                #[cfg(windows)]
                if let Some(v) = self.views.get(&tab) {
                    engine::park(&v.webview, on);
                }
                #[cfg(not(windows))]
                let _ = (tab, on);
            }
            Ev::Cookies(rows) => {
                if let Some(v) = self.views.values().next() {
                    for c in rows.iter().filter_map(cookie) {
                        let _ = v.webview.set_cookie(&c);
                    }
                }
            }
            Ev::Show(tab) => self.show(tab),
            Ev::Hide => self.hide(),
            Ev::Quit => {
                self.views.clear();
                *flow = ControlFlow::Exit;
            }
        }
    }
}

fn place(view: &View, shown: bool) {
    let at = if shown { SHOWN_AT } else { AWAY };
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        let _ = view.window.set_skip_taskbar(!shown);
        engine::mute(&view.webview, !shown);
    }
    #[cfg(not(windows))]
    view.window.set_visible(shown);
    view.window.set_outer_position(LogicalPosition::new(at.0, at.1));
}

#[cfg(windows)]
mod engine {
    use std::sync::Arc;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, ICoreWebView2_3, ICoreWebView2_8, ICoreWebView2_19,
        ICoreWebView2WebResourceRequestedEventArgs,
    };
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, TrySuspendCompletedHandler, WebResourceRequestedEventHandler,
        take_pwstr,
    };
    use windows::Win32::System::Com::IStream;
    use windows::core::{HSTRING, Interface, PWSTR, w};
    use wry::{WebView, WebViewExtWindows};

    use crate::block::Kind;
    use crate::page::Browser;

    pub fn cdp(webview: &WebView, browser: &Arc<Browser>, id: String, method: &str, params: &str) {
        let (b, done) = (Arc::clone(browser), id.clone());
        let handler = CallDevToolsProtocolMethodCompletedHandler::create(Box::new(move |res, text: String| {
            let answer = match res {
                Ok(()) => serde_json::from_str(&text).map_err(|e| e.to_string()),
                Err(e) => Err(e.message()),
            };
            b.fulfil(&done, answer);
            Ok(())
        }));
        let core = webview.webview();
        let sent = unsafe { core.CallDevToolsProtocolMethod(&HSTRING::from(method), &HSTRING::from(params), &handler) };
        if let Err(e) = sent {
            browser.fulfil(&id, Err(e.message()));
        }
    }

    pub fn mute(webview: &WebView, muted: bool) {
        if let Ok(core) = webview.webview().cast::<ICoreWebView2_8>() {
            let _ = unsafe { core.SetIsMuted(muted) };
        }
    }

    pub fn park(webview: &WebView, on: bool) {
        let (controller, core) = (webview.controller(), webview.webview());
        let level =
            if on { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        unsafe {
            if !on {
                if let Ok(page) = core.cast::<ICoreWebView2_3>() {
                    let _ = page.Resume();
                }
                let _ = controller.SetIsVisible(true);
            }
            if let Ok(page) = core.cast::<ICoreWebView2_19>() {
                let _ = page.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
                let _ = page.SetMemoryUsageTargetLevel(level);
            }
            if on {
                let _ = controller.SetIsVisible(false);
                if let Ok(page) = core.cast::<ICoreWebView2_3>() {
                    let _ = page.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(()))));
                }
            }
        }
    }

    fn kind(args: &ICoreWebView2WebResourceRequestedEventArgs) -> Kind {
        let mut context = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
        if unsafe { args.ResourceContext(&mut context) }.is_err() {
            return Kind::Other;
        }
        match context {
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => Kind::Page,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => Kind::Image,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => Kind::Font,
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => Kind::Media,
            _ => Kind::Other,
        }
    }

    fn filter(webview: &WebView, browser: &Arc<Browser>, tab: u32) -> windows::core::Result<()> {
        let (core, env, b) = (webview.webview(), webview.environment(), Arc::clone(browser));
        let handler = WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut uri = PWSTR::null();
            unsafe { args.Request()?.Uri(&mut uri)? };
            if b.blocks(tab, &take_pwstr(uri), kind(&args)) {
                let empty = unsafe { env.CreateWebResourceResponse(None::<&IStream>, 403, w!("Blocked"), w!(""))? };
                unsafe { args.SetResponse(&empty)? };
            }
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            core.AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
            core.add_WebResourceRequested(&handler, &mut token)
        }
    }

    pub fn prepare(webview: &WebView, browser: &Arc<Browser>, tab: u32, muted: bool) {
        mute(webview, muted);
        if std::env::var_os("WISPLY_BROWSER_NOBLOCK").is_none() {
            let _ = filter(webview, browser, tab);
        }
    }
}

fn cookie(row: &serde_json::Value) -> Option<wry::cookie::Cookie<'static>> {
    use wry::cookie::{Cookie, Expiration, SameSite, time::OffsetDateTime};
    let text = |k: &str| row.get(k).and_then(serde_json::Value::as_str).unwrap_or("").to_string();
    let flag = |k: &str| row.get(k).and_then(serde_json::Value::as_bool).unwrap_or(false);
    if text("name").is_empty() || text("domain").is_empty() {
        return None;
    }
    let mut c = Cookie::new(text("name"), text("value"));
    c.set_domain(text("domain"));
    c.set_path(if text("path").is_empty() { "/".to_string() } else { text("path") });
    c.set_secure(flag("secure"));
    c.set_http_only(flag("httpOnly"));
    c.set_same_site(match text("sameSite").as_str() {
        "strict" => SameSite::Strict,
        "no_restriction" => SameSite::None,
        _ => SameSite::Lax,
    });
    let until = row.get("expirationDate").and_then(serde_json::Value::as_f64);
    if let Some(at) = until.and_then(|t| OffsetDateTime::from_unix_timestamp(t as i64).ok()) {
        c.set_expires(Expiration::DateTime(at));
    }
    Some(c)
}

fn main() -> wry::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(arg) = args.first().filter(|a| ["--version", "-V", "--help", "-h"].contains(&a.as_str())) {
        let version = format!("wisply-browser {}", env!("CARGO_PKG_VERSION"));
        println!("{}", if arg.contains('V') || arg == "--version" { version } else { format!("{version}: {HELP}") });
        return Ok(());
    }
    let home = wisply_proto::home();
    let dir = home.join("browser");
    fs::create_dir_all(&dir).map_err(io_err)?;
    let guard =
        fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock")).map_err(io_err)?;
    if guard.try_lock().is_err() {
        return Ok(());
    }
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let salt = wisply_proto::random_token().map_err(io_err)?;
    let browser = Arc::new(Browser::new(home.clone(), event_loop.create_proxy(), salt));
    browser.shown.store(args.iter().any(|a| a == "--show"), SeqCst);
    let mut ui = Ui {
        browser: Arc::clone(&browser),
        context: WebContext::new(Some(dir.join("profile"))),
        views: HashMap::new(),
        downloads: dir.join("downloads"),
    };
    host::start(Arc::clone(&browser));
    event_loop.run(move |event, target, flow| {
        let _held = &guard;
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(ev) => ui.handle(ev, target, flow),
            Event::WindowEvent { window_id, event: WindowEvent::CloseRequested, .. }
                if ui.by_window(window_id).is_some() =>
            {
                ui.hide();
            }
            _ => {}
        }
    })
}
