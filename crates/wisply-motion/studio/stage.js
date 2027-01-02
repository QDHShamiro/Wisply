const wanted = { main: null, strip: null, busy: false };

function frame(tries) {
  wanted.main = { t: S.t, tries };
  pump();
}

async function pump() {
  if (wanted.busy) return;
  const job = wanted.main || (S.sound ? null : wanted.strip);
  if (!job) return;
  if (job === wanted.main) wanted.main = null; else wanted.strip = null;
  wanted.busy = true;
  try {
    let url = `frame?size=960&t=${job.t.toFixed(4)}`;
    if (!job.done) url += "&hits=1";
    if (job.tries) url += "&try=" + encodeURIComponent(JSON.stringify(job.tries));
    const r = await fetch(url);
    if (r.ok) {
      const pic = await createImageBitmap(await r.blob());
      if (job.done) job.done(pic);
      else {
        show(pic);
        S.hits = JSON.parse(r.headers.get("X-Hits") || "[]");
        if (!job.tries) drawMarks();
      }
      pic.close();
    } else if (r.status !== 409 && !job.done) say(await r.text());
  } catch (e) {
    if (!job.done) say(e.message);
  }
  wanted.busy = false;
  if (!wanted.main && !wanted.strip && !S.sound) nextStrip();
  pump();
}

function show(pic) {
  const c = $("picture");
  if (c.width !== pic.width || c.height !== pic.height) Object.assign(c, { width: pic.width, height: pic.height });
  c.getContext("2d").drawImage(pic, 0, 0);
}

function fitStage() {
  if (!S.p) return;
  const { width: w, height: h } = S.p.settings, r = $("room").getBoundingClientRect();
  const k = Math.min(r.width / w, r.height / h);
  Object.assign($("stage").style, { width: w * k + "px", height: h * k + "px", left: (r.width - w * k) / 2 + "px", top: (r.height - h * k) / 2 + "px" });
}

function play() {
  if (S.sound) return pause();
  if (!S.dur) return;
  if (S.t >= S.dur - frameLen()) S.t = 0;
  start();
}

function start() {
  const from = S.t, audio = new Audio(`sound?from=${from.toFixed(4)}&v=${S.stamp}`);
  const me = S.sound = { audio, from, ready: [], open: 0, next: from, step: STEP, began: performance.now(), heard: false };
  audio.onended = () => { if (S.sound === me) { S.t = S.dur; pause(); } };
  const tick = () => {
    if (S.sound !== me) return;
    S.t = Math.min(from + audio.currentTime, S.dur);
    moveHead(true);
    roll(me);
    if (!me.heard && (me.ready.length >= HEAD_START || performance.now() - me.began > 1200)) {
      me.heard = true;
      audio.play().catch(e => { if (S.sound === me) { pause(); say(e.message); } });
    }
    requestAnimationFrame(tick);
  };
  tick();
  drawHead();
}

const STEP = 1 / 30, SLOWEST = 1 / 10, AHEAD = 20, HEAD_START = 8;

function roll(me) {
  let pic = null;
  while (me.ready.length && me.ready[0].t <= S.t + 0.008) {
    if (pic) pic.close();
    pic = me.ready.shift().pic;
  }
  if (pic) { show(pic); pic.close(); }
  const spare = me.next - S.t;
  if (me.heard && spare < 0.12) me.step = Math.min(me.step * 1.25, SLOWEST);
  else if (me.ready.length > AHEAD / 2) me.step = Math.max(me.step * 0.97, STEP);
  if (spare < 0) me.next = S.t + 0.12;
  while (me.open < 3 && me.open + me.ready.length < AHEAD && me.next < S.dur) {
    fetchAhead(me, me.next);
    me.next += me.step;
  }
}

async function fetchAhead(me, t) {
  me.open++;
  try {
    const r = await fetch(`frame?size=960&play=1&t=${t.toFixed(4)}`);
    const pic = r.ok && await createImageBitmap(await r.blob());
    if (pic && S.sound === me) {
      me.ready.push({ t, pic });
      me.ready.sort((a, b) => a.t - b.t);
    } else if (pic) pic.close();
  } catch { }
  me.open--;
}

