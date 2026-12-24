// Wisply browser: in-page driver.
// Runs at document start in the top frame, after the extension's page bundle
// (page*.js builds globalThis.__lt). It adds:
//   __w(id, fn, args, wait)  run a page function, post the result to the host
//   fmt.*                    output formatting, same text as the extension
//   dom.*                    input without a debugger (used where there is no CDP)
// The host learns about navigation from the "commit", "dcl" and "spa" events.
(() => {
  if (window.__w) return;
  const ipc = window.ipc;
  if (!ipc || typeof ipc.postMessage !== "function") return;
  const send = ipc.postMessage.bind(ipc);
  const pack = JSON.stringify;

  const NAV_LINES = 40;
  const NAV_CHARS = 1600;
  const SETTLE_MAX_MS = 1500;
  const TAB = String(window.__wtab || "t1");
  // An inner frame gets this bundle from the host, in a world of its own: it
  // only answers calls, the page hooks below belong to the top document.
  const TOP = !window.__wframe;
  const HEAD_KEY = "__wisply_head";

  const post = (msg) => {
    try {
      send(pack(msg));
    } catch (e) {}
  };
  const ev = (name, more) => post(Object.assign({ ev: name, url: location.href }, more || {}));

  const trunc = (s, n) => {
    s = String(s || "");
    return s.length > n ? s.slice(0, n - 3) + "..." : s;
  };

  const SECRET_PARAM = /^((access|id|refresh|auth)_?token|token|code|sig|signature|key|api_?key|secret|password|passwd|pass|pwd|pw|otp|x-amz-(signature|credential|security-token)|x-goog-(signature|credential))$/i;

  function short(url, max) {
    try {
      const u = new URL(url);
      if (u.protocol === "about:" || u.protocol === "data:") return url.slice(0, max || 60);
      for (const k of [...u.searchParams.keys()]) {
        if (/^(utm_|fbclid|gclid|mc_|ref_|igshid|si$)/i.test(k)) u.searchParams.delete(k);
        else if (SECRET_PARAM.test(k)) u.searchParams.set(k, "***");
      }
      const s = u.host.replace(/^www\./, "") + u.pathname.replace(/\/$/, "") + u.search + u.hash;
      const lim = max || 70;
      return s.length > lim ? s.slice(0, lim - 3) + "..." : s;
    } catch (e) {
      return String(url).slice(0, max || 70);
    }
  }

  // Deferred scripts run before DOMContentLoaded: until then the page is not done.
  function unready() {
    if (document.readyState === "loading") return true;
    if (document.readyState === "complete") return false;
    const nav = performance.getEntriesByType("navigation")[0];
    return !!nav && !(nav.domContentLoadedEventStart > 0);
  }

  function header(res) {
    let h = "[" + TAB + "] " + trunc(res.title || "(no title)", 70) + " - " + short(res.url || "", 80);
    if (res.scroll !== undefined && res.scroll !== null) h += " (scroll " + res.scroll + "%)";
    if (res.loading || unready()) h += " (still loading)";
    return h;
  }

  function lastHead() {
    try {
      return JSON.parse(sessionStorage.getItem(HEAD_KEY) || "null");
    } catch (e) {
      return null;
    }
  }

  function keepHead(head) {
    try {
      sessionStorage.setItem(HEAD_KEY, pack(head));
    } catch (e) {}
  }

  function sameHead(res, lines) {
    const bare = lines.map((l) => (/^e\d+ /.test(l) ? l.replace(/^e\d+ /, "").replace(/ ->\S*$/, "").replace(/ \*$/, "") : null));
    let origin = "";
    try {
      origin = new URL(res.url).origin;
    } catch (e) {}
    const prev = lastHead();
    keepHead({ origin, bare: bare.slice(0, 60), url: res.url });
    if (!prev || prev.origin !== origin || prev.url === res.url) return lines;
    let n = 0;
    while (n < lines.length && bare[n] !== null && bare[n] === prev.bare[n]) n++;
    if (n < 6) return lines;
    const first = lines[0].split(" ")[0], last = lines[n - 1].split(" ")[0];
    return [first + "-" + last + " same header as the last page (" + n + " items, wisply snap --all)"].concat(lines.slice(n));
  }

  function formatSnap(res, limit, whole) {
    if (res.error) throw new Error(res.error);
    if (res.unchanged) return header(res) + "\nunchanged since last snap (refs still valid)";
    const out = [header(res)];
    for (const n of res.notes || []) out.push(n);
    if (res.said) out.push("text: " + res.said);
    if (res.delta) {
      const d = res.delta;
      // "tokens -> wisply", not "tokens: wisply": the daemon's secret scrub reads "tokens: x" as a secret.
      const all = " (all " + d.total + " lines" + (d.chars ? ", ~" + Math.round(d.chars / 4).toLocaleString("en-US") + " tokens" : "") + " -> wisply snap --full)";
      out.push(res.lines.length || d.gone ? "changed since your last snap: +" + res.lines.length + (d.gone ? ", -" + d.gone + " gone" : "") + all : "no change since your last snap" + all);
      out.push(...res.lines);
      return out.join("\n");
    }
    let lines = res.lines || [];
    if (!whole && res.removed === undefined) lines = sameHead(res, lines);
    let cut = 0;
    if (limit) {
      let n = 0;
      for (let chars = 0; n < lines.length && n < limit && chars + lines[n].length <= NAV_CHARS; n++) chars += lines[n].length + 1;
      n = Math.max(n, Math.min(lines.length, 1));
      cut = lines.length - n;
      lines = lines.slice(0, n);
    }
    out.push(...lines);
    if (!lines.length && !res.searched) {
      if (res.removed !== undefined) out.push("(nothing new)");
      else if (res.peek) out.push("(no controls in view)" + (res.said ? "" : " text: " + res.peek));
      else if (res.peek === "") out.push("(nothing drawn yet: some pages only draw in a visible window -> try: wisply shot)");
      else out.push("(no interactive elements in view)");
    }
    if (res.removed) out.push("-" + res.removed + " gone");
    if (cut) out.push("... +" + cut + " more (wisply snap)");
    const more = [];
    if (res.below) more.push(res.below + " below");
    if (res.above) more.push(res.above + " above");
    if (more.length) out.push("more: " + more.join(", ") + " (scroll or snap --all)");
    return out.join("\n");
  }

  const lt = () => window.__lt;
  const quiet = async (f) => {
    try {
      return await f();
    } catch (e) {
      return null;
    }
  };
  const snapOr = async (opts) => {
    try {
      return await lt().snap(opts);
    } catch (e) {
      return { error: String((e && e.message) || e) };
    }
  };
  const withKeys = (out, res) => (res && res.keys && res.keys.length ? { out, keys: res.keys } : { out });
  const here = () => ({ title: document.title, url: location.href });

  function stillBusy(calm, res) {
    const max = (calm && calm.max) || SETTLE_MAX_MS;
    if (calm && calm.changed && calm.ms >= max - 30 && res && !res.error) {
      res.notes = (res.notes || []).concat("page still changing after " + Math.round(max / 100) / 10 + " s: it may still be loading (a second snap shows only what is new)");
    }
    return res;
  }

  // `open` answers about 2 s after it was asked, however lively the page is, but gives it 0.4 s after it could be read.
  const OPEN_MS = 1800, LEAST_MS = 400, FETCHING_MS = 600, LANDED_MS = 150, HANGS_MS = 3000;
  // What the page is fetching right now, and when the last of it came.
  const flight = new Set();
  let landed = 0;
  function fetching() {
    const t = { at: Date.now() };
    flight.add(t);
    return () => {
      flight.delete(t);
      landed = Date.now();
    };
  }
  const busy = () => Date.now() - landed < LANDED_MS || [...flight].some((t) => Date.now() - t.at < HANGS_MS);

  // A loaded page without news for 50 ms is calm, unless it is still fetching: then it is asked again for a while.
  async function calmOnOpen(spent) {
    const max = Math.max(LEAST_MS, Math.min(SETTLE_MAX_MS, OPEN_MS - spent));
    let ms = 0, changed = false;
    for (;;) {
      const calm = await quiet(() => lt().act.settle(300, max - ms, 0, 50, true));
      if (!calm) return null;
      ms += calm.ms;
      changed = changed || calm.changed;
      if (ms >= Math.min(max - 30, FETCHING_MS) || !busy()) return { ms, changed, max };
    }
  }

  // What `open` prints once the page is loaded.
  async function opened(a) {
    const L = lt();
    const calm = await calmOnOpen(a.waited || 0);
    if (a.quiet) return { out: header(here()) };
    const extras = (r) => Object.assign(r, { net: calls.filter((c) => c.size > 1024).length + earlier().filter((e) => e.decodedBodySize > 1024).length, webmcp: tools.size });
    const narrow = !!(a.filter || a.scope);
    const opts = { force: true, filter: a.filter || null, scope: a.scope || null, media: !!a.media, say: !narrow };
    let res = await snapOr(opts);
    if (!narrow && !res.error && !(res.lines || []).length) {
      const peek = (await quiet(() => L.act.peek(300))) || "";
      if (peek) res.peek = peek;
      else {
        await quiet(() => L.act.settle(400, 2500, 2500));
        res = await snapOr(opts);
        if (!res.error && !(res.lines || []).length) res.peek = (await quiet(() => L.act.peek(300))) || "";
      }
    }
    if (res.error) return extras({ out: header(here()) + "\n" + res.error });
    return extras(withKeys(formatSnap(stillBusy(calm, res), narrow ? 0 : NAV_LINES, narrow), res));
  }

  async function moved() {
    const L = lt();
    const calm = await quiet(() => L.act.settle(300, SETTLE_MAX_MS, 0, 150));
    const res = await L.snap({ force: true, say: "start" });
    return { out: formatSnap(stillBusy(calm, res), NAV_LINES) };
  }

  async function snapCmd(a) {
    const opts = { all: !!a.all, scope: a.scope || null, filter: a.filter || null, diff: !!a.diff, force: !!a.force || !!a.full || !!a.links, media: !!a.media, links: !!a.links };
    opts.plain = !a.full && !opts.all && !opts.scope && !opts.filter && !opts.diff && !opts.force && !opts.media;
    opts.say = !opts.scope && !opts.filter;
    const res = await lt().snap(opts);
    return withKeys(formatSnap(res, 0, opts.all || !!opts.scope || !!opts.filter || opts.force || opts.diff || opts.media), res);
  }

  async function textCmd(a) {
    const res = await lt().act.text({ filter: a.filter || null, raw: !!a.raw, links: !!a.links, why: a.why || "" });
    return header({ title: res.title, url: res.url, loading: res.loading }) + "\n" + res.text;
  }

  // Tail printed after an action that moved to another page.
  async function navTail() {
    const L = lt();
    await quiet(() => L.act.settle(250, 3000));
    const res = await quiet(() => L.snap({ force: true, say: "start" }));
    return { url: location.href, tail: res && !res.error ? "\n" + formatSnap(res, NAV_LINES) : "" };
  }

  // Tail printed after an action that stayed on the page.
  async function sameTail(target, calm) {
    const L = lt();
    if (calm) await quiet(() => L.act.settle(250, 3000));
    let d = await quiet(() => L.diff());
    if (d && !d.added.length && !d.removed && !d.text && target) {
      const now = await quiet(() => L.act.lineOf(target.ref));
      if (now && now !== target.line) return " -> " + now;
      await quiet(() => L.act.settle(150, 2000, 500));
      d = await quiet(() => L.diff());
    }
    return diffText(d);
  }

  // New lines an action shows before "+N more": enough for a dialog or menu that opened, so no snap is needed after it.
  // Same text as extension/actions.js diffText.
  const ACT_LINES = 10;

  function diffText(d) {
    if (!d) return "";
    const words = d.text ? "\nnew text: " + d.text : "";
    if (!d.added.length && !d.removed) return words;
    if (!d.added.length) return " (-" + d.removed + " gone)" + words;
    const shown = [];
    let chars = 0;
    for (const line of d.added) {
      if (shown.length >= ACT_LINES || (shown.length && chars + line.length > NAV_CHARS)) break;
      shown.push(line);
      chars += line.length + 1;
    }
    let s = " (+" + d.added.length + " new" + (d.removed ? ", -" + d.removed + " gone" : "") + ")\n" + shown.join("\n");
    if (d.added.length > shown.length) s += "\n... +" + (d.added.length - shown.length) + " more (wisply snap --diff)";
    return s + words;
  }

  // ---- what the page said and fetched ------------------------------------
  // Kept in the page, so it costs nothing until someone asks: the last console
  // errors, the last JSON answers to GET calls, and the page's WebMCP tools.

  const LOG_MAX = 60;
  const NET_MAX = 30;
  const BODY_MAX = 200000;
  const logs = [];
  const calls = [];
  const tools = new Map();
  let callSeq = 0;

  function logLine(line) {
    logs.push(line);
    if (logs.length > LOG_MAX) logs.shift();
  }

  function log(kind, parts) {
    const said = parts.map((p) => {
      if (typeof p === "string") return p;
      if (p instanceof Error) return p.name + ": " + p.message;
      try {
        const s = pack(p);
        return s === undefined ? String(p) : s;
      } catch (e) {
        return String(p);
      }
    });
    logLine(kind + ": " + said.join(" ").replace(/\s+/g, " ").slice(0, 200));
  }

  function watchConsole() {
    for (const [name, kind] of [["error", "error"], ["warn", "warning"]]) {
      const real = console[name];
      console[name] = function () {
        try {
          log(kind, [...arguments]);
        } catch (e) {}
        return real.apply(this, arguments);
      };
    }
    const check = console.assert;
    console.assert = function (ok) {
      try {
        if (!ok) log("assert", [...arguments].slice(1));
      } catch (e) {}
      return check.apply(this, arguments);
    };
    const first = (s) => String(s).split("\n")[0].slice(0, 200);
    addEventListener("error", (e) => {
      if (e.error instanceof Error) logLine("exception: " + first(e.error.name + ": " + e.error.message));
      else if (e.message) logLine("exception: " + first(e.message));
    });
    addEventListener("unhandledrejection", (e) => {
      const r = e.reason;
      logLine("exception: Uncaught (in promise) " + first(r instanceof Error ? r.name + ": " + r.message : r));
    });
  }

  const jsonType = (t) => /json/i.test(String(t || ""));

  // Safari lets this script in after the page's first calls. The browser's list still names them, and what they brought
  // is read again, from the cache where it can be, once someone asks for it.
  const LATE = !!window.__wclock;
  const BORN = LATE ? performance.now() : 0;
  const rawFetch = window.fetch;
  const taken = new Set();
  const site = (host) => host.split(".").slice(-2).join(".");

  function earlier() {
    if (!LATE) return [];
    const data = (e) => {
      if (e.startTime >= BORN || taken.has(e.name) || !/^(fetch|xmlhttprequest)$/.test(e.initiatorType)) return false;
      const u = new URL(e.name);
      if (/log.?out|sign.?out|delete|remove|track|event/i.test(u.pathname)) return false;
      return site(u.hostname) === site(location.hostname) && /api|json|graphql|ajax|rest|data|\/v\d/i.test(u.pathname + u.search);
    };
    return performance.getEntriesByType("resource").filter(data).slice(-12);
  }

  async function readEarlier() {
    await Promise.all(earlier().map(async (e) => {
      taken.add(e.name);
      try {
        const r = await rawFetch.call(window, e.name, { cache: "force-cache" });
        if (r.ok && jsonType(r.headers.get("content-type"))) gotBody(sawCall(r.url, r.status), await r.text());
      } catch (e) {}
    }));
  }

  function sawCall(url, status) {
    const c = { id: "n" + ++callSeq, url: String(url), status, size: 0, body: "" };
    calls.push(c);
    if (calls.length > NET_MAX) calls.shift();
    return c;
  }

  function gotBody(c, text) {
    c.size = text.length;
    c.body = text.slice(0, BODY_MAX);
  }

  function watchNet() {
    const realFetch = window.fetch;
    if (typeof realFetch === "function") {
      window.fetch = function (input, init) {
        const p = realFetch.apply(this, arguments);
        try {
          const method = String((init && init.method) || (input && typeof input === "object" && input.method) || "GET").toUpperCase();
          if (method === "GET") {
            const came = fetching();
            p.then(came, came);
            p.then((r) => {
              try {
                if (r.status >= 200 && r.status < 400 && jsonType(r.headers.get("content-type"))) {
                  const c = sawCall(r.url, r.status);
                  r.clone().text().then((t) => gotBody(c, t), () => {});
                }
              } catch (e) {}
            }, () => {});
          }
        } catch (e) {}
        return p;
      };
    }
    const X = window.XMLHttpRequest;
    if (!X) return;
    const how = new WeakMap();
    const open = X.prototype.open, sendIt = X.prototype.send;
    X.prototype.open = function (method, url) {
      try {
        how.set(this, { method: String(method || "GET").toUpperCase(), url: String(url) });
      } catch (e) {}
      return open.apply(this, arguments);
    };
    X.prototype.send = function () {
      const h = how.get(this);
      if (h && h.method === "GET") {
        this.addEventListener("loadend", fetching(), { once: true });
        this.addEventListener("load", () => {
          try {
            if (this.status < 200 || this.status >= 400 || !jsonType(this.getResponseHeader("content-type"))) return;
            const kind = this.responseType;
            const text = kind === "" || kind === "text" ? this.responseText : kind === "json" ? pack(this.response) : null;
            if (typeof text === "string") gotBody(sawCall(this.responseURL || new URL(h.url, location.href).href, this.status), text);
          } catch (e) {}
        });
      }
      return sendIt.apply(this, arguments);
    };
  }

  function watchTools() {
    const wrap = (mc) => {
      if (!mc || mc.__ltWrapped) return;
      const reg = mc.registerTool && mc.registerTool.bind(mc);
      if (reg) mc.registerTool = (tool, ...rest) => {
        try {
          if (tool && tool.name) tools.set(tool.name, tool);
        } catch (e) {}
        return reg(tool, ...rest);
      };
      const unreg = mc.unregisterTool && mc.unregisterTool.bind(mc);
      if (unreg) mc.unregisterTool = (name, ...rest) => {
        tools.delete(name);
        return unreg(name, ...rest);
      };
      const provide = mc.provideContext && mc.provideContext.bind(mc);
      if (provide) mc.provideContext = (c, ...rest) => {
        try {
          tools.clear();
          for (const t of (c && c.tools) || []) tools.set(t.name, t);
        } catch (e) {}
        return provide(c, ...rest);
      };
      try {
        mc.__ltWrapped = true;
      } catch (e) {}
    };
    try {
      wrap(document.modelContext);
    } catch (e) {}
    try {
      wrap(navigator.modelContext);
    } catch (e) {}
  }

  function consoleCmd() {
    if (logs.length) return logs.slice(-30).join("\n");
    return LATE ? "no console errors since Wisply is in the page (Safari lets it in after the start)" : "no console errors";
  }

  async function netCmd(a) {
    await readEarlier();
    if (a.op !== "body") return { calls: calls.map((c) => ({ id: c.id, url: c.url, status: c.status, size: c.size })) };
    const hit = calls.find((c) => c.id === a.id);
    if (!hit) throw new Error("that call is gone -> try: wisply net");
    return { url: hit.url, size: hit.size, body: hit.body };
  }

  async function webmcp(a) {
    if (a.op === "list") {
      return {
        api: !!(document.modelContext || navigator.modelContext),
        tools: [...tools.values()].map((t) => ({ name: t.name, description: String(t.description || "").slice(0, 200), readOnly: !!(t.annotations && t.annotations.readOnlyHint), schema: t.inputSchema || null })),
      };
    }
    const name = String(a.name || "");
    const t = tools.get(name);
    if (!t) throw new Error("no tool " + name);
    const r = await t.execute(a.args || {}, { requestUserInteraction: async (cb) => cb() });
    return { result: pack(r === undefined ? null : r) };
  }

  // WebKit on a Mac goes back from paper to screen only after it reported the PDF: what is read before that is laid
  // out for paper.
  async function onScreen(max) {
    const paper = matchMedia("print"), end = Date.now() + max;
    while (paper.matches && Date.now() < end) await new Promise((r) => setTimeout(r, 5));
    return !paper.matches;
  }

  const fmt = { onScreen, opened, moved, snap: snapCmd, text: textCmd, navTail, sameTail, header: () => header(here()), short, here, console: consoleCmd, net: netCmd, webmcp };

  // ---- input without a debugger ------------------------------------------

  function deepAt(x, y) {
    let el = document.elementFromPoint(x, y);
    while (el && el.shadowRoot) {
      const inner = el.shadowRoot.elementFromPoint(x, y);
      if (!inner || inner === el) break;
      el = inner;
    }
    return el;
  }

  function deepActive() {
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    return el && el !== document.body && el !== document.documentElement ? el : null;
  }

  // Where the engine gives the host no way into a frame, input that lands on one is handed back with the child
  // it was meant for, and the host runs it there.
  function childOf(el) {
    if (!el || !/^I?FRAME$/.test(el.tagName)) return -1;
    for (let i = 0; i < window.length; i++) if (window[i] === el.contentWindow) return i;
    return -1;
  }

  // The top left corner of a frame's view: inside its border and padding.
  function viewOf(el) {
    const r = el.getBoundingClientRect(), s = getComputedStyle(el);
    return { x: r.left + el.clientLeft + (parseFloat(s.paddingLeft) || 0), y: r.top + el.clientTop + (parseFloat(s.paddingTop) || 0) };
  }

  function intoFrame(el, x, y) {
    const i = childOf(el);
    if (i < 0) return null;
    const at = viewOf(el);
    return { into: i, x: x - at.x, y: y - at.y };
  }

  function frameEl(i, root) {
    for (const el of (root || document).querySelectorAll("*")) {
      if (/^I?FRAME$/.test(el.tagName) && el.contentWindow === window[i]) return el;
      const inner = el.shadowRoot && frameEl(i, el.shadowRoot);
      if (inner) return inner;
    }
    return null;
  }

  function frameBox(i) {
    const el = frameEl(i);
    if (!el) throw new Error("the frame is not on the page any more -> try: wisply snap");
    const r = el.getBoundingClientRect();
    if (r.bottom <= 0 || r.top >= innerHeight || r.right <= 0 || r.left >= innerWidth) el.scrollIntoView({ block: "center", inline: "nearest", behavior: "instant" });
    return viewOf(el);
  }

  function focusFrame(i) {
    const el = frameEl(i);
    if (el) el.focus({ preventScroll: true });
    return { ok: true };
  }

  const FOCUSABLE = 'a[href], button, input, select, textarea, [tabindex], [contenteditable=""], [contenteditable="true"]';

  function mouse(el, type, x, y, more) {
    const init = Object.assign({ bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0, buttons: 0 }, more || {});
    const Kind = /^pointer/.test(type) && window.PointerEvent ? PointerEvent : MouseEvent;
    return el.dispatchEvent(new Kind(type, Object.assign(init, Kind === MouseEvent ? {} : { pointerId: 1, pointerType: "mouse", isPrimary: true })));
  }

  // The last click or key press: `wisply dialog accept` does it again.
  let did = null;

  function clickAt(x, y, button, count) {
    const el = deepAt(x, y);
    if (!el) return { none: true };
    const frame = intoFrame(el, x, y);
    if (frame) {
      el.focus({ preventScroll: true });
      return frame;
    }
    did = { again: () => mouse(el, "click", x, y, { detail: 1 }), at: Date.now() };
    const btn = { left: 0, middle: 1, right: 2 }[button || "left"] || 0;
    const held = { 0: 1, 1: 4, 2: 2 }[btn];
    mouse(el, "pointermove", x, y);
    mouse(el, "mousemove", x, y);
    for (let i = 1; i <= (count || 1); i++) {
      mouse(el, "pointerdown", x, y, { button: btn, buttons: held, detail: i });
      const go = mouse(el, "mousedown", x, y, { button: btn, buttons: held, detail: i });
      if (go) {
        const f = el.closest ? el.closest(FOCUSABLE) : null;
        if (f && f !== deepActive()) f.focus({ preventScroll: true });
        else if (!f && deepActive()) deepActive().blur();
      }
      mouse(el, "pointerup", x, y, { button: btn, detail: i });
      mouse(el, "mouseup", x, y, { button: btn, detail: i });
      if (btn === 0) mouse(el, "click", x, y, { detail: i });
      else if (btn === 2) mouse(el, "contextmenu", x, y, { button: 2 });
      else mouse(el, "auxclick", x, y, { button: 1 });
    }
    if (btn === 0 && count === 2) mouse(el, "dblclick", x, y, { detail: 2 });
    return { ok: true };
  }

  function hover(x, y) {
    const el = deepAt(x, y);
    if (!el) return { none: true };
    const frame = intoFrame(el, x, y);
    if (frame) return frame;
    for (const t of ["pointerover", "pointerenter", "mouseover", "mouseenter", "pointermove", "mousemove"]) mouse(el, t, x, y, /enter$/.test(t) ? { bubbles: false } : {});
    return { ok: true };
  }

  function scrollerAt(x, y) {
    for (let el = deepAt(x, y); el && el !== document.documentElement; el = el.parentElement || (el.getRootNode() || {}).host) {
      const s = getComputedStyle(el);
      if (/(auto|scroll)/.test(s.overflowY) && el.scrollHeight > el.clientHeight + 1) return el;
    }
    return document.scrollingElement || document.documentElement;
  }

  function wheel(x, y, dy) {
    const el = deepAt(x, y) || document.body;
    const go = el.dispatchEvent(new WheelEvent("wheel", { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, deltaY: dy, deltaMode: 0 }));
    if (go) scrollerAt(x, y).scrollBy({ top: dy, behavior: "instant" });
    return { ok: true };
  }

  const textual = (el) => el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !/^(checkbox|radio|button|submit|reset|file|image|range|color)$/i.test(el.type)));

  function setNative(el, value) {
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const d = Object.getOwnPropertyDescriptor(proto, "value");
    if (d && d.set) d.set.call(el, value);
    else el.value = value;
  }

  function insert(text) {
    const el = deepActive();
    if (!el) return { none: true };
    if (childOf(el) >= 0) return { into: childOf(el) };
    text = String(text);
    if (textual(el)) {
      let a = el.selectionStart, b = el.selectionEnd;
      if (typeof a !== "number") {
        // Email and number fields hide their selection, only the browser's own insert keeps to it.
        if (/^(email|number)$/i.test(el.type) && document.execCommand("insertText", false, text)) return { ok: true };
        a = b = el.value.length;
      }
      if (!el.dispatchEvent(new InputEvent("beforeinput", { bubbles: true, cancelable: true, composed: true, inputType: "insertText", data: text }))) return { ok: true };
      setNative(el, el.value.slice(0, a) + text + el.value.slice(b));
      try {
        el.setSelectionRange(a + text.length, a + text.length);
      } catch (e) {}
      el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: text }));
      return { ok: true };
    }
    if (el.isContentEditable) {
      if (document.execCommand("insertText", false, text)) return { ok: true };
      el.dispatchEvent(new InputEvent("beforeinput", { bubbles: true, cancelable: true, composed: true, inputType: "insertText", data: text }));
      return { ok: true };
    }
    return { none: true };
  }

  function erase(el, forward) {
    if (!textual(el)) return;
    let a = el.selectionStart, b = el.selectionEnd;
    if (typeof a !== "number") return void document.execCommand(forward ? "forwardDelete" : "delete");
    if (a === b) {
      if (forward) b = Math.min(el.value.length, b + 1);
      else a = Math.max(0, a - 1);
    }
    setNative(el, el.value.slice(0, a) + el.value.slice(b));
    try {
      el.setSelectionRange(a, a);
    } catch (e) {}
    el.dispatchEvent(new InputEvent("input", { bubbles: true, composed: true, inputType: forward ? "deleteContentForward" : "deleteContentBackward" }));
  }

  function tabNext(back) {
    const all = [...document.querySelectorAll(FOCUSABLE)].filter((e) => e.tabIndex >= 0 && !e.disabled && e.getClientRects().length);
    if (!all.length) return;
    const at = all.indexOf(deepActive());
    all[(at + (back ? -1 : 1) + all.length) % all.length].focus();
  }

  // k: { key, code, vk, text, mods } with mods bits alt 1, ctrl 2, meta 4, shift 8.
  function key(k) {
    const el = deepActive() || document.body;
    if (childOf(el) >= 0) return { into: childOf(el) };
    did = { again: () => key(k), at: Date.now() };
    const init = { key: k.key, code: k.code, keyCode: k.vk, which: k.vk, bubbles: true, cancelable: true, composed: true, altKey: !!(k.mods & 1), ctrlKey: !!(k.mods & 2), metaKey: !!(k.mods & 4), shiftKey: !!(k.mods & 8) };
    const go = el.dispatchEvent(new KeyboardEvent("keydown", init));
    const plain = !(k.mods & 7);
    if (go && plain) {
      if (k.key === "Enter") {
        if (el.tagName === "TEXTAREA" || (el.isContentEditable && el !== document.body)) insert("\n");
        else if (el.tagName === "INPUT" && el.form) {
          if (typeof el.form.requestSubmit === "function") el.form.requestSubmit();
          else el.form.submit();
        } else if (el !== document.body && /^(A|BUTTON|SUMMARY)$/.test(el.tagName)) el.click();
      } else if (k.key === " " && /^(BUTTON|SUMMARY)$/.test(el.tagName)) el.click();
      else if (k.key === " " && el.tagName === "INPUT" && /^(checkbox|radio)$/i.test(el.type)) el.click();
      else if (k.key === "Tab") tabNext(!!(k.mods & 8));
      else if (k.key === "Backspace") erase(el, false);
      else if (k.key === "Delete") erase(el, true);
      else if (k.key === "Escape" && el !== document.body && !el.isContentEditable) {
        /* pages close their own layers on keydown */
      } else if (/^Page(Up|Down)$/.test(k.key) || k.key === "Home" || k.key === "End") {
        if (!textual(el)) {
          const s = document.scrollingElement || document.documentElement;
          if (k.key === "Home") s.scrollTo({ top: 0, behavior: "instant" });
          else if (k.key === "End") s.scrollTo({ top: s.scrollHeight, behavior: "instant" });
          else s.scrollBy({ top: (k.key === "PageUp" ? -1 : 1) * innerHeight * 0.9, behavior: "instant" });
        }
      } else if (k.text && k.text !== "\r") insert(k.text);
    } else if (go && k.mods === 2 && /^a$/i.test(k.key) && textual(el)) el.select();
    el.dispatchEvent(new KeyboardEvent("keyup", init));
    return { ok: true, prevented: !go };
  }

  // What the engines say to a return outside of every function. They read all of the code first, so nothing ran yet.
  const LOOSE = /Illegal return|return not in function|Return statements are only/;

  function wrap(code) {
    if (/(^|[;{}\n])\s*(const|let|class)\s/.test(code)) return "{" + code + "\n}";
    return code;
  }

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
    const text = bare(code);
    for (let at = text.length, n = 0; at > 0 && n < 40; n++) {
      at = Math.max(text.lastIndexOf(";", at - 1), text.lastIndexOf("\n", at - 1));
      const tail = text.slice(at + 1);
      if (at < 0 || !tail.trim() || (text[at] === "\n" && /^\s*[-+(\[/`]/.test(tail))) continue;
      const f = make(text.slice(0, at + 1) + "return (" + tail + "\n)");
      if (f) return f;
    }
    return new Async(text);
  }

  async function js(code) {
    // A page whose policy refuses eval: the host runs the code from outside instead (src/strict.rs).
    try {
      (0, eval)("0");
    } catch (e) {
      throw new Error("__strict");
    }
    const text = String(code);
    return said(() => {
      if (/\bawait\b/.test(text)) return lastValue(text)();
      try {
        return (0, eval)(wrap(text));
      } catch (e) {
        if (!(e instanceof SyntaxError) || !LOOSE.test(e.message)) throw e;
        return (0, eval)("(async()=>{" + text + "\n})()");
      }
    }, text);
  }

  // Safari takes the script itself where the page forbids eval, and hands over its promise.
  const told = (running, code) => said(() => running, String(code));

  async function said(run, code) {
    let v;
    try {
      v = await run();
    } catch (e) {
      const why = String((e && (e.name ? e.name + ": " + e.message : e.message)) || e).split("\n")[0];
      const lost = lt().act.lost(why, String(code));
      throw new Error("js: " + why + (lost ? "\n" + lost : ""));
    }
    if (v === undefined) return "undefined";
    if (typeof v === "string") return v;
    if (typeof v === "function" || typeof v === "symbol") return String(v);
    try {
      const s = pack(v);
      return s === undefined ? String(v) : s;
    } catch (e) {
      return String(v);
    }
  }

  function setFiles(mark, data) {
    const el = document.querySelector('[data-lt-mark="' + mark + '"]');
    if (el) el.removeAttribute("data-lt-mark");
    if (!el || !el.matches("input[type=file]")) return "no file input near the ref";
    const dt = new DataTransfer();
    for (const f of data) dt.items.add(new File([Uint8Array.from(atob(f.b64), (c) => c.charCodeAt(0))], f.name, { type: f.mime }));
    el.files = dt.files;
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return "";
  }

  function loginFields() {
    const seen = (e) => {
      const r = e.getBoundingClientRect();
      return r.width > 0 && r.height > 0 && !e.disabled && getComputedStyle(e).visibility !== "hidden";
    };
    const pass = [...document.querySelectorAll('input[type="password"]')].find(seen) || null;
    const scope = (pass && pass.form) || document;
    const users = [...scope.querySelectorAll('input[type="email"],input[type="text"],input[type="tel"],input:not([type])')].filter(seen);
    const named = (u) => /user|e-?mail|login|ident|account|konto/i.test([u.autocomplete, u.name, u.id, u.placeholder].join(" "));
    let user = users.find(named) || null;
    if (!user && pass) user = users.filter((u) => u.compareDocumentPosition(pass) & Node.DOCUMENT_POSITION_FOLLOWING).pop() || null;
    return { user, pass };
  }

  function setValue(el, value) {
    el.focus();
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value").set.call(el, value);
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
  }

  function login(user, pass) {
    const f = loginFields();
    if (!f.user && !f.pass) return "none";
    if (f.user && user) setValue(f.user, user);
    if (f.pass) setValue(f.pass, pass);
    const el = f.pass || f.user;
    const form = el.form;
    const button = form && (form.querySelector('button[type="submit"],input[type="submit"]') || form.querySelector("button:not([type=button])"));
    setTimeout(() => {
      if (button) button.click();
      else if (form && form.requestSubmit) form.requestSubmit();
      else el.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", code: "Enter", keyCode: 13, bubbles: true }));
    }, 50);
    return f.pass ? "filled" : "user";
  }

  const hasLogin = () => !!loginFields().pass;

  function loginSeen() {
    try {
      const f = loginFields();
      if (f.pass && f.pass.value) ev("login", { user: f.user ? f.user.value : sessionStorage.getItem("__wuser") || "", pass: f.pass.value });
      else if (f.user && f.user.value) sessionStorage.setItem("__wuser", f.user.value);
    } catch (_) {}
  }
  addEventListener("submit", loginSeen, true);
  addEventListener("keydown", (e) => e.key === "Enter" && loginSeen(), true);
  addEventListener("click", (e) => e.target && e.target.closest && e.target.closest('button,input[type="submit"],[role="button"]') && loginSeen(), true);

  // ---- dialogs -----------------------------------------------------------

  const ASKED_MS = 5000;
  let asked = null, yes = null;

  function ask(kind, message) {
    message = String(message === undefined ? "" : message).slice(0, 200);
    const y = kind !== "alert" && yes && Date.now() < yes.until ? yes : null;
    if (y) yes = null;
    else if (kind !== "alert") asked = did && Date.now() - did.at < ASKED_MS ? { again: did.again, kind, message } : null;
    ev("dialog", { kind, message, yes: !!y, again: !y && kind !== "alert" && !!asked });
    return y;
  }

  function accept(text) {
    const q = asked;
    asked = null;
    if (!q) return { none: true };
    yes = { text, until: Date.now() + ASKED_MS };
    q.again();
    return { kind: q.kind, message: q.message };
  }

  // The size of the view. A new width takes the engine a moment, so the answer waits up to a second for it.
  const size = (w) =>
    new Promise((done) => {
      const end = Date.now() + 1000;
      (function look() {
        if (!w || Math.abs(innerWidth - w) <= 1 || Date.now() > end) done({ w: innerWidth, h: innerHeight });
        else setTimeout(look, 20);
      })();
    });

  const dom = { clickAt, hover, wheel, insert, key, js, told, setFiles, login, hasLogin, accept, size, frameBox, focusFrame };

  // ---- calls from the host -----------------------------------------------

  function reply(id, ok, payload) {
    post(ok ? { w: id, ok: true, result: payload === undefined ? null : payload } : { w: id, ok: false, error: String(payload).slice(0, 400) });
  }

  function resolve(fn) {
    if (fn.startsWith("fmt.")) return fmt[fn.slice(4)];
    if (fn.startsWith("dom.")) return dom[fn.slice(4)];
    const L = lt();
    if (!L || !L.act) return null;
    const dot = fn.indexOf(".");
    return dot > 0 ? (L[fn.slice(0, dot)] || {})[fn.slice(dot + 1)] : L[fn];
  }

  function run(id, fn, args, late) {
    try {
      const f = resolve(fn);
      if (typeof f !== "function") return reply(id, false, lt() && lt().act ? "no page function " + fn : "__missing");
      const done = (v) => reply(id, true, late && v && typeof v === "object" ? Object.assign(v, { loading: true }) : v);
      const r = f.apply(null, args || []);
      if (r && typeof r.then === "function") r.then(done, (e) => reply(id, false, (e && e.message) || e));
      else done(r);
    } catch (e) {
      reply(id, false, (e && e.message) || e);
    }
  }

  // Inner frames are called by value: the host awaits this in the frame's world.
  async function direct(fn, args) {
    const f = resolve(fn);
    if (typeof f !== "function") throw new Error("no page function " + fn);
    return f.apply(null, args || []);
  }

  function call(id, fn, args, wait) {
    const nav = wait ? performance.getEntriesByType("navigation")[0] : null;
    if (!nav || nav.domContentLoadedEventStart > 0 || document.readyState !== "loading") return run(id, fn, args, false);
    let done = false;
    const go = (late) => {
      if (done) return;
      done = true;
      run(id, fn, args, late);
    };
    document.addEventListener("DOMContentLoaded", () => go(false), { once: true });
    setTimeout(() => go(true), Math.max(0, wait - performance.now()));
  }

  try {
    Object.defineProperty(window, "__w", { value: call, writable: false, configurable: false, enumerable: false });
  } catch (e) {
    window.__w = call;
  }
  // The code of a strict page comes in as a function of its own, src/strict.rs builds the call.
  const outside = (id, code, run) => said(run, code).then((v) => reply(id, true, v), (e) => reply(id, false, e.message));
  try {
    Object.defineProperty(window, "__wjs", { value: outside, writable: false, configurable: false, enumerable: false });
  } catch (e) {
    window.__wjs = outside;
  }
  if (!TOP) {
    window.__wcall = direct;
    return;
  }

  // ---- what the host needs to know without asking -------------------------

  // Where the engine cannot hold a dialog open for `wisply dialog`, the page
  // hears "cancel" at once, so it never hangs behind a hidden window. `wisply
  // dialog accept` then does the click again, and this time the answer is yes.
  if (!window.__wdialogs) {
    window.alert = (m) => void ask("alert", m);
    window.confirm = (m) => !!ask("confirm", m);
    window.prompt = (m, preset) => {
      const y = ask("prompt", m);
      return y ? String(y.text ?? preset ?? "") : null;
    };
  }

  watchConsole();
  watchNet();
  watchTools();

  for (const name of ["pushState", "replaceState"]) {
    const real = history[name];
    history[name] = function () {
      const before = location.href;
      const r = real.apply(this, arguments);
      if (location.href !== before) ev("spa");
      return r;
    };
  }
  addEventListener("popstate", () => ev("spa"));
  addEventListener("hashchange", () => ev("spa"));

  ev("commit");
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", () => ev("dcl", { title: document.title }), { once: true });
  else ev("dcl", { title: document.title });
})();
