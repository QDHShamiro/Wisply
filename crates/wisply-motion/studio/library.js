const GERMAN = {
  aurora: "Polarlicht", bevel: "Kante", blinds: "Jalousie", blur: "Unschärfe", blur_cut: "Unschärfe", bokeh: "Lichtpunkte", burn: "Verbrennen", chroma_key: "Greenscreen weg", chromatic: "Farbversatz",
  circle: "Kreis", clock: "Uhr", confetti: "Konfetti", cover: "Drüberschieben", crt: "Röhrenfernseher", cube: "Würfel", deband: "Streifen glätten", diamond: "Raute", dip: "Über eine Farbe", dissolve: "Auflösen",
  doors: "Türen", duotone: "Zwei Farben", fade: "Überblenden", fisheye: "Fischauge", flare: "Linsenlicht", flash: "Blitz", flip: "Karte umdrehen", fog: "Nebel", frost: "Milchglas", glass: "Riffelglas",
  glitch: "Störung", glitch_cut: "Störung", glow: "Leuchten", grade: "Farblook", grain: "Filmkorn", grid: "Raster", grid_floor: "Neonboden", halftone: "Druckpunkte", hologram: "Hologramm", hue: "Farbton",
  ink: "Tinte", invert: "Umkehren", kaleidoscope: "Kaleidoskop", letterbox: "Kinobalken", levels: "Helligkeit", light_leak: "Lichteinfall", light_rays: "Lichtstrahlen", luma_fade: "Hell nach dunkel",
  luma_key: "Schwarz weg", mask: "Maske", mirror: "Spiegel", motion_blur: "Bewegungsunschärfe", neon: "Neonlinien", old_film: "Alter Film", outline: "Umriss", paint: "Ölbild", pixelate: "Verpixeln",
  pixels: "Pixel", posterize: "Wenige Farben", push_in: "Hineinfahren", rain: "Regen", rgb: "Farben trennen", ripple: "Wasserring", roll: "Filmrolle", shadow: "Weicher Schatten", shake: "Wackeln",
  sharpen: "Schärfen", shine: "Glanz", sketch: "Zeichnung", slide: "Schieben", snow: "Schnee", sparks: "Funken", speed_lines: "Tempolinien", spin: "Drehen", spotlight: "Scheinwerfer", stars: "Sternenflug",
  stretch: "Dehnen", strobe: "Stroboskop", swirl: "Strudel", thermal: "Wärmebild", tile: "Kacheln", tiles: "Kacheln", tilt_shift: "Miniatur", twirl: "Verdrehen", uncover: "Wegschieben", vhs: "VHS-Kassette",
  wave: "Welle", whip: "Reißschwenk", wipe: "Wischen", zoom: "Zoomschlag", zoom_blur: "Zoomunschärfe",
  amount: "Stärke", angle: "Winkel", size: "Größe", speed: "Tempo", softness: "Weichheit", density: "Menge", count: "Anzahl", radius: "Radius", color: "Farbe", hue_shift: "Farbton", brightness: "Helligkeit",
  contrast: "Kontrast", saturation: "Sättigung", exposure: "Belichtung", temperature: "Wärme", tint: "Tönung", threshold: "Schwelle", intensity: "Stärke", opacity: "Deckkraft", distance: "Abstand",
  width: "Breite", height: "Höhe", x: "Seitlich", y: "Hoch/runter", direction: "Richtung", strength: "Stärke", feather: "Weicher Rand", rotation: "Drehung", thickness: "Dicke", scale: "Größe", red: "Rot", green: "Grün", blue: "Blau",
};
const nameOf = id => (german && GERMAN[id]) || (S.cat.plugins.find(p => p.id === id) || {}).name || id;
const paramName = p => (german && GERMAN[p.id]) || p.label || p.id.replace(/_/g, " ");
const SOUNDS = { whoosh: "Rauschen", swish: "Wischer", hit: "Schlag", boom: "Wumms", riser: "Anstieg", pop: "Plopp", click: "Klick", glitch: "Störung", tick: "Ticken", snare: "Snare", flash: "Blitz", beat: "Beat-Musik" };

const unit = () => Math.min(S.p.settings.width, S.p.settings.height) / 1080;

