// `wisply viewport` in Firefox, which cannot fake a screen size: the tab moves into a popup window of its own, sized so
// that the page inside is as wide and high as asked. A move never loads the page again.
import * as T from "./tabs.js";

const STEP_MS = 25;
const WAIT_MS = 500;
const FOCUS_MS = 300;
const LATE_MS = 700;
// Tab id -> where the tab came from. `from` is null for a popup the page had opened itself: it is only resized.
const views = new Map();
let turn = Promise.resolve();

// One change at a time: the idle sweep may put a tab back while a command sizes another. Our own focus changes must not
// count as the user's.
function inTurn(fn) {
  const run = turn.then(fn);
  turn = run.catch(() => {});
  return run;
}

async function quietly(fn) {
  T.acts(true);
  try {
    return await fn();
  } finally {
    T.acts(false);
  }
}

// Answers {} when the page got the size asked for, else the size it got.
export function resize(tabId, { width, height }) {
  return inTurn(() => quietly(async () => {
    const tab = await chrome.tabs.get(tabId);
    let view = views.get(tabId);
    // The user took the tab elsewhere meanwhile: it starts over from there.
    if (!view || view.popup !== tab.windowId) view = await moveOut(tab);
    const [w, h] = await fit(tabId, view.popup, width, height);
    return w === width && h === height ? {} : { width: w, height: h };
  }));
}

export function reset(tabId) {
  return inTurn(async () => {
    const view = views.get(tabId);
    if (!view) return {};
    views.delete(tabId);
    const before = await inner(tabId).catch(() => null);
    await quietly(() => moveBack(tabId, view));
    // The answer waits for the page: the next command would still read the old size.
    if (before) await changed(tabId, before).catch(() => {});
    return {};
  });
}

async function focusedWindow() {
  const found = (await chrome.windows.getAll()).find((w) => w.focused);
  return found ? found.id : null;
}

const windowOf = (id) => chrome.windows.get(id).catch(() => null);

// A closing window passes the focus on whenever the system gets to it, and another window of Firefox may get it: the
// first such change within a moment is undone.
function keep(windowId) {
  const over = () => chrome.windows.onFocusChanged.removeListener(back);
  const back = (id) => {
    if (id === windowId || id === chrome.windows.WINDOW_ID_NONE) return;
    over();
    chrome.windows.update(windowId, { focused: true }).catch(() => {});
  };
  chrome.windows.onFocusChanged.addListener(back);
  setTimeout(over, LATE_MS);
}

// A new window (`taker`) takes the focus a moment after it is there: wait for that, then give it back.
async function giveBack(windowId, taker, closing) {
  const end = Date.now() + FOCUS_MS;
  while (taker !== undefined && Date.now() < end && !(await windowOf(taker))?.focused) await T.sleep(STEP_MS);
  if (closing) keep(windowId);
  await chrome.windows.update(windowId, { focused: true }).catch(() => {});
}

async function moveOut(tab) {
  const win = await chrome.windows.get(tab.windowId, { populate: true });
  const bounds = { left: win.left, top: win.top, width: win.width, height: win.height };
  const view = { popup: win.id, from: null, bounds, state: win.state };
  if (win.type !== "popup" || win.tabs.length > 1) {
    const focused = await focusedWindow();
    // A popup takes no tab groups: an own tab is noted as ours meanwhile.
    const label = await T.groupOf(tab.id);
    if (label) await T.hold(tab.id, label);
    if (tab.pinned) await chrome.tabs.update(tab.id, { pinned: false });
    let popup;
    try {
      popup = await chrome.windows.create({ tabId: tab.id, type: "popup", incognito: tab.incognito, left: win.left, top: win.top });
    } catch (e) {
      if (tab.pinned) await chrome.tabs.update(tab.id, { pinned: true });
      throw new Error("Firefox does not move this tab (" + e.message + ") -> try: wisply browser use brave (or any Chromium browser)");
    }
    const [stand] = await chrome.tabs.query({ active: true, windowId: win.id }).catch(() => []);
    Object.assign(view, { popup: popup.id, from: win.id, index: tab.index, pinned: tab.pinned, active: tab.active, stand: stand && stand.id });
    // A window that only held this tab is closed now: its focus stays with the tab.
    const alone = win.tabs.length === 1;
    if (focused !== null) await giveBack(alone && focused === win.id ? popup.id : focused, popup.id, alone);
  }
  views.set(tab.id, view);
  return view;
}

