#![cfg_attr(windows, windows_subsystem = "windows")]

mod assets;
mod bridge;
mod folder;
mod link;
#[cfg(windows)]
mod paths;
mod win;

use std::borrow::Cow;

use tao::dpi::LogicalSize;
use tao::event::{Event, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoopBuilder};
use tao::window::{Icon, Theme, WindowBuilder};
use wry::WebViewBuilder;
use wry::http::Response;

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
    let arg = std::env::args().nth(1);
    let page = arg.as_deref().and_then(link::page);
    let quiet = std::env::var_os(QUIET_ENV).is_some();
    #[cfg(windows)]
    if page.is_some_and(|p| link::hand_over(p, quiet)) {
        return Ok(());
    }
    let home = wisply_proto::home();
    let mut events = EventLoopBuilder::<Ev>::with_user_event();
    #[cfg(windows)]
    let handed = {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let (send, handed) = std::sync::mpsc::channel();
        events.with_msg_hook(move |msg| link::taken(msg).is_some_and(|page| send.send(page).is_ok()));
        handed
    };
    let event_loop = events.build();
    #[cfg(windows)]
    {
        let proxy = event_loop.create_proxy();
        std::thread::spawn(move || handed.iter().try_for_each(|page| proxy.send_event(Ev::Page(page))));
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
        builder.with_taskbar_icon(icon(ICON_BIG))
    };
    let window = builder.build(&event_loop).map_err(|e| wry::Error::Io(std::io::Error::other(e.to_string())))?;
    #[cfg(windows)]
    {
        use tao::platform::windows::WindowExtWindows;
        win::set_owner(window.hwnd());
    }
    let builder = WebViewBuilder::new()
        .with_background_color(BACKGROUND)
        .with_transparent(true)
        .with_custom_protocol("wisply".into(), |_, req| {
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
        .with_navigation_handler(|url| ours(&url))
        .with_new_window_req_handler(|url, _| {
            bridge::open_outside(&url);
            wry::NewWindowResponse::Deny
        })
        .with_focused(!quiet)
        .with_url(page.map_or_else(|| START.to_string(), |p| format!("{START}#/{p}")));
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
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => *flow = ControlFlow::Exit,
            #[cfg(windows)]
            Event::WindowEvent { event: WindowEvent::Resized(_), .. } => {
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
