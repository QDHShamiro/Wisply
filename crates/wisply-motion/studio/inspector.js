const NAMES = {
  fade: ["Einblenden", "Fade"], pop: ["Aufpoppen", "Pop"], zoom_in: ["Größer werden", "Zoom in"], zoom_out: ["Kleiner werden", "Zoom out"],
  slide_left: ["Nach links", "Slide left"], slide_right: ["Nach rechts", "Slide right"], slide_up: ["Nach oben", "Slide up"], slide_down: ["Nach unten", "Slide down"],
  whip: ["Reißen", "Whip"], spin: ["Drehen", "Spin"], drop: ["Fallen", "Drop"], rise: ["Aufsteigen", "Rise"], blur: ["Unschärfe", "Blur"], swing: ["Schwingen", "Swing"],
  wipe_right: ["Aufdecken rechts", "Wipe right"], wipe_left: ["Aufdecken links", "Wipe left"], wipe_up: ["Aufdecken hoch", "Wipe up"], wipe_down: ["Aufdecken runter", "Wipe down"],
  flip: ["Umklappen", "Flip"], fold: ["Aufklappen", "Fold"], pulse: ["Pulsieren", "Pulse"], heartbeat: ["Herzschlag", "Heartbeat"], float: ["Schweben", "Float"],
  wiggle: ["Wackeln", "Wiggle"], shake: ["Zittern", "Shake"], flicker: ["Flackern", "Flicker"], turn: ["Um die Achse", "Turn"], hover: ["Schweben in 3D", "Hover"],
  typewriter: ["Schreibmaschine", "Typewriter"], words: ["Wort für Wort", "Word by word"], karaoke: ["Karaoke", "Karaoke"], highlight: ["Mitfärben", "Highlight"],
  blur_in: ["Scharf werden", "Blur in"], reveal: ["Hochschieben", "Reveal"], wave: ["Welle", "Wave"], glitch: ["Störung", "Glitch"], bounce: ["Hüpfen", "Bounce"],
  linear: ["Gleichmäßig", "Linear"], in: ["Langsam los", "Ease in"], out: ["Sanft landen", "Ease out"], in_out: ["Beides", "In and out"], hold: ["Halten", "Hold"], back: ["Überschwingen", "Back"],
  expo: ["Scharf", "Expo"], elastic: ["Gummi", "Elastic"], sine: ["Weich", "Sine"], circ: ["Lang landen", "Circ"], easy_ease: ["Weich an und aus", "Easy ease"],
  rect: ["Rechteck", "Box"], ellipse: ["Kreis", "Circle"], line: ["Linie", "Line"], star: ["Stern", "Star"], polygon: ["Vieleck", "Polygon"], pie: ["Tortenstück", "Pie"],
  normal: ["Normal", "Normal"], add: ["Addieren", "Add"], screen: ["Aufhellen weich", "Screen"], multiply: ["Abdunkeln weich", "Multiply"], overlay: ["Überlagern", "Overlay"],
  soft_light: ["Weiches Licht", "Soft light"], hard_light: ["Hartes Licht", "Hard light"], darken: ["Dunkler", "Darken"], lighten: ["Heller", "Lighten"], difference: ["Differenz", "Difference"],
  exclusion: ["Ausschluss", "Exclusion"], color_dodge: ["Farbig abwedeln", "Colour dodge"], color_burn: ["Farbig nachbelichten", "Colour burn"],
  contain: ["Ganz zeigen", "Show all"], cover: ["Ausfüllen", "Fill"], stretch: ["Strecken", "Stretch"], none: ["Originalgröße", "Original size"],
  left: ["Links", "Left"], center: ["Mitte", "Centre"], right: ["Rechts", "Right"],
};
const word = id => (NAMES[id] ? NAMES[id][german ? 0 : 1] : id.replace(/_/g, " "));
const shapeName = word;
const EASES = ["linear", "easy_ease", "in", "out", "in_out", "hold", "back", "bounce", "elastic", "expo", "sine", "circ"];
const TEXTS = ["typewriter", "words", "pop", "rise", "karaoke", "highlight", "blur_in", "reveal", "wave", "glitch", "bounce"];
const FONTS = ["Poppins Bold", "Poppins Regular", "Anton", "Archivo Black", "Bebas Neue"];

