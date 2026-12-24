import { h } from "../dom";
import { T } from "../text";

const NS = "http://www.w3.org/2000/svg";
const W = 800;
const H = 200;
const PAD = 6;

type Say = (day: string, value: string) => string;

export const num = (n: number) => Math.round(n).toLocaleString("en-US");
export const last = (v: number[]) => v[v.length - 1] ?? 0;

function svg<K extends keyof SVGElementTagNameMap>(tag: K, attrs: Record<string, string | number>): SVGElementTagNameMap[K] {
  const el = document.createElementNS(NS, tag);
  for (const [k, v] of Object.entries(attrs)) el.setAttribute(k, String(v));
  return el;
}

export function niceDay(day: string | undefined | null): string {
  const [y, m, d] = (day ?? "").split("-").map(Number);
  if (!y || !m || !d) return day ?? "";
  return new Date(y, m - 1, d).toLocaleDateString("en-US", { month: "short", day: "numeric" });
}

function hover(box: HTMLElement, days: string[], values: number[], at: (i: number) => [number, number], say: Say): void {
  const mark = h("div", { class: "mark" });
  const tip = h("div", { class: "tip" });
  box.append(mark, tip);
  box.addEventListener("mousemove", (e) => {
    const r = box.getBoundingClientRect();
    const i = Math.max(0, Math.min(values.length - 1, Math.round(((e.clientX - r.left) / r.width) * (values.length - 1))));
    const [x, y] = at(i);
    mark.style.left = `${(x / W) * 100}%`;
    mark.style.top = `${(y / H) * 100}%`;
    tip.style.left = `${Math.min(80, Math.max(0, (x / W) * 100 - 8))}%`;
    tip.textContent = say(niceDay(days[i]), num(values[i] ?? 0));
    box.classList.add("hover");
  });
  box.addEventListener("mouseleave", () => box.classList.remove("hover"));
}

export function line(title: string, days: string[], values: number[], cls: string, say: Say = T.intel.tip): HTMLElement {
  const max = Math.max(1, ...values);
  const min = Math.min(...values);
  const lo = min === max ? 0 : Math.max(0, min - (max - min) * 0.15);
  const x = (i: number) => (values.length < 2 ? W / 2 : (i / (values.length - 1)) * W);
  const y = (v: number) => H - PAD - ((v - lo) / (max - lo || 1)) * (H - 2 * PAD);
  const pts = values.map((v, i) => `${x(i).toFixed(1)},${y(v).toFixed(1)}`).join(" ");
  const chart = svg("svg", { viewBox: `0 0 ${W} ${H}`, preserveAspectRatio: "none", class: "line" });
  chart.append(svg("polygon", { points: `0,${H} ${pts} ${W},${H}`, class: "area" }), svg("polyline", { points: pts, class: "stroke", "vector-effect": "non-scaling-stroke" }));
  const box = h("div", { class: "plot" }, chart, h("span", { class: "ymax" }, num(max)), h("span", { class: "ymin" }, num(lo)));
  hover(box, days, values, (i) => [x(i), y(values[i] ?? 0)], say);
  const axis = h("div", { class: "axis" }, h("span", {}, niceDay(days[0])), h("span", {}, niceDay(days[days.length - 1])));
  return h("section", { class: `panel intel-chart ${cls}` }, h("h2", { class: "row" }, h("span", { class: "grow" }, title), h("span", { class: "big" }, num(last(values)))), box, axis);
}
