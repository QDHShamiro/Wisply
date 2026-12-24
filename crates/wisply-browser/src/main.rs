#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(any(windows, target_os = "macos")))]
mod away;
#[cfg_attr(not(windows), allow(dead_code))]
mod block;
mod cmds;
#[cfg(not(windows))]
mod filters;
mod fresh;
mod host;
mod input;
mod login;
#[cfg(any(target_os = "macos", test))]
mod moved;
#[cfg(target_os = "macos")]
mod osa;
mod page;
mod picture;
#[cfg(target_os = "macos")]
mod safari;
#[cfg_attr(windows, allow(dead_code))]
mod strict;
mod tools;
#[cfg(windows)]
mod trim;
mod url;
mod vault;
#[cfg(not(windows))]
mod webframes;

use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::Ordering::SeqCst;
use std::sync::{Arc, Mutex};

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
     --disable-background-timer-throttling --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --autoplay-policy=document-user-activation-required \
     --disable-gpu-compositing";

const PAGE_REC: &str = include_str!("../../../extension/page-rec.js");
const MAX_TABS: usize = 24;

pub fn bundle(tab: u32) -> String {
    let dialogs = if cfg!(windows) { "window.__wdialogs=1;" } else { "" };
    format!("window.__wtab=\"t{tab}\";{dialogs}\n{PAGE_BUNDLE}")
}

/// The same page scripts for Safari, with timers that also run while other windows cover the page.
#[cfg(target_os = "macos")]
pub fn safari_driver() -> String {
    const FRAMES: &str = include_str!("../js/safari-frame.js");
    format!(
        "((setTimeout,clearTimeout,setInterval,clearInterval)=>{{\n{PAGE_BUNDLE}\n;{FRAMES}\n}})(...window.__wclock);"
    )
}

/// The recorder was written for the extension; here its messages go to the host.
pub fn rec_script() -> String {
    let send =
        "(m)=>{try{window.ipc.postMessage(JSON.stringify({ev:\"rec\",step:m.step,url:location.href}))}catch(e){}}";
    let own = !cfg!(windows);
    format!("(()=>{{const chrome={{runtime:{{sendMessage:{send}}}}},OWN_EVENTS={own};\n{PAGE_REC}\n}})()")
}

