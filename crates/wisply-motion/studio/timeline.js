const SIDE = 100, CELL = 55;
const ROWS = [["text", L("Text", "Text")], ["form", L("Formen", "Shapes")], ["pic", L("Bild", "Picture")], ["sound", L("Töne", "Sounds")], ["music", L("Musik", "Music")]];
const SIGNS = { text: "text", form: "forms", pic: "media", sound: "voice", music: "sounds" };
const filmed = c => (c.scene || []).some(k => k.clips.some(x => x.src && !isSound(x.src) || filmed(x)));
const rowOf = it => it.kind === "text" ? "text" : it.kind === "audio" ? (it.b - it.a > 8 ? "music" : "sound")
  : it.kind === "shape" || it.kind === "color" || (it.kind === "scene" && it.depth && !filmed(it.c)) ? "form" : "pic";
const xOf = t => SIDE + t * S.zoom;
let lanes = [];

function stacked(list) {
  const groups = new Map();
  for (const i of list) {
    const key = i.parent && i.kind !== "audio" && /\d$/.test(i.id) ? i.parent.id + "/" + i.id.replace(/\d+$/, "") : i.id;
    groups.set(key, [...(groups.get(key) || []), i]);
  }
  return [...groups].flatMap(([key, g]) => {
    g.sort((a, b) => a.a - b.a);
    if (g.length < 3 || S.open.has(key) || g.some((i, n) => n && i.a >= g[n - 1].b)) return g;
    return [{ ...g[0], a: g[0].a, b: Math.max(...g.map(i => i.b)), many: g.map(i => i.id), key }];
  });
}

const title = it => {
  if (!it.many) return label(it);
  const names = [...new Set(it.many.map(i => label(item(i))))];
  return names.length > 1 ? names.slice(0, 6).join(", ") + (names.length > 6 ? " …" : "") : `${it.many.length} × ${names[0]}`;
};

function layLanes() {
  lanes = [];
  for (const [row, name] of ROWS) {
    const list = stacked(S.items.filter(i => rowOf(i) === row)).sort((a, b) => a.a - b.a || a.depth - b.depth), rows = [];
    for (const it of list) {
      let r = rows.find(r => r.end <= it.a + 1e-3);
      if (!r) rows.push(r = { items: [], end: 0 });
      r.items.push(it);
      r.end = it.b;
    }
    if (!rows.length) rows.push({ items: [], end: 0 });
    rows.forEach((r, i) => lanes.push({ name: i ? "" : name, row, big: row === "pic" && !i, items: r.items }));
  }
}

function drawTime() {
  layLanes();
  const room = $("scroll").clientWidth;
  $("lanes").style.width = Math.max(room, xOf(S.dur) + room * 0.3) + "px";
  $("rows").replaceChildren(...lanes.map(l => {
    l.el = el("div", { class: l.big ? "row big" : "row", "data-row": l.row }, el("label", {}, l.name && ico(SIGNS[l.row]), l.name));
    l.shown = new Map();
    return l.el;
  }));
  drawSeen();
  moveHead();
}

function seen() {
  const s = $("scroll");
  return [(s.scrollLeft - 300) / S.zoom, (s.scrollLeft + s.clientWidth + 300) / S.zoom];
}

function drawSeen() {
  const [from, to] = seen();
  drawRuler(from, to);
  for (const l of lanes) {
    for (const [it, e] of l.shown) if (it.b < from || it.a > to) { e.remove(); l.shown.delete(it); }
    for (const it of l.items) {
      if (it.b < from || it.a > to) continue;
      let e = l.shown.get(it);
      if (!e) { e = clipBox(it, l.row); l.shown.set(it, e); l.el.append(e); }
      paint(it, e, from, to);
    }
  }
  nextStrip();
}

function drawRuler(from, to) {
  const steps = [0.1, 0.2, 0.5, 1, 2, 5, 10, 30, 60, 120, 300], step = steps.find(s => s * S.zoom >= 70) || 600, out = [];
  for (let t = Math.max(0, Math.floor(from / step) * step); t < to; t += step) {
    const m = Math.floor(t / 60 + 1e-9), s = t - m * 60;
    out.push(el("span", { style: { left: xOf(t) + "px" } }, `${m}:${step < 1 ? s.toFixed(1).padStart(4, "0").replace(".", L(",", ".")) : String(Math.round(s)).padStart(2, "0")}`));
  }
  const marks = (S.p.markers || []).filter(m => m.t >= from && m.t <= to).slice(0, 400);
  $("ruler").replaceChildren(...out, ...marks.map(m => el("i", { title: m.label || "", style: { left: xOf(m.t) + "px" } })));
}

