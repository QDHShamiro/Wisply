"use strict";
const german = (navigator.language || "en").startsWith("de");
const L = (de, en) => (german ? de : en);
document.documentElement.lang = german ? "de" : "en";
const $ = id => document.getElementById(id);
const S = { p: null, stamp: "", dur: 0, cat: { plugins: [], motions: [], loops: [], blends: [], sounds: [], ais: [] },
  t: 0, sel: [], hits: [], zoom: 80, panel: "chat", open: new Set(), part: "base", curve: null, sound: null, items: [] };
const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const round = (v, n = 3) => Number(v.toFixed(n));

function el(tag, props = {}, ...kids) {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(props)) {
    if (k === "class") e.className = v;
    else if (k === "style") Object.assign(e.style, v);
    else if (k.startsWith("on")) e.addEventListener(k.slice(2), v);
    else if (k in e) e[k] = v;
    else e.setAttribute(k, v);
  }
  e.append(...kids.filter(k => k !== null && k !== undefined && k !== false));
  return e;
}

function svg(tag, props = {}) {
  const e = document.createElementNS("http://www.w3.org/2000/svg", tag);
  for (const [k, v] of Object.entries(props)) e.setAttribute(k, v);
  return e;
}

const ICONS = {
  chat: "M4 5h16v11H9l-5 4zM8.5 9.5h7M8.5 12.5h4", media: "M4 5h16v14H4zM10 9v6l5-3z", text: "M5 7V5h14v2M12 5v14M9.5 19h5", forms: "M4 4h9v9H4zM15.5 10.2a5 5 0 1 1-5.3 5.3",
  sounds: "M9 18V6l10-2v11.5M9 18a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0zM19 15.5a2.5 2.5 0 1 1-5 0a2.5 2.5 0 0 1 5 0z", voice: "M12 3a3 3 0 0 0-3 3v5a3 3 0 0 0 6 0V6a3 3 0 0 0-3-3zM6 11a6 6 0 0 0 12 0M12 17v4",
  ai: "M4 5h16v14H4zM4 16l4.5-4.5 4 4L15 13l5 4.5M15 8.5v.1", effects: "M12 3l2 6.5 6.5 2.5-6.5 2.5L12 21l-2-6.5L3.5 12 10 9.5z", cuts: "M4 6l7 6-7 6zM20 6l-7 6 7 6z",
  undo: "M8.5 5L4 9.5L8.5 14M4 9.5h10a5 5 0 0 1 0 10h-3", redo: "M15.5 5L20 9.5L15.5 14M20 9.5H10a5 5 0 0 0 0 10h3", play: "M8 5.5v13l10.5-6.5z", pause: "M7.5 6h3v12h-3zM13.5 6h3v12h-3z",
  back: "M6 6v12M18 6l-8.5 6L18 18z", next: "M18 6v12M6 6l8.5 6L6 18z", full: "M4 9V4h5M15 4h5v5M20 15v5h-5M9 20H4v-5", out: "M12 15V4M7.5 8.5L12 4l4.5 4.5M5 15v5h14v-5",
  split: "M12 3v18M8 7H4v10h4M16 7h4v10h-4", trash: "M5 7h14M10 4h4M7 7l1 13h8l1-13M10.5 11v5M13.5 11v5", copy: "M9 9h11v11H9zM5 15H4V4h11v1", up: "M12 4l8 4.5-8 4.5-8-4.5zM4 15.5l8 4.5 8-4.5M12 13v0", down: "M12 20l8-4.5-8-4.5-8 4.5zM4 8.5L12 4l8 4.5",
  marker: "M7 21V4h11l-3 4 3 4H7", less: "M6 12h12", plus: "M12 5.5v13M5.5 12h13", fit: "M3 6v12M21 6v12M7 12h10M9.5 9.5L7 12l2.5 2.5M14.5 9.5L17 12l-2.5 2.5", close: "M6.5 6.5l11 11M17.5 6.5l-11 11",
  eye: "M2.5 12C5 7.5 8.3 5.5 12 5.5s7 2 9.5 6.5c-2.5 4.5-5.8 6.5-9.5 6.500S5 16.5 2.5 12zM12 9a3 3 0 1 0 0 6a3 3 0 0 0 0-6z", hidden: "M4 4l16 16M9 6a10 10 0 0 1 3-.5c3.7 0 7 2 9.5 6.500a15 15 0 0 1-3 3.800M6 7.500A15 15 0 0 0 2.5 12c2.5 4.5 5.8 6.5 9.5 6.500a9 9 0 0 0 4-.9",
  send: "M12 19V5.5M6 11.5l6-6 6 6", halt: "M8 8h8v8H8z", folder: "M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z", file: "M6 3h8l4 4v14H6zM14 3v4h4",
};
function ico(name) {
  const s = svg("svg", { class: "i", viewBox: "0 0 24 24", "aria-hidden": "true" });
  s.append(svg("path", { d: ICONS[name] }));
  return s;
}
const iconButton = (name, title, run, more = {}) => el("button", { class: "ib", title, "aria-label": title.replace(/ \(.*\)$/, ""), onclick: run, ...more }, ico(name));
function dress(id, name, title) {
  $(id).replaceChildren(ico(name));
  $(id).title = title;
  $(id).setAttribute("aria-label", title.replace(/ \(.*\)$/, ""));
}

