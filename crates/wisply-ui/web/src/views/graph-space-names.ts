import { T } from "../text";
import { brief } from "./graph-names";
import { project, type Pose } from "./graph-space-layout";

const LINE = 16;
const GLYPH = 7;
const PAD = 14;
const HOME_AT = [0, -5.2, 0];

export type Area = { name: string; count: number; at: number[]; hub: string };
export type Names = (camera: Pose, wide: number, tall: number, want: number[], forced: number) => void;

function pill(layer: HTMLElement, cls: string, title: string, under: string, run: () => void): HTMLElement {
  const el = document.createElement("button");
  el.className = cls;
  const name = document.createElement("b");
  name.textContent = title;
  el.append(name);
  if (under) {
    const small = document.createElement("small");
    small.textContent = under;
    el.append(small);
  }
  el.addEventListener("click", run);
  layer.append(el);
  return el;
}

/** The website's signs: one per big group, "Home" under the hole, and names for the lit stars. */
export function names(layer: HTMLElement, at: Float32Array, label: (i: number) => string, areas: Area[], pick: (hub: string | null) => void): Names {
  const signs = areas.map((a) => ({ el: pill(layer, "area", a.name, T.graph.stars(a.count), () => pick(a.hub)), at: new Float32Array(a.at) }));
  signs.push({ el: pill(layer, "home", T.graph.home, "", () => pick(null)), at: new Float32Array(HOME_AT) });
  const tags = new Map<number, HTMLElement>();
  const tag = (i: number, text: string) => {
    let el = tags.get(i);
    if (!el) {
      el = document.createElement("span");
      el.textContent = text;
      tags.set(i, el);
      layer.append(el);
    }
    return el;
  };
  return (camera, wide, tall, want, forced) => {
    for (const sign of signs) {
      const p = project(camera, sign.at, 0, wide, tall);
      const seen = p !== null && p[0] > 0 && p[0] < wide && p[1] > 0 && p[1] < tall;
      sign.el.hidden = !seen;
      if (p) sign.el.style.transform = `translate(${p[0]}px, ${p[1]}px) translate(-50%, -50%)`;
    }
    const boxes: [number, number, number][] = [];
    const used = new Set<number>();
    want.forEach((i, rank) => {
      if (used.has(i)) return;
      const p = project(camera, at, i, wide, tall);
      if (!p || p[0] < 0 || p[0] > wide || p[1] < 0 || p[1] > tall) return;
      const text = brief(label(i));
      const len = text.length * GLYPH + PAD;
      if (rank >= forced && boxes.some(([x, y, w]) => Math.abs(y - p[1]) < LINE && p[0] < x + w && x < p[0] + len)) return;
      boxes.push([p[0], p[1], len]);
      used.add(i);
      tag(i, text).style.transform = `translate(${Math.round(p[0] + 9)}px, ${Math.round(p[1] - 8)}px)`;
    });
    for (const [i, el] of tags) {
      if (used.has(i)) continue;
      el.remove();
      tags.delete(i);
    }
  };
}