const TITLES = [
  [L("Titel", "Title"), { font: "Poppins Bold", size: 130 }, { in: { preset: "rise", duration: 0.5 } }],
  [L("Untertitel", "Subtitle"), { font: "Poppins Regular", size: 56, color: "#c9ced6" }, { in: { preset: "fade", duration: 0.4 } }, 0.16],
  [L("Großer Schlag", "Big hit"), { font: "Anton", size: 220, uppercase: true }, { in: { preset: "pop", duration: 0.35 } }],
  [L("Wort für Wort", "Word by word"), { font: "Poppins Bold", size: 84, anim: { style: "reveal", per: 0.12 } }, {}],
  [L("Schreibmaschine", "Typewriter"), { font: "Poppins Regular", size: 64, anim: { style: "typewriter", per: 0.045 } }, {}],
  [L("Mit Kasten", "On a box"), { font: "Poppins Bold", size: 64, color: "#111111", background: "#f2b84bff" }, { in: { preset: "wipe_right", duration: 0.4 } }, 0.3],
  [L("Zähler", "Counter"), { font: "Poppins Bold", size: 220, content: "{}", count: { value: [{ t: 0, v: 0, ease: "out" }, { t: 2, v: 1000 }], group: L(".", ",") } }, {}],
];
const FORMS = [
  ["rect", { kind: "rect", width: 600, height: 340, radius: 24 }], ["ellipse", { kind: "ellipse", width: 400, height: 400 }], ["line", { kind: "line", width: 800, height: 20, stroke: "#ffffff", stroke_width: 8 }],
  ["star", { kind: "star", width: 400, height: 400 }], ["polygon", { kind: "polygon", width: 400, height: 400, points: 6 }], ["pie", { kind: "pie", width: 400, height: 400, trim_end: 0.7 }],
];

function addText([, text, animate, y]) {
  const k = unit(), name = text.content || L("Dein Text", "Your text");
  put("video", { duration: 3, text: { ...text, content: name, size: Math.round(text.size * k) }, animate, transform: y ? { y: Math.round(y * S.p.settings.height) } : {} });
}

function addForm(shape) {
  const k = unit(), s = { fill: "#f2b84b", ...shape };
  for (const f of ["width", "height", "radius", "stroke_width"]) if (s[f]) s[f] = Math.round(s[f] * k);
  put("video", { duration: 3, shape: s, animate: { in: { preset: "pop", duration: 0.4 } } });
}

async function addFile(path, kind, t = S.t) {
  const sound = kind === "audio";
  let duration = 3;
  if (kind !== "image") {
    const info = await tool("probe", { file: path });
    if (!info) return;
    duration = info.duration || 3;
  }
  const start = round(t, 4), type = sound ? "audio" : "video", track = room(type, start, start + duration) || freshTrack(sound ? "a" : "v");
  const out = await tool("add", { media: path, at: start, track });
  if (out && out.created) select([out.created.at(-1)]);
}

async function addSound(kind, t = S.t) {
  const out = await tool("sfx", { kind, at: kind === "beat" ? [] : [round(t, 3)] });
  if (out && out.created) select([out.created.at(-1)]);
}

function addEffect(id, target) {
  const list = target ? [target] : S.sel.filter(i => item(i) && item(i).kind !== "audio");
  S.part = "fx";
  if (list.length) return edit(list.map(clip => ({ op: "add_effect", clip, plugin: id })));
  put("video", { duration: Math.max(0.5, Math.min(3, S.dur - S.t || 3)), adjust: true, name: nameOf(id), effects: [{ plugin: id }] });
}

function cutNear(t = S.t) {
  const it = one(), can = i => i && i.kind !== "audio" && i.k.clips.some(c => c !== i.c && Math.abs(c.start + c.duration - i.c.start) < 0.05);
  if (can(it)) return it;
  return S.items.filter(i => i.depth === 0 && can(i)).sort((a, b) => Math.abs(a.a - t) - Math.abs(b.a - t))[0];
}

function addCut(id, target) {
  const it = target || cutNear();
  if (!it) return say(L("Ein Übergang braucht zwei Teile, die direkt aneinander liegen.", "A transition needs two parts right next to each other."));
  const old = it.c.transition;
  S.part = "move";
  select([it.id]);
  seek(it.a, true);
  edit([{ op: "set_transition", clip: it.id, plugin: id, duration: old ? old.duration : Math.min(0.6, (it.b - it.a) * it.rate) }]);
}

