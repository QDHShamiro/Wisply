// Wisply browser, macOS and Linux: the part that sits in every embedded frame, in a script world the page cannot see.
// It asks the host for work, and the answer to that question is the work. The host's Rust code puts `load` in front,
// which builds the page functions; a frame nobody asks about never builds them.
if (window === window.top || window.__wpoll) return;
const host = window.webkit && window.webkit.messageHandlers && window.webkit.messageHandlers.wframe;
if (!host) return;
window.__wpoll = 1;
const send = (m) => host.postMessage(JSON.stringify(m));
const id = Array.from(crypto.getRandomValues(new Uint32Array(3))).join("-");

// Which child of which child of the top page this frame is: how the host finds the frames around it.
function path() {
  const out = [];
  for (let w = window; w !== window.top; w = w.parent) {
    const up = w.parent;
    let i = up.length - 1;
    while (i >= 0 && up[i] !== w) i--;
    out.unshift(i);
  }
  return out;
}

async function run(c) {
  let msg;
  try {
    let out;
    if (c.f === "who") out = { url: location.href, path: path() };
    else {
      if (!window.__wcall) load();
      out = await window.__wcall(c.f, c.a);
    }
    msg = { w: c.w, ok: true, result: out === undefined ? null : out };
  } catch (e) {
    msg = { w: c.w, ok: false, error: String((e && e.message) || e).slice(0, 400) };
  }
  send(msg);
}

// The next question goes out before the work starts, so the host always has one to answer. An empty answer means
// the host let go of this one (the top page moved on).
function poll() {
  send({ poll: id }).then(
    (c) => {
      if (!c) return void setTimeout(poll, 200);
      poll();
      run(JSON.parse(c));
    },
    () => {},
  );
}
poll();
