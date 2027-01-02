#![cfg_attr(windows, windows_subsystem = "windows")]

mod assets;
mod bridge;
#[cfg(windows)]
mod card;
mod folder;
mod link;
#[cfg(windows)]
mod paths;
mod reopen;
#[cfg(windows)]
mod shot;
mod video;
mod win;

use std::borrow::Cow;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, Theme, WindowBuilder};
use wry::WebViewBuilder;
use wry::http::Response;

/// Starts the small card instead of the window, and names its page.
const OVERLAY: &str = "overlay";
const TITLE: &str = "Wisply";
const SIZE: (f64, f64) = (1280.0, 820.0);
const MIN_SIZE: (f64, f64) = (720.0, 480.0);
const START: &str = "wisply://localhost/";
const BACKGROUND: (u8, u8, u8, u8) = (0, 0, 0, 0);
#[cfg(windows)]
const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --lang=en-US --accept-lang=en-US";
const QUIET_ENV: &str = "WISPLY_UI_QUIET";
const HELP: &str = "the Wisply window, open it with wisply ui";
const ICON_SMALL: &[u8] = include_bytes!("../icons/32.png");
const ICON_BIG: &[u8] = include_bytes!("../icons/256.png");

pub enum Ev {
    Reply(u64, i32, String),
    /// Another start of the window wants this page shown here.
    Page(String),
    /// The program was started again, this one is over.
    Quit,
    /// The page of the overlay wants something of its window.
    #[cfg(windows)]
    Card(u64, Vec<String>),
    /// The keys of the overlay were pressed.
    #[cfg(windows)]
    Toggle,
    #[cfg(windows)]
    Show,
    /// Time to look what is in front.
    #[cfg(windows)]
    Front,
}

fn ours(url: &str) -> bool {
    let rest = url.strip_prefix("wisply://localhost").or_else(|| url.strip_prefix("http://wisply.localhost"));
    rest.is_some_and(|r| r.is_empty() || r.starts_with('/')) || url == "about:blank"
}

fn icon(png: &[u8]) -> Option<Icon> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?.into_rgba8();
    let (w, h) = img.dimensions();
    Icon::from_rgba(img.into_raw(), w, h).ok()
}