let toastTimer = 0;
function say(text) {
  $("toast").textContent = text;
  $("toast").classList.add("on");
  clearTimeout(toastTimer);
  toastTimer = setTimeout(() => $("toast").classList.remove("on"), 6000);
}

async function ask(path, body) {
  const r = await fetch(path, body === undefined ? {} : { method: "POST", body: JSON.stringify(body) });
  if (!r.ok) throw new Error(await r.text());
  return r.json();
}

let chain = Promise.resolve();
function tool(name, args = {}) {
  const run = chain.then(async () => {
    try {
      const out = await ask("tool", { name, args });
      await load();
      return out;
    } catch (e) {
      say(e.message);
      draw();
      return null;
    }
  });
  chain = run;
  return run;
}
const edit = ops => tool("apply", { ops });

async function load() {
  const v = await ask("project");
  if (v.stamp === S.stamp) return;
  Object.assign(S, { p: v.project, stamp: v.stamp, dur: v.duration, name: v.name });
  S.items = flatten();
  S.sel = S.sel.filter(id => item(id));
  S.t = clamp(S.t, 0, Math.max(0, S.dur));
  if (S.sound) restart();
  draw();
}

async function watch() {
  for (;;) {
    try {
      const v = await ask("changed?since=" + S.stamp);
      if (v.stamp !== S.stamp) await load();
    } catch {
      await new Promise(r => setTimeout(r, 2000));
    }
  }
}

const isPic = s => /\.(png|jpe?g|webp|gif|svg|bmp|tiff?)$/i.test(s || "");
const isSound = s => /\.(mp3|wav|m4a|flac|ogg|opus|aac)$/i.test(s || "");

function kindOf(c, k) {
  if (c.scene && c.scene.length) return "scene";
  if (c.adjust) return "adjust";
  if (c.text) return "text";
  if (c.color) return "color";
  if (c.shape) return "shape";
  return k.kind === "audio" ? "audio" : "media";
}

const speedOf = c => (typeof c.speed === "number" ? c.speed : 1) || 1;

function flatten() {
  const out = [];
  const walk = (tracks, base, rate, from, to, parent, depth) => {
    tracks.forEach((k, ti) => {
      for (const c of k.clips) {
        const a = base + c.start / rate, b = a + c.duration / rate, kind = kindOf(c, k);
        const it = { c, id: c.id, k, ti, tracks, kind, base, rate, parent, depth, a: Math.max(a, from), b: Math.min(b, to), real: a };
        if (it.b - it.a < 1e-4) continue;
        out.push(it);
        if (kind === "scene" && (depth === 0 || S.open.has(c.id))) {
          const r = rate * speedOf(c);
          walk(c.scene, a - (c.in || 0) / r, r, it.a, it.b, it, depth + 1);
        }
      }
    });
  };
  walk(S.p.tracks, 0, 1, 0, Infinity, null, 0);
  return out;
}

const item = id => S.items.find(i => i.id === id);
const one = () => (S.sel.length ? item(S.sel[S.sel.length - 1]) : null);
const mates = it => (S.sel.length > 1 && S.sel.includes(it.id) ? S.sel.map(item).filter(i => i && i.kind === it.kind) : [it]);
const local = it => (S.t - it.base) * it.rate - it.c.start;
const frameLen = () => 1 / S.p.settings.fps;

function label(it) {
  const c = it.c, n = c.id.match(/(\d+)$/);
  if (/-bg$/.test(c.id)) return L("Hintergrund", "Background");
  if (it.kind === "scene" && (!c.name || c.name === c.id)) {
    const inner = c.scene.flatMap(k => k.clips).find(x => x.text || x.shape || x.src);
    if (it.depth && inner) return label({ c: inner, kind: "", depth: it.depth });
    return (it.depth ? L("Gruppe", "Group") : L("Szene", "Scene")) + (n ? " " + n[1] : "");
  }
  if (c.name) return c.name;
  if (c.text) return c.text.content.replace(/\s+/g, " ").slice(0, 60);
  if (c.shape) return shapeName(c.shape.kind || "rect");
  if (c.src) return c.src.split("/").pop().replace(/-[0-9a-f]{6,}(?=\.)/, "");
  return { scene: L("Szene", "Scene"), adjust: L("Anpassung", "Adjustment"), color: L("Fläche", "Colour") }[it.kind] || c.id;
}

