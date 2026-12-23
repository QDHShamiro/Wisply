import { attach, send, dragged, dropDragged, CDP } from "./cdp.js";
import { page, cfg, FRAME_REF } from "./pagecall.js";

// Without the debugger (Firefox) the moves are DOM events made in the page, see page-dom.js.
async function dom(tabId, fn, args, fid) {
  const r = await page(tabId, "dom." + fn, args, fid);
  if (r && r.none) throw new Error(fn === "insert" ? "no text field has the focus -> try: wisply click <ref> first" : "nothing on the page at that point -> try: wisply snap");
  return r;
}

// Vivaldi draws its window itself: while its address bar has the focus, text and keys meant for a tab land there, a
// password too, and Enter searches the web for them. A lone Shift tells whether the page hears its keys.
async function strays(tabId, fid) {
  if (cfg.brand !== "vivaldi") return false;
  const ask = (fn) => page(tabId, fn, [], fid);
  if ((await ask("act.focusedRef")).frame) return false;
  await ask("act.armKey");
  const shift = { key: "Shift", code: "ShiftLeft", windowsVirtualKeyCode: 16, nativeVirtualKeyCode: 16 };
  await send(tabId, "Input.dispatchKeyEvent", Object.assign({ type: "rawKeyDown", modifiers: 8 }, shift));
  await send(tabId, "Input.dispatchKeyEvent", Object.assign({ type: "keyUp" }, shift));
  for (let i = 0; i < 3; i++) {
    if (i) await new Promise((r) => setTimeout(r, 60));
    if ((await ask("act.keySeen")).seen) return false;
  }
  await chrome.scripting.executeScript({ target: { tabId, frameIds: [fid] }, files: ["page-dom.js"] });
  return true;
}

function frameOf(ref) {
  const m = FRAME_REF.exec(ref || "");
  return m ? Number(m[1]) : 0;
}

const MODS = { alt: 1, option: 1, ctrl: 2, control: 2, strg: 2, meta: 4, cmd: 4, win: 4, super: 4, shift: 8, umschalt: 8, altgr: 3 };
const MOD_KEYS = { 1: ["Alt", "AltLeft", 18], 2: ["Control", "ControlLeft", 17], 4: ["Meta", "MetaLeft", 91], 8: ["Shift", "ShiftLeft", 16] };
const NAMED = {
  enter: ["Enter", "Enter", 13, "\r"],
  return: ["Enter", "Enter", 13, "\r"],
  tab: ["Tab", "Tab", 9],
  escape: ["Escape", "Escape", 27],
  esc: ["Escape", "Escape", 27],
  backspace: ["Backspace", "Backspace", 8],
  delete: ["Delete", "Delete", 46],
  del: ["Delete", "Delete", 46],
  space: [" ", "Space", 32, " "],
  up: ["ArrowUp", "ArrowUp", 38],
  down: ["ArrowDown", "ArrowDown", 40],
  left: ["ArrowLeft", "ArrowLeft", 37],
  right: ["ArrowRight", "ArrowRight", 39],
  arrowup: ["ArrowUp", "ArrowUp", 38],
  arrowdown: ["ArrowDown", "ArrowDown", 40],
  arrowleft: ["ArrowLeft", "ArrowLeft", 37],
  arrowright: ["ArrowRight", "ArrowRight", 39],
  home: ["Home", "Home", 36],
  end: ["End", "End", 35],
  pageup: ["PageUp", "PageUp", 33],
  pagedown: ["PageDown", "PageDown", 34],
  pgup: ["PageUp", "PageUp", 33],
  pgdn: ["PageDown", "PageDown", 34],
  insert: ["Insert", "Insert", 45],
  ins: ["Insert", "Insert", 45],
  bksp: ["Backspace", "Backspace", 8],
  entf: ["Delete", "Delete", 46],
  pos1: ["Home", "Home", 36],
  plus: ["+", "Equal", 187, "+"],
  minus: ["-", "Minus", 189, "-"],
  comma: [",", "Comma", 188, ","],
  period: [".", "Period", 190, "."],
};

