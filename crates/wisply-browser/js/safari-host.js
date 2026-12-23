// Wisply in Safari: runs in one long-lived `osascript -l JavaScript` and passes Wisply's wishes on to Safari.
// A line of JSON comes in, {n, c, ...}, a line of JSON goes out, {n, ok} or {n, error, code}.
ObjC.import("Foundation");

const app = Application("Safari");
const kept = {};

const windowOf = (m) => app.windows.byId(m.w);
const tabOf = (m) => windowOf(m).tabs[m.i];

// The windows from front to back. One without tabs (settings, downloads) is none of ours.
function list() {
  const out = [];
  const ids = app.windows.id();
  for (const id of ids) {
    try {
      const w = app.windows.byId(id);
      const urls = w.tabs.url();
      const names = w.tabs.name();
      if (!urls.length || urls.length !== names.length) continue;
      out.push({ id, at: w.currentTab.index() - 1, tabs: urls.map((u, i) => [u || "", names[i] || ""]) });
    } catch (e) {
      if (e.errorNumber === -1743) throw e;
    }
  }
  return { windows: ids.length, list: out };
}

// What goes into a page never runs in a tab that carries another tab's name: the user may have moved the tabs.
function js(m) {
  const me = JSON.stringify(m.t);
  let text = kept.page + "\nif(!window.__wtab||window.__wtab===" + me + "){";
  if (m.driver) text += "if(!window.__w){window.__wtab=" + me + ";\n" + kept.driver + "\n}";
  if (m.s) text += "if(window.__w){\n" + m.s + "\n}";
  const said = app.doJavaScript(text + "}\nwindow.__wlook()", { in: tabOf(m) });
  const out = { said: typeof said === "string" ? said : null };
  if (m.count || (m.busy && out.said && out.said.includes('{"w":'))) {
    out.tabs = windowOf(m).tabs.length;
    out.windows = app.windows.length;
  }
  return out;
}

// Safari puts a new window before the others, so the one the user had in front goes back there.
function makeWindow(m) {
  const before = app.windows.id();
  app.Document({ url: "about:blank" }).make();
  const now = app.windows.id();
  const id = now.find((x) => !before.includes(x));
  if (id === undefined) throw new Error("Safari did not open a window");
  const w = app.windows.byId(id);
  const at = w.bounds();
  w.bounds = { x: at.x, y: at.y, width: m.w, height: m.h };
  const front = before.find((x) => {
    try {
      return app.windows.byId(x).visible();
    } catch (e) {
      return false;
    }
  });
  if (front !== undefined) app.windows.byId(front).index = 1;
  return { w: id, i: 0 };
}

function makeTab(m) {
  const w = windowOf(m);
  w.tabs.push(app.Tab({ url: "about:blank" }));
  return { w: m.w, i: w.tabs.length - 1 };
}

// The same rules as in the driver: the value of the last statement comes back. Here the parts are only read, not run.
function body(code) {
  const Async = (async () => {}).constructor;
  const reads = (text) => {
    try {
      new Async(text);
      return true;
    } catch (e) {
      return false;
    }
  };
  const bare = (s) => s.replace(/[;\s]+$/, "");
  const whole = "return (" + bare(code) + "\n)";
  if (reads(whole)) return whole;
  const text = bare(code);
  for (let at = text.length, n = 0; at > 0 && n < 40; n++) {
    at = Math.max(text.lastIndexOf(";", at - 1), text.lastIndexOf("\n", at - 1));
    const tail = text.slice(at + 1);
    if (at < 0 || !tail.trim() || (text[at] === "\n" && /^\s*[-+(\[/`]/.test(tail))) continue;
    const cut = text.slice(0, at + 1) + "return (" + tail + "\n)";
    if (reads(cut)) return cut;
  }
  try {
    new Async(text);
  } catch (e) {
    throw new Error(e.name + ": " + e.message);
  }
  return text;
}

// These need no Safari. Any other step would start it again after the user closed it.
const alone = ["up", "keep", "body"];

const steps = {
  up: () => app.running(),
  keep: (m) => {
    kept[m.name] = m.s;
    return true;
  },
  list,
  js,
  body: (m) => body(m.s),
  window: makeWindow,
  tab: makeTab,
  load: (m) => {
    tabOf(m).url = m.u;
    return true;
  },
  // The way to a place in the same page closes what the page asks, and the page stays.
  hush: (m) => {
    const tab = tabOf(m);
    const url = tab.url();
    tab.url = url.includes("#") ? url : url + "#";
    return true;
  },
  front: (m) => {
    windowOf(m).currentTab = tabOf(m);
    return true;
  },
  show: (m) => {
    windowOf(m).index = 1;
    app.activate();
    return true;
  },
  close: (m) => {
    tabOf(m).close();
    return true;
  },
  bounds: (m) => {
    const w = windowOf(m);
    if (m.to) w.bounds = m.to;
    return w.bounds();
  },
};

(() => {
  const input = $.NSFileHandle.fileHandleWithStandardInput;
  const output = $.NSFileHandle.fileHandleWithStandardOutput;
  const say = (o) => output.writeData($(JSON.stringify(o) + "\n").dataUsingEncoding($.NSUTF8StringEncoding));
  let parts = [];
  for (;;) {
    const data = input.availableData;
    if (!Number(data.length)) return;
    const lines = ObjC.unwrap($.NSString.alloc.initWithDataEncoding(data, $.NSUTF8StringEncoding)).split("\n");
    for (let i = 0; i < lines.length; i++) {
      parts.push(lines[i]);
      if (i === lines.length - 1) break;
      const text = parts.join("");
      parts = [];
      let m = {};
      try {
        m = JSON.parse(text);
        if (!alone.includes(m.c) && !app.running()) throw Object.assign(new Error("Safari is closed"), { errorNumber: -600 });
        say({ n: m.n, ok: steps[m.c](m) });
      } catch (e) {
        say({ n: m.n || 0, error: String((e && e.message) || e), code: (e && e.errorNumber) || 0 });
      }
    }
  }
})();
