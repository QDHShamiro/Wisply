// Wisply in Safari: every script sent into a page starts with this. A page in Safari cannot call Wisply, so what it has
// to say waits here until the next look from outside:
//   ipc.postMessage(text)  where the driver puts its messages, as in Wisply's own browser
//   __wlook()              hands them over, with what Wisply has to know about the page
//   __wclock               timers for the page scripts
(() => {
  if (window.__wlook) return;
  const box = [];
  const timers = new Map();
  let seq = 0;
  let left = 0;

  // Safari lets the timers of a covered window run once a second. A look comes many times a second while a command
  // waits, so it runs whatever is due by then.
  const fire = (id) => {
    const t = timers.get(id);
    if (!t || Date.now() + 2 < t.at) return;
    if (t.every) t.at = Date.now() + t.every;
    else stop(id);
    t.run();
  };
  const start = (every) => (f, ms, ...args) => {
    const id = ++seq;
    const wait = Math.max(0, Number(ms) || 0);
    const real = (every ? setInterval : setTimeout)(() => fire(id), wait);
    timers.set(id, { at: Date.now() + wait, every: every ? wait || 1 : 0, real, run: () => f(...args) });
    return id;
  };
  const stop = (id) => {
    const t = timers.get(id);
    if (!t) return;
    timers.delete(id);
    (t.every ? clearInterval : clearTimeout)(t.real);
  };

  // Safari works `timeOrigin` out anew each time, and it drifts: the first answer is the document's number.
  const born = new WeakMap();
  const doc = () => {
    if (!born.has(document)) born.set(document, performance.timeOrigin + Math.random());
    return born.get(document);
  };

  const look = () => {
    for (const id of [...timers.keys()]) {
      try {
        fire(id);
      } catch (e) {}
    }
    const state = {
      doc: doc(),
      ready: document.readyState,
      url: location.href,
      title: document.title,
      driver: !!window.__w,
      tab: String(window.__wtab || ""),
      left,
      size: [innerWidth, innerHeight, outerWidth, outerHeight],
      hidden: document.hidden,
    };
    return '{"said":[' + box.splice(0).join(",") + '],"state":' + JSON.stringify(state) + "}";
  };

  const hide = (name, value) => Object.defineProperty(window, name, { value, enumerable: false, configurable: true });
  hide("ipc", { postMessage: (text) => void box.push(text) });
  hide("__wclock", [start(false), stop, start(true), stop]);
  hide("__wlook", look);
  // The page is about to go: a click that leads away is told from one that stays before the next page is there.
  addEventListener("beforeunload", () => void (left = Date.now()), true);
})();
