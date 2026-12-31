import { board, type IntelData } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { T } from "../text";
import { card, last, line, niceDay, num, plot, stacked } from "./chart";
import { smart } from "./smart";

const RANGE_KEY = "wisply.intel";
const RANGES = ["7", "30", "90", "all"];
const LEARN = ["remembered", "learned", "vault", "claude", "lessons", "routines"];
const WORK = ["sessions", "done", "bugs", "ideas"];

function delta(w: [number, number] | undefined): string {
  return T.intel.week(...(w ?? [0, 0]));
}

function tile(label: string, value: string, note: string, extra = "", cls = ""): HTMLElement {
  return h("div", { class: `stat ${cls}` }, h("div", { class: "label" }, label), h("div", { class: "value" }, value), h("div", { class: "note" }, note), extra ? h("div", { class: "note" }, extra) : null);
}

function knows(d: IntelData): HTMLElement[] {
  const today = last(d.gain);
  const best = today > 0 && today >= d.best ? T.intel.newHigh : d.best ? T.intel.best(num(d.best), niceDay(d.best_day)) : "";
  return card(T.intel.score, num(last(d.score)), "", delta(d.weeks.score), best, "knowledge", plot(d.days, d.score));
}

function tiles(d: IntelData): HTMLElement {
  const t = d.totals;
  const rate = t.ups + t.downs ? Math.round((t.ups / (t.ups + t.downs)) * 100) : 0;
  return h(
    "div",
    { class: "stats" },
    tile(T.intel.knowledge, num(last(d.knowledge)), delta(d.weeks.knowledge), T.intel.knowledgeNote(t.notes ?? 0)),
    tile(T.intel.lessons, num(t.lessons ?? 0), T.intel.lessonsNote(t.ups ?? 0, t.downs ?? 0), rate ? T.intel.rate(rate) : delta(d.weeks.lessons)),
    tile(T.intel.routines, num(t.routines ?? 0), T.intel.routinesNote(t.routine_runs ?? 0, t.routine_ok ?? 0), delta(d.weeks.routines)),
    tile(T.intel.done, num(t.done ?? 0), T.intel.doneNote(t.found ?? 0), delta(d.weeks.done)),
  );
}

const empty = (d: IntelData) => !last(d.score) && !d.totals.notes;

function content(d: IntelData): HTMLElement[] {
  if (empty(d)) return [];
  const t = d.totals;
  const points = d.points.map(([k, w]) => `${w} × ${T.intel.series[k] ?? k}`).join(" + ");
  return [
    tiles(d),
    h("div", { class: "intel-pair" }, line(T.intel.knowledgeChart, d.days, d.knowledge, "knowledge"), line(T.intel.gainChart, d.days, d.gain, "gain")),
    stacked(T.intel.daily, d.days, d.daily, LEARN, T.intel.series),
    stacked(T.intel.work, d.days, d.daily, WORK, T.intel.series),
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
  const [versus, works, known, more] = [h("div", {}), h("section", { class: "panel twin" }), h("section", { class: "panel twin" }), h("div", { class: "smart-more" })];
  const fold = h("details", { class: "fold" }, h("summary", {}, T.intel.details), body);
  const load = async () => {
    const mine = ++ask;
    mount(seg, ...RANGES.map((r) => h("button", { class: r === range ? "on" : "", "aria-pressed": String(r === range), onclick: () => pickRange(r) }, T.intel.ranges[r])));
    try {
      const d = await board<IntelData>("intelligence", range);
      if (!live || mine !== ask) return;
      mount(known, ...(empty(d) ? [h("h2", {}, T.intel.score), h("div", { class: "empty" }, T.intel.none)] : knows(d)));
      mount(body, ...content(d));
      fold.hidden = empty(d);
    } catch (e) {
      if (live && mine === ask) mount(known, h("div", { class: "error" }, (e as Error).message));
    }
  };
  const pickRange = (r: string) => {
    range = r;
    localStorage.setItem(RANGE_KEY, r);
    void load();
  };
  mount(view, h("div", { class: "page intel" }, h("div", { class: "row head" }, heading("intelligence"), seg), versus, h("div", { class: "twins" }, works, known), more, fold));
  const stop = smart(works, more, versus);
  await load();
  return () => {
    stop();
    live = false;
  };
}
