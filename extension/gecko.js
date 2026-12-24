// Firefox has no chrome.debugger. What Wisply asks of it is answered here with the extension APIs Firefox does have:
// gecko-watch.js holds dialogs and hears the console, gecko-net.js keeps the JSON a page loads, gecko-view.js sizes a
// window of its own in place of a faked screen.
import { fire, listen } from "./gecko-bus.js";
import { body, listenTo, unlisten } from "./gecko-net.js";
import { print } from "./gecko-pdf.js";
import { reset, resize } from "./gecko-view.js";
import { answerDialog, speak, start, unwatch, watch } from "./gecko-watch.js";

export { listen, start };

const NOOP = new Set(["Page.enable", "Emulation.setFocusEmulationEnabled", "Network.enable", "Page.addScriptToEvaluateOnNewDocument", "Page.screencastFrameAck", "DOM.getDocument"]);
const NEEDS = {
  "DOM.setFileInputFiles": "upload",
};
const FRAME_MS = 250;
const films = new Map();

export function missing(what) {
  return new Error(what + " needs the Chromium debugger, which Firefox does not have -> try: wisply browser use brave (or any Chromium browser)");
}

export async function attach(tabId) {
  listenTo(tabId);
  await watch(tabId);
}

export function detach(tabId) {
  unfilm(tabId);
  unlisten(tabId);
  unwatch(tabId);
  reset(tabId).catch(() => {});
}

// Handed into the page as text, so it stands on its own: runs the code and packs what comes out like the debugger.
async function answer(run) {
  const pack = (v) => {
    if (v === undefined) return { type: "undefined" };
    if (typeof v === "function" || typeof v === "symbol" || (typeof v === "number" && !Number.isFinite(v))) return { type: typeof v, description: String(v) };
    try {
      return { type: typeof v, value: JSON.parse(JSON.stringify(v)) };
    } catch (e) {
      return { type: typeof v, description: String(v) };
    }
  };
  try {
    return { result: pack(await run()) };
  } catch (e) {
    return { exceptionDetails: { text: String((e && e.message) || e), exception: { description: e && e.name ? e.name + ": " + e.message : String(e) } } };
  }
}

