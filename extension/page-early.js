// Firefox only, see gecko-watch.js: in every frame of the tabs Wisply works in, before the page's own scripts.
(() => {
  if (globalThis.__ltEarly) return void globalThis.__ltEarly.on();
  const KEEP = 30;
  const GAP_MS = 100;
  const page = window.wrappedJSObject;
  const real = { alert: window.alert, confirm: window.confirm, prompt: window.prompt };
  const tell = (m) => browser.runtime.sendMessage(Object.assign({ lt: "early" }, m)).catch(() => null);
  const hooks = [];
  const lines = [];
  let live = false;
  let timer = 0;

  function words(v) {
    try {
      const o = (v && v.wrappedJSObject) || v;
      return o && typeof o === "object" && typeof o.message === "string" ? (o.name || "Error") + ": " + o.message : String(o);
    } catch (e) {
      return typeof v;
    }
  }

  // The page stands still until the held request is answered.
  function ask(type, message, preset) {
    const key = [...crypto.getRandomValues(new Uint32Array(4))].join("-");
    tell({ dialog: key, type, message, preset });
    const x = new XMLHttpRequest();
    x.open("GET", "https://wisply.invalid/dialog?" + key, false);
    try {
      x.send();
    } catch (e) {
      return { key };
    }
    const said = /^moz-extension:/.test(x.responseURL) ? new URL(x.responseURL).searchParams : null;
    return said && !said.get("own") ? { ok: said.get("ok") === "1", text: said.get("t") } : { key };
  }

  function dialog(type, args) {
    const message = args.length ? words(args[0]) : "";
    const preset = args.length > 1 ? words(args[1]) : "";
    const a = ask(type, message, preset);
    if (a.key) {
      const r = Reflect.apply(real[type], window, type === "prompt" ? [message, preset] : [message]);
      tell({ closed: a.key });
      return r;
    }
    if (type === "alert") return undefined;
    return type === "confirm" ? a.ok : a.ok ? a.text : null;
  }

  function send() {
    if (timer || !lines.length) return;
    tell({ lines: lines.splice(0) });
    timer = setTimeout(() => {
      timer = 0;
      send();
    }, GAP_MS);
  }

  function note(method, params) {
    lines.push({ method, params });
    if (lines.length > KEEP) lines.shift();
    if (live) send();
  }

  function put(target, name, fn) {
    const theirs = target[name];
    exportFunction(fn, target, { defineAs: name });
    hooks.push({ target, name, theirs, ours: target[name] });
  }

  function off() {
    live = false;
    for (const h of hooks.splice(0)) if (h.target[h.name] === h.ours) h.target[h.name] = h.theirs;
  }

  function on() {
    if (hooks.length) return;
    for (const type of ["alert", "confirm", "prompt"]) {
      // A function of the page's own shows no blocking dialog.
      if (/\[native code\]/.test(String(page[type]))) put(page, type, function () { return dialog(type, arguments); });
    }
    const con = page.console;
    for (const [name, type] of [["error", "error"], ["warn", "warning"], ["assert", "assert"]]) {
      const theirs = con[name];
      put(con, name, function (...args) {
        if (type !== "assert" || !args[0]) note("Runtime.consoleAPICalled", { type, args: (type === "assert" ? args.slice(1) : args).map((v) => ({ value: words(v) })) });
        return Reflect.apply(theirs, con, args);   // not theirs.apply: the page may not read our array
      });
    }
  }

  const thrown = (text) => {
    if (hooks.length) note("Runtime.exceptionThrown", { exceptionDetails: { text } });
  };
  window.addEventListener("error", (e) => {
    if (typeof e.message === "string") thrown(e.error && typeof e.error === "object" ? words(e.error) : e.message);
  }, true);
  window.addEventListener("unhandledrejection", (e) => thrown(words(e.reason)), true);

  // Only the tabs Wisply works in keep the hooks; every other page has its own functions back within milliseconds.
  const hello = () => tell({ hello: true }).then((r) => {
    if (!r) return;
    if (!r.on) return off();
    on();
    if (r.console) {
      live = true;
      send();
    }
  });
  browser.runtime.onMessage.addListener((m) => {
    if (m && m.lt === "early" && m.off) off();
  });
  window.addEventListener("pageshow", (e) => {
    if (e.persisted) hello();
  });
  globalThis.__ltEarly = { on, speak: () => { live = true; return lines.splice(0); } };
  on();
  hello();
})();
