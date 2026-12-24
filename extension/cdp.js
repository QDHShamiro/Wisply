import * as G from "./gecko.js";

// Chromium browsers have chrome.debugger; Firefox does not, and gecko.js stands in where it can.
export const CDP = !!(globalThis.chrome && chrome.debugger && chrome.debugger.sendCommand);
export const missing = G.missing;
const attached = new Map();
const SILENT_MS = 400;
const dialogs = new Map();
const logs = new Map();
const nets = new Map();
const pending = new Map();
// What a page is fetching right now, and when the last of it came.
const flight = new Map();
const landed = new Map();
const LANDED_MS = 80, HANGS_MS = 3000;
const listeners = [];
const drags = new Map();
const IDLE_MS = 300000;
const WEBMCP_HOOK = `(() => {
  if (window.__ltWebMCP) return;
  const tools = new Map();
  window.__ltWebMCP = tools;
  const wrap = (mc) => {
    if (!mc || mc.__ltWrapped) return;
    const reg = mc.registerTool && mc.registerTool.bind(mc);
    if (reg) mc.registerTool = (tool, ...rest) => { try { if (tool && tool.name) tools.set(tool.name, tool); } catch (e) {} return reg(tool, ...rest); };
    const unreg = mc.unregisterTool && mc.unregisterTool.bind(mc);
    if (unreg) mc.unregisterTool = (name, ...rest) => { tools.delete(name); return unreg(name, ...rest); };
    const provide = mc.provideContext && mc.provideContext.bind(mc);
    if (provide) mc.provideContext = (c, ...rest) => { try { tools.clear(); for (const t of (c && c.tools) || []) tools.set(t.name, t); } catch (e) {} return provide(c, ...rest); };
    try { mc.__ltWrapped = true; } catch (e) {}
  };
  try { wrap(document.modelContext); } catch (e) {}
  try { wrap(navigator.modelContext); } catch (e) {}
})();`;

export function dragged(tabId) {
  return drags.get(tabId) || null;
}

export function dropDragged(tabId) {
  drags.delete(tabId);
}

export function onEvent(fn) {
  listeners.push(fn);
}

function emit(kind, tabId, data) {
  for (const fn of listeners) {
    try {
      fn(kind, tabId, data);
    } catch (e) {}
  }
}

export function send(tabId, method, params) {
  const call = CDP ? chrome.debugger.sendCommand({ tabId }, method, params || {}) : G.send(tabId, method, params);
  return method === "Runtime.evaluate" ? untilDialog(tabId, call) : call;
}

// What happens in the tabs: fn(tabId, method, params), with the debugger's own names and fields in Firefox as well.
export function onDebug(fn) {
  if (CDP) chrome.debugger.onEvent.addListener((src, method, params) => fn(src.tabId, method, params));
  else G.listen(fn);
}

function untilDialog(tabId, call) {
  call.catch(() => {});
  return new Promise((resolve, reject) => {
    let timer;
    const tick = () => {
      const d = dialogs.get(tabId);
      if (d) return reject(new Error("dialog open: " + d.type + ' "' + String(d.message || "").slice(0, 80) + '" -> try: wisply dialog accept|dismiss'));
      timer = setTimeout(tick, 100);
    };
    call.then(
      (v) => (clearTimeout(timer), resolve(v)),
      (e) => (clearTimeout(timer), reject(e)),
    );
    tick();
  });
}

