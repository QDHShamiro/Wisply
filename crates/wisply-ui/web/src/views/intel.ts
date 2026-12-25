import { board, type IntelData } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { T } from "../text";
import { last, line, niceDay, num } from "./chart";
import { dayShown } from "./insight-logic";
import { smart } from "./smart";

const RANGE_KEY = "wisply.intel";
const RANGES = ["7", "30", "90", "all"];
const LEARN = ["remembered", "learned", "vault", "claude", "lessons", "routines"];
const WORK = ["sessions", "done", "bugs", "ideas"];
const LABELS = 8;
const DAY_BARS = 45;
const WEEK_BARS = 200;

type Bucket = { label: string; short: string; values: number[] };

const sum = (v: number[]) => v.reduce((a, b) => a + b, 0);

function delta(w: [number, number] | undefined): string {
  const [n, prev] = w ?? [0, 0];
  return T.intel.week(n, prev);
}

function tile(label: string, value: string, note: string, extra = "", cls = ""): HTMLElement {
  return h("div", { class: `stat ${cls}` }, h("div", { class: "label" }, label), h("div", { class: "value" }, value), h("div", { class: "note" }, note), extra ? h("div", { class: "note" }, extra) : null);
}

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

function column(g: Bucket, keys: string[], max: number, showDay: boolean): HTMLElement {
  const lines = keys.map((k, j) => (g.values[j] ? `${T.intel.series[k] ?? k}: ${num(g.values[j])}` : "")).filter(Boolean);
  return h(
    "div",
    { class: "scol", title: [g.label, ...lines].join("\n") },
    h("div", { class: "sstack" }, keys.map((k, j) => (g.values[j] ? h("div", { class: `seg s-${k}`, style: `height:${(g.values[j] / max) * 100}%` }) : null))),
    h("div", { class: "sday" }, showDay ? g.short : ""),
  );
}

function stacked(title: string, days: string[], daily: Record<string, number[]>, keys: string[]): HTMLElement {
  const groups = buckets(days, daily, keys);
  const max = Math.max(1, ...groups.map((g) => sum(g.values)));
  const every = Math.ceil(groups.length / LABELS);
  const cols = groups.map((g, i) => column(g, keys, max, dayShown(i, groups.length, every)));
  const legend = h("div", { class: "legend" }, keys.map((k) => h("span", {}, h("i", { class: `s-${k}` }), T.intel.series[k] ?? k, h("b", {}, num(sum(daily[k] ?? []))))));
  return h("section", { class: "panel intel-chart" }, h("h2", {}, title), h("div", { class: "sbars" }, cols), legend);
}

function tiles(d: IntelData): HTMLElement {
  const t = d.totals;
  const today = last(d.gain);
  const high = today > 0 && today >= d.best;
  const best = high ? T.intel.newHigh : d.best ? T.intel.best(num(d.best), niceDay(d.best_day)) : "";
  const rate = t.ups + t.downs ? Math.round((t.ups / (t.ups + t.downs)) * 100) : 0;
  return h(
    "div",
    { class: "stats intel-stats" },
    tile(T.intel.score, num(last(d.score)), delta(d.weeks.score), best, high ? "good" : "accent"),
    tile(T.intel.knowledge, num(last(d.knowledge)), delta(d.weeks.knowledge), T.intel.knowledgeNote(t.notes ?? 0)),
    tile(T.intel.lessons, num(t.lessons ?? 0), T.intel.lessonsNote(t.ups ?? 0, t.downs ?? 0), rate ? T.intel.rate(rate) : delta(d.weeks.lessons)),
    tile(T.intel.routines, num(t.routines ?? 0), T.intel.routinesNote(t.routine_runs ?? 0, t.routine_ok ?? 0), delta(d.weeks.routines)),
    tile(T.intel.done, num(t.done ?? 0), T.intel.doneNote(t.found ?? 0), delta(d.weeks.done)),
  );
}

function content(d: IntelData): HTMLElement[] {
  const t = d.totals;
  if (!last(d.score) && !t.notes) return [h("div", { class: "empty" }, T.intel.none)];
  const points = d.points.map(([k, w]) => `${w} × ${T.intel.series[k] ?? k}`).join(" + ");
  return [
    tiles(d),
    line(T.intel.growth, d.days, d.score, "score"),
    h("div", { class: "intel-pair" }, line(T.intel.knowledgeChart, d.days, d.knowledge, "knowledge"), line(T.intel.gainChart, d.days, d.gain, "gain")),
    stacked(T.intel.daily, d.days, d.daily, LEARN),
    stacked(T.intel.work, d.days, d.daily, WORK),
    h("div", { class: "footnote" }, T.intel.recallNote(t.hits ?? 0, t.recalled ?? 0, t.notes ?? 0)),
    h("div", { class: "footnote" }, T.intel.how(points)),
  ];
}

export async function intel(view: HTMLElement): Promise<() => void> {
  let range = RANGES.find((r) => r === localStorage.getItem(RANGE_KEY)) ?? "30";
  let live = true;
  let ask = 0;
  const seg = h("div", { class: "seg" });
  const body = h("div", { class: "intel-body" });
  const top = h("div", { class: "smart-top" });
  const load = async () => {
    const mine = ++ask;
    mount(seg, ...RANGES.map((r) => h("button", { class: r === range ? "on" : "", "aria-pressed": String(r === range), onclick: () => pickRange(r) }, T.intel.ranges[r])));
    try {
      const d = await board<IntelData>("intelligence", range);
      if (live && mine === ask) mount(body, ...content(d));
    } catch (e) {
      if (live && mine === ask) mount(body, h("div", { class: "error" }, (e as Error).message));
    }
  };
  const pickRange = (r: string) => {
    range = r;
    localStorage.setItem(RANGE_KEY, r);
    void load();
  };
  mount(view, h("div", { class: "page intel" }, h("div", { class: "row head" }, heading("intelligence", T.intel.title, T.intel.sub)), top, h("div", { class: "row head intel-old" }, h("div", { class: "grow" }, h("h2", {}, T.intel.old), h("div", { class: "sub" }, T.intel.oldSub)), seg), body));
  const stop = smart(top);
  await load();
  return () => {
    stop();
    live = false;
  };
}
