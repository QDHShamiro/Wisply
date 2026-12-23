use std::thread;
use std::time::Duration;

use serde_json::{Value, json};

use crate::page::{Browser, CALL_MS, Tab, lock};

const ALT: u32 = 1;
const CTRL: u32 = 2;
const META: u32 = 4;
const SHIFT: u32 = 8;

struct Key {
    key: String,
    code: String,
    vk: u32,
    text: Option<String>,
}

fn key(key: &str, code: &str, vk: u32, text: Option<&str>) -> Key {
    Key { key: key.into(), code: code.into(), vk, text: text.map(str::to_string) }
}

fn modifier(name: &str) -> Option<u32> {
    Some(match name {
        "alt" | "option" => ALT,
        "ctrl" | "control" | "strg" => CTRL,
        "meta" | "cmd" | "win" | "super" => META,
        "shift" | "umschalt" => SHIFT,
        "altgr" => ALT | CTRL,
        _ => return None,
    })
}

fn mod_key(bit: u32) -> (&'static str, &'static str, u32) {
    match bit {
        ALT => ("Alt", "AltLeft", 18),
        CTRL => ("Control", "ControlLeft", 17),
        META => ("Meta", "MetaLeft", 91),
        _ => ("Shift", "ShiftLeft", 16),
    }
}

fn named(low: &str) -> Option<Key> {
    Some(match low {
        "enter" | "return" => key("Enter", "Enter", 13, Some("\r")),
        "tab" => key("Tab", "Tab", 9, None),
        "escape" | "esc" => key("Escape", "Escape", 27, None),
        "backspace" | "bksp" => key("Backspace", "Backspace", 8, None),
        "delete" | "del" | "entf" => key("Delete", "Delete", 46, None),
        "space" => key(" ", "Space", 32, Some(" ")),
        "up" | "arrowup" => key("ArrowUp", "ArrowUp", 38, None),
        "down" | "arrowdown" => key("ArrowDown", "ArrowDown", 40, None),
        "left" | "arrowleft" => key("ArrowLeft", "ArrowLeft", 37, None),
        "right" | "arrowright" => key("ArrowRight", "ArrowRight", 39, None),
        "home" | "pos1" => key("Home", "Home", 36, None),
        "end" => key("End", "End", 35, None),
        "pageup" | "pgup" => key("PageUp", "PageUp", 33, None),
        "pagedown" | "pgdn" => key("PageDown", "PageDown", 34, None),
        "insert" | "ins" => key("Insert", "Insert", 45, None),
        "plus" => key("+", "Equal", 187, Some("+")),
        "minus" => key("-", "Minus", 189, Some("-")),
        "comma" => key(",", "Comma", 188, Some(",")),
        "period" => key(".", "Period", 190, Some(".")),
        _ => return None,
    })
}

fn key_def(name: &str) -> Result<Key, String> {
    let low = name.to_lowercase();
    if let Some(k) = named(&low) {
        return Ok(k);
    }
    if let Some(n) = low.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Ok(key(&format!("F{n}"), &format!("F{n}"), 111 + n, None));
    }
    let mut chars = name.chars();
    if let (Some(c), None) = (chars.next(), chars.next()) {
        let s = c.to_string();
        if c.is_ascii_alphabetic() {
            let up = c.to_ascii_uppercase();
            return Ok(key(&s, &format!("Key{up}"), up as u32, Some(&s)));
        }
        if c.is_ascii_digit() {
            return Ok(key(&s, &format!("Digit{c}"), c as u32, Some(&s)));
        }
        return Ok(key(&s, "", 0, Some(&s)));
    }
    Err(format!("unknown key '{name}'"))
}

fn parse_combo(combo: &str) -> (u32, String) {
    let c: String = combo.chars().filter(|ch| !ch.is_whitespace()).collect();
    let mut parts: Vec<&str> = if c == "+" || c.ends_with("++") {
        let mut p: Vec<&str> = c[..c.len().saturating_sub(2)].split('+').filter(|s| !s.is_empty()).collect();
        p.push("+");
        p
    } else {
        c.split('+').filter(|s| !s.is_empty()).collect()
    };
    let many = parts.len() > 1;
    let mut mods = 0;
    let mut keys = Vec::new();
    for p in &parts {
        match modifier(&p.to_lowercase()) {
            Some(m) if many => mods |= m,
            _ => keys.push(*p),
        }
    }
    let last = keys.pop().or_else(|| parts.pop()).unwrap_or("");
    (mods, last.to_string())
}

#[cfg(windows)]
fn dom(b: &Browser, tab: &Tab, f: &str, args: Value) -> Result<(), String> {
    b.call(tab, f, args, CALL_MS).map(|_| ())
}

