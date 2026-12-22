// Firefox has no chrome.debugger. The few debugger calls Wisply needs everywhere are answered here
// with the extension APIs Firefox does have; the rest fail with a clear way out.
const NOOP = new Set(["Page.enable", "Emulation.setFocusEmulationEnabled", "Network.enable", "Page.addScriptToEvaluateOnNewDocument", "DOM.getDocument"]);
const NEEDS = {
  "Runtime.enable": "console",
  "Network.getResponseBody": "net",
  "Page.printToPDF": "pdf",
  "Page.startScreencast": "proof video",
  "Page.handleJavaScriptDialog": "dialog",
  "DOM.setFileInputFiles": "upload",
  "Emulation.setDeviceMetricsOverride": "viewport",
  "Emulation.clearDeviceMetricsOverride": "viewport",
};

export function missing(what) {
  return new Error(what + " needs the Chromium debugger, which Firefox does not have -> try: wisply browser use brave (or any Chromium browser)");
}

// Runs in the page itself (MAIN world), so page variables and the page's own fetch are there.
// repl: top-level await like the console, the value of a last expression comes back.
function inPage(expression, repl) {
  const pack = (v) => {
    if (v === undefined) return { type: "undefined" };
    if (typeof v === "function" || typeof v === "symbol") return { type: typeof v, description: String(v) };
    try {
      return { type: typeof v, value: JSON.parse(JSON.stringify(v)) };
    } catch (e) {
      return { type: typeof v, description: String(v) };
    }
  };
  const fail = (e) => ({ exceptionDetails: { text: String((e && e.message) || e), exception: { description: e && e.name ? e.name + ": " + e.message : String(e) } } });
  // The value of the last statement comes back, as in the console. Nothing tells where that statement begins:
  // the code is cut from the end until the rest reads as a value.
  function lastValue(code) {
    const Async = (async () => {}).constructor;
    const make = (body) => {
      try {
        return new Async(body);
      } catch (e) {
        if (!(e instanceof SyntaxError)) throw e;
      }
    };
    const bare = (s) => s.replace(/[;\s]+$/, "");
    const whole = make("return (" + bare(code) + "\n)");
    if (whole) return whole;
    const text = bare(code.replace(/^\{([\s\S]*)\n\}$/, "$1"));
    for (let at = text.length, n = 0; at > 0 && n < 40; n++) {
      at = Math.max(text.lastIndexOf(";", at - 1), text.lastIndexOf("\n", at - 1));
      const tail = text.slice(at + 1);
      if (at < 0 || !tail.trim() || (text[at] === "\n" && /^\s*[-+(\[/`]/.test(tail))) continue;
      const f = make(text.slice(0, at + 1) + "return (" + tail + "\n)");
      if (f) return f;
    }
    return new Async(text);
  }
  try {
    const v = repl ? lastValue(expression)() : (0, eval)(expression);
    if (v && typeof v.then === "function") return v.then((x) => ({ result: pack(x) }), fail);
    return { result: pack(v) };
  } catch (e) {
    return fail(e);
  }
}

async function evaluate(tabId, params) {
  const [r] = await chrome.scripting.executeScript({ target: { tabId }, world: "MAIN", func: inPage, args: [String(params.expression || ""), !!params.replMode] });
  const out = r && r.result;
  if (!out) throw new Error("the page did not answer");
  const d = out.exceptionDetails;
  if (d && /CSP|Content Security Policy|unsafe-eval/i.test(d.text)) throw new Error("this page forbids running code (its Content Security Policy), Firefox gives no way past it -> try: wisply browser use brave");
  return out;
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
  const url = await browser.tabs.captureTab(tabId, opts);
  return { data: String(url).replace(/^data:[^,]*,/, "") };
}

export async function send(tabId, method, params) {
  params = params || {};
  if (NOOP.has(method)) return {};
  if (method === "Runtime.evaluate") return evaluate(tabId, params);
  if (method === "Page.getLayoutMetrics") return layout(tabId);
  if (method === "Page.captureScreenshot") return capture(tabId, params);
  throw missing(NEEDS[method] || method);
}
