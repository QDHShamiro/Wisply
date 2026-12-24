const want = __WANT__;
const clean = (s) => String(s || "").replace(/\s+/g, " ").trim().slice(0, 80);
const loose = (s) => s.replace(/[0-9]+/g, "#");
const lines = [];
const seen = new Set();
const take = (text) => {
  for (const part of String(text || "").split("\n")) {
    const s = clean(part);
    if (s.length > 1 && /[\p{L}\p{N}]/u.test(s) && !seen.has(s)) {
      seen.add(s);
      lines.push(s);
    }
  }
};
const shown = (el) => el.getClientRects().length > 0;
const deep = (root) => {
  for (const el of root.querySelectorAll("*")) {
    if (!el.shadowRoot) continue;
    for (const kid of el.shadowRoot.children) if (shown(kid)) take(kid.innerText);
    deep(el.shadowRoot);
  }
};
if (document.body) {
  const first = '[role="alert"],[role="status"],[aria-live],dialog[open],[role="dialog"],h1,h2,h3';
  for (const el of document.querySelectorAll(first)) if (shown(el)) take(el.innerText);
  take(document.body.innerText);
  deep(document);
}
const near = new Map();
for (const s of lines) if (!near.has(loose(s))) near.set(loose(s), s);
const missing = [];
const changed = [];
want.forEach((w, i) => {
  if (seen.has(w)) return;
  const now = near.get(loose(w));
  if (now === undefined) missing.push(i);
  else changed.push([i, now]);
});
const failed = new Set();
for (const e of [...performance.getEntriesByType("navigation"), ...performance.getEntriesByType("resource")]) {
  if (!(e.responseStatus >= 400)) continue;
  const at = new URL(e.name, location.href);
  if (at.hostname === location.hostname) failed.add(e.responseStatus + " " + loose(at.pathname));
}
const few = [];
let room = 7000;
for (const s of lines) {
  room -= s.length + 4;
  if (room < 0) break;
  few.push(s);
}
return JSON.stringify({
  wt: 1,
  path: location.pathname + (/^#!?\//.test(location.hash) ? location.hash : ""),
  host: location.hostname,
  busy: document.readyState !== "complete" || !!document.querySelector('[aria-busy="true"]'),
  lines: few,
  failed: [...failed].slice(0, 12),
  missing,
  changed,
});