fn main() -> wry::Result<()> {
    if let Some(arg) = std::env::args().nth(1).filter(|a| ["--version", "-V", "--help", "-h"].contains(&a.as_str())) {
        let version = format!("wisply-ui {}", env!("CARGO_PKG_VERSION"));
        println!("{}", if arg.contains('V') || arg == "--version" { version } else { format!("{version}: {HELP}") });
        return Ok(());
    }
    let again = reopen::wait();
    let arg = std::env::args().nth(1);
    let page = arg.as_deref().and_then(link::page);
    let quiet = std::env::var_os(QUIET_ENV).is_some();
    #[cfg(windows)]
    if page.is_some_and(|p| link::hand_over(p, quiet)) {
        return Ok(());
    }
    let over = cfg!(windows) && arg.as_deref() == Some(OVERLAY);
    #[cfg(windows)]
    if over && card::running() {
        return Ok(());
    }
    let home = wisply_proto::home();
    let mut events = EventLoopBuilder::<Ev>::with_user_event();
    #[cfg(windows)]
    let handed = {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let (send, handed) = std::sync::mpsc::channel();
        events.with_msg_hook(move |msg| {
            let heard = if over { card::heard(msg) } else { link::taken(msg).map(Ev::Page) };
            heard.is_some_and(|ev| send.send(ev).is_ok())
        });
        handed
    };
    let event_loop = events.build();
    #[cfg(windows)]
    {
        let proxy = event_loop.create_proxy();
        std::thread::spawn(move || handed.iter().try_for_each(|ev| proxy.send_event(ev)));
    }
    let proxy = event_loop.create_proxy();
    let builder = WindowBuilder::new()
        .with_title(TITLE)
        .with_theme(Some(Theme::Dark))
        .with_transparent(true)
        .with_window_icon(icon(if cfg!(windows) { ICON_SMALL } else { ICON_BIG }))
        .with_inner_size(LogicalSize::new(SIZE.0, SIZE.1))
        .with_min_inner_size(LogicalSize::new(MIN_SIZE.0, MIN_SIZE.1))
        .with_focused(!quiet);
    #[cfg(windows)]
    let builder = {
        use tao::platform::windows::WindowBuilderExtWindows;
        let builder = builder.with_taskbar_icon(icon(ICON_BIG));
        if over {
            builder
                .with_title(card::TITLE)
                .with_decorations(false)
                .with_undecorated_shadow(false)
                .with_resizable(false)
                .with_min_inner_size(LogicalSize::new(1.0, 1.0))
                .with_always_on_top(true)
                .with_visible(false)
                .with_focused(false)
        } else {
            builder
        }
    };
    let window = builder.build(&event_loop).map_err(|e| wry::Error::Io(std::io::Error::other(e.to_string())))?;
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win::set_owner(window.hwnd());
    }
    #[cfg(windows)]
    let mut card = over.then(|| {
        use tao::platform::windows::WindowExtWindows;
        card::watch(event_loop.create_proxy());
        card::Card::new(window.hwnd())
    });
    #[cfg(windows)]
    let mut store = wry::WebContext::new(card::store().filter(|_| over));
    #[cfg(windows)]
    let builder = WebViewBuilder::new_with_web_context(&mut store);
    #[cfg(not(windows))]
    let builder = WebViewBuilder::new();
    let start = if over { format!("{START}{OVERLAY}.html") } else { START.to_string() };
    let builder = builder
        .with_background_color(BACKGROUND)
        .with_transparent(true)
        .with_custom_protocol("wisply".into(), |_, req| {
            #[cfg(windows)]
            if req.uri().path() == shot::PATH
                && let Some(picture) = shot::last()
            {
                let answer =
                    Response::builder().header("Content-Type", "image/bmp").header("Cache-Control", "no-store");
                return answer.body(Cow::Owned(picture)).unwrap_or_default();
            }
            let (status, kind, body) = assets::serve(req.uri().path());
            Response::builder()
                .status(status)
                .header("Content-Type", kind)
                .header("Content-Security-Policy", assets::CSP)
                .header("Cache-Control", "no-store")
                .body(Cow::Borrowed(body))
                .unwrap_or_else(|_| Response::new(Cow::Borrowed(&[][..])))
        })
        .with_ipc_handler(move |req| bridge::ask(&home, &proxy, req.body()))
        .with_navigation_handler(|url| ours(&url) || video::is_editor(&url))
        .with_new_window_req_handler(|url, _| {
            bridge::open_outside(&url);
            wry::NewWindowResponse::Deny
        })
        .with_focused(!quiet && !over)
        .with_initialization_script(format!("window.wisply = \"{}\"", env!("CARGO_PKG_VERSION")))
        .with_url(page.or(again.filter(|_| !over)).map_or(start, |p| format!("{START}#/{p}")));
    #[cfg(windows)]
    let builder = {
        use wry::WebViewBuilderExtWindows;
        builder.with_additional_browser_args(BROWSER_ARGS)
    };
    #[cfg(any(windows, target_os = "macos"))]
    let webview = builder.build(&window)?;
    #[cfg(windows)]
    paths::listen(&webview, event_loop.create_proxy());
    #[cfg(not(any(windows, target_os = "macos")))]
    let webview = {
        use tao::platform::unix::WindowExtUnix;
        use wry::WebViewBuilderExtUnix;
        let vbox = window.default_vbox().ok_or(wry::Error::MessageSender)?;
        builder.build_gtk(vbox)?
    };
    event_loop.run(move |event, _, flow| {
        *flow = ControlFlow::Wait;
        match event {
            Event::UserEvent(Ev::Reply(id, code, out)) => {
                let text = serde_json::to_string(&out).unwrap_or_else(|_| "\"\"".into());
                let _ = webview.evaluate_script(&format!("window.lt && window.lt.done({id}, {code}, {text})"));
            }
            Event::UserEvent(Ev::Page(page)) => {
                let _ = webview.evaluate_script(&format!("location.hash = \"#/{page}\""));
            }
            #[cfg(windows)]
            Event::UserEvent(Ev::Card(id, argv)) => {
                let (code, out) = card.as_mut().map_or_else(card::start, |c| c.run(&argv, &webview));
                let text = serde_json::to_string(&out).unwrap_or_else(|_| "\"\"".into());
                let _ = webview.evaluate_script(&format!("window.lt && window.lt.done({id}, {code}, {text})"));
            }
            #[cfg(windows)]
            Event::UserEvent(ev @ (Ev::Toggle | Ev::Show | Ev::Front)) => {
                if let Some(c) = card.as_mut() {
                    match ev {
                        Ev::Toggle => c.toggle(&webview),
                        Ev::Show => c.show(true, &webview),
                        _ => c.front(&webview),
                    }
                }
            }
            // Alt+F4 only hides the overlay: its keys still have to work.
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } if card.is_some() => {
                if let Some(c) = card.as_mut() {
                    c.show(false, &webview);
                }
            }
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::ScaleFactorChanged { .. }, .. } if card.is_some() => {
                if let Some(c) = card.as_ref() {
                    c.settle();
                }
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } | Event::UserEvent(Ev::Quit) => {
                *flow = ControlFlow::Exit;
            }
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } if card.is_none() => {
                let _ = webview.set_visible(!window.is_minimized());
            }
            _ => {}
        }
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_icons_decode() {
        assert!(super::icon(super::ICON_SMALL).is_some() && super::icon(super::ICON_BIG).is_some());
    }

    #[test]
    fn only_own_pages_load_inside_the_window() {
        assert!(super::ours("wisply://localhost/") && super::ours("http://wisply.localhost/app.js"));
        assert!(!super::ours("https://example.com") && !super::ours("http://wisply.localhost.evil.com/"));
    }
}
