import { h } from "../dom";
import { T } from "../text";
import { dayShown } from "./insight-logic";

const NS = "http://www.w3.org/2000/svg";
const W = 800;
const H = 200;
const PAD = 6;

const LABELS = 8;
const DAY_BARS = 45;
const WEEK_BARS = 200;

type Say = (day: string, value: string) => string;
type Bucket = { label: string; short: string; values: number[] };

export const num = (n: number) => Math.round(n).toLocaleString("en-US");
const sum = (v: number[]) => v.reduce((a, b) => a + b, 0);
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

/** The curve with its days below. */
export function plot(days: string[], values: number[], say: Say = T.intel.tip): HTMLElement[] {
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
  return [box, axis];
}

export function line(title: string, days: string[], values: number[], cls: string): HTMLElement {
  return h("section", { class: `panel intel-chart ${cls}` }, h("h2", { class: "row" }, h("span", { class: "grow" }, title), h("span", { class: "big" }, num(last(values)))), plot(days, values));
}

/** One of the two big cards on top of the page: they have the same size. */
export function card(title: string, value: string, tone: string, note: string, sub: string, cls: string, curve: HTMLElement[]): HTMLElement[] {
  return [h("h2", {}, title), h("div", { class: "smart-head" }, h("div", { class: `smart-score ${tone}` }, value), h("div", {}, h("b", {}, note), h("div", { class: "sub" }, sub))), h("div", { class: `twin-plot ${cls}` }, curve)];
}

/** Days, or weeks and months when there are many. */
function buckets(days: string[], daily: Record<string, number[]>, keys: string[]): Bucket[] {
  const n = days.length;
  const size = n <= DAY_BARS ? 1 : n <= WEEK_BARS ? 7 : 30;
  const out: Bucket[] = [];
  for (let end = n; end > 0; end -= size) {
    const start = Math.max(0, end - size);
    const label = size === 1 ? niceDay(days[start]) : `${niceDay(days[start])} – ${niceDay(days[end - 1])}`;
    out.unshift({ label, short: niceDay(days[start]), values: keys.map((k) => sum((daily[k] ?? []).slice(start, end))) });
  }
  return out;
}

/** One bar for each day with a part for each key. `names`: how the keys are called, their colours are the classes `s-<key>`. */
export function stacked(title: string, days: string[], daily: Record<string, number[]>, keys: string[], names: Record<string, string>, show: (n: number) => string = num): HTMLElement {
  const groups = buckets(days, daily, keys);
  const max = Math.max(1, ...groups.map((g) => sum(g.values)));
  const every = Math.ceil(groups.length / LABELS);
  const name = (k: string) => names[k] ?? k;
  const cols = groups.map((g, i) => {
    const lines = keys.map((k, j) => (g.values[j] ? `${name(k)}: ${show(g.values[j])}` : "")).filter(Boolean);
    const all = lines.length > 1 ? [`${g.label}: ${show(sum(g.values))}`] : [g.label];
    return h(
      "div",
      { class: "scol", title: [...all, ...lines].join("\n") },
      h("div", { class: "sstack" }, keys.map((k, j) => (g.values[j] ? h("div", { class: `slab s-${k}`, style: `height:${(g.values[j] / max) * 100}%` }) : null))),
      h("div", { class: "sday" }, dayShown(i, groups.length, every) ? g.short : ""),
    );
  });
  const legend = h("div", { class: "legend" }, keys.map((k) => h("span", {}, h("i", { class: `s-${k}` }), name(k), h("b", {}, show(sum(daily[k] ?? []))))));
  return h("section", { class: "panel intel-chart" }, h("h2", { class: "row" }, h("span", { class: "grow" }, title), h("span", { class: "smax" }, T.intel.top(show(max)))), h("div", { class: "sbars" }, cols), legend);
}
