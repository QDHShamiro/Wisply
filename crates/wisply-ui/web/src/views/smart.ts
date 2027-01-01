import { board, type Compare, type CompareRun, type Mistake, type Smart, type SmartApp, type SmartWeek } from "../api";
import { h, mount } from "../dom";
import { T } from "../text";
import { card, niceDay, plot } from "./chart";
import { alike, change, ends, lasting, perTask, short, type Sum, tone, total } from "./smart-logic";

const COUNTING_MS = 3000;
const RUNNING_MS = 2000;

const signed = (n: number) => (n > 0 ? `+${n}` : n < 0 ? `−${-n}` : "0");

const per100 = (n: number) => n.toFixed(n < 10 ? 1 : 0);

function part(label: string, help: string, first: number | null, now: number | null): HTMLElement {
  const pct = change(first, now);
  const note = first === null || now === null ? T.smart.notCounted : pct === null ? T.smart.wasNone : T.smart.was(per100(first), signed(pct));
  return h("div", { class: "stat", title: help }, h("div", { class: "label" }, label), h("div", { class: "value" }, now === null ? "–" : per100(now)), h("div", { class: `note ${tone(pct, true)}` }, note));
}

function parts(first: SmartWeek, now: SmartWeek): HTMLElement {
  return h("div", { class: "stats" }, part(T.smart.errors, T.smart.errorsHelp, first.errors, now.errors), part(T.smart.again, T.smart.againHelp, first.again, now.again), part(T.smart.stops, T.smart.stopsHelp, first.stops, now.stops));
}

/** What went wrong most often in the last seven days. */
function mistakes(list: Mistake[]): HTMLElement | null {
  if (!list.length) return null;
  const row = (m: Mistake) => {
    const pct = change(m.before, m.now);
    const than = m.before ? T.smart.weekBefore(m.before) : T.smart.isNew;
    return h("div", { class: "source mistake" }, h("div", {}, h("b", {}, m.text.replaceAll("?", "…")), m.help ? h("small", {}, T.smart.help(m.help)) : null), h("span", { class: "source-bar" }, h("span", { class: "s-miss", style: `width:${(100 * m.now) / list[0].now}%` })), h("span", { class: "source-n" }, `${m.now}×`, h("small", { class: tone(pct ?? 100, true) }, than)));
  };
  return h("section", { class: "panel mistakes" }, h("h2", {}, T.smart.often), list.some((m) => m.told) ? h("div", { class: "sub" }, T.smart.told) : null, list.map(row));
}

function head(app: SmartApp): HTMLElement[] {
  const [first, now] = ends(app);
  const before = app.weeks[app.weeks.length - 2];
  const note = first === now ? T.smart.firstWeek : now.score > 100 ? T.smart.better(now.score - 100) : now.score < 100 ? T.smart.worse(100 - now.score) : T.smart.equal;
  const sub = [T.smart.since(niceDay(first.week)), now.running ? T.smart.running : "", before ? T.smart.before(before.score) : ""].filter(Boolean).join(" · ");
  const say = (day: string, value: string) => T.smart.tip(day, value);
  return card(T.smart.title, String(now.score), now.score >= 100 ? "good" : "bad", note, sub, "score", plot(app.weeks.map((w) => w.week), app.weeks.map((w) => w.score), say));
}

/** What stands below the score: its parts, the other AIs and how it is counted. */
function below(d: Smart): (HTMLElement | null)[] {
  const [main, ...rest] = d.apps;
  if (!main) return [];
  const others = rest.map((a) => T.smart.other(T.smart.apps[a.id] ?? a.id, ends(a)[1].score)).join(" · ");
  return [h("h2", {}, T.smart.parts), parts(...ends(main)), h("div", { class: "footnote" }, T.smart.how), others ? h("div", { class: "footnote" }, others) : null, mistakes(d.often)];
}

/** One number of both sides: how far they are apart, and both below. */
function versusTile(label: string, value: string, look: string, a: string, b: string): HTMLElement {
  return h("div", { class: "stat" }, h("div", { class: "label" }, label), h("div", { class: `value ${look}` }, value), h("div", { class: "note" }, T.smart.both(a, b)));
}