function bezier([x1, y1, x2, y2], x) {
  const at = (a, b, s) => 3 * (1 - s) * (1 - s) * s * a + 3 * (1 - s) * s * s * b + s * s * s;
  let lo = 0, hi = 1;
  for (let i = 0; i < 40; i++) {
    const m = (lo + hi) / 2;
    if (at(x1, x2, m) < x) lo = m; else hi = m;
  }
  return at(y1, y2, (lo + hi) / 2);
}

function bounce(x) {
  const n = 7.5625, d = 2.75;
  if (x < 1 / d) return n * x * x;
  if (x < 2 / d) return n * (x -= 1.5 / d) * x + 0.75;
  if (x < 2.5 / d) return n * (x -= 2.25 / d) * x + 0.9375;
  return n * (x -= 2.625 / d) * x + 0.984375;
}

const points = e => (/^bezier/.test(e || "") ? e.match(/-?[\d.]+(?:e-?\d+)?/g).map(Number) : null);

function ease(name, x) {
  const p = points(name);
  if (p) return bezier(p, x);
  switch (name) {
    case "in": return x ** 3;
    case "out": return 1 - (1 - x) ** 3;
    case "in_out": return x < 0.5 ? 4 * x ** 3 : 1 - (-2 * x + 2) ** 3 / 2;
    case "hold": return 0;
    case "back": return 1 + 2.70158 * (x - 1) ** 3 + 1.70158 * (x - 1) ** 2;
    case "expo": return x <= 0 ? 0 : x >= 1 ? 1 : x < 0.5 ? 2 ** (20 * x - 10) / 2 : (2 - 2 ** (-20 * x + 10)) / 2;
    case "bounce": return bounce(x);
    case "elastic": return x <= 0 || x >= 1 ? x : 2 ** (-10 * x) * Math.sin((x * 10 - 0.75) * 2 * Math.PI / 3) + 1;
    case "sine": return -(Math.cos(Math.PI * x) - 1) / 2;
    case "circ": return Math.sqrt(1 - (x - 1) ** 2);
    case "easy_ease": return bezier([1 / 3, 0, 2 / 3, 1], x);
    default: return x;
  }
}

function at(v, t) {
  if (!Array.isArray(v)) return v;
  if (!v.length) return 0;
  if (t <= v[0].t) return v[0].v;
  for (let i = 1; i < v.length; i++) {
    const a = v[i - 1], b = v[i];
    if (t < b.t) return a.v + (b.v - a.v) * ease(a.ease, (t - a.t) / (b.t - a.t || 1));
  }
  return v[v.length - 1].v;
}

const get = (o, path) => path.split(".").reduce((v, k) => (v === null || v === undefined ? undefined : v[k]), o);
const near = (a, b) => Math.abs(a - b) <= frameLen() * 0.55;

const ANIMATED = ["speed", "volume", ...["x", "y", "scale", "rotation", "opacity", "anchor_x", "anchor_y", "shake", "rotation_x", "rotation_y", "z", "thickness"].map(k => "transform." + k),
  ...["width", "height", "radius", "stroke_width", "trim_start", "trim_end", "trim_offset"].map(k => "shape." + k)];

function keyed(c) {
  const out = ANIMATED.map(path => [path, get(c, path)]);
  (c.effects || []).forEach((e, i) => Object.entries(e.params || {}).forEach(([k, v]) => out.push([`effects.${i}.params.${k}`, v])));
  return out.filter(([, v]) => Array.isArray(v) && v.length);
}

function clock(t) {
  const s = Math.max(0, t), m = Math.floor(s / 60);
  return `${m}:${(s - m * 60).toFixed(2).padStart(5, "0")}`.replace(".", L(",", "."));
}

function select(ids, keep) {
  const list = [].concat(ids);
  S.sel = keep ? [...S.sel.filter(i => !list.includes(i)), ...list.filter(i => !S.sel.includes(i))] : list;
  S.curve = null;
  draw(false);
}

function draw(picture = true) {
  if (!S.p) return;
  drawHead();
  drawTime();
  drawInspector();
  drawMarks();
  if (picture && !S.sound) frame();
}

function seek(t, still) {
  S.t = clamp(t, 0, Math.max(0, S.dur));
  if (S.sound) restart();
  else if (!still) frame();
  moveHead();
  drawInspectorSoon();
}