// false when the browser kept silent: what the tab loads next may go unseen.
export async function attach(tabId) {
  const now = Date.now();
  const a = attached.get(tabId);
  if (a) {
    a.last = now;
    return true;
  }
  if (!CDP) {
    attached.set(tabId, { last: now, runtime: false });
    await Promise.race([G.attach(tabId).catch(() => {}), new Promise((r) => setTimeout(r, SILENT_MS))]);
    return true;
  }
  try {
    await chrome.debugger.attach({ tabId }, "1.3");
  } catch (e) {
    const m = String((e && e.message) || e);
    if (!/already attached/i.test(m)) throw new Error("cannot control this tab (" + m + ")");
  }
  attached.set(tabId, { last: now, runtime: false });
  // Vivaldi's debugger answers a new tab only once it has a page, so nobody waits for these longer than a moment.
  const calls = [
    ["Page.enable"],
    ["Emulation.setFocusEmulationEnabled", { enabled: true }],
    ["Network.enable", { maxTotalBufferSize: 8000000, maxResourceBufferSize: 2000000 }],
    ["Page.addScriptToEvaluateOnNewDocument", { source: WEBMCP_HOOK }],
  ];
  const told = Promise.all(calls.map(([method, params]) => send(tabId, method, params).catch(() => {}))).then(() => true);
  return Promise.race([told, new Promise((r) => setTimeout(() => r(false), SILENT_MS))]);
}

export function netList(tabId) {
  return nets.get(tabId) || [];
}

export async function netBody(tabId, requestId) {
  await attach(tabId);
  return send(tabId, "Network.getResponseBody", { requestId });
}