function hush() {
  for (const { pic } of S.sound.ready) pic.close();
  S.sound.ready = [];
  const a = S.sound.audio;
  S.sound = null;
  a.onended = null;
  a.pause();
  a.removeAttribute("src");
  a.load();
}

function restart() {
  hush();
  start();
}

function pause() {
  if (!S.sound) return;
  hush();
  drawHead();
  frame();
  drawInspector();
}

function quadOf(id) {
  const hit = S.hits.findLast(h => h[0] === id);
  const { width: w, height: h } = S.p.settings;
  return hit && [0, 2, 4, 6].map(i => [hit[1][i] * w, hit[1][i + 1] * h]);
}

const dist = (a, b) => Math.hypot(a[0] - b[0], a[1] - b[1]);
const middle = q => [0, 1].map(i => (q[0][i] + q[1][i] + q[2][i] + q[3][i]) / 4);

function holds(q, [x, y]) {
  let plus = 0, minus = 0;
  for (let i = 0; i < 4; i++) {
    const a = q[i], b = q[(i + 1) % 4], s = (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);
    if (s > 0) plus++; else if (s < 0) minus++;
  }
  return !plus || !minus;
}

function spot(e) {
  const r = $("stage").getBoundingClientRect();
  return [(e.clientX - r.left) / r.width * S.p.settings.width, (e.clientY - r.top) / r.height * S.p.settings.height];
}

function covers(q) {
  const { width: w, height: h } = S.p.settings;
  return [[1, 1], [w - 1, 1], [w - 1, h - 1], [1, h - 1]].every(p => holds(q, p));
}

function drawMarks(shift = q => q, guides = []) {
  const m = $("marks"), { width: w, height: h } = S.p.settings;
  m.setAttribute("viewBox", `0 0 ${w} ${h}`);
  m.replaceChildren();
  for (const [x1, y1, x2, y2] of guides) m.append(svg("line", { class: "guide", x1, y1, x2, y2 }));
  if (S.sound) return;
  const px = w / ($("stage").clientWidth || w);
  for (const id of S.sel) {
    let q = quadOf(id);
    if (!q) continue;
    q = shift(q);
    m.append(svg("polygon", { class: "box", points: q.join(" "), "data-id": id }));
    if (S.sel.length > 1) continue;
    for (const [x, y] of q) m.append(svg("rect", { class: "knob", "data-act": "size", x: x - 5 * px, y: y - 5 * px, width: 10 * px, height: 10 * px, "stroke-width": px }));
    const top = [0, 1].map(i => (q[0][i] + q[1][i]) / 2), mid = middle(q), d = dist(top, mid) || 1;
    const k = [0, 1].map(i => top[i] + (top[i] - mid[i]) / d * 22 * px);
    m.append(svg("circle", { class: "knob turn", "data-act": "turn", cx: k[0], cy: k[1], r: 5.5 * px, "stroke-width": px }));
  }
}

function valueOps(it, path, v) {
  const old = get(it.c, path), t = round(local(it), 4);
  if (!Array.isArray(old)) return [{ op: "set", clip: it.id, path, value: v }];
  const here = old.find(k => near(k.t, t)), before = old.findLast(k => k.t <= t);
  return [{ op: "keyframe", clip: it.id, path, t: here ? here.t : t, v, ease: (here || before || {}).ease || "easy_ease" }];
}

function drag(e, move, done) {
  const target = e.currentTarget, x = e.clientX, y = e.clientY;
  let moved = false;
  target.setPointerCapture(e.pointerId);
  const go = ev => {
    if (!moved && Math.hypot(ev.clientX - x, ev.clientY - y) < 3) return;
    moved = true;
    move(ev, ev.clientX - x, ev.clientY - y);
  };
  const stop = ev => {
    target.removeEventListener("pointermove", go);
    target.removeEventListener("pointerup", stop);
    target.removeEventListener("pointercancel", stop);
    done(moved && ev.type === "pointerup", ev);
  };
  target.addEventListener("pointermove", go);
  target.addEventListener("pointerup", stop);
  target.addEventListener("pointercancel", stop);
}

