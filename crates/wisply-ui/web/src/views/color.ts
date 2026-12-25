import { choose, fit, HEX, load, PRESETS, type Theme } from "../accent";
import { h } from "../dom";
import { fade } from "../look";
import { T } from "../text";

const BLUE = PRESETS[0].hex;

/** The main colour of the window: fixed ones, an own one, and the way back. */
export function colorRow(): HTMLElement {
  let own = !PRESETS.some((p) => p.hex === (load() ?? BLUE));
  const take = (hex: string | null) =>
    fade(() => {
      own = false;
      choose(hex);
      show();
    });
  const swatch = (id: string, label: string, hex: string | null, onchange: () => void) =>
    h("input", { type: "radio", name: "main-color", value: id, title: label, "aria-label": label, style: hex ? `background:${hex}` : undefined, onchange });
  const mine = swatch("own", T.settings.ownColor, null, () => {
    own = true;
    show();
  });
  const swatches = [...PRESETS.map((p) => swatch(p.id, T.settings.colors[p.id], p.hex, () => take(p.hex))), mine];
  const name = h("span", { "aria-hidden": "true" });
  const back = h("button", { type: "button", class: "ghost", onclick: () => { take(null); swatches[0].focus(); } }, T.settings.blueAgain);
  const wheel = h("input", {
    type: "color",
    title: T.settings.pickColor,
    "aria-label": T.settings.pickColor,
    oninput: () => {
      choose(wheel.value);
      show();
    },
  });
  const typed = () => `#${code.value.trim().replace(/^#/, "")}`.toLowerCase();
  const code = h("input", {
    type: "text",
    spellcheck: "false",
    maxlength: 7,
    "aria-label": T.settings.hexColor,
    "aria-describedby": "color-note",
    oninput: () => {
      if (!HEX.test(typed())) return;
      choose(typed());
      show();
    },
    onchange: () => {
      if (HEX.test(typed())) return void (code.value = typed());
      code.classList.add("bad");
      code.setAttribute("aria-invalid", "true");
      note.textContent = T.settings.badColor;
    },
  });
  const field = h("div", { class: "field" }, wheel, code);
  const note = h("div", { class: "help", id: "color-note", role: "status" });
  function show(): void {
    const saved = load();
    const color = saved ?? BLUE;
    const preset = PRESETS.find((p) => p.hex === color) ?? PRESETS[0];
    const theme = (document.documentElement.dataset.theme ?? "dark") as Theme;
    for (const s of swatches) s.checked = s.value === (own ? "own" : preset.id);
    mine.style.background = own ? color : "";
    name.textContent = own ? T.settings.ownColor : T.settings.colors[preset.id];
    back.hidden = !saved;
    field.hidden = !own;
    wheel.value = color;
    if (document.activeElement !== code) code.value = color;
    code.classList.remove("bad");
    code.removeAttribute("aria-invalid");
    note.textContent = saved && fit(saved, theme) !== saved ? T.settings.fitted(theme === "light") : "";
  }
  show();
  return h(
    "div",
    { class: "setting stack colors" },
    h("div", {}, h("div", {}, T.settings.color), h("div", { class: "help" }, T.settings.colorHelp)),
    h("div", { class: "swatches" }, h("div", { role: "radiogroup", "aria-label": T.settings.color }, swatches), name, back),
    field,
    note,
  );
}
