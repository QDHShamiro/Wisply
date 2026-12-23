import * as C from "./cdp.js";

const MIN_GAP_MS = 200;
const MAX_FRAMES = 400;
const DRAIN_MAX = 120;
const MAX_ERRORS = 200;
// Firefox names an aborted load NS_BINDING_ABORTED, or only by its number 2152398850, and one that an add-on stopped
// NS_ERROR_ABORT.
const QUIET_FAILS = /ERR_ABORTED|ERR_BLOCKED_BY_CLIENT|NS_BINDING_ABORTED|NS_ERROR_ABORT|2152398850/;
const SHOT_MS = 4000;

const pr = { on: false, tabId: null, frames: [], errors: [], urls: new Map(), last: 0, quality: 55, width: 1280 };

function thin() {
  pr.frames = pr.frames.filter((_, i) => i % 2 === 0);
}

function error(kind, text) {
  if (pr.errors.length >= MAX_ERRORS) return;
  pr.errors.push({ t: Date.now(), kind, text: String(text || "").replace(/\s+/g, " ").slice(0, 300) });
}

async function cast(tabId) {
  await C.attach(tabId);
  await C.enableConsole(tabId).catch(() => {});
  await C.send(tabId, "Page.startScreencast", { format: "jpeg", quality: pr.quality, maxWidth: pr.width, maxHeight: pr.width, everyNthFrame: 1 });
  pr.tabId = tabId;
}

async function uncast() {
  if (pr.tabId === null) return;
  await C.send(pr.tabId, "Page.stopScreencast").catch(() => {});
  pr.tabId = null;
}

C.onDebug((tabId, method, params) => {
  if (!pr.on) return;
  if (method === "Page.screencastFrame") {
    if (tabId !== pr.tabId) return;
    C.send(tabId, "Page.screencastFrameAck", { sessionId: params.sessionId }).catch(() => {});
    const now = Date.now();
    if (now - pr.last < MIN_GAP_MS) return;
    pr.last = now;
    pr.frames.push({ t: now, data: params.data });
    if (pr.frames.length > MAX_FRAMES) thin();
  } else if (method === "Runtime.consoleAPICalled") {
    if (params.type === "error" || params.type === "assert") {
      error("console", (params.args || []).map((a) => (a.value !== undefined ? String(a.value) : a.description || a.type)).join(" "));
    }
  } else if (method === "Runtime.exceptionThrown") {
    const d = params.exceptionDetails || {};
    error("exception", String((d.exception && d.exception.description) || d.text || "exception").split("\n")[0]);
  } else if (method === "Network.requestWillBeSent") {
    pr.urls.set(params.requestId, params.request.method + " " + params.request.url);
    if (pr.urls.size > 2000) pr.urls.delete(pr.urls.keys().next().value);
  } else if (method === "Network.responseReceived") {
    const r = params.response || {};
    if (r.status >= 400) error("http " + r.status, (pr.urls.get(params.requestId) || "GET").split(" ")[0] + " " + r.url);
  } else if (method === "Network.loadingFailed") {
    if (!params.canceled && !QUIET_FAILS.test(params.errorText || "")) error("failed", (pr.urls.get(params.requestId) || params.requestId) + " (" + params.errorText + ")");
  }
});

if (C.CDP) chrome.debugger.onDetach.addListener((src) => {
  if (src.tabId === pr.tabId) pr.tabId = null;
});

async function still(tabId) {
  const shot = C.send(tabId, "Page.captureScreenshot", { format: "jpeg", quality: 70 }).then((r) => r.data);
  const late = new Promise((resolve) => setTimeout(() => resolve(null), SHOT_MS));
  return Promise.race([shot, late]).catch(() => null);
}

function drain() {
  const frames = pr.frames.splice(0, DRAIN_MAX);
  const errors = pr.errors.splice(0, pr.errors.length);
  return { out: "", frames, errors, more: pr.frames.length > 0, tab: pr.tabId };
}

export async function proofStart(a, tabId) {
  if (pr.on) await uncast();
  Object.assign(pr, { on: true, frames: [], errors: [], urls: new Map(), last: 0, quality: a.quality || 55, width: a.width || 1280 });
  await cast(tabId);
  return { out: "recording", tab: tabId };
}

export async function proofDrain(tabId, shot) {
  if (pr.on && tabId !== null && tabId !== pr.tabId) {
    await uncast();
    await cast(tabId).catch((e) => error("wisply", "cannot film this tab: " + e.message));
  }
  const image = shot && pr.on && pr.tabId !== null ? await still(pr.tabId) : null;
  return Object.assign(drain(), { shot: image });
}

export async function proofStop() {
  if (pr.on) {
    await uncast();
    pr.on = false;
    pr.urls = new Map();
  }
  return drain();
}