const alive = id => { const i = item(id); return i && S.t >= i.a - 1e-3 && S.t < i.b + 1e-3; };

function stageDown(e) {
  if (e.button || !S.p) return;
  if (S.sound) pause();
  document.activeElement.blur();
  const p = spot(e), act = e.target.dataset && e.target.dataset.act;
  if (!act) {
    const under = S.hits.filter((h, i) => holds(quadOf(h[0]), p) && S.hits.findLastIndex(x => x[0] === h[0]) === i && alive(h[0]));
    const id = under.length ? under[e.altKey ? Math.max(0, under.length - 2) : under.length - 1][0] : null;
    const kept = e.target.dataset && e.target.dataset.id;
    if (!(kept && !e.altKey && !e.shiftKey && (S.sel.length > 1 || id === kept || covers(quadOf(id || kept))))) select(id ? [id] : [], e.shiftKey);
  }
  const it = one(), q = it && quadOf(it.id);
  if (!q || (!act && !S.sel.some(id => quadOf(id) && !covers(quadOf(id)))  && !(e.target.dataset && e.target.dataset.id))) return;
  const list = S.sel.map(item).filter(i => i && quadOf(i.id));
  const mid = middle(q), { width: w, height: h } = S.p.settings;
  const grown = i => (i.parent && quadOf(i.parent.id) ? dist(quadOf(i.parent.id)[0], quadOf(i.parent.id)[1]) / w : 1) || 1;
  const val = (i, path, def) => at(get(i.c, path) ?? def, local(i));
  let ops = null;
  drag(e, ev => {
    const n = spot(ev);
    let shift, guides = [];
    if (act === "size") {
      const k = dist(n, mid) / (dist(p, mid) || 1);
      ops = valueOps(it, "transform.scale", round(Math.max(0.01, val(it, "transform.scale", 1) * k), 4));
      shift = c => [mid[0] + (c[0] - mid[0]) * k, mid[1] + (c[1] - mid[1]) * k];
    } else if (act === "turn") {
      const angle = o => Math.atan2(o[1] - mid[1], o[0] - mid[0]);
      const was = val(it, "transform.rotation", 0);
      let deg = was + (angle(n) - angle(p)) * 180 / Math.PI;
      if (ev.shiftKey) deg = Math.round(deg / 15) * 15;
      const r = (deg - was) * Math.PI / 180, cs = Math.cos(r), sn = Math.sin(r);
      ops = valueOps(it, "transform.rotation", round(deg, 2));
      shift = ([x, y]) => [mid[0] + (x - mid[0]) * cs - (y - mid[1]) * sn, mid[1] + (x - mid[0]) * sn + (y - mid[1]) * cs];
    } else {
      const d = [n[0] - p[0], n[1] - p[1]];
      if (ev.shiftKey) d[Math.abs(d[0]) < Math.abs(d[1]) ? 0 : 1] = 0;
      if (Math.abs(mid[0] + d[0] - w / 2) < w * 0.006) { d[0] = w / 2 - mid[0]; guides.push([w / 2, 0, w / 2, h]); }
      if (Math.abs(mid[1] + d[1] - h / 2) < w * 0.006) { d[1] = h / 2 - mid[1]; guides.push([0, h / 2, w, h / 2]); }
      ops = list.flatMap(i => [0, 1].filter(a => d[a]).flatMap(a => valueOps(i, "transform." + "xy"[a], round(val(i, "transform." + "xy"[a], 0) + d[a] / grown(i), 1))));
      shift = ([x, y]) => [x + d[0], y + d[1]];
    }
    const ids = S.sel;
    drawMarks(c => c.map(shift), guides);
    S.sel = ids;
    frame(ops);
  }, good => {
    if (good && ops && ops.length) edit(ops);
    else { drawMarks(); if (ops) frame(); }
  });
}

$("stage").addEventListener("pointerdown", stageDown);
$("stage").addEventListener("dblclick", () => { const t = document.querySelector("#right textarea"); if (t) { t.focus(); t.select(); } });
new ResizeObserver(() => requestAnimationFrame(() => { fitStage(); if (S.p) drawMarks(); })).observe($("room"));