function clipBox(it, row) {
  const tr = it.c.transition, on = (it.many || [it.id]).some(i => S.sel.includes(i));
  const e = el("div", { class: `clip ${row}${on ? " on" : ""}${it.many ? " many" : ""}${it.k.hidden || (it.kind === "audio" && (it.c.muted || it.k.muted)) ? " off" : ""}`, title: it.many ? title(it) + L(" (Doppelklick: einzeln zeigen)", " (double-click: show each)") : label(it), "data-id": it.id,
    style: { left: xOf(it.a) + "px", width: Math.max(3, (it.b - it.a) * S.zoom - 1) + "px" } },
  !it.many && el("em"), tr && el("s", { title: nameOf(tr.plugin), style: { width: tr.duration / it.rate / 2 * S.zoom + "px" } }),
  el("span", {}, title(it)), !it.many && el("em"));
  if (on && !it.many) {
    const times = [...new Set(keyed(it.c).flatMap(([, v]) => v.map(k => round(k.t, 3))))];
    for (const t of times) e.append(el("u", { "data-t": t, title: clock(t), style: { left: (it.real + t / it.rate - it.a) * S.zoom + "px" } }));
  }
  e.addEventListener("pointerdown", ev => clipDown(ev, it, e));
  if (it.many) e.addEventListener("dblclick", () => { S.open.add(it.key); draw(false); });
  else if (it.kind === "scene" && it.depth) e.addEventListener("dblclick", () => { S.open.has(it.id) ? S.open.delete(it.id) : S.open.add(it.id); S.items = flatten(); draw(false); });
  return e;
}

const waves = new Map(), strips = new Map();

function wave(src) {
  if (!waves.has(src)) {
    waves.set(src, null);
    fetch("wave?src=" + encodeURIComponent(src)).then(r => r.ok ? r.arrayBuffer() : null)
      .then(b => { if (b) { waves.set(src, new Uint8Array(b)); drawSeen(); } }).catch(() => {});
  }
  return waves.get(src);
}

const tallOf = e => (e.parentNode.classList.contains("big") ? 50 : 30);

function surface(e, x, w) {
  const H = tallOf(e);
  let c = e.querySelector("canvas");
  if (!c) e.prepend(c = el("canvas"));
  const dpr = devicePixelRatio || 1;
  c.width = Math.max(1, Math.round(w * dpr));
  c.height = Math.round(H * dpr);
  Object.assign(c.style, { left: x + "px", width: w + "px", height: H + "px" });
  const g = c.getContext("2d");
  g.scale(dpr, dpr);
  return g;
}

function paint(it, e, from, to) {
  const a = Math.max(it.a, from), b = Math.min(it.b, to), w = (b - a) * S.zoom;
  if (w < 2) return;
  if (it.kind === "audio") {
    const data = wave(it.c.src);
    if (!data) return;
    const g = surface(e, (a - it.a) * S.zoom, w), sp = speedOf(it.c);
    const loud = t => data[Math.floor(((it.c.in || 0) + (t - it.real) * it.rate * sp) * 100)] || 0;
    g.fillStyle = rowOf(it) === "music" ? "#5fd39b" : "#5cc8dc";
    for (let x = 0; x < w; x += 3) {
      let p = 0;
      for (let i = 0; i < 3; i++) p = Math.max(p, loud(a + (x + i) / S.zoom));
      const h = Math.max(1, p / 255 * 24);
      g.fillRect(x, 15 - h / 2, 2, h);
    }
  } else if (rowOf(it) === "pic" && it.kind !== "adjust") {
    const H = tallOf(e), g = surface(e, (a - it.a) * S.zoom, w), first = Math.floor((a - it.a) * S.zoom / CELL);
    for (let i = first; i * CELL < (b - it.a) * S.zoom; i++) {
      const pic = strips.get(cell(it, i).key);
      if (pic && pic !== "none") g.drawImage(pic, 0, 50 - H, CELL * 2, H * 2, i * CELL - (a - it.a) * S.zoom, 0, CELL, H);
    }
  }
}

const prints = new WeakMap();
function print(c) {
  if (!prints.has(c)) {
    let h = 0;
    for (const ch of JSON.stringify({ ...c, start: 0 })) h = (h * 31 + ch.charCodeAt(0)) | 0;
    prints.set(c, h);
  }
  return prints.get(c);
}