struct View {
    webview: WebView,
    window: Window,
    #[cfg(not(any(windows, target_os = "macos")))]
    away: away::Away,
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
        let spare = self.browser.tab(id).is_some_and(|t| t.spare.load(SeqCst));
        let shown = self.browser.shown.load(SeqCst) && !spare;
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
                if fresh.tabs().len() >= MAX_TABS {
                    fresh.send(Ev::Load { tab: id, url });
                } else {
                    fresh.opening.fetch_add(1, SeqCst);
                    let b = Arc::clone(&fresh);
                    std::thread::spawn(move || {
                        cmds::popup(&b, id, url);
                        b.opening.fetch_sub(1, SeqCst);
                    });
                }
                NewWindowResponse::Deny
            })
            .with_download_started_handler(move |from, path| {
                let name = path.file_name().map(|n| n.to_os_string()).unwrap_or_else(|| "download".into());
                let _ = fs::create_dir_all(&folder);
                *path = folder.join(name);
                started.fetching.fetch_add(1, SeqCst);
                page::lock(&started.downloads).push(format!("started {} ({})", path.display(), url::short(&from, 60)));
                true
            })
            .with_download_completed_handler(move |_, path, ok| {
                let name = path.map(|p| p.display().to_string()).unwrap_or_default();
                let line = if ok { format!("done {name}") } else { format!("failed {name}") };
                page::lock(&done.downloads).push(line);
                done.fetching.fetch_sub(1, SeqCst);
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
        let view = View { webview: builder.build(&window)?, window };
        #[cfg(not(any(windows, target_os = "macos")))]
        let view = {
            let (webview, away) = away::Away::build(builder, &window, shown)?;
            View { webview, window, away }
        };
        #[cfg(windows)]
        engine::prepare(&view.webview, &self.browser, id, !shown);
        #[cfg(not(windows))]
        filters::block_ads(&view.webview, &self.downloads.with_file_name("filters"));
        #[cfg(not(windows))]
        webframes::install(&view.webview, &self.browser, id);
        self.views.insert(id, view);
        Ok(())
    }

    fn show(&mut self, tab: Option<u32>, focus: bool) {
        self.browser.shown.store(true, SeqCst);
        let front = tab.or_else(|| self.browser.target().map(|t| t.id));
        for (id, view) in &self.views {
            if self.browser.tab(*id).is_some_and(|t| t.spare.load(SeqCst)) {
                continue;
            }
            #[cfg(windows)]
            if self.browser.tab(*id).is_some_and(|t| t.asleep.swap(false, SeqCst)) {
                engine::park(&view.webview, false);
            }
            place(view, true);
            if focus && Some(*id) == front {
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
            #[cfg(target_os = "macos")]
            Ev::Js { .. } | Ev::Look { .. } => {}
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
                        Hist::Fresh => fresh::reload(&v.webview),
                    };
                }
            }
            Ev::Cdp { tab, id, session, method, params } => match self.views.get(&tab) {
                #[cfg(windows)]
                Some(v) => engine::cdp(&v.webview, &self.browser, id, session.as_deref(), &method, &params),
                #[cfg(not(windows))]
                Some(_) => {
                    let _ = session;
                    self.browser.fulfil(&id, Err(format!("{method} {params}: no debugger on this system")));
                }
                None => self.browser.fulfil(&id, Err("tab is gone -> try: wisply tabs".into())),
            },
            Ev::Dialog { tab, id, accept, text } => {
                #[cfg(windows)]
                engine::answer(tab, accept, text);
                #[cfg(not(windows))]
                let _ = (accept, text);
                self.browser.clear_dialog(tab);
                self.browser.fulfil(&id, Ok(serde_json::Value::Null));
            }
            Ev::Mute { tab, on } => {
                #[cfg(windows)]
                if let Some(v) = self.views.get(&tab) {
                    engine::mute(&v.webview, on);
                }
                #[cfg(not(windows))]
                let _ = (tab, on);
            }
            Ev::NewTab { id, reply } => {
                let _ = reply.try_send(self.open(id, target).map_err(|e| e.to_string()));
            }
            Ev::Warm => {
                if let Some(id) = self.browser.spare_tab()
                    && self.open(id, target).is_err()
                {
                    self.browser.drop_tab(id);
                }
            }
            Ev::Close { tab } | Ev::Sleep { tab } => {
                #[cfg(windows)]
                engine::answer(tab, false, None);
                #[cfg(not(windows))]
                webframes::forget(Some(tab));
                self.views.remove(&tab);
            }
            Ev::Park { tab, on } => {
                #[cfg(windows)]
                if let Some(v) = self.views.get(&tab) {
                    engine::park(&v.webview, on);
                }
                #[cfg(not(any(windows, target_os = "macos")))]
                if let Some(v) = self.views.get(&tab) {
                    v.away.rest(on);
                }
                #[cfg(target_os = "macos")]
                let _ = (tab, on);
            }
            #[cfg(not(windows))]
            Ev::Size { tab, w, h } => {
                if let Some(v) = self.views.get(&tab) {
                    v.window.set_inner_size(LogicalSize::new(w, h));
                    #[cfg(not(target_os = "macos"))]
                    v.away.resize(w, h);
                }
            }
            #[cfg(not(windows))]
            Ev::Script { tab, id, body } => match self.views.get(&tab) {
                Some(v) => {
                    let b = Arc::clone(&self.browser);
                    strict::run(&v.webview, &body, move |why| b.fulfil(&id, Err(why)));
                }
                None => self.browser.fulfil(&id, Err("tab is gone -> try: wisply tabs".into())),
            },
            #[cfg(not(windows))]
            Ev::Picture { tab, id, area } => match self.views.get(&tab) {
                Some(v) => {
                    use base64::Engine;
                    let b = Arc::clone(&self.browser);
                    picture::take(&v.webview, area, move |got| {
                        let text = got.map(|raw| base64::engine::general_purpose::STANDARD.encode(raw));
                        b.fulfil(
                            &id,
                            text.map(serde_json::Value::from).map_err(|e| format!("no picture of the page: {e}")),
                        );
                    });
                }
                None => self.browser.fulfil(&id, Err("tab is gone -> try: wisply tabs".into())),
            },
            #[cfg(not(windows))]
            Ev::Frame { tab, id, frame, cmd } => {
                if !webframes::give(tab, &frame, cmd) {
                    self.browser.fulfil(&id, Err(page::NO_FRAME.into()));
                }
            }
            #[cfg(not(windows))]
            Ev::Native { tab, id, job } => {
                // The jar is the same for every view.
                let view = match job {
                    tools::Job::Import(_) => self.views.values().next(),
                    _ => self.views.get(&tab),
                };
                match view {
                    Some(v) => {
                        let file = self.downloads.with_file_name(format!("{id}.pdf"));
                        let b = Arc::clone(&self.browser);
                        tools::run(&v.webview, job, file, Box::new(move |got| b.fulfil(&id, got)));
                    }
                    None => self.browser.fulfil(&id, Err("tab is gone -> try: wisply tabs".into())),
                }
            }
            #[cfg(windows)]
            Ev::Cookies(rows) => {
                if let Some(v) = self.views.values().next() {
                    for c in rows.iter().filter_map(cookie) {
                        let _ = v.webview.set_cookie(&c);
                    }
                }
            }
            Ev::Show(tab, focus) => self.show(tab, focus),
            Ev::Hide => self.hide(),
            Ev::Quit => {
                #[cfg(not(windows))]
                webframes::forget(None);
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
    #[cfg(not(any(windows, target_os = "macos")))]
    view.away.place(&view.webview, &view.window, shown);
    #[cfg(not(windows))]
    view.window.set_visible(shown);
    view.window.set_outer_position(LogicalPosition::new(at.0, at.1));
}

#[cfg(windows)]
mod engine {
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::sync::Arc;

    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT, COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD,
        COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM, COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, ICoreWebView2_3, ICoreWebView2_8, ICoreWebView2_11, ICoreWebView2_19,
        ICoreWebView2Deferral, ICoreWebView2DevToolsProtocolEventReceivedEventArgs2,
        ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2WebResourceRequestedEventArgs,
    };
    use webview2_com::{
        CallDevToolsProtocolMethodCompletedHandler, DevToolsProtocolEventReceivedEventHandler,
        ScriptDialogOpeningEventHandler, TrySuspendCompletedHandler, WebMessageReceivedEventHandler,
        WebResourceRequestedEventHandler, take_pwstr,
    };
    use windows::Win32::System::Com::IStream;
    use windows::core::{HSTRING, Interface, PWSTR, w};
    use wry::{WebView, WebViewExtWindows};

    use crate::block::Kind;
    use crate::page::Browser;

    type Held = (ICoreWebView2ScriptDialogOpeningEventArgs, ICoreWebView2Deferral);

    thread_local! {
        static DIALOGS: RefCell<HashMap<u32, Held>> = RefCell::default();
    }

    fn release(held: Option<Held>, accept: bool, text: Option<String>) {
        let Some((args, deferral)) = held else { return };
        unsafe {
            if accept {
                let mut usual = PWSTR::null();
                let said = match text {
                    Some(t) => Some(t),
                    None => args.DefaultText(&mut usual).ok().map(|()| take_pwstr(usual)),
                };
                if let Some(t) = said {
                    let _ = args.SetResultText(&HSTRING::from(t));
                }
                let _ = args.Accept();
            }
            let _ = deferral.Complete();
        }
    }

    pub fn answer(tab: u32, accept: bool, text: Option<String>) {
        release(DIALOGS.with(|d| d.borrow_mut().remove(&tab)), accept, text);
    }

    /// A dialog stays open until `wisply dialog` answers it, the way it does
    /// in a browser a person sits in front of.
    fn dialogs(webview: &WebView, browser: &Arc<Browser>, tab: u32) -> windows::core::Result<()> {
        let (core, b) = (webview.webview(), Arc::clone(browser));
        let handler = ScriptDialogOpeningEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_SCRIPT_DIALOG_KIND_ALERT;
            unsafe { args.Kind(&mut kind)? };
            if kind == COREWEBVIEW2_SCRIPT_DIALOG_KIND_BEFOREUNLOAD {
                return unsafe { args.Accept() };
            }
            let name = match kind {
                COREWEBVIEW2_SCRIPT_DIALOG_KIND_CONFIRM => "confirm",
                COREWEBVIEW2_SCRIPT_DIALOG_KIND_PROMPT => "prompt",
                _ => "alert",
            };
            let mut said = PWSTR::null();
            unsafe { args.Message(&mut said)? };
            let deferral = unsafe { args.GetDeferral()? };
            release(DIALOGS.with(|d| d.borrow_mut().insert(tab, (args, deferral))), false, None);
            b.on_dialog(tab, name, take_pwstr(said));
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            core.Settings()?.SetAreDefaultScriptDialogsEnabled(false)?;
            core.add_ScriptDialogOpening(&handler, &mut token)
        }
    }

    /// wry drops every message from a page whose address has no host (`file:///C:/page.html`): it cannot turn the
    /// address into a request. Those pages get their own receiver, so a local page answers like any other.
    fn file_pages(webview: &WebView, browser: &Arc<Browser>, tab: u32) -> windows::core::Result<()> {
        let b = Arc::clone(browser);
        let handler = WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut from = PWSTR::null();
            unsafe { args.Source(&mut from)? };
            if !crate::url::hostless(&take_pwstr(from)) {
                return Ok(());
            }
            let mut body = PWSTR::null();
            unsafe { args.TryGetWebMessageAsString(&mut body)? };
            b.on_ipc(tab, &take_pwstr(body));
            Ok(())
        }));
        let mut token = 0;
        unsafe { webview.webview().add_WebMessageReceived(&handler, &mut token) }
    }

    /// Tells what a page drags, see `input::drag`.
    fn drags(webview: &WebView, browser: &Arc<Browser>, tab: u32) -> windows::core::Result<()> {
        let b = Arc::clone(browser);
        let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
            let Some(args) = args else { return Ok(()) };
            let mut body = PWSTR::null();
            unsafe { args.ParameterObjectAsJson(&mut body)? };
            b.on_drag(tab, &take_pwstr(body));
            Ok(())
        }));
        let mut token = 0;
        unsafe {
            webview
                .webview()
                .GetDevToolsProtocolEventReceiver(w!("Input.dragIntercepted"))?
                .add_DevToolsProtocolEventReceived(&handler, &mut token)
        }
    }

    fn targets(webview: &WebView, browser: &Arc<Browser>, tab: u32) -> windows::core::Result<()> {
        let core = webview.webview();
        for (name, attached) in [(w!("Target.attachedToTarget"), true), (w!("Target.detachedFromTarget"), false)] {
            let b = Arc::clone(browser);
            let handler = DevToolsProtocolEventReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                let mut body = PWSTR::null();
                unsafe { args.ParameterObjectAsJson(&mut body)? };
                let mut parent = String::new();
                if let Ok(more) = args.cast::<ICoreWebView2DevToolsProtocolEventReceivedEventArgs2>() {
                    let mut sid = PWSTR::null();
                    if unsafe { more.SessionId(&mut sid) }.is_ok() {
                        parent = take_pwstr(sid);
                    }
                }
                b.on_target(tab, &take_pwstr(body), parent, attached);
                Ok(())
            }));
            let mut token = 0;
            unsafe {
                core.GetDevToolsProtocolEventReceiver(name)?.add_DevToolsProtocolEventReceived(&handler, &mut token)?
            };
        }
        Ok(())
    }

    pub fn cdp(
        webview: &WebView,
        browser: &Arc<Browser>,
        id: String,
        session: Option<&str>,
        method: &str,
        params: &str,
    ) {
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
        let (method, params) = (HSTRING::from(method), HSTRING::from(params));
        let sent = unsafe {
            match session {
                Some(s) => core.cast::<ICoreWebView2_11>().and_then(|inner| {
                    inner.CallDevToolsProtocolMethodForSession(&HSTRING::from(s), &method, &params, &handler)
                }),
                None => core.CallDevToolsProtocolMethod(&method, &params, &handler),
            }
        };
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
        let _ = dialogs(webview, browser, tab);
        let _ = targets(webview, browser, tab);
        let _ = drags(webview, browser, tab);
        let _ = file_pages(webview, browser, tab);
        if std::env::var_os("WISPLY_BROWSER_NOBLOCK").is_none() {
            let _ = filter(webview, browser, tab);
        }
    }
}

