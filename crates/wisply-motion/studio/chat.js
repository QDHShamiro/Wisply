let lines = { lines: [], busy: false, undo: false }, draft = "", chatTimer = 0;
const STEPS = { apply: ["Projekt geändert", "Project changed"], make: ["Video neu gebaut", "Video built"], info: ["Projekt gelesen", "Project read"], sheet: ["Bilder angesehen", "Pictures checked"],
  frame: ["Bild angesehen", "Picture checked"], language: ["Anleitung gelesen", "Guide read"], text: ["Text eingefügt", "Text added"], sfx: ["Ton eingefügt", "Sound added"], effect: ["Effekt geändert", "Effect changed"],
  animate: ["Bewegung geändert", "Movement changed"], set: ["Wert geändert", "Value changed"], transition: ["Übergang geändert", "Transition changed"], undo: ["Rückgängig gemacht", "Undone"] };

const IDEAS = [L("Mach die Schnitte passend zur Musik", "Cut it to the beat of the music"), L("Setz Untertitel, Wort für Wort", "Add captions, word by word"),
  L("Mach den Anfang spannender", "Make the start more exciting"), L("Gib dem Text mehr Bewegung", "Give the text more movement")];

function drawChat() {
  if (S.panel !== "chat") return;
  const talk = el("div", { id: "talk" }, ...lines.lines.map(l => el("div", { class: l.who }, l.who === "step" && STEPS[l.text] ? STEPS[l.text][german ? 0 : 1] : l.text)));
  if (!lines.lines.length) talk.append(el("p", { class: "mut" }, S.cat.ais.length ? L("Schreib es in deinen Worten. Was du angeklickt hast, weiß die KI.", "Write it in your own words. The AI knows what you have selected.")
    : L("Für den Chat Claude Code oder Codex installieren. Alles andere geht auch ohne.", "Install Claude Code or Codex to use the chat. Everything else works without it.")));
  if (!lines.lines.length && S.cat.ais.length) talk.append(el("div", { class: "list ideas" }, ...IDEAS.map(t => el("button", { onclick: () => { draft = t; drawChat(); $("ask").focus(); } }, t))));
  if (lines.undo) talk.append(el("button", { onclick: async () => { try { await ask("chat-undo", {}); await load(); hear(); } catch (e) { say(e.message); } } }, L("Rückgängig", "Undo")));
  const box = el("textarea", { id: "ask", placeholder: L("Was soll sich ändern?", "What should change?"), "aria-label": L("Nachricht", "Message"), value: draft, disabled: !S.cat.ais.length, oninput: e => { draft = e.target.value; },
    onkeydown: e => { if (e.key === "Enter" && !e.shiftKey && !e.isComposing) { e.preventDefault(); send(); } } });
  const had = document.activeElement && document.activeElement.id === "ask";
  if (lines.busy) talk.append(el("p", { class: "mut" }, L("arbeitet …", "working …")));
  $("left").replaceChildren(el("div", { class: "top" }, el("h3", {}, L("KI-Chat", "AI chat")), S.cat.ais.length > 0 && AI), talk, el("div", { class: "ask" }, box,
    lines.busy ? iconButton("halt", L("Anhalten", "Stop"), () => ask("chat-stop", {}).catch(e => say(e.message)), { class: "go" }) : iconButton("send", L("Senden (Enter)", "Send (Enter)"), send, { class: "go", disabled: !S.cat.ais.length })));
  talk.scrollTop = talk.scrollHeight;
  if (had) { box.focus(); box.setSelectionRange(draft.length, draft.length); }
}

async function send() {
  const text = draft.trim();
  if (!text || lines.busy) return;
  const names = S.sel.map(item).filter(Boolean).map(i => `${i.id} (${label(i)})`);
  const about = `Playhead: ${S.t.toFixed(2)} s. ${names.length ? "Selected: " + names.join(", ") : "Nothing is selected"}.`;
  try {
    await ask("chat", { ai: AI.value, text, about });
    draft = "";
    hear();
  } catch (e) { say(e.message); }
}

async function hear() {
  clearTimeout(chatTimer);
  try {
    const now = await ask("chat");
    if (JSON.stringify(now) !== JSON.stringify(lines)) { lines = now; drawChat(); }
  } catch { return; }
  if (lines.busy) chatTimer = setTimeout(hear, 500);
}

let exportTimer = 0, exporting = false;
async function exportVideo() {
  if (exporting) return ask("stop", {}).catch(e => say(e.message));
  try { await ask("export", {}); } catch (e) { return say(e.message); }
  exporting = true;
  followExport();
}

async function followExport() {
  clearTimeout(exportTimer);
  let v;
  try { v = await ask("export"); } catch { return; }
  exporting = v.running;
  $("export").replaceChildren(ico(v.running ? "halt" : "out"), v.running ? `${Math.floor(v.done / (v.total || 1) * 100)} %` : L("Exportieren", "Export"));
  $("export").title = v.running ? L("Anhalten", "Stop") : "";
  if (v.running) exportTimer = setTimeout(followExport, 400);
  else if (v.text) say(v.failed ? v.text : v.text.replace(/^video /, L("Fertig: ", "Done: ")));
}