export async function evaluate(tabId, expression) {
  await attach(tabId);
  const r = await send(tabId, "Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true, userGesture: true });
  if (r.exceptionDetails) {
    const d = r.exceptionDetails;
    throw new Error((d.exception && d.exception.description ? d.exception.description : d.text || "error").split("\n")[0]);
  }
  return r.result ? r.result.value : undefined;
}

export function isAttached(tabId) {
  return attached.has(tabId);
}

export function dialog(tabId) {
  return dialogs.get(tabId);
}

export async function answerDialog(tabId, accept, text) {
  await attach(tabId);
  const params = { accept };
  if (text !== undefined && text !== null) params.promptText = String(text);
  try {
    await send(tabId, "Page.handleJavaScriptDialog", params);
  } finally {
    if (CDP) dialogs.delete(tabId);   // in Firefox the next dialog of the page may already be here
  }
}

export async function enableConsole(tabId) {
  await attach(tabId);
  const a = attached.get(tabId);
  // Firefox is asked every time: what still waits in the page comes along.
  if (a && (!a.runtime || !CDP)) {
    a.runtime = true;
    if (!logs.has(tabId)) logs.set(tabId, []);
    await send(tabId, "Runtime.enable");
  }
}

export function consoleLines(tabId) {
  return logs.get(tabId) || [];
}

function remote(args) {
  return (args || [])
    .map((a) => (a.value !== undefined ? String(a.value) : a.description || a.type))
    .join(" ")
    .replace(/\s+/g, " ")
    .slice(0, 200);
}

function push(tabId, line) {
  const list = logs.get(tabId) || [];
  list.push(line);
  if (list.length > 60) list.shift();
  logs.set(tabId, list);
}

function land(requestId) {
  const f = flight.get(requestId);
  if (!f) return;
  flight.delete(requestId);
  if (!landed.has(f.tabId)) landed.set(f.tabId, new Map());
  landed.get(f.tabId).set(f.host, Date.now());
}

// Nobody hears any more how these requests end.
function landAll(tabId) {
  landed.delete(tabId);
  for (const [id, f] of flight) if (f.tabId === tabId) flight.delete(id);
}

function hostOf(url) {
  try {
    return new URL(url).host;
  } catch (e) {
    return "";
  }
}

// Whether code or data is on its way into the page; with `url` only what comes from that page's own server, so neither
// ads nor statistics. A request that hangs (long polling) does not count for ever.
export function busy(tabId, url) {
  const now = Date.now(), host = url ? hostOf(url) : null;
  const counts = (h) => host === null || h === host;
  for (const [h, at] of landed.get(tabId) || []) if (counts(h) && now - at < LANDED_MS) return true;
  for (const f of flight.values()) if (f.tabId === tabId && counts(f.host) && now - f.at < HANGS_MS) return true;
  return false;
}

onDebug((tabId, method, params) => {
  if (method === "Page.javascriptDialogOpening") {
    dialogs.set(tabId, { type: params.type, message: params.message, prompt: params.defaultPrompt });
    emit("dialog", tabId, params);
  } else if (method === "Input.dragIntercepted") {
    drags.set(tabId, params.data);
  } else if (method === "Page.javascriptDialogClosed") {
    dialogs.delete(tabId);
  } else if (method === "Runtime.consoleAPICalled") {
    if (params.type === "error" || params.type === "warning" || params.type === "assert") {
      push(tabId, params.type + ": " + remote(params.args));
    }
  } else if (method === "Runtime.exceptionThrown") {
    const d = params.exceptionDetails || {};
    const text = (d.exception && d.exception.description) || d.text || "exception";
    push(tabId, "exception: " + String(text).split("\n")[0].slice(0, 200));
  } else if (method === "Network.requestWillBeSent") {
    if (params.type === "XHR" || params.type === "Fetch") pending.set(params.requestId, { method: params.request.method, at: Date.now() });
    if (["XHR", "Fetch", "Script"].includes(params.type)) flight.set(params.requestId, { tabId, host: hostOf(params.request.url), at: Date.now() });
  } else if (method === "Network.responseReceived") {
    const m = pending.get(params.requestId);
    const mime = (params.response && params.response.mimeType) || "";
    // Only what the page itself loads: an extension of Vivaldi's own does that inside the page as well.
    if (m && m.method === "GET" && /json/i.test(mime) && params.response.status < 400 && /^https?:/i.test(params.response.url)) {
      const list = nets.get(tabId) || [];
      list.push({ id: params.requestId, url: params.response.url, status: params.response.status, size: 0, at: m.at });
      if (list.length > 30) list.shift();
      nets.set(tabId, list);
    }
    pending.delete(params.requestId);
  } else if (method === "Network.loadingFinished") {
    land(params.requestId);
    const hit = (nets.get(tabId) || []).find((x) => x.id === params.requestId);
    if (hit) hit.size = params.encodedDataLength || 0;
  } else if (method === "Network.loadingFailed") {
    pending.delete(params.requestId);
    land(params.requestId);
  }
});

if (CDP) chrome.debugger.onDetach.addListener((src) => {
  attached.delete(src.tabId);
  landAll(src.tabId);
});

// A new page: the browser lets go of the answers the last one got.
chrome.webNavigation.onCommitted.addListener((d) => {
  if (d.frameId !== 0 || !nets.has(d.tabId)) return;
  nets.set(d.tabId, nets.get(d.tabId).filter((x) => x.at >= d.timeStamp));
});

chrome.tabs.onRemoved.addListener((tabId) => {
  if (!CDP) G.detach(tabId);
  attached.delete(tabId);
  dialogs.delete(tabId);
  logs.delete(tabId);
  nets.delete(tabId);
  landAll(tabId);
});

export function sweep() {
  const now = Date.now();
  for (const [tabId, a] of attached) {
    if (now - a.last > IDLE_MS && !dialogs.has(tabId)) {
      attached.delete(tabId);
      landAll(tabId);
      if (CDP) chrome.debugger.detach({ tabId }).catch(() => {});
      else G.detach(tabId);
    }
  }
}

export const idle = () => attached.size === 0;

export function detachAll() {
  for (const tabId of attached.keys()) {
    if (CDP) chrome.debugger.detach({ tabId }).catch(() => {});
    else G.detach(tabId);
  }
  attached.clear();
}

if (!CDP) {
  G.start();
  // A window the page opens: the dialogs and calls of its first moments count as well.
  chrome.webNavigation.onCreatedNavigationTarget.addListener((d) => void (attached.has(d.sourceTabId) && attach(d.tabId)));
}