let hoverTimer = 0, looping = 0;
function tryOn(make) {
  return {
    onpointerenter: () => { hoverTimer = setTimeout(() => { if (!S.sound) make(); }, 120); },
    onpointerleave: () => { clearTimeout(hoverTimer); clearInterval(looping); looping = 0; if (!S.sound) frame(); },
  };
}

function tryEffect(id) {
  const it = one();
  if (it && it.kind !== "audio") return frame([{ op: "add_effect", clip: it.id, plugin: id }]);
  frame([{ op: "add_track", kind: "video", id: "try" }, { op: "add_clip", track: "try", clip: { start: 0, duration: S.dur + 1, adjust: true, effects: [{ plugin: id }] } }]);
}

function tryCut(id) {
  const it = cutNear();
  if (!it) return;
  const began = performance.now(), ops = [{ op: "set_transition", clip: it.id, plugin: id, duration: 0.8 }];
  clearInterval(looping);
  looping = setInterval(() => {
    wanted.main = { t: it.a - 0.45 + (performance.now() - began) / 1000 % 1.2 * 0.75, tries: ops };
    pump();
  }, 40);
}

const TABS = [
  ["media", L("Medien", "Media"), filesPanel],
  ["text", L("Text", "Text"), () => grid(TITLES.map(t => tile(t[0], el("span", { class: "say", style: { fontFamily: t[1].font, textTransform: t[1].uppercase ? "uppercase" : "", fontSize: t[1].size > 200 ? "28px" : t[1].size < 60 ? "14px" : "", ...(t[1].background ? { color: "#111", background: "#f2b84b", padding: "2px 8px" } : {}) } }, t[3] === undefined && t[1].count ? "1.000" : SHOWN[t[1].anim ? t[1].anim.style : ""] || L("Dein Text", "Your text")), () => addText(t))))],
  ["forms", L("Formen", "Shapes"), () => [el("div", { class: "grid three" }, ...FORMS.map(([n, s]) => tile(word(n), shapeSign(n), () => addForm(s)))), el("h3", {}, L("Flächen", "Areas")),
    ...listOf([[L("Farbfläche", "Colour area"), () => put("video", { duration: 3, color: "#1d3557" })], [L("Anpassung für alles darunter", "Adjustment for all below"), () => put("video", { duration: 3, adjust: true })]])]],
  ["sounds", L("Töne", "Sounds"), soundsPanel],
  ["voice", L("Stimme", "Voice"), voicePanel],
  ["ai", L("KI-Bild", "AI image"), aiPanel],
  ["effects", L("Effekte", "Effects"), () => plugList("effect", addEffect, tryEffect)],
  ["cuts", L("Übergänge", "Transitions"), () => plugList("transition", addCut, tryCut)],
];

const SHOWN = { reveal: L("Wort\nfür Wort", "Word\nby word"), typewriter: L("Dein Te_", "Your te_") };
const SIGN = { rect: "M3 6.5h18v11H3z", ellipse: "M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18z", line: "M3 11h18v2H3z", star: "M12 2.5l2.9 6.3 6.9.8-5.1 4.7 1.4 6.8L12 17.7l-6.1 3.4 1.4-6.8-5.1-4.7 6.9-.8z", polygon: "M12 2.5l8.2 4.75v9.5L12 21.5l-8.2-4.75v-9.5z", pie: "M12 12V3a9 9 0 1 1-9 9z" };
function shapeSign(name) {
  const s = svg("svg", { viewBox: "0 0 24 24" });
  s.append(svg("path", { d: SIGN[name] }));
  return s;
}
const grid = tiles => [el("div", { class: "grid" }, ...tiles)];
const tile = (name, pic, run, more = {}) => el("button", { class: "tile", title: name, onclick: run, ...more }, el("span", { class: "pic" }, pic), el("span", {}, name));
const listOf = list => [el("div", { class: "list" }, ...list.map(([name, run, kind, id]) => el("button", { onclick: run, draggable: !!id, ondragstart: e => e.dataTransfer.setData("text/plain", `${kind}:${id}`) }, name)))];