/// Input that lands on a frame goes on into it.
#[cfg(not(windows))]
fn dom(b: &Browser, tab: &Tab, f: &str, args: Value) -> Result<(), String> {
    let res = b.call(tab, f, args.clone(), CALL_MS)?;
    crate::cmds::follow_into_frame(b, tab, f, args, res)
}

fn mouse(b: &Browser, tab: &Tab, params: Value) -> Result<(), String> {
    b.cdp(tab, "Input.dispatchMouseEvent", params).map(|_| ())
}

fn key_event(b: &Browser, tab: &Tab, params: Value) -> Result<(), String> {
    b.cdp(tab, "Input.dispatchKeyEvent", params).map(|_| ())
}

pub fn click(b: &Browser, tab: &Tab, x: f64, y: f64, button: Option<&str>, count: u64) -> Result<(), String> {
    let button = button.unwrap_or("left");
    let count = count.max(1);
    if !b.use_cdp {
        return dom(b, tab, "dom.clickAt", json!([x, y, button, count]));
    }
    let buttons = match button {
        "right" => 2,
        "middle" => 4,
        _ => 1,
    };
    mouse(b, tab, json!({"type": "mouseMoved", "x": x, "y": y}))?;
    for i in 1..=count {
        mouse(
            b,
            tab,
            json!({"type": "mousePressed", "x": x, "y": y, "button": button, "buttons": buttons, "clickCount": i}),
        )?;
        mouse(
            b,
            tab,
            json!({"type": "mouseReleased", "x": x, "y": y, "button": button, "buttons": 0, "clickCount": i}),
        )?;
    }
    Ok(())
}

pub fn hover(b: &Browser, tab: &Tab, x: f64, y: f64) -> Result<(), String> {
    if !b.use_cdp {
        return dom(b, tab, "dom.hover", json!([x, y]));
    }
    mouse(b, tab, json!({"type": "mouseMoved", "x": x, "y": y}))?;
    thread::sleep(Duration::from_millis(80));
    Ok(())
}

pub fn wheel(b: &Browser, tab: &Tab, x: f64, y: f64, dy: f64) -> Result<(), String> {
    if !b.use_cdp {
        return dom(b, tab, "dom.wheel", json!([x, y, dy]));
    }
    mouse(b, tab, json!({"type": "mouseWheel", "x": x, "y": y, "deltaX": 0, "deltaY": dy}))
}

fn between(a: (f64, f64), b: (f64, f64), f: f64) -> (f64, f64) {
    (a.0 + (b.0 - a.0) * f, a.1 + (b.1 - a.1) * f)
}

/// `aim` answers where the target is once the drag has begun: it may have to be scrolled into the window first.
pub fn drag(
    b: &Browser,
    tab: &Tab,
    from: (f64, f64),
    aim: impl FnOnce() -> Result<(f64, f64), String>,
) -> Result<(), String> {
    if !b.use_cdp {
        return page_drag(b, tab, from, aim);
    }
    let caught = b.cdp(tab, "Input.setInterceptDrags", json!({"enabled": true})).is_ok();
    lock(&tab.drag).take();
    let done = debugger_drag(b, tab, from, aim, caught);
    if done.is_err() {
        let data = lock(&tab.drag).clone();
        if let Some(data) = data {
            let _ = drag_event(b, tab, "dragCancel", from, &data);
        }
        let _ = release(b, tab, from);
    }
    if caught {
        let _ = b.cdp(tab, "Input.setInterceptDrags", json!({"enabled": false}));
    }
    lock(&tab.drag).take();
    done
}

fn release(b: &Browser, tab: &Tab, at: (f64, f64)) -> Result<(), String> {
    mouse(b, tab, json!({"type": "mouseReleased", "x": at.0, "y": at.1, "button": "left", "clickCount": 1}))
}

fn drag_event(b: &Browser, tab: &Tab, kind: &str, at: (f64, f64), data: &Value) -> Result<(), String> {
    let params = json!({"type": kind, "x": at.0, "y": at.1, "data": data});
    b.cdp(tab, "Input.dispatchDragEvent", params).map(|_| ())
}

