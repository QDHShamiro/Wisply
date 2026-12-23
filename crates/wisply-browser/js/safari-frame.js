// Wisply in Safari, frames: a script from outside reaches the page itself, and from there every frame of the page's
// own site. Frames of other sites stay shut. The host calls this as page functions:
//   safari.frames()                      every frame below the page and its place
//   safari.into(id, name, args, driver)  runs a page function in one of them
{
  const mark = Math.random().toString(36).slice(2, 8);
  const ids = new WeakMap();
  let seq = 0;
  const SECRET = /[?&#][^=&]*(token|key|secret|sig|session|auth|code|pass)[^=&]*=/i;

  const free = (w) => {
    try {
      return !!w.document && typeof w.eval === "function";
    } catch (e) {
      return false;
    }
  };

  // A frame of another site does not tell where it is, only the element that holds it knows where it began.
  const urlOf = (up, w) => {
    if (free(w)) return w.location.href;
    const el = [...up.document.querySelectorAll("iframe, frame")].find((k) => k.contentWindow === w);
    return (el && el.src) || "";
  };

  const all = () => {
    const out = [];
    const walk = (up, path) => {
      for (let i = 0; i < up.length && out.length < 60; i++) {
        const w = up[i], at = [...path, i];
        if (!ids.has(w)) ids.set(w, mark + ++seq);
        out.push({ w, id: ids.get(w), path: at, url: urlOf(up, w) });
        if (free(w)) walk(w, at);
      }
    };
    walk(window, []);
    return out;
  };

  const shut = (url) => {
    const plain = url && url.length < 250 && !SECRET.test(url);
    const way = plain ? "wisply open " + url : "open the address in the iframe's src as a page of its own";
    return new Error("Safari keeps Wisply out of this frame (another site, or no scripts allowed) -> try: " + way);
  };

  const into = async (id, name, args, driver) => {
    const hit = all().find((k) => k.id === id);
    if (!hit) throw new Error("__noframe");
    const w = hit.w;
    if (!free(w)) throw shut(hit.url);
    if (!w.__wcall) {
      if (!driver) throw new Error("__bare");
      const own = { __wframe: 1, __wtab: window.__wtab, __wclock: window.__wclock, ipc: { postMessage() {} } };
      for (const [k, value] of Object.entries(own)) Object.defineProperty(w, k, { value, configurable: true });
      try {
        w.eval(driver);
      } catch (e) {
        throw /EvalError|unsafe-eval|TrustedScript/.test(String(e)) ? shut(hit.url) : e;
      }
    }
    return w.__wcall(name, args);
  };

  globalThis.__lt.safari = { into, frames: () => all().map(({ id, path, url }) => ({ id, path, url })) };
}