const num = s => { const v = Number(String(s).replace(",", ".").replace(/[^\d.eE+-]/g, "")); return s.trim && !s.trim() || !isFinite(v) ? null : v; };
const nice = (v, n = 2) => String(round(v, n)).replace(".", L(",", "."));

function field(name, ...kids) {
  return el("div", { class: "fld" }, typeof name === "string" ? el("label", { title: name }, name) : name, ...kids);
}

function number(name, h) {
  const k = h.k || 1, t = h.time(), v = h.read(), now = at(v ?? h.def ?? 0, t), list = Array.isArray(v) ? v : null;
  const fit = x => clamp(x, h.min ?? -Infinity, h.max ?? Infinity);
  const show = x => nice(x * k, h.n ?? 2) + (h.unit || "");
  const input = el("input", { value: show(now), "aria-label": name });
  const put = x => h.write(round(fit(x), 5), list);
  const save = () => {
    const x = num(input.value);
    if (x === null || input.value === show(now)) { input.value = show(now); return; }
    edit(put(x / k));
  };
  input.addEventListener("change", save);
  input.addEventListener("focus", () => { input.select(); if (list) openCurve(h, name); });
  input.addEventListener("keydown", e => {
    if (e.key === "Enter") input.blur();
    if (e.key === "Escape") { input.value = show(now); input.blur(); }
    if (e.key === "ArrowUp" || e.key === "ArrowDown") {
      e.preventDefault();
      const step = (h.step || 1) * (e.shiftKey ? 10 : 1) / k * (e.key === "ArrowUp" ? 1 : -1);
      input.value = show(fit((num(input.value) ?? 0) / k + step));
      frame(put(num(input.value) / k));
    }
  });
  const tag = el("label", { class: "drag", title: L("Ziehen zum Ändern", "Drag to change") }, name);
  tag.addEventListener("pointerdown", e => {
    let x = now;
    drag(e, (ev, dx) => {
      x = fit(now + dx * (h.step || 1) / k * (ev.shiftKey ? 5 : 1) * 0.5);
      input.value = show(x);
      frame(put(x));
    }, good => (good && x !== now ? edit(put(x)) : frame()));
  });
  let key = el("span", { class: "none" });
  if (h.keys) {
    const here = list && list.find(q => near(q.t, t));
    key = el("button", { class: "key" + (here ? " here" : list ? " some" : ""), title: here ? L("Punkt entfernen", "Remove keyframe") : L("Punkt setzen", "Add keyframe"),
      onclick: () => {
        const rest = list ? list.filter(q => q !== here) : [];
        const all = here ? rest : [...rest, { t: round(t, 4), v: round(now, 5), ease: "easy_ease" }].sort((a, b) => a.t - b.t);
        edit(h.replace(all.length ? all : here.v));
      } });
  }
  const [lo, hi] = h.slide || [h.min, h.max];
  if (lo === undefined || hi === undefined) return field(tag, input, key);
  const fill = e => e.style.setProperty("--v", clamp((e.value - lo) / (hi - lo || 1) * 100, 0, 100) + "%");
  const bar = el("input", { type: "range", min: lo, max: hi, step: (hi - lo) / 200, value: clamp(now, lo, hi), tabIndex: -1, "aria-label": name,
    oninput: e => { fill(e.target); input.value = show(Number(e.target.value)); frame(put(Number(e.target.value))); }, onchange: e => edit(put(Number(e.target.value))) });
  fill(bar);
  return field(tag, bar, input, key);
}

const clipNum = (it, name, path, o = {}) => number(name, {
  ...o, keys: !o.fixed, time: () => local(it), read: () => get(it.c, path),
  write: v => mates(it).flatMap(m => {
    const mine = /^transform\.[xy]$/.test(path) ? round((at(get(m.c, path) ?? 0, local(m)) || 0) + v - at(get(it.c, path) ?? 0, local(it)), 5) : v;
    return o.fixed ? [{ op: "set", clip: m.id, path, value: mine }] : valueOps(m, path, mine);
  }),
  replace: value => mates(it).map(m => ({ op: "set", clip: m.id, path, value })), id: path, span: it.c.duration, back: t => it.real + t / it.rate,
});