function keyDef(name) {
  const low = name.toLowerCase();
  if (NAMED[low]) return NAMED[low];
  const f = /^f([1-9]|1[0-9]|2[0-4])$/.exec(low);
  if (f) return ["F" + f[1], "F" + f[1], 111 + Number(f[1])];
  if (name.length === 1) {
    const c = name;
    if (/[a-z]/i.test(c)) return [c, "Key" + c.toUpperCase(), c.toUpperCase().charCodeAt(0), c];
    if (/[0-9]/.test(c)) return [c, "Digit" + c, c.charCodeAt(0), c];
    return [c, "", 0, c];
  }
  throw new Error("unknown key '" + name + "'");
}

export function parseCombo(combo) {
  const c = combo.replace(/\s+/g, "");
  const parts = c === "+" || c.endsWith("++") ? c.slice(0, -2).split("+").filter(Boolean).concat(["+"]) : c.split("+").filter(Boolean);
  let mods = 0;
  const keys = [];
  for (const p of parts) {
    const m = MODS[p.toLowerCase()];
    if (m && parts.length > 1) mods |= m;
    else keys.push(p);
  }
  if (!keys.length) {
    const last = parts[parts.length - 1];
    if (last) keys.push(last);
  }
  return { mods, key: keys[keys.length - 1] };
}

// `ref`: the field the key is meant for, when one is known.
export async function press(tabId, combo, ref) {
  const { mods, key } = parseCombo(combo);
  const made = async (fid) => {
    const [k, code, vk, text] = keyDef(key);
    await dom(tabId, "key", [{ key: k, code, vk, text, mods }], fid);
  };
  if (!CDP) return made();
  await attach(tabId);
  if (await strays(tabId, frameOf(ref))) return made(frameOf(ref));
  const held = [];
  for (const bit of [2, 1, 4, 8]) {
    if (mods & bit) {
      held.push(bit);
      const [k, code, vk] = MOD_KEYS[bit];
      const now = held.reduce((a, b) => a | b, 0);
      await send(tabId, "Input.dispatchKeyEvent", { type: "rawKeyDown", key: k, code, windowsVirtualKeyCode: vk, modifiers: now });
    }
  }
  const [k, code, vk, text] = keyDef(key);
  const plain = text !== undefined && !(mods & (1 | 2 | 4));
  const ev = { key: k, code, windowsVirtualKeyCode: vk, nativeVirtualKeyCode: vk, modifiers: mods };
  if (plain) await send(tabId, "Input.dispatchKeyEvent", Object.assign({ type: "keyDown", text, unmodifiedText: text }, ev));
  else await send(tabId, "Input.dispatchKeyEvent", Object.assign({ type: "rawKeyDown" }, ev));
  await send(tabId, "Input.dispatchKeyEvent", Object.assign({ type: "keyUp" }, ev));
  let now = mods;
  for (const bit of held.reverse()) {
    now &= ~bit;
    const [mk, mcode, mvk] = MOD_KEYS[bit];
    await send(tabId, "Input.dispatchKeyEvent", { type: "keyUp", key: mk, code: mcode, windowsVirtualKeyCode: mvk, modifiers: now });
  }
}

export const timings = [];

export async function click(tabId, x, y, opts) {
  timings.length = 0;
  let t = Date.now();
  const lap = (n) => {
    const now = Date.now();
    timings.push(n + " " + (now - t));
    t = now;
  };
  const button = (opts && opts.button) || "left";
  const count = (opts && opts.count) || 1;
  if (!CDP) {
    await dom(tabId, "clickAt", [x, y, button, count]);
    lap("dom");
    return;
  }
  await attach(tabId);
  lap("attach");
  const buttons = { left: 1, right: 2, middle: 4 }[button] || 1;
  send(tabId, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y }).catch(() => {});
  for (let i = 1; i <= count; i++) {
    await send(tabId, "Input.dispatchMouseEvent", { type: "mousePressed", x, y, button, buttons, clickCount: i });
    lap("down");
    await send(tabId, "Input.dispatchMouseEvent", { type: "mouseReleased", x, y, button, buttons: 0, clickCount: i });
    lap("up");
  }
}

export async function move(tabId, x, y) {
  if (!CDP) return void (await dom(tabId, "hover", [x, y]));
  await attach(tabId);
  send(tabId, "Input.dispatchMouseEvent", { type: "mouseMoved", x, y }).catch(() => {});
  await new Promise((r) => setTimeout(r, 80));
}