function result(all: CompareRun[]): HTMLElement {
  const runs = alike(all);
  const [a, b] = [total(runs.flatMap((r) => r.with)), total(runs.flatMap((r) => r.without))];
  const count = runs.flatMap((r) => r.with).length;
  const [tokens, time] = [change(b.tokens, a.tokens), change(b.ms, a.ms)];
  const percent = (pct: number | null) => (pct === null ? "–" : `${signed(pct)}%`);
  const of = (n: number) => T.smart.of(n, count);
  const cell = (s: Sum, times: number) => h("td", { class: s.solved === times ? "" : "bad" }, `${s.solved}/${times} · ${short(s.tokens / times)} · ${lasting(s.ms / times)}`);
  const last = new Date(runs[runs.length - 1].at * 1000).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" });
  return h(
    "div",
    {},
    h("p", { class: "verdict" }, T.smart.verdict(tokens ?? 0, time ?? 0, a.solved - b.solved)),
    h(
      "div",
      { class: "stats" },
      versusTile(T.smart.solved, of(a.solved), a.solved > b.solved ? "good" : a.solved < b.solved ? "bad" : "", of(a.solved), of(b.solved)),
      versusTile(T.smart.used, percent(tokens), tone(tokens, true), short(a.tokens), short(b.tokens)),
      versusTile(T.smart.time, percent(time), tone(time, true), lasting(a.ms), lasting(b.ms)),
    ),
    h("div", { class: "footnote" }, T.smart.ran(runs.length, last, runs[runs.length - 1].version)),
    h(
      "details",
      {},
      h("summary", {}, T.smart.each),
      h("table", { class: "smart-table" }, h("tr", {}, h("th", {}, T.smart.eachHead), h("th", {}, T.smart.with), h("th", {}, T.smart.without)), perTask(runs).map((t) => h("tr", {}, h("td", {}, T.smart.tasks[t.task] ?? t.task), cell(t.with, t.times), cell(t.without, t.times)))),
    ),
  );
}

function compare(c: Compare, act: (word: string) => void, problem: string): HTMLElement {
  const plan = c.plan ? T.smart.plan(Math.round(c.plan.pct), Math.round(c.plan.age / 60)) : T.smart.noPlan;
  const stopped = problem || c.why || (c.blocked ?? "");
  const button = c.running
    ? h("button", { disabled: c.stopping, onclick: () => act("stop") }, c.stopping ? T.smart.stopping : T.smart.stop)
    : h("button", { class: "primary", disabled: !!c.blocked, onclick: () => act("start") }, T.smart.start);
  return h(
    "section",
    { class: "panel smart-compare" },
    h("h2", { class: "row" }, h("span", { class: "grow" }, T.smart.compare), button),
    c.running ? h("div", { class: "note" }, T.smart.progress(c.done, c.total)) : null,
    c.running ? h("progress", { max: c.total, value: c.done }) : null,
    stopped && !c.running ? h("div", { class: "error" }, stopped) : null,
    c.runs.length ? result(c.runs) : h("div", { class: "empty" }, T.smart.never),
    h("div", { class: "footnote" }, `${T.smart.compareSub} ${plan}`),
  );
}

/** Fills the card of the weekly score, its parts and the comparison; they ask again on their own while something is being counted. */
export function smart(top: HTMLElement, more: HTMLElement, versus: HTMLElement): () => void {
  let live = true;
  let counting = 0;
  const failed = (where: HTMLElement, e: unknown) => live && mount(where, h("div", { class: "error" }, (e as Error).message));
  const week = async () => {
    try {
      const d = await board<Smart>("smart");
      if (!live) return;
      mount(top, ...(d.apps[0] ? head(d.apps[0]) : [h("h2", {}, T.smart.title), h("div", { class: "empty" }, d.counting ? T.smart.counting : T.smart.none)]));
      mount(more, ...below(d));
      if (d.counting) counting = window.setTimeout(() => void week(), COUNTING_MS);
    } catch (e) {
      failed(top, e);
    }
  };
  let asking = 0;
  const again = () => {
    window.clearTimeout(asking);
    asking = window.setTimeout(() => void runs(), RUNNING_MS);
  };
  const runs = async (...words: string[]) => {
    let problem = "";
    try {
      const c = await board<Compare>("compare", ...words).catch((e: Error) => {
        if (!words.length) throw e;
        problem = e.message;
        return board<Compare>("compare");
      });
      if (!live) return;
      mount(versus, compare(c, (word) => void runs(word), problem));
      if (c.running) again();
    } catch (e) {
      failed(versus, e);
    }
  };
  void week();
  void runs();
  return () => {
    live = false;
    window.clearTimeout(counting);
    window.clearTimeout(asking);
  };
}