function plugList(kind, add, attempt) {
  const all = S.cat.plugins.filter(p => p.kind === kind).sort((a, b) => nameOf(a.id).localeCompare(nameOf(b.id)));
  const rows = all.map(p => tile(nameOf(p.id), el("img", { loading: "lazy", alt: "", src: `look?kind=${kind}&id=${encodeURIComponent(p.id)}`, onerror: e => e.target.remove() }), () => { clearInterval(looping); add(p.id); }, { title: p.description || "", draggable: true, ondragstart: e => e.dataTransfer.setData("text/plain", `${kind}:${p.id}`), ...tryOn(() => attempt(p.id)) }));
  const find = el("input", { class: "find", placeholder: L("Suchen", "Search"), oninput: e => {
    const q = e.target.value.toLowerCase();
    rows.forEach((r, i) => { r.hidden = !`${nameOf(all[i].id)} ${all[i].id} ${all[i].name} ${all[i].description}`.toLowerCase().includes(q); r.style.display = r.hidden ? "none" : ""; });
  } });
  return [find, ...grid(rows)];
}

const heard = new Audio();
function soundRow(name, id, about) {
  return el("div", { class: "soundrow" },
    el("button", { class: "hear", title: L("Anhören", "Listen"), onclick: () => {
      heard.src = "listen?name=" + encodeURIComponent(id);
      heard.play().catch(() => say(L("Der Ton lässt sich gerade nicht laden.", "This sound cannot be loaded right now.")));
    } }, ico("play")),
    el("button", { class: "grow", title: about || "", onclick: () => addSound(String(id)), draggable: true, ondragstart: e => e.dataTransfer.setData("text/plain", `sound:${id}`) }, name));
}

function soundsPanel() {
  const made = S.cat.sounds.map(s => soundRow(german ? SOUNDS[s] || s : s, s));
  const list = el("div", { class: "list" }, ...made);
  let timer = 0, asked = 0;
  const find = el("input", { class: "find", placeholder: L("2000 Töne durchsuchen, z. B. Glas", "Search 2000 sounds, like glass"), oninput: e => {
    clearTimeout(timer);
    const q = e.target.value.trim(), me = ++asked;
    if (q.length < 2) return list.replaceChildren(...made);
    timer = setTimeout(async () => {
      let found;
      try { found = await ask("find-sound?q=" + encodeURIComponent(q)); } catch (err) { return say(err.message); }
      if (me !== asked) return;
      list.replaceChildren(...(found.length ? found.map(s => soundRow(`${s.title} (${s.seconds.toFixed(1)} s)`, s.id, s.kind)) : [el("p", { class: "mut" }, L("Nichts gefunden.", "Nothing found."))]));
    }, 180);
  } });
  const auto = el("button", { onclick: () => tool("sfx", { kind: "auto" }), title: L("Leise Töne für alle Schnitte und schnellen Bewegungen", "Quiet sounds for all cuts and quick movements") }, L("Töne automatisch setzen", "Add sounds automatically"));
  return [find, el("div", { class: "chips" }, auto), list];
}

const VOICES = [
  ["f1", L("Frau 1", "Woman 1")], ["f2", L("Frau 2", "Woman 2")], ["f3", L("Frau 3", "Woman 3")], ["f4", L("Frau 4", "Woman 4")], ["f5", L("Frau 5", "Woman 5")],
  ["m1", L("Mann 1", "Man 1")], ["m2", L("Mann 2", "Man 2")], ["m3", L("Mann 3", "Man 3")], ["m4", L("Mann 4", "Man 4")], ["m5", L("Mann 5", "Man 5")],
  ["qwen", L("Qwen (besser, langsamer)", "Qwen (better, slower)")], ["gemini:Kore", L("Gemini (eigener Schlüssel)", "Gemini (own key)")],
];
const LOOKS = [["clean", L("Ruhig", "Clean")], ["bold", L("Fett", "Bold")], ["karaoke", "Karaoke"], ["box", L("Kasten", "Box")], ["single", L("Ein Wort", "One word")], ["film", "Film"], ["type", L("Schreibmaschine", "Typewriter")]];
const typed = { say: "", voice: "f1", speed: 1, ai: "", kind: "picture" };

