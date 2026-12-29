import { h, mount } from "../dom";
import { T } from "../text";
import type { Plan } from "./session-data";

const KEY = "wisply.usage.off";
/** The programs that tell how much of a plan is used. */
const AIS = [
  ["claude", "Claude"],
  ["codex", "Codex"],
];
const HIGH = 80;
const W = T.sessions.usage;

/** What the user does not want to see: an AI, or one limit of it as "claude/week". */
function unwanted(): Set<string> {
  try {
    return new Set(JSON.parse(localStorage.getItem(KEY) ?? "[]") as string[]);
  } catch {
    return new Set();
  }
}

export const usageArgs = (byHand = false): string[] => {
  const off = unwanted();
  const without = [...off].filter((id) => !id.includes("/")).map((id) => `-${id}`);
  return [`--usage=${["all", ...without].join(",")}`, ...(byHand ? ["--now"] : [])];
};

export const partName = (p: Plan["parts"][number]) => W.parts[p.key] ?? (p.key.startsWith("model ") ? W.model(p.name) : p.name || W.limit);
export const at = (t: number) => new Date(t * 1000).toLocaleString("en-GB", { weekday: "short", hour: "2-digit", minute: "2-digit" });

/** How much of the plans is used, and which of them stand here. `renew` asks the programs again. */
export function usageBox(renew: () => Promise<void>): { el: HTMLElement; draw: (plans?: Plan[]) => void } {
  let plans: Plan[] = [];
  let setting = false;
  let asked = false;
  let drawn = "";
  /** How full each bar stood, so that it moves on from there. */
  const stood = new Map<string, number>();
  const el = h("section", { class: "ses-plan", "aria-label": W.title });
  const again = async () => {
    asked = true;
    paint();
    await renew();
    asked = false;
    paint();
  };
  const toggle = (key: string) => {
    const off = unwanted();
    if (!off.delete(key)) off.add(key);
    localStorage.setItem(KEY, JSON.stringify([...off]));
    paint();
    void renew();
  };
  const choice = (key: string, name: string, on: boolean, inner = false) => h("button", { type: "button", role: "switch", class: inner ? "inner" : "", "aria-checked": String(on), "data-key": key, onclick: () => toggle(key) }, name);
  const paint = () => {
    const off = unwanted();
    const shown = plans.filter((p) => !off.has(p.ai)).map((p) => ({ ...p, parts: p.parts.filter((x) => !off.has(`${p.ai}/${x.key}`)) }));
    const now = Date.now() / 1000;
    const old = (p: Plan) => (p.asking || asked ? W.asking : p.at ? W.updated(now - p.at) : W.nothing);
    const state = JSON.stringify([setting, [...off], shown, shown.map(old), plans.length]);
    if (state === drawn) return;
    drawn = state;
    const focus = (document.activeElement as HTMLElement | null)?.dataset.key;
    const bars = shown.map((p) => [
      h("div", { class: "of" }, h("b", {}, p.name), h("small", {}, old(p))),
      ...p.parts.map((x) => h("div", { class: x.used >= HIGH ? "part high" : "part", title: W.help(x.used, at(x.reset)) }, h("span", { class: "ellipsis" }, partName(x)), h("progress", { max: 100, value: stood.get(`${p.ai}/${x.key}`) ?? 0, "data-bar": `${p.ai}/${x.key}`, "aria-label": partName(x) }), h("span", {}, `${x.used}%`), h("small", {}, W.reset(at(x.reset))))),
    ]);
    const known = new Map([...AIS, ...plans.map((p) => [p.ai, p.name])].map(([id, name]) => [id, name]));
    const choices = [...known].sort(([a], [b]) => a.localeCompare(b)).flatMap(([id, name]) => [
      choice(id, name, !off.has(id)),
      ...(off.has(id) ? [] : (plans.find((p) => p.ai === id)?.parts ?? []).map((x) => choice(`${id}/${x.key}`, partName(x), !off.has(`${id}/${x.key}`), true))),
    ]);
    mount(
      el,
      h(
        "header",
        {},
        h("span", { class: "ellipsis" }, W.title),
        shown.length && !setting ? h("button", { type: "button", "data-key": "again", title: W.againHelp, onclick: () => void again() }, W.again) : null,
        h("button", { type: "button", "data-key": "set", "aria-expanded": String(setting), title: W.setHelp, onclick: () => ((setting = !setting), paint()) }, setting ? W.done : W.set),
      ),
      ...(setting ? [h("small", {}, W.choose), ...choices] : bars.length ? bars.flat() : [h("small", {}, [...known.keys()].some((id) => !off.has(id)) ? W.nothing : W.allOff)]),
    );
    const used = new Map<string, number>(shown.flatMap((p) => p.parts.map((x) => [`${p.ai}/${x.key}`, x.used] as const)));
    // The bar has to be there with its old value before the new one can move it.
    void el.offsetWidth;
    for (const bar of el.querySelectorAll<HTMLProgressElement>("[data-bar]")) {
      const key = bar.dataset.bar ?? "";
      bar.value = used.get(key) ?? 0;
      stood.set(key, bar.value);
    }
    if (focus) el.querySelector<HTMLElement>(`[data-key="${CSS.escape(focus)}"]`)?.focus();
  };
  paint();
  return {
    el,
    draw(next) {
      plans = next ?? [];
      paint();
    },
  };
}