fn debugger_drag(
    b: &Browser,
    tab: &Tab,
    from: (f64, f64),
    aim: impl FnOnce() -> Result<(f64, f64), String>,
    caught: bool,
) -> Result<(), String> {
    let dragged = || lock(&tab.drag).clone();
    let to_point = |(x, y): (f64, f64)| {
        mouse(b, tab, json!({"type": "mouseMoved", "x": x, "y": y, "button": "left", "buttons": 1}))?;
        thread::sleep(Duration::from_millis(16));
        Ok::<(), String>(())
    };
    mouse(
        b,
        tab,
        json!({"type": "mousePressed", "x": from.0, "y": from.1, "button": "left", "buttons": 1, "clickCount": 1}),
    )?;
    // A few pixels first: the page starts its drag while the source is still under the pointer.
    for d in [6.0, 12.0] {
        to_point((from.0 + d, from.1 + d))?;
    }
    for _ in 0..10 {
        if !caught || dragged().is_some() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    let to = aim()?;
    for i in 1..=10 {
        if dragged().is_some() {
            break;
        }
        to_point(between(from, to, f64::from(i) / 10.0))?;
    }
    if let Some(data) = dragged() {
        for (kind, f) in [("dragEnter", 0.5), ("dragOver", 0.5), ("dragOver", 1.0), ("dragOver", 1.0), ("drop", 1.0)] {
            drag_event(b, tab, kind, between(from, to, f), &data)?;
        }
    }
    release(b, tab, to)
}

/// Without the debugger the page makes the events itself, one call per step, see extension/page-act.js.
fn page_drag(
    b: &Browser,
    tab: &Tab,
    from: (f64, f64),
    aim: impl FnOnce() -> Result<(f64, f64), String>,
) -> Result<(), String> {
    let held = b.call(tab, "act.grab", json!([from.0, from.1]), CALL_MS)?;
    if held.get("frame").is_some() {
        return Err("drag inside this frame needs a Chromium browser -> try: wisply browser use brave".into());
    }
    if held.get("none").is_some() {
        return Err("nothing on the page at that point -> try: wisply snap".into());
    }
    let carry = |(x, y): (f64, f64)| dom(b, tab, "act.carry", json!([x, y]));
    let carried = aim().and_then(|to| {
        for f in [0.25, 0.5, 0.75, 1.0, 1.0] {
            carry(between(from, to, f))?;
        }
        Ok(to)
    });
    // A failed step lets go outside the window, so the page does not stay in the middle of a drag.
    let end = *carried.as_ref().unwrap_or(&(-1.0, -1.0));
    if carried.is_err() {
        let _ = carry(end);
    }
    let dropped = dom(b, tab, "act.drop", json!([end.0, end.1]));
    carried.and(dropped)
}

pub fn insert(b: &Browser, tab: &Tab, text: &str) -> Result<(), String> {
    if !b.use_cdp {
        return dom(b, tab, "dom.insert", json!([text]));
    }
    b.cdp(tab, "Input.insertText", json!({"text": text})).map(|_| ())
}

pub fn press(b: &Browser, tab: &Tab, combo: &str) -> Result<(), String> {
    let (mods, name) = parse_combo(combo);
    let k = key_def(&name)?;
    if !b.use_cdp {
        let arg = json!({"key": k.key, "code": k.code, "vk": k.vk, "text": k.text, "mods": mods});
        return dom(b, tab, "dom.key", json!([arg]));
    }
    let mut held = Vec::new();
    let mut now = 0;
    for bit in [CTRL, ALT, META, SHIFT] {
        if mods & bit != 0 {
            held.push(bit);
            now |= bit;
            let (key, code, vk) = mod_key(bit);
            key_event(
                b,
                tab,
                json!({"type": "rawKeyDown", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": now}),
            )?;
        }
    }
    let plain = k.text.is_some() && mods & (ALT | CTRL | META) == 0;
    let mut ev = json!({"key": k.key, "code": k.code, "windowsVirtualKeyCode": k.vk, "nativeVirtualKeyCode": k.vk, "modifiers": mods});
    let mut send = |kind: &str, text: Option<&String>| {
        ev["type"] = json!(kind);
        if let Some(t) = text {
            ev["text"] = json!(t);
            ev["unmodifiedText"] = json!(t);
        }
        key_event(b, tab, ev.clone())
    };
    if plain {
        send("keyDown", k.text.as_ref())?
    } else {
        send("rawKeyDown", None)?
    }
    send("keyUp", None)?;
    for bit in held.into_iter().rev() {
        now &= !bit;
        let (key, code, vk) = mod_key(bit);
        key_event(
            b,
            tab,
            json!({"type": "keyUp", "key": key, "code": code, "windowsVirtualKeyCode": vk, "modifiers": now}),
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combos_split_into_modifiers_and_key() {
        assert_eq!(parse_combo("Ctrl+Shift+A"), (CTRL | SHIFT, "A".to_string()));
        assert_eq!(parse_combo("Enter"), (0, "Enter".to_string()));
        assert_eq!(parse_combo("ctrl++"), (CTRL, "+".to_string()));
        assert_eq!(parse_combo("+"), (0, "+".to_string()));
        assert_eq!(parse_combo("shift"), (0, "shift".to_string()));
    }

    #[test]
    fn keys_are_known() {
        assert_eq!(key_def("f5").map(|k| k.vk), Ok(116));
        assert_eq!(key_def("a").map(|k| (k.code, k.vk)), Ok(("KeyA".to_string(), 65)));
        assert_eq!(key_def("pos1").map(|k| k.key), Ok("Home".to_string()));
        assert!(key_def("nope").is_err());
    }
}
