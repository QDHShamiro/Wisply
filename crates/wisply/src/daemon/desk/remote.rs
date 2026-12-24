use std::os::windows::process::CommandExt;
use std::process::Command;

use image::codecs::jpeg::JpegEncoder;
use image::imageops;
use wisply_core::Fail;

use super::input::{self, Button};
use super::{combo, grab, win};
use crate::daemon::agents::{Input, Shot};

const QUALITY: u8 = 60;
const NO_WINDOW: u32 = 0x0800_0000;
const HWND_BROADCAST: isize = 0xFFFF;
const WM_SYSCOMMAND: u32 = 0x0112;
const SC_MONITORPOWER: usize = 0xF170;
const MEDIA: &[(&str, u16)] =
    &[("vol-up", 0xAF), ("vol-down", 0xAE), ("mute", 0xAD), ("play", 0xB3), ("next", 0xB0), ("prev", 0xB1)];

pub fn screen(width: u32) -> Option<Shot> {
    let img = grab::screen(win::virtual_screen())?;
    let (w, h) = img.dimensions();
    let img = if w > width {
        let tall = (u64::from(h) * u64::from(width) / u64::from(w)).max(1) as u32;
        imageops::thumbnail(&img, width, tall)
    } else {
        img
    };
    let mut jpeg = Vec::new();
    JpegEncoder::new_with_quality(&mut jpeg, QUALITY).encode_image(&img).ok()?;
    Some(Shot { jpeg, w: img.width(), h: img.height() })
}

/// Where the pointer is, as a part of the whole picture: the picture itself does not show it.
pub fn cursor() -> Option<(f64, f64)> {
    let (l, t, r, b) = win::virtual_screen();
    let (x, y) = input::cursor();
    let part = |at: i32, from: i32, to: i32| (f64::from(at - from) / f64::from((to - from).max(1))).clamp(0.0, 1.0);
    (r > l && b > t).then(|| (part(x, l, r), part(y, t, b)))
}

pub fn input(i: &Input) -> Result<(), Fail> {
    match i {
        Input::Move(x, y) => {
            let (l, t, r, b) = win::virtual_screen();
            input::set_cursor(l + (f64::from(r - l) * x) as i32, t + (f64::from(b - t) * y) as i32);
        }
        Input::Nudge(dx, dy) => {
            let (x, y) = input::cursor();
            input::set_cursor(x + dx, y + dy);
        }
        Input::Click { right, double } => {
            input::click(if *right { Button::Right } else { Button::Left }, if *double { 2 } else { 1 });
        }
        Input::Down => input::mouse_down(),
        Input::Up => input::mouse_up(),
        Input::Wheel(d) => input::wheel(*d),
        Input::Type(t) => input::type_text(t),
        Input::Key(c) => input::press(&combo::parse(c, input::scan).map_err(Fail::new)?, false),
    }
    Ok(())
}

fn run(program: &str, args: &[&str]) -> Result<(), Fail> {
    Command::new(program)
        .args(args)
        .creation_flags(NO_WINDOW)
        .spawn()
        .map(drop)
        .map_err(|e| Fail::new(format!("{program} did not start: {e}")))
}

pub fn action(name: &str, apps: &[(String, String)]) -> Result<(), Fail> {
    if let Some((_, vk)) = MEDIA.iter().find(|(n, _)| *n == name) {
        input::key(*vk, false, false);
        input::key(*vk, true, false);
        return Ok(());
    }
    if let Some(app) = name.strip_prefix("open-") {
        let (_, path) = apps.iter().find(|(n, _)| n == app).ok_or_else(|| Fail::new("unknown app"))?;
        return if win::open_target(path) { Ok(()) } else { Err(Fail::new("app did not open")) };
    }
    match name {
        "lock" => run("rundll32.exe", &["user32.dll,LockWorkStation"]),
        "screen-off" => {
            win::post(HWND_BROADCAST, WM_SYSCOMMAND, SC_MONITORPOWER, 2);
            Ok(())
        }
        "restart" => run("shutdown", &["/r", "/t", "5"]),
        "shutdown" => run("shutdown", &["/s", "/t", "5"]),
        _ => Err(Fail::new("unknown action")),
    }
}