const set = (it, path, value) => edit(mates(it).map(m => ({ op: "set", clip: m.id, path, value })));

function choice(name, value, list, write, preview) {
  const s = el("select", { "aria-label": name, onchange: e => write(e.target.value) }, ...list.map(([v, n]) => el("option", { value: v, selected: v === value }, n)));
  if (preview) s.addEventListener("input", () => {});
  return field(name, s, el("span", { class: "none" }));
}

function color(name, value, write, off) {
  const plain = /^#[0-9a-f]{6}/i.test(value || "");
  const text = el("input", { value: value || L("keine", "none"), "aria-label": name, onchange: e => write(e.target.value.trim()) });
  const swatch = el("input", { type: "color", value: plain ? value.slice(0, 7) : "#ffffff", "aria-label": name, onchange: e => write(e.target.value + (plain ? value.slice(7) : "")) });
  return field(name, text, swatch, off && value ? el("button", { class: "x", onclick: () => write(null), title: L("Entfernen", "Remove") }, ico("close")) : el("span", { class: "none" }));
}

const check = (name, value, write) => field(name, el("input", { type: "checkbox", checked: value, "aria-label": name, onchange: e => write(e.target.checked) }));

function openCurve(h, name) {
  S.curve = { h, name };
  const old = $("curves");
  if (old) old.replaceWith(curveBox());
}

function curveBox() {
  const box = el("div", { id: "curves" });
  if (!S.curve) return box;
  const { h, name } = S.curve, v = h.read();
  if (!Array.isArray(v) || v.length < 2) return box;
  const W = 340, H = 120, pad = 14, t = h.time(), end = Math.max(h.span, v.at(-1).t) || 1;
  const all = Array.from({ length: 171 }, (_, i) => at(v, i / 170 * end)), lo = Math.min(...all, ...v.map(k => k.v)), hi = Math.max(...all, ...v.map(k => k.v)), high = hi - lo || 1;
  const X = s => s / end * W, Y = y => H - pad - (y - lo) / high * (H - 2 * pad);
  const pic = svg("svg", { id: "curve", viewBox: `0 0 ${W} ${H}`, preserveAspectRatio: "none" });
  pic.append(svg("path", { d: "M" + all.map((y, i) => `${X(i / 170 * end).toFixed(1)},${Y(y).toFixed(1)}`).join("L") }));
  pic.append(svg("line", { x1: X(t), x2: X(t), y1: 0, y2: H, style: "stroke:var(--accent)" }));
  let i = v.findLastIndex(k => k.t <= t + frameLen() * 0.55);
  i = clamp(i, 0, v.length - 2);
  const a = v[i], b = v[i + 1], wide = b.t - a.t, tall = b.v - a.v;
  const write = e => edit(h.replace(v.map((k, n) => (n === i ? { ...k, ease: e } : k))));
  const named = { easy_ease: [1 / 3, 0, 2 / 3, 1], linear: [1 / 3, 1 / 3, 2 / 3, 2 / 3] }, p = points(a.ease) || named[a.ease || "linear"];
  if (p && wide > 0 && Math.abs(tall) > 1e-9) {
    for (const n of [0, 2]) {
      const from = n ? b : a, hx = X(a.t + p[n] * wide), hy = Y(a.v + p[n + 1] * tall);
      const line = svg("line", { x1: X(from.t), y1: Y(from.v), x2: hx, y2: hy }), dot = svg("circle", { class: "h", cx: hx, cy: hy, r: 6 });
      dot.addEventListener("pointerdown", e => {
        const r = pic.getBoundingClientRect(), q = [...p];
        drag(e, ev => {
          q[n] = round(clamp(((ev.clientX - r.left) / r.width * end - a.t) / wide, 0, 1));
          q[n + 1] = round(clamp((lo + (H - pad - (ev.clientY - r.top) / r.height * H) / (H - 2 * pad) * high - a.v) / tall, -2, 3));
          for (const [o, kx, ky] of [[line, "x2", "y2"], [dot, "cx", "cy"]]) { o.setAttribute(kx, X(a.t + q[n] * wide)); o.setAttribute(ky, Y(a.v + q[n + 1] * tall)); }
        }, good => good && write(`bezier(${q.join(",")})`));
      });
      pic.append(line, dot);
    }
  }
  for (const k of v) {
    const dot = svg("circle", { class: "k", cx: X(k.t), cy: Y(k.v), r: 5 });
    dot.addEventListener("click", () => seek(h.back(k.t)));
    pic.append(dot);
  }
  box.append(el("h3", {}, `${L("Kurve", "Curve")}: ${name}`), pic,
    choice(L("Ab diesem Punkt", "From this point"), points(a.ease) ? "own" : a.ease || "linear", [...EASES.map(e => [e, word(e)]), ["own", L("Eigene Kurve", "Own curve")]], e => e !== "own" ? write(e) : write("bezier(0.3,0,0.2,1)")));
  return box;
}

