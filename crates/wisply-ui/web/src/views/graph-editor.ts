import { h, mount, pick } from "../dom";
import { T } from "../text";
import { NEON } from "./graph-data";
import { LOOKS, copyName, type Design, type Looks } from "./graph-design";

const COLORS_MAX = 12;
const SLIDERS = [["size", 0.5, 2], ["glow", 0, 2], ["motion", 0, 3], ["dust", 0, 3]] as const;
const FREE = { accent: { hole: "#f0a04b", galaxy: "#96aaff", plain: "#96aaff" }, background: { hole: "#0a0a0b", galaxy: "#12141e", plain: "#12141e" } };

type Deeds = { tell: (...argv: string[]) => Promise<void>; close: () => void };

const value = (e: Event) => (e.target as HTMLInputElement).value;

/** The panel that changes the shown design; a built-in one becomes a copy of the user's own first. */
export function editor(looks: Looks, d: Design, deeds: Deeds): HTMLElement {
  const t = T.graph.design;
  const state = h("div", { class: "state bad" }, looks.problem);
  const run = (...argv: string[]) => void deeds.tell("graph", ...argv).catch((e: Error) => mount(state, e.message));
  const set = (key: string, to: string | number) => {
    if (d.own) run("set", d.name, `${key}=${to}`);
    else run("new", copyName(looks, t.copy(d.name)), `from=${d.name}`, `${key}=${to}`);
  };
  const colors = d.colors.length ? d.colors : NEON;
  const recolor = (next: string[]) => set("colors", next.join(","));
  const swatches = colors.map((color, i) =>
    h(
      "span",
      {},
      h("input", { type: "color", value: color, "aria-label": `${t.colors} ${i + 1}`, onchange: (e: Event) => recolor(colors.map((c, k) => (k === i ? value(e) : c))) }),
      colors.length > 1 ? h("button", { type: "button", "aria-label": t.remove, title: t.remove, onclick: () => recolor(colors.filter((_, k) => k !== i)) }, "×") : null,
    ),
  );
  const single = (key: "accent" | "background", label: string) =>
    h(
      "div",
      { class: "row" },
      label,
      h(
        "span",
        { class: "end" },
        d[key] ? h("button", { type: "button", onclick: () => set(key, "") }, t.reset) : null,
        h("input", { type: "color", value: d[key] || FREE[key][d.look], "aria-label": label, onchange: (e: Event) => set(key, value(e)) }),
      ),
    );
  let sure = false;
  const erase = h("button", {
    type: "button",
    class: "danger",
    onclick: () => {
      if (sure) return run("delete", d.name);
      sure = true;
      erase.textContent = t.sure;
    },
  }, t.erase);
  const rename = (e: Event) => {
    const name = value(e).trim();
    if (name && name !== d.name) run("rename", d.name, name);
  };
  return h(
    "div",
    { class: "detail editor" },
    h("button", { type: "button", class: "back", onclick: deeds.close }, `← ${T.graph.back}`),
    h("h3", {}, d.name),
    d.own ? null : h("div", { class: "meta" }, t.builtIn),
    state,
    d.own ? h("label", {}, t.name, h("input", { type: "text", value: d.name, maxlength: 40, spellcheck: "false", onchange: rename })) : null,
    h("div", { class: "row" }, t.look, pick(LOOKS.map((look) => ({ value: look, label: t.looks[look] })), d.look, (look) => set("look", look))),
    h("h2", {}, t.colors),
    h(
      "div",
      { class: "colors" },
      swatches,
      colors.length < COLORS_MAX ? h("button", { type: "button", "aria-label": t.add, title: t.add, onclick: () => recolor([...colors, NEON[colors.length % NEON.length]]) }, "+") : null,
      d.colors.length ? h("button", { type: "button", onclick: () => recolor([]) }, t.reset) : null,
    ),
    d.look === "plain" ? null : single("accent", t.accent[d.look]),
    single("background", t.background),
    SLIDERS.filter(([key]) => d.look !== "plain" || key === "size").map(([key, min, max]) =>
      h("label", {}, t.sizes[key], h("input", { type: "range", min, max, step: 0.1, value: d[key], onchange: (e: Event) => set(key, value(e)) })),
    ),
    d.own ? erase : null,
    h("div", { class: "faint" }, t.ask),
  );
}
