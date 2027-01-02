function drawHead() {
  const s = S.p.settings, sizes = { "1920x1080": "Full HD", "3840x2160": "4K", "1080x1920": L("Hochkant Full HD", "Tall Full HD") };
  $("name").textContent = S.name;
  document.title = `${S.name} · Wisply Editor`;
  $("facts").textContent = `${sizes[`${s.width}x${s.height}`] || `${s.width} × ${s.height}`}, ${s.fps} ${L("Bilder", "fps")}, ${nice(S.dur, 1)} s`;
  dress("play", S.sound ? "pause" : "play", S.sound ? L("Anhalten (Leertaste)", "Pause (Space)") : L("Abspielen (Leertaste)", "Play (Space)"));
  fitStage();
}

dress("back", "back", L("Zum Anfang (Pos1)", "To the start (Home)"));
dress("next", "next", L("Zum Ende (Ende)", "To the end (End)"));
dress("undo", "undo", L("Rückgängig (Strg+Z)", "Undo (Ctrl+Z)"));
dress("redo", "redo", L("Wiederholen (Strg+Y)", "Redo (Ctrl+Y)"));
dress("full", "full", L("Vollbild", "Full screen"));
const AI = el("select", { "aria-label": L("KI", "AI") });
$("export").replaceChildren(ico("out"), L("Exportieren", "Export"));
$("back").addEventListener("click", () => seek(0));
$("next").addEventListener("click", () => seek(S.dur - frameLen()));
$("play").addEventListener("click", play);
$("undo").addEventListener("click", () => tool("undo"));
$("redo").addEventListener("click", () => tool("redo"));
$("export").addEventListener("click", exportVideo);
$("full").addEventListener("click", () => (document.fullscreenElement ? document.exitFullscreen() : $("room").requestFullscreen()));
AI.addEventListener("change", e => localStorage.setItem("wisply-ai", e.target.value));

document.addEventListener("keydown", e => {
  if (!S.p || /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName) && e.target.type !== "range") return;
  const ctrl = e.ctrlKey || e.metaKey, k = e.key.toLowerCase(), step = frameLen() * (e.shiftKey ? 10 : 1);
  const run = ctrl ? { z: () => tool(e.shiftKey ? "redo" : "undo"), y: () => tool("redo"), d: () => act.copy(), c: () => { S.clip = S.sel.at(-1); }, v: () => { if (S.clip && item(S.clip)) { S.sel = [S.clip]; act.copy(S.t); } },
    a: () => select(S.items.filter(i => !i.depth).map(i => i.id)) }[k]
    : { " ": play, s: act.split, m: act.marker, delete: () => act.remove(e.shiftKey), backspace: () => act.remove(e.shiftKey), arrowleft: () => seek(S.t - step), arrowright: () => seek(S.t + step),
      home: () => seek(0), end: () => seek(S.dur - frameLen()), escape: () => select([]), "+": () => zoomTo(S.zoom * 1.3), "-": () => zoomTo(S.zoom / 1.3) }[k];
  if (!run) return;
  e.preventDefault();
  if (k === " " && e.target.tagName === "BUTTON") e.target.blur();
  run();
});

(async () => {
  try {
    await load();
    S.cat = await ask("catalog");
    AI.replaceChildren(...S.cat.ais.map(a => el("option", { value: a.id }, a.name)));
    const last = localStorage.getItem("wisply-ai");
    if (S.cat.ais.some(a => a.id === last)) AI.value = last;
    fitTime();
    draw(false);
    drawPanel();
    hear();
    followExport();
    watch();
  } catch (e) { say(e.message); }
})();