function cell(it, i) {
  const t = Math.min(it.a + (i + 0.5) * CELL / S.zoom, it.b - 0.01);
  return { t, key: it.c.id + ":" + round(t - it.a, 2) + ":" + (it.kind === "scene" ? print(it.c) : it.c.src) };
}

let loading = false;
function nextStrip() {
  if (loading || S.sound || wanted.main || !S.p) return;
  const [from, to] = seen();
  for (const it of S.items) {
    if (rowOf(it) !== "pic" || it.kind === "adjust" || it.b < from || it.a > to) continue;
    const first = Math.max(0, Math.floor((from + 300 / S.zoom - it.a) * S.zoom / CELL));
    for (let i = first; i * CELL < (Math.min(it.b, to) - it.a) * S.zoom; i++) {
      const c = cell(it, i);
      if (strips.has(c.key)) continue;
      if (strips.size > 600) strips.delete(strips.keys().next().value);
      loading = true;
      const keep = pic => {
        if (pic) {
          const s = el("canvas", { width: CELL * 2, height: 100 }), k = Math.max(CELL * 2 / pic.width, 100 / pic.height);
          s.getContext("2d").drawImage(pic, CELL - pic.width * k / 2, 50 - pic.height * k / 2, pic.width * k, pic.height * k);
          strips.set(c.key, s);
        } else strips.set(c.key, "none");
        loading = false;
        requestAnimationFrame(drawSeen);
      };
      if (it.kind === "scene") {
        wanted.strip = { t: c.t, done: keep };
        pump();
        setTimeout(() => { if (wanted.strip && wanted.strip.done === keep) { wanted.strip = null; loading = false; } }, 8000);
      } else {
        const t = (it.c.in || 0) + (c.t - it.real) * it.rate * speedOf(it.c);
        fetch(`thumb?t=${t.toFixed(2)}&src=${encodeURIComponent(it.c.src)}`).then(r => r.ok ? r.blob() : null)
          .then(b => b ? createImageBitmap(b) : null).then(keep, () => keep(null));
      }
      return;
    }
  }
}

function moveHead(follow) {
  $("head").style.left = xOf(S.t) - 1 + "px";
  $("clock").replaceChildren(el("b", {}, clock(S.t)), el("span", { class: "mut" }, ` / ${clock(S.dur)}`));
  const s = $("scroll"), x = xOf(S.t);
  if (follow && (x > s.scrollLeft + s.clientWidth - 40 || x < s.scrollLeft + SIDE)) s.scrollLeft = x - SIDE - 60;
}

function snaps(skip) {
  const out = [0, S.t, S.dur];
  for (const i of S.items) if (!skip.includes(i.id)) out.push(i.a, i.b);
  for (const m of S.p.markers || []) out.push(m.t);
  return out;
}

function snap(list, t) {
  const best = list.reduce((b, s) => (Math.abs(s - t) < Math.abs(b - t) ? s : b), Infinity);
  return Math.abs(best - t) * S.zoom < 8 ? best : Math.round(t * S.p.settings.fps) / S.p.settings.fps;
}

function clipDown(e, it, box) {
  if (e.button) return;
  e.stopPropagation();
  document.activeElement.blur();
  const edge = e.target.tagName === "EM" ? (e.target === box.querySelector("em") ? "start" : "end") : "";
  if (e.target.tagName === "U") return keyDown(e, it);
  const was = S.sel.includes(it.id);
  if (!was || e.shiftKey || it.many) select(it.many || [it.id], e.shiftKey);
  const live = lanes.flatMap(l => [...l.shown]), boxes = new Map(live.map(([i, b]) => [i.id, b]));
  const list = edge ? [it] : S.sel.map(item).filter(Boolean), grip = snaps(list.map(i => i.id));
  const target = boxes.get(it.id);
  if (!target) return;
  let d = 0;
  drag({ currentTarget: target, clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId }, (ev, dx) => {
    d = dx / S.zoom;
    if (edge) {
      const t0 = edge === "start" ? it.a : it.b;
      d = clamp(snap(grip, t0 + d) - t0, edge === "start" ? -it.a : 2 * frameLen() - (it.b - it.a), edge === "start" ? it.b - it.a - 2 * frameLen() : Infinity);
      if (edge === "start") target.style.left = xOf(it.a + d) + "px";
      target.style.width = (it.b - it.a + (edge === "start" ? -d : d)) * S.zoom + "px";
      return;
    }
    const a = snap(grip, it.a + d) - it.a, b = snap(grip, it.b + d) - it.b;
    d = Math.max(Math.abs(a - d) <= Math.abs(b - d) ? a : b, -Math.min(...list.map(i => i.a)));
    for (const i of list) if (boxes.get(i.id)) boxes.get(i.id).style.left = xOf(i.a + d) + "px";
  }, moved => {
    if (!moved) { if (was && !it.many && !e.shiftKey && S.sel.length > 1) select([it.id]); return; }
    if (Math.abs(d) < 1e-5) return draw(false);
    if (edge) return edit([{ op: "trim", clip: it.id, [edge]: round(it.c.start + ((edge === "start" ? it.a : it.b) + d - it.real) * it.rate, 5) }]);
    const chosen = new Set(list.map(i => i.id)), inside = i => i.parent && (chosen.has(i.parent.id) || inside(i.parent));
    edit(list.filter(i => !inside(i)).map(i => ({ op: "move", clip: i.id, start: round(i.c.start + d * i.rate, 5) })));
  });
}