// The inner size of the page; where no script may run, what Firefox says about the tab.
async function inner(tabId) {
  const asked = chrome.scripting.executeScript({ target: { tabId }, func: () => [innerWidth, innerHeight], injectImmediately: true });
  const [r] = (await Promise.race([asked.catch(() => null), T.sleep(WAIT_MS)])) || [];
  if (r && r.result) return r.result;
  const tab = await chrome.tabs.get(tabId);
  const zoom = await chrome.tabs.getZoom(tabId).catch(() => 1);
  return [Math.round(tab.width / zoom), Math.round(tab.height / zoom)];
}

// The page learns of a new window size a little later than the window.
async function changed(tabId, before) {
  const end = Date.now() + WAIT_MS;
  let now = await inner(tabId);
  while (String(now) === String(before) && Date.now() < end) {
    await T.sleep(STEP_MS);
    now = await inner(tabId);
  }
  return now;
}

// Grows or shrinks the window by what the page is off. Ends with what the screen and the system allow.
async function fit(tabId, windowId, width, height) {
  const zoom = await chrome.tabs.getZoom(tabId).catch(() => 1);
  let got = await inner(tabId);
  for (let round = 0, stuck = 0; round < 5 && stuck < 2 && (got[0] !== width || got[1] !== height); round++) {
    const win = await chrome.windows.get(windowId);
    if (win.state !== "normal") await chrome.windows.update(windowId, { state: "normal" });
    await chrome.windows.update(windowId, {
      width: win.width + Math.round((width - got[0]) * zoom),
      height: win.height + Math.round((height - got[1]) * zoom),
    });
    const now = await changed(tabId, got);
    stuck = String(now) === String(got) ? stuck + 1 : 0;
    got = now;
  }
  return got;
}

async function moveBack(tabId, view) {
  const tab = await chrome.tabs.get(tabId).catch(() => null);
  // Closed or taken elsewhere by the user: nothing of theirs is moved.
  if (!tab || tab.windowId !== view.popup) return;
  if (view.from === null) {
    await chrome.windows.update(view.popup, view.state === "normal" ? view.bounds : { state: view.state });
    return;
  }
  const focused = await focusedWindow();
  const label = await T.groupOf(tabId);
  let home = await windowOf(view.from);
  const made = !home;
  if (home) await chrome.tabs.move(tabId, { windowId: home.id, index: view.index });
  else home = await newHome(tab, view);
  if (view.pinned) {
    await chrome.tabs.update(tabId, { pinned: true });
    await chrome.tabs.move(tabId, { index: view.index });
  }
  if (label) {
    await T.addToGroup(tabId, label);
    if ((await chrome.tabs.get(tabId)).index !== view.index) await chrome.tabs.move(tabId, { index: view.index });
  }
  if (view.active) {
    const [shown] = await chrome.tabs.query({ active: true, windowId: home.id });
    if (!shown || shown.id === view.stand) await chrome.tabs.update(tabId, { active: true });
  }
  // Whoever looked at the popup looks at the tab's home now.
  if (focused !== null) await giveBack(focused === view.popup ? home.id : focused, made ? home.id : undefined, true);
}

// The tab was alone in its window, which closed when it left: a window of its own again, same place and size.
async function newHome(tab, view) {
  const home = await chrome.windows.create({ tabId: tab.id, type: "normal", incognito: tab.incognito, ...view.bounds });
  if (view.state !== "normal") await chrome.windows.update(home.id, { state: view.state }).catch(() => {});
  await T.moved(view.from, home.id);
  for (const other of views.values()) if (other.from === view.from) other.from = home.id;
  return home;
}