async function withYes(button, name, args, after) {
  const label = button.textContent;
  button.disabled = true;
  button.textContent = L("Läuft", "Working");
  try {
    after(await ask("tool", { name, args }));
    await load();
  } catch (e) {
    const cost = e.message.match(/\$[\d.]+\d/), setup = e.message.match(/`setup (\w+)`/);
    if (setup && e.message.includes("ask the user")) button.after(question(L("Dafür werden einmal 6 GB geladen.", "This needs a download of 6 GB once."), () => withYes(button, "setup", { what: setup[1] }, () => withYes(button, name, args, after))));
    else if (e.message.includes("ask the user")) button.after(question(L(`Das kostet etwa ${cost ? cost[0] : "etwas"} über deinen eigenen Schlüssel.`, `This costs about ${cost ? cost[0] : "something"} on your own key.`), () => withYes(button, name, { ...args, paid: true }, after)));
    else say(e.message);
  }
  button.textContent = label;
  button.disabled = false;
}

function question(text, yes) {
  const box = el("div", { class: "asked" }, el("p", {}, text),
    el("button", { onclick: () => { box.remove(); yes(); } }, L("Ja, machen", "Yes, go on")), el("button", { onclick: () => box.remove() }, L("Nein", "No")));
  document.querySelectorAll(".asked").forEach(b => b.remove());
  return box;
}

function voicePanel() {
  const go = el("button", { class: "main", onclick: () => {
    if (!typed.say.trim()) return say(L("Schreib zuerst, was gesagt werden soll.", "Write first what should be said."));
    withYes(go, "say", { text: typed.say, voice: typed.voice, speed: typed.speed, at: round(S.t, 3) }, () => say(L("Die Stimme liegt auf der Zeitleiste.", "The voice is on the timeline.")));
  } }, L("Sprechen lassen", "Speak"));
  return [
    el("textarea", { rows: 5, placeholder: L("Was soll gesagt werden?", "What should be said?"), value: typed.say, oninput: e => { typed.say = e.target.value; } }),
    el("div", { class: "pair" },
      el("select", { "aria-label": L("Stimme", "Voice"), onchange: e => { typed.voice = e.target.value; } }, ...VOICES.map(([id, name]) => el("option", { value: id, selected: id === typed.voice }, name))),
      el("select", { "aria-label": L("Tempo", "Speed"), onchange: e => { typed.speed = Number(e.target.value); } }, ...[0.8, 0.9, 1, 1.1, 1.2, 1.35].map(v => el("option", { value: v, selected: v === typed.speed }, `${v.toLocaleString()}x`)))),
    go,
    el("h3", {}, L("Untertitel", "Captions")),
    el("p", { class: "mut" }, L("Wort für Wort, aus allem, was gesprochen wird.", "Word by word, from everything that is spoken.")),
    el("div", { class: "list" }, ...LOOKS.map(([id, name]) => el("button", { onclick: e => withYes(e.currentTarget, "captions", { look: id }, () => say(L("Untertitel gesetzt.", "Captions added."))) }, name))),
  ];
}

function aiPanel() {
  const go = el("button", { class: "main", onclick: () => {
    if (!typed.ai.trim()) return say(L("Beschreib zuerst, was zu sehen ist.", "Describe first what it shows."));
    const args = { prompt: typed.ai, at: round(S.t, 3) };
    if (typed.kind === "clip") args.clip = 5;
    if (typed.kind === "gemini") args.with = "gemini";
    withYes(go, "imagine", args, () => say(L("Liegt auf der Zeitleiste.", "It is on the timeline.")));
  } }, L("Erstellen", "Create"));
  return [
    el("textarea", { rows: 5, placeholder: L("Was ist zu sehen? Englisch klappt am besten.", "What does it show?"), value: typed.ai, oninput: e => { typed.ai = e.target.value; } }),
    el("select", { "aria-label": L("Art", "Kind"), onchange: e => { typed.kind = e.target.value; } },
      ...[["picture", L("Bild, kostenlos auf diesem PC", "Picture, free on this PC")], ["gemini", L("Bild von Gemini", "Picture from Gemini")], ["clip", L("Clip, 5 Sekunden, von Gemini", "Clip, 5 seconds, from Gemini")]].map(([id, name]) => el("option", { value: id, selected: id === typed.kind }, name))),
    go,
  ];
}