export async function wheel(tabId, x, y, dy) {
  if (!CDP) return void (await dom(tabId, "wheel", [x, y, dy]));
  await attach(tabId);
  await send(tabId, "Input.dispatchMouseEvent", { type: "mouseWheel", x, y, deltaX: 0, deltaY: dy });
}

const nap = (ms) => new Promise((r) => setTimeout(r, ms));
const between = (a, b, f) => ({ x: a.x + (b.x - a.x) * f, y: a.y + (b.y - a.y) * f });

// The drag the page started, once the debugger has told of it (it is caught, so the system never gets it).
async function caughtDrag(tabId, ms) {
  for (let t = 0; t < ms && !dragged(tabId); t += 10) await nap(10);
  return dragged(tabId);
}

// Without the debugger the page makes the events itself, one call per step, see page-act.js.
async function pageDrag(tabId, a, aim) {
  const g = await page(tabId, "act.grab", [a.x, a.y]);
  if (g.frame) throw new Error("drag inside this frame needs a Chromium browser -> try: wisply browser use brave");
  if (g.none) throw new Error("nothing on the page at that point -> try: wisply snap");
  let end = { x: -1, y: -1 };
  try {
    const b = await aim();
    for (const f of [0.25, 0.5, 0.75, 1, 1]) {
      const p = between(a, b, f);
      await page(tabId, "act.carry", [p.x, p.y]);
    }
    end = b;
  } finally {
    // A failed step lets go outside the window, so the page does not stay in the middle of a drag.
    if (end.x < 0) await page(tabId, "act.carry", [end.x, end.y]).catch(() => {});
    await page(tabId, "act.drop", [end.x, end.y]);
  }
}

// `aim` answers where the target is once the drag has begun: it may have to be scrolled into the window first.
export async function drag(tabId, a, aim) {
  if (!CDP) return pageDrag(tabId, a, aim);
  await attach(tabId);
  const caught = await send(tabId, "Input.setInterceptDrags", { enabled: true }).then(() => true, () => false);
  dropDragged(tabId);
  const mouse = (type, p, more) => send(tabId, "Input.dispatchMouseEvent", Object.assign({ type, x: p.x, y: p.y, button: "left" }, more));
  // Not awaited: a hidden tab answers a move late.
  const move = (p) => mouse("mouseMoved", p, { buttons: 1 }).catch(() => {});
  let done = false;
  let at = a;
  try {
    await mouse("mousePressed", a, { buttons: 1, clickCount: 1 });
    // A few pixels first: the page starts its drag while the source is still under the pointer.
    for (const d of [6, 12]) {
      move({ x: a.x + d, y: a.y + d });
      await nap(16);
    }
    let data = caught ? await caughtDrag(tabId, 100) : null;
    const b = await aim();
    if (!data) {
      for (let i = 1; i <= 10 && !dragged(tabId); i++) {
        at = between(a, b, i / 10);
        move(at);
        await nap(16);
      }
      data = dragged(tabId);
    }
    if (data) {
      for (const [type, f] of [["dragEnter", 0.5], ["dragOver", 0.5], ["dragOver", 1], ["dragOver", 1], ["drop", 1]]) {
        const p = between(a, b, f);
        await send(tabId, "Input.dispatchDragEvent", { type, x: p.x, y: p.y, data });
      }
    }
    at = b;
    await mouse("mouseReleased", b, { buttons: 0, clickCount: 1 });
    done = true;
  } finally {
    if (!done) {
      const data = dragged(tabId);
      if (data) await send(tabId, "Input.dispatchDragEvent", { type: "dragCancel", x: at.x, y: at.y, data }).catch(() => {});
      await mouse("mouseReleased", at, { buttons: 0, clickCount: 1 }).catch(() => {});
    }
    if (caught) await send(tabId, "Input.setInterceptDrags", { enabled: false }).catch(() => {});
    dropDragged(tabId);
  }
}

// True: the page did not hear its keys, so the text was put in inside it.
export async function insertText(tabId, text, ref) {
  if (!CDP) return void (await dom(tabId, "insert", [text]));
  await attach(tabId);
  if (await strays(tabId, frameOf(ref))) {
    await dom(tabId, "insert", [text], frameOf(ref));
    return true;
  }
  await send(tabId, "Input.insertText", { text });
}