function textPart(it) {
  const x = it.c.text, put = (p, v) => set(it, "text." + p, v);
  const an = x.anim;
  return [
    mates(it).length === 1 && el("textarea", { value: x.content, "aria-label": L("Text", "Text"), onchange: e => put("content", e.target.value),
      oninput: e => frame([{ op: "set", clip: it.id, path: "text.content", value: e.target.value }]) }),
    choice(L("Schrift", "Font"), x.font, [...new Set([...FONTS, x.font])].map(f => [f, f.split(/[\\/]/).pop()]), v => put("font", v)),
    clipNum(it, L("Größe", "Size"), "text.size", { fixed: true, unit: " px", min: 4, step: 1 }),
    color(L("Farbe", "Colour"), x.fill || x.color || "#ffffff", v => edit(/\(/.test(v || "") ? [{ op: "set", clip: it.id, path: "text.fill", value: v }]
      : [{ op: "set", clip: it.id, path: "text.fill", value: null }, { op: "set", clip: it.id, path: "text.color", value: v || "#ffffff" }])),
    choice(L("Ausrichtung", "Align"), x.align || "center", ["left", "center", "right"].map(a => [a, word(a)]), v => put("align", v)),
    choice(L("Wörter", "Words"), an ? an.style : "", [["", L("auf einmal", "all at once")], ...TEXTS.map(t => [t, word(t)])], v => put("anim", v ? { ...(an || {}), style: v } : null)),
    an && ["karaoke", "highlight"].includes(an.style) && color(L("Wortfarbe", "Word colour"), an.highlight || "#ffd400", v => put("anim.highlight", v)),
    el("details", { open: !!(x.outline || x.shadow || x.glow || x.background || x.max_width || x.uppercase) }, el("summary", {}, L("Rand, Schatten, Licht", "Outline, shadow, glow")),
      color(L("Rand", "Outline"), x.outline, v => edit([{ op: "set", clip: it.id, path: "text.outline", value: v }, ...(v && !x.outline_width ? [{ op: "set", clip: it.id, path: "text.outline_width", value: 6 }] : [])]), true),
      x.outline && clipNum(it, L("Randdicke", "Outline width"), "text.outline_width", { fixed: true, unit: " px", min: 0 }),
      color(L("Hintergrund", "Background"), x.background, v => put("background", v), true),
      check(L("Schatten", "Shadow"), !!x.shadow, v => put("shadow", v ? {} : null)),
      x.shadow && clipNum(it, L("Weichheit", "Softness"), "text.shadow.blur", { fixed: true, unit: " px", min: 0 }),
      color(L("Leuchten", "Glow"), x.glow && x.glow.color, v => put("glow", v ? { ...(x.glow || {}), color: v } : null), true),
      x.glow && clipNum(it, L("Stärke", "Strength"), "text.glow.strength", { fixed: true, k: 100, unit: " %", def: 1, min: 0, max: 4 }),
      clipNum(it, L("Umbruch ab", "Wrap at"), "text.max_width", { fixed: true, unit: " px", min: 0, step: 5 }),
      check(L("Großbuchstaben", "Capitals"), !!x.uppercase, v => put("uppercase", v))),
  ];
}

function shapePart(it) {
  const s = it.c.shape, kind = s.kind || "rect", px = { unit: " px", min: 0, def: 400 };
  return [
    choice(L("Form", "Shape"), kind, ["rect", "ellipse", "line", "star", "polygon", "pie"].map(k => [k, word(k)]), v => set(it, "shape.kind", v)),
    color(L("Füllung", "Fill"), s.fill || "#ffffff", v => set(it, "shape.fill", v || "none")),
    clipNum(it, L("Breite", "Width"), "shape.width", px),
    clipNum(it, L("Höhe", "Height"), "shape.height", px),
    ["rect", "star", "polygon"].includes(kind) && clipNum(it, L("Ecken rund", "Rounding"), "shape.radius", { ...px, def: 0 }),
    ["star", "polygon"].includes(kind) && clipNum(it, L("Ecken", "Corners"), "shape.points", { fixed: true, n: 0, def: 5, min: 3, max: 64, step: 0.2 }),
    color(L("Rand", "Outline"), s.stroke, v => edit([{ op: "set", clip: it.id, path: "shape.stroke", value: v }, ...(v && !s.stroke_width ? [{ op: "set", clip: it.id, path: "shape.stroke_width", value: 8 }] : [])]), true),
    (s.stroke || kind === "line") && clipNum(it, L("Randdicke", "Outline width"), "shape.stroke_width", { ...px, def: 0 }),
    (s.stroke || kind === "line" || kind === "pie") && clipNum(it, L("Zeichnen bis", "Draw up to"), "shape.trim_end", { k: 100, unit: " %", def: 1, min: 0, max: 1, n: 1 }),
  ];
}

function moves(it) {
  const a = it.c.animate || {}, out = [];
  for (const [key, name, list] of [["in", L("Rein", "In"), S.cat.motions], ["loop", L("Dauernd", "Loop"), S.cat.loops], ["out", L("Raus", "Out"), S.cat.motions]]) {
    const v = a[key], time = key === "loop" ? "period" : "duration";
    out.push(choice(name, v ? v.preset : "", [["", L("keine", "none")], ...list.map(m => [m, word(m)])],
      p => set(it, "animate." + key, p ? { ...(v || { [time]: key === "loop" ? 2 : 0.5 }), preset: p } : null)));
    if (v) out.push(clipNum(it, L("Dauer", "Length"), `animate.${key}.${time}`, { fixed: true, unit: " s", min: 0.02, step: 0.02, def: key === "loop" ? 1 : 0.5 }),
      clipNum(it, L("Stärke", "Strength"), `animate.${key}.amount`, { fixed: true, k: 100, unit: " %", def: 1, min: 0, max: 5, n: 0 }));
  }
  return out;
}

function effectsPart(it) {
  const list = it.c.effects || [];
  if (!list.length) return [el("p", { class: "mut", style: { marginBottom: "12px" } }, L("Noch kein Effekt.", "No effect yet.")), el("button", { class: "main", onclick: () => openPanel("effects") }, ico("plus"), L("Effekt aussuchen", "Choose an effect"))];
  return list.map((e, i) => {
    const plug = S.cat.plugins.find(p => p.id === e.plugin && p.kind === "effect");
    return el("div", { class: "fx" },
      el("div", {}, el("b", {}, nameOf(e.plugin)),
        iconButton(e.disabled ? "hidden" : "eye", e.disabled ? L("Einschalten", "Turn on") : L("Ausschalten", "Turn off"), () => set(it, `effects.${i}.disabled`, !e.disabled)),
        iconButton("trash", L("Entfernen", "Remove"), () => edit([{ op: "remove_effect", clip: it.id, index: i }]))),
      ...(e.disabled || !plug ? [] : plug.params.map(p => {
        const span = (p.max ?? 1) - (p.min ?? 0);
        return clipNum(it, paramName(p), `effects.${i}.params.${p.id}`, { def: p.default, min: p.min ?? undefined, max: p.max ?? undefined, step: span > 20 ? 1 : span / 200, n: 3 });
      })));
  });
}

function cameraPart(scene) {
  const it = scene && item(scene), cam = (it ? it.c.camera : S.p.camera) || {}, time = () => (it ? (S.t - it.a) * it.rate * speedOf(it.c) + (it.c.in || 0) : S.t);
  const who = it ? { scene } : {};
  const row = (name, path, o = {}) => number(name, { ...o, keys: true, time, read: () => cam[path],
    write: (v, list) => {
      if (!list) return [{ op: "set_camera", ...who, camera: { ...cam, [path]: v } }];
      const t = time(), here = list.find(k => near(k.t, t)), before = list.findLast(k => k.t <= t);
      return [{ op: "camera_keyframe", ...who, path, t: here ? here.t : round(t, 4), v, ease: (here || before || {}).ease || "easy_ease" }];
    },
    replace: v => [{ op: "set_camera", ...who, camera: { ...cam, [path]: v } }], id: path, span: it ? it.c.duration : S.dur,
    back: t => (it ? it.a + (t - (it.c.in || 0)) / it.rate / speedOf(it.c) : t) });
  return el("details", { open: Object.keys(cam).length > 0 }, el("summary", {}, L("3D-Kamera", "3D camera")),
    row(L("Herumfahren", "Orbit"), "orbit", { unit: "°" }), row(L("Von oben", "Tilt"), "tilt", { unit: "°" }), row(L("Kippen", "Roll"), "roll", { unit: "°" }),
    row("Zoom", "zoom", { k: 100, unit: " %", def: 1, min: 0.05 }), row(L("Seitlich", "Sideways"), "x", { unit: " px" }), row(L("Hoch/runter", "Up/down"), "y", { unit: " px" }), row(L("Tiefe", "Depth"), "z", { unit: " px" }),
    row(L("Objektiv", "Lens"), "lens", { unit: "°", def: 40, min: 1, max: 150 }), row(L("Unschärfe", "Blur"), "blur", { unit: " px", min: 0 }), row(L("Scharf bei", "Focus"), "focus", { unit: " px" }),
    row(L("Licht", "Light"), "light", { k: 100, unit: " %", min: 0, max: 1 }),
    Object.keys(cam).length > 0 && el("button", { onclick: () => edit([{ op: "set_camera", ...who }]) }, L("Kamera zurücksetzen", "Reset camera")));
}

function videoPart() {
  const s = S.p.settings, put = v => edit([{ op: "set_settings", ...v }]);
  const sizes = [["1920x1080", L("Quer, Full HD", "Wide, Full HD")], ["3840x2160", L("Quer, 4K", "Wide, 4K")], ["2560x1440", L("Quer, 1440p", "Wide, 1440p")], ["1080x1920", L("Hoch, TikTok", "Tall, TikTok")], ["1080x1080", L("Quadrat", "Square")], ["1080x1350", "4:5"]];
  const now = `${s.width}x${s.height}`, blur = s.motion_blur || {};
  if (!sizes.some(z => z[0] === now)) sizes.unshift([now, now]);
  return [el("h3", {}, L("Video", "Video")),
    choice(L("Format", "Format"), now, sizes, v => { const [width, height] = v.split("x").map(Number); put({ width, height }); }),
    choice(L("Bilder je s", "Frame rate"), String(s.fps), [...new Set([24, 25, 30, 50, 60, 120, s.fps])].sort((a, b) => a - b).map(f => [String(f), String(f)]), v => put({ fps: Number(v) })),
    color(L("Hintergrund", "Background"), s.background || "#000000", v => v && put({ background: v })),
    check(L("Wischeffekt", "Motion blur"), blur.on !== false, v => put({ motion_blur: v })),
    choice(L("Lautstärke", "Loudness"), String(s.loudness || 0), [["0", L("wie gemischt", "as mixed")], ["-14", "YouTube, -14 LUFS"], ["-10.5", "TikTok, -10,5 LUFS"], ...(s.loudness && ![-14, -10.5].includes(s.loudness) ? [[String(s.loudness), s.loudness + " LUFS"]] : [])], v => put({ loudness: Number(v) })),
    cameraPart(null), curveBox(),
    el("p", { class: "mut", style: { marginTop: "18px" } }, L("Etwas im Bild oder in der Leiste unten anklicken, dann stehen hier seine Regler.", "Click something in the picture or on the timeline to change it here."))];
}

function clipPart(it) {
  const c = it.c, seen = it.kind !== "audio", percent = { k: 100, unit: " %", def: 1, min: 0 }, out = [el("h3", {}, mates(it).length > 1 ? `${mates(it).length} ${L("zusammen", "together")}` : label(it))];
  if (c.text) out.push(...textPart(it));
  if (c.shape) out.push(...shapePart(it));
  if (c.color) out.push(color(L("Farbe", "Colour"), c.color, v => v && set(it, "color", v)));
  if (seen) out.push(
    clipNum(it, L("Seitlich", "Position x"), "transform.x", { unit: " px", step: 2 }), clipNum(it, L("Hoch/runter", "Position y"), "transform.y", { unit: " px", step: 2 }),
    clipNum(it, L("Größe", "Scale"), "transform.scale", { ...percent, n: 0, slide: [0, 3] }), clipNum(it, L("Drehung", "Rotation"), "transform.rotation", { unit: "°" }),
    clipNum(it, L("Deckkraft", "Opacity"), "transform.opacity", { ...percent, max: 1, n: 0 }));
  if (c.src) {
    out.push(!isPic(c.src) && clipNum(it, L("Tempo", "Speed"), "speed", { ...percent, min: 0.05, n: 0, slide: [0.1, 4] }),
      !isPic(c.src) && clipNum(it, L("Lautstärke", "Volume"), "volume", { ...percent, n: 0, slide: [0, 2] }), !isPic(c.src) && check(L("Stumm", "Mute"), !!c.muted, v => set(it, "muted", v)),
      seen && !/\.(svg|html?)$/i.test(c.src) && choice(L("Freistellen", "Cut out"), c.cutout ? (c.cutout.object ? "object" : "people") : "", [["", L("Aus", "Off")], ["people", L("Menschen", "People")], ["object", L("Ding oder Tier", "Thing or animal")]], v => cutOut(it.id, v)),
      seen && choice(L("Einpassen", "Fit"), (c.transform || {}).fit || "contain", ["contain", "cover", "stretch", "none"].map(f => [f, word(f)]), v => set(it, "transform.fit", v)));
  }
  out.push(clipNum(it, L("Einblenden", "Fade in"), "fade_in", { fixed: true, unit: " s", min: 0, step: 0.02 }), clipNum(it, L("Ausblenden", "Fade out"), "fade_out", { fixed: true, unit: " s", min: 0, step: 0.02 }));
  if (!seen) return [...out, curveBox()];
  const real = it.kind !== "adjust", parts = [["base", L("Grundlagen", "Basics")], ["move", L("Bewegung", "Movement")], ["fx", L("Effekte", "Effects")], ["deep", "3D"]];
  const tabs = el("div", { class: "parts" }, ...parts.map(([id, name]) => el("button", { class: id === S.part ? "on" : "", onclick: () => { S.part = id; lastShown = ""; drawInspector(); } }, name)));
  if (S.part === "fx") return [out[0], tabs, ...effectsPart(it), curveBox()];
  if (S.part === "move") return [out[0], tabs, ...moves(it), ...transitionPart(it), curveBox()];
  if (S.part === "deep") return [out[0], tabs, real && clipNum(it, L("Tiefe", "Depth"), "transform.z", { unit: " px", step: 4 }),
    real && clipNum(it, L("Kippen vor", "Turn x"), "transform.rotation_x", { unit: "°", slide: [-180, 180] }), real && clipNum(it, L("Drehen quer", "Turn y"), "transform.rotation_y", { unit: "°", slide: [-180, 180] }),
    real && clipNum(it, L("Dicke", "Thickness"), "transform.thickness", { unit: " px", min: 0, slide: [0, 100] }),
    clipNum(it, L("Wackeln", "Shake"), "transform.shake", { k: 1000, min: 0, step: 0.5 }),
    real && check(L("Kamera filmt es", "Seen by camera"), !!(c.transform || {}).three_d, v => set(it, "transform.three_d", v)),
    it.kind === "scene" && !it.depth && cameraPart(it.id), curveBox()];
  if (real) out.push(follows(it));
  out.push(choice(L("Mischen", "Blend"), c.blend || "normal", S.cat.blends.map(b => [b, word(b)]), v => set(it, "blend", v)), curveBox());
  return [out[0], tabs, ...out.slice(1)];
}

function transitionPart(it) {
  const tr = it.c.transition;
  if (!tr) return [];
  const plug = S.cat.plugins.find(p => p.id === tr.plugin && p.kind === "transition");
  return [el("h3", {}, L("Übergang davor", "Transition before it")),
    choice(L("Art", "Kind"), tr.plugin, S.cat.plugins.filter(p => p.kind === "transition").map(p => [p.id, nameOf(p.id)]), v => edit([{ op: "set_transition", clip: it.id, plugin: v, duration: tr.duration }])),
    clipNum(it, L("Dauer", "Length"), "transition.duration", { fixed: true, unit: " s", min: 0.04, max: 5, slide: [0.04, 2], step: 0.02 }),
    ...(plug ? plug.params.map(p => clipNum(it, paramName(p), `transition.params.${p.id}`, { fixed: true, def: p.default, min: p.min ?? undefined, max: p.max ?? undefined, step: ((p.max ?? 1) - (p.min ?? 0)) / 200, n: 3 })) : []),
    el("button", { onclick: () => edit([{ op: "remove_transition", clip: it.id }]) }, ico("trash"), L("Übergang entfernen", "Remove transition"))];
}

async function cutOut(clip, keep) {
  if (!keep) return tool("cutout", { clip, off: true });
  if (S.cutting) return say(L("Es wird schon etwas freigestellt.", "Something is being cut out already."));
  S.cutting = true;
  say(L("Der Hintergrund wird entfernt, das dauert etwas. Du kannst weiterarbeiten.", "The background is being removed, this takes a while. You can go on working."));
  try {
    await ask("tool", { name: "cutout", args: { clip, get: true, object: keep === "object" } });
    await load();
    say(L("Fertig, der Hintergrund ist weg.", "Done, the background is gone."));
  } catch (e) { say(e.message); draw(); }
  S.cutting = false;
}

function follows(it) {
  const go = async face => {
    say(L("Ich schaue mir das Video an …", "Looking at the video …"));
    const out = await tool("track", { layer: it.id, at: round(it.c.start + local(it), 3), ...(face ? { face: true } : {}) });
    if (out) say(L(`Folgt jetzt. Gesehen in ${out.seen_percent} % der Zeit.`, `Follows now. Seen ${out.seen_percent} % of the time.`));
  };
  return el("div", { class: "fld" }, el("label", { title: L("Erst die Ebene auf die Stelle im Video schieben, dann hier klicken", "Put the layer on the spot in the video first, then click") }, L("Folgen", "Follow")),
    el("button", { onclick: () => go(false) }, L("Dieser Stelle", "This spot")), el("button", { onclick: () => go(true) }, L("Dem Gesicht", "The face")));
}

let lastShown = "";
function drawInspector() {
  const box = $("right"), it = one(), who = it ? it.id : "", top = box.scrollTop, had = document.activeElement;
  const typing = who === lastShown && box.contains(had) && had.tagName === "TEXTAREA" && had.value !== had.defaultValue;
  if (typing) return;
  const open = who === lastShown ? [...box.querySelectorAll("details")].map(d => d.open) : null;
  const at = who === lastShown && box.contains(had) ? [...box.querySelectorAll("input,select,textarea,button")].indexOf(had) : -1;
  if (S.curve && it) { const row = S.curve; S.curve = null; S.keepCurve = [row.h.id, row.name]; }
  box.replaceChildren(...(it ? clipPart(it) : videoPart()).filter(Boolean));
  if (S.keepCurve && it) {
    const [id, name] = S.keepCurve;
    openCurve({ id, time: () => local(it), read: () => get(it.c, id), replace: value => [{ op: "set", clip: it.id, path: id, value }], span: it.c.duration, back: t => it.real + t / it.rate }, name);
  }
  S.keepCurve = null;
  if (open) box.querySelectorAll("details").forEach((d, i) => { if (open[i] !== undefined) d.open = open[i]; });
  if (at >= 0) { const e = box.querySelectorAll("input,select,textarea,button")[at]; if (e) e.focus({ preventScroll: true }); }
  box.scrollTop = who === lastShown ? top : 0;
  lastShown = who;
}

let soon = 0;
function drawInspectorSoon() {
  if (soon) return;
  soon = requestAnimationFrame(() => { soon = 0; if (!S.sound) drawInspector(); });
}