let folder = "";
function filesPanel() {
  const box = el("div");
  const open = async dir => {
    let v;
    try { v = await ask("files?dir=" + encodeURIComponent(dir)); } catch (e) { return say(e.message); }
    folder = v.dir;
    const short = p => p.split(/[\\/]/).filter(Boolean).pop() || p;
    box.replaceChildren(
      el("button", { class: "main", style: { marginBottom: "12px" }, onclick: () => $("pick").click() }, ico("plus"), L("Datei wählen", "Choose a file")),
      el("div", { class: "chips" }, el("button", { onclick: () => open(v.project) }, L("Projekt", "Project")), ...v.places.map(p => el("button", { onclick: () => open(p) }, short(p)))),
      el("input", { class: "find", placeholder: L("Link von TikTok, YouTube, Instagram", "Link from TikTok, YouTube, Instagram"), onchange: async e => {
        const link = e.target.value.trim();
        if (!link) return;
        say(L("Wird geladen", "Loading"));
        const got = await tool("grab", { link });
        if (got) { say(got.title); addFile(got.file, "video"); }
      } }),
      el("p", { class: "mut", title: v.dir, style: { marginBottom: "8px" } }, short(v.dir)),
      ...grid([...(v.up ? [tile(L("Eine Ebene höher", "Up one folder"), ico("up"), () => open(v.up))] : []),
        ...v.files.map(f => f.kind === "folder" ? tile(f.name, ico("folder"), () => open(f.path))
          : tile(f.name, f.kind === "audio" ? ico("sounds") : el("img", { loading: "lazy", alt: "", src: `thumb?t=1&src=${encodeURIComponent(f.path)}` }), () => addFile(f.path, f.kind),
            { draggable: true, ondragstart: e => e.dataTransfer.setData("text/plain", `${f.kind}:${f.path}`) }))]));
  };
  open(folder);
  return [box];
}

async function upload(files, t = S.t) {
  for (const f of files) {
    const r = await fetch("upload?name=" + encodeURIComponent(f.name), { method: "POST", body: f });
    if (!r.ok) { say(await r.text()); continue; }
    const { path } = await r.json();
    await addFile(path, isPic(path) ? "image" : isSound(path) ? "audio" : "video", t);
  }
}

function drawPanel() {
  for (const b of $("tabs").children) b.classList.toggle("on", b.dataset.id === S.panel);
  const tab = TABS.find(t => t[0] === S.panel);
  clearInterval(looping);
  if (!tab) return drawChat();
  $("left").replaceChildren(el("div", { class: "top" }, el("h3", {}, tab[1])), ...tab[2]());
}

function openPanel(id) {
  S.panel = id;
  drawPanel();
}

$("tabs").append(...[["chat", L("KI-Chat", "AI chat")], ...TABS].map(([id, name]) => el("button", { "data-id": id, onclick: () => openPanel(id) }, ico(id), name)));
$("pick").addEventListener("change", e => { upload([...e.target.files]); e.target.value = ""; });
document.addEventListener("dragover", e => { e.preventDefault(); $("time").classList.add("drop"); });
document.addEventListener("dragleave", e => { if (!e.relatedTarget) $("time").classList.remove("drop"); });
document.addEventListener("dragend", () => $("time").classList.remove("drop"));
document.addEventListener("drop", e => {
  e.preventDefault();
  $("time").classList.remove("drop");
  const over = e.target.closest && e.target.closest("#scroll"), t = over ? Math.max(0, (e.clientX - $("lanes").getBoundingClientRect().left - SIDE) / S.zoom) : S.t;
  if (e.dataTransfer.files.length) return upload([...e.dataTransfer.files], t);
  const [kind, ...rest] = e.dataTransfer.getData("text/plain").split(":"), id = rest.join(":");
  const box = e.target.closest && e.target.closest(".clip"), clip = box && box.dataset.id;
  if (kind === "effect") addEffect(id, clip);
  else if (kind === "transition") { if (clip) select([clip]); S.t = t; addCut(id); }
  else if (kind === "sound") addSound(id, t);
  else if (["video", "image", "audio"].includes(kind)) addFile(id, kind, t);
});