#[cfg(windows)]
fn cookie(row: &serde_json::Value) -> Option<wry::cookie::Cookie<'static>> {
    use wry::cookie::{Cookie, Expiration, SameSite, time::OffsetDateTime};
    let row = tools::row(row, tools::now())?;
    let mut c = Cookie::new(row.name, row.value);
    c.set_domain(row.domain);
    c.set_path(row.path);
    c.set_secure(row.secure);
    c.set_http_only(row.http_only);
    c.set_same_site(match row.same_site {
        tools::Same::Strict => SameSite::Strict,
        tools::Same::None => SameSite::None,
        tools::Same::Lax => SameSite::Lax,
    });
    if let Ok(at) = OffsetDateTime::from_unix_timestamp(row.until) {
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
    #[cfg(target_os = "macos")]
    if args.iter().any(|a| a == "--safari") {
        return safari::serve(home, &dir).map_err(io_err);
    }
    let guard =
        fs::OpenOptions::new().create(true).truncate(false).write(true).open(dir.join("lock")).map_err(io_err)?;
    if guard.try_lock().is_err() {
        return Ok(());
    }
    let event_loop = EventLoopBuilder::<Ev>::with_user_event().build();
    let salt = wisply_proto::random_token().map_err(io_err)?;
    let proxy = Mutex::new(event_loop.create_proxy());
    let sink = Arc::new(move |ev| page::lock(&proxy).send_event(ev).is_ok());
    let browser = Arc::new(Browser::new(home.clone(), sink, salt));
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