function keyDown(e, it) {
  const t = Number(e.target.dataset.t), mark = e.target, left = parseFloat(mark.style.left);
  let d = 0;
  drag({ currentTarget: mark, clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId }, (ev, dx) => {
    d = clamp(snap([S.t], it.real + t / it.rate + dx / S.zoom), it.a, it.b) - it.real - t / it.rate;
    mark.style.left = left + d * S.zoom + "px";
  }, moved => {
    if (!moved) return seek(it.real + t / it.rate);
    const ops = keyed(it.c).filter(([, v]) => v.some(k => near(k.t, t))).map(([path, v]) => ({
      op: "set", clip: it.id, path,
      value: v.map(k => (near(k.t, t) ? { ...k, t: round(t + d * it.rate, 4) } : k)).filter((k, i, all) => near(k.t, t + d * it.rate) ? all.findLastIndex(o => near(o.t, k.t)) === i : true).sort((a, b) => a.t - b.t),
    }));
    edit(ops);
  });
}

function zoomTo(z, x = $("scroll").clientWidth / 2) {
  const s = $("scroll"), t = (s.scrollLeft + x - SIDE) / S.zoom;
  S.zoom = clamp(z, 2, 1200);
  $("zoom").value = Math.log(S.zoom);
  drawTime();
  s.scrollLeft = t * S.zoom + SIDE - x;
}

function fitTime() {
  zoomTo((($("scroll").clientWidth - SIDE) * 0.96) / (S.dur || 10));
  $("scroll").scrollLeft = 0;
  drawSeen();
}

function timeDown(e) {
  if (e.button || e.target.closest(".clip")) return;
  const at = ev => (ev.clientX - $("lanes").getBoundingClientRect().left - SIDE) / S.zoom;
  if (at(e) < 0) return;
  document.activeElement.blur();
  if (!e.target.closest("#ruler") && S.sel.length) select([]);
  seek(snap([], at(e)));
  drag({ currentTarget: $("lanes"), clientX: e.clientX, clientY: e.clientY, pointerId: e.pointerId }, ev => seek(snap([], at(ev))), () => {});
}

const act = {
  split() {
    const list = (S.sel.length ? S.sel.map(item) : S.items.filter(i => !i.depth)).filter(i => i && S.t > i.a + 0.01 && S.t < i.b - 0.01);
    if (!list.length) return say(L("Hier ist nichts zum Teilen.", "There is nothing to split here."));
    edit(list.map(i => ({ op: "split", clip: i.id, at: round((S.t - i.base) * i.rate, 5) })));
  },
  remove(ripple) {
    const list = S.sel.map(item).filter(Boolean), chosen = new Set(S.sel);
    const inside = i => i.parent && (chosen.has(i.parent.id) || inside(i.parent));
    if (list.length) edit(list.filter(i => !inside(i)).map(i => ({ op: "delete", clip: i.id, ripple: !!ripple })));
  },
  async copy(at) {
    const it = one();
    if (!it) return;
    const clip = structuredClone(it.c);
    delete clip.id;
    delete clip.transition;
    if (it.parent && it.parent.depth === 0) {
      const start = at === undefined ? it.c.start : Math.max(0, (at - it.base) * it.rate);
      const out = await edit([{ op: "add_clip", track: `${it.parent.id}/${it.k.id}`, clip: { ...clip, start } }]);
      if (out && out.created) select([out.created.at(-1)]);
    } else put(it.kind === "audio" ? "audio" : "video", { ...clip, duration: it.b - it.a }, at === undefined ? it.b : at);
  },
  layer(up) {
    const it = one();
    if (!it || it.kind === "audio") return;
    const free = k => k.clips.every(c => c === it.c || c.start >= it.c.start + it.c.duration - 1e-6 || c.start + c.duration <= it.c.start + 1e-6);
    const list = it.tracks.map((k, i) => [k, i]).filter(([k, i]) => k.kind === "video" && (up ? i > it.ti : i < it.ti) && free(k));
    const next = up ? list[0] : list.at(-1);
    if (next) return edit([{ op: "move", clip: it.id, start: it.c.start, track: next[0].id }]);
    if (it.depth) return say(L("Weiter geht es hier nicht.", "It cannot go further here."));
    const id = freshTrack("v");
    edit([{ op: "add_track", kind: "video", id, index: up ? S.p.tracks.length : 0 }, { op: "move", clip: it.id, start: it.c.start, track: id }]);
  },
  marker() {
    const m = (S.p.markers || []).find(m => near(m.t, S.t));
    edit([m ? { op: "remove_marker", t: m.t } : { op: "add_marker", t: round(S.t, 4) }]);
  },
};