// Handed over as text as well. The value of the last statement comes back, as in the console. Nothing tells where that
// statement begins: the code is cut from the end until the rest reads as a value.
function bodyOf(code) {
  const Async = (async () => {}).constructor;
  const reads = (text) => {
    try {
      new Async(text);
      return true;
    } catch (e) {
      if (!(e instanceof SyntaxError)) throw e;
      return false;
    }
  };
  const bare = (s) => s.replace(/[;\s]+$/, "");
  const text = bare(code.replace(/^\{([\s\S]*)\n\}$/, "$1"));
  for (const all of [bare(code), text]) {
    const whole = "return (" + all + "\n)";
    if (reads(whole)) return whole;
  }
  for (let at = text.length, n = 0; at > 0 && n < 40; n++) {
    at = Math.max(text.lastIndexOf(";", at - 1), text.lastIndexOf("\n", at - 1));
    const tail = text.slice(at + 1);
    if (at < 0 || !tail.trim() || (text[at] === "\n" && /^\s*[-+(\[/`]/.test(tail))) continue;
    const cut = text.slice(0, at + 1) + "return (" + tail + "\n)";
    if (reads(cut)) return cut;
  }
  new Async(text);
  return text;
}

// Runs in the page itself (MAIN world), so page variables and the page's own fetch are there.
// repl: top-level await like the console, the value of a last expression comes back.
function inPage(answer, bodyOf, code, repl) {
  try {
    new Function("return 1");
  } catch (e) {
    return { strict: true };
  }
  const own = (text) => new Function("return (" + text + "\n)")();
  const Async = (async () => {}).constructor;
  return own(answer)(() => (repl ? new Async(own(bodyOf)(code))() : (0, eval)(code)));
}

// A page whose policy forbids running code still runs a script file an extension puts there. Runs beside the page: the
// code is cut and checked here, the page only gets the finished file and calls back with the answer.
function byScript(answer, bodyOf, code) {
  const failed = (e) => ({ exceptionDetails: { text: String(e.message), exception: { description: e.name + ": " + e.message } } });
  let text;
  try {
    text = new Function("return (" + bodyOf + "\n)")()(code);
  } catch (e) {
    return failed(e);
  }
  return new Promise((done) => {
    const name = "_" + [...crypto.getRandomValues(new Uint32Array(3))].join("");
    exportFunction((said) => done(JSON.parse(said)), window, { defineAs: name });
    const file = "(async () => { const tell = window." + name + "; delete window." + name + "; tell(JSON.stringify(await (" + answer + ")(async () => {" + text + "\n}))); })();";
    const address = URL.createObjectURL(new Blob([file], { type: "text/javascript" }));
    const tag = document.createElement("script");
    const over = () => {
      URL.revokeObjectURL(address);
      tag.remove();
    };
    tag.onload = over;
    tag.onerror = () => {
      over();
      done(failed(new Error("this page forbids running code (its Content Security Policy)")));
    };
    tag.src = address;
    (document.head || document.documentElement).append(tag);
  });
}

async function evaluate(tabId, params) {
  const args = [String(answer), String(bodyOf), String(params.expression || "")];
  const run = (world, func, more) => chrome.scripting.executeScript({ target: { tabId }, world, func, args: args.concat(more), injectImmediately: true });
  let [r] = await run("MAIN", inPage, [!!params.replMode]);
  if (r && r.result && r.result.strict) [r] = await run("ISOLATED", byScript, []);
  if (!r || !r.result) throw new Error("the page did not answer");
  return r.result;
}

async function layout(tabId) {
  const [r] = await chrome.scripting.executeScript({
    target: { tabId },
    func: () => {
      const v = window.visualViewport;
      const s = document.scrollingElement || document.documentElement;
      const view = { pageX: scrollX, pageY: scrollY, clientWidth: v ? v.width : innerWidth, clientHeight: v ? v.height : innerHeight, scale: v ? v.scale : 1, zoom: 1 };
      return { cssVisualViewport: view, cssLayoutViewport: view, cssContentSize: { x: 0, y: 0, width: s.scrollWidth, height: s.scrollHeight } };
    },
  });
  return r.result;
}

async function capture(tabId, params) {
  const opts = { format: params.format === "png" ? "png" : "jpeg", quality: params.quality || 80 };
  const c = params.clip;
  if (c) {
    opts.rect = { x: c.x, y: c.y, width: c.width, height: c.height };
    opts.scale = c.scale || 1;
  }
  if (params.scale) opts.scale = params.scale;
  const url = await chrome.tabs.captureTab(tabId, opts);
  return { data: String(url).replace(/^data:[^,]*,/, "") };
}

// The proof video: pictures in a row, only when something changed.
async function film(tabId, params) {
  unfilm(tabId);
  const state = { on: true, last: "" };
  films.set(tabId, state);
  const width = (await chrome.tabs.get(tabId)).width || 1280;
  const opts = { format: params.format, quality: params.quality, scale: Math.min(1, (params.maxWidth || 1280) / width) };
  const next = async () => {
    const shot = await capture(tabId, opts).catch(() => null);
    if (!state.on) return;
    if (shot && shot.data !== state.last) {
      state.last = shot.data;
      fire(tabId, "Page.screencastFrame", { data: shot.data, sessionId: 0 });
    }
    state.timer = setTimeout(next, FRAME_MS);
  };
  next();
  return {};
}

function unfilm(tabId) {
  const state = films.get(tabId);
  if (!state) return;
  state.on = false;
  clearTimeout(state.timer);
  films.delete(tabId);
}

export async function send(tabId, method, params) {
  params = params || {};
  if (NOOP.has(method)) return {};
  switch (method) {
    case "Runtime.evaluate":
      return evaluate(tabId, params);
    case "Runtime.enable":
      return speak(tabId);
    case "Page.getLayoutMetrics":
      return layout(tabId);
    case "Page.captureScreenshot":
      return capture(tabId, params);
    case "Page.printToPDF":
      return print(tabId, params);
    case "Page.startScreencast":
      return film(tabId, params);
    case "Page.stopScreencast":
      unfilm(tabId);
      return {};
    case "Page.handleJavaScriptDialog":
      return answerDialog(tabId, params);
    case "Network.getResponseBody":
      return body(tabId, params.requestId);
    case "Emulation.setDeviceMetricsOverride":
      return resize(tabId, params);
    case "Emulation.clearDeviceMetricsOverride":
      return reset(tabId);
  }
  throw missing(NEEDS[method] || method);
}