function freshTrack(letter) {
  for (let i = 1; ; i++) if (!S.p.tracks.some(k => k.id === letter + i)) return letter + i;
}

function room(kind, a, b) {
  const list = S.p.tracks.filter(k => k.kind === kind);
  const free = k => k.clips.every(c => c.start >= b - 1e-6 || c.start + c.duration <= a + 1e-6);
  if (kind === "audio") return (list.find(free) || {}).id;
  const top = list.findLastIndex(k => k.clips.some(c => c.start < b && c.start + c.duration > a));
  return (list.slice(top + 1).find(free) || {}).id;
}

async function put(kind, clip, t = S.t) {
  const start = round(t, 4), ops = [];
  let track = room(kind, start, start + clip.duration);
  if (!track) ops.push({ op: "add_track", kind, id: track = freshTrack(kind === "audio" ? "a" : "v") });
  const out = await edit([...ops, { op: "add_clip", track, clip: { ...clip, start } }]);
  if (out && out.created) {
    select([out.created.at(-1)]);
    if (S.t < start || S.t >= start + clip.duration) seek(start);
  }
}

$("tools").append(
  iconButton("split", L("Teilen (S)", "Split (S)"), act.split),
  iconButton("trash", L("Löschen (Entf)", "Delete (Del)"), () => act.remove()),
  iconButton("copy", L("Verdoppeln (Strg+D)", "Duplicate (Ctrl+D)"), () => act.copy()),
  el("span", { class: "sep" }),
  iconButton("up", L("Nach vorn", "Forward"), () => act.layer(true)),
  iconButton("down", L("Nach hinten", "Backward"), () => act.layer(false)),
  el("span", { class: "sep" }),
  iconButton("marker", L("Marke setzen (M)", "Set marker (M)"), act.marker),
  el("span", { class: "sep" }),
  iconButton("less", L("Kleiner (-)", "Smaller (-)"), () => zoomTo(S.zoom / 1.3)),
  el("input", { id: "zoom", type: "range", min: Math.log(2), max: Math.log(1200), step: 0.01, value: Math.log(80), "aria-label": "Zoom", oninput: e => zoomTo(Math.exp(e.target.value)) }),
  iconButton("plus", L("Größer (+)", "Bigger (+)"), () => zoomTo(S.zoom * 1.3)),
  iconButton("fit", L("Alles zeigen", "Show all"), fitTime));
$("lanes").addEventListener("pointerdown", timeDown);
$("scroll").addEventListener("scroll", () => requestAnimationFrame(() => S.p && drawSeen()), { passive: true });
$("scroll").addEventListener("wheel", e => {
  if (!e.ctrlKey && !e.altKey) return;
  e.preventDefault();
  zoomTo(S.zoom * Math.exp(-e.deltaY * 0.0015), e.clientX - $("scroll").getBoundingClientRect().left);
}, { passive: false });
$("split").addEventListener("pointerdown", e => {
  const h = $("time").clientHeight;
  drag(e, (ev, dx, dy) => document.documentElement.style.setProperty("--down", clamp(h - dy, 120, innerHeight - 300) + "px"), () => draw(false));
});
new ResizeObserver(() => requestAnimationFrame(() => S.p && drawTime())).observe($("scroll"));
