import { board, type Compare, type CompareRow, type CompareRun, type Smart, type SmartApp, type SmartWeek } from "../api";
import { h, mount } from "../dom";
import { T } from "../text";
import { line, niceDay } from "./chart";
import { change, ends, lasting, open, short, tone, total } from "./smart-logic";

const COUNTING_MS = 3000;
const RUNNING_MS = 2000;

const signed = (n: number) => (n > 0 ? `+${n}` : String(n));

function part(label: string, first: number, now: number, show: (n: number) => string, less: boolean): HTMLElement {
  const pct = change(first, now);
  return h("div", { class: "stat" }, h("div", { class: "label" }, label), h("div", { class: "value" }, show(now)), h("div", { class: `note ${tone(pct, less)}` }, pct === null ? T.smart.wasNone : T.smart.was(show(first), signed(pct))));
}

const per100 = (n: number) => n.toFixed(n < 10 ? 1 : 0);

function parts(first: SmartWeek, now: SmartWeek): HTMLElement {
  return h(
    "div",
    { class: "stats" },
    part(T.smart.errors, first.errors, now.errors, per100, true),
    part(T.smart.again, first.again, now.again, per100, true),
    part(T.smart.tokens, first.tokens, now.tokens, short, true),
    first.looks || now.looks ? part(T.smart.looks, first.looks, now.looks, per100, false) : null,
  );
}

function head(app: SmartApp, at: number): HTMLElement {
  const [first, now] = ends(app);
  const before = app.weeks[app.weeks.length - 2];
  const note = app.weeks.length < 2 ? T.smart.firstWeek : now.score > 100 ? T.smart.better(now.score - 100) : now.score < 100 ? T.smart.worse(100 - now.score) : T.smart.equal;
  return h(
    "section",
    { class: "panel smart" },
    h(
      "div",
      { class: "smart-head" },
      h("div", { class: `smart-score ${now.score >= 100 ? "good" : "bad"}` }, String(now.score)),
      h("div", {}, h("b", {}, note), h("div", { class: "sub" }, T.smart.since(niceDay(first.week)), open(now.week, at) ? ` · ${T.smart.running}` : "", before ? ` · ${T.smart.before(before.score)}` : "")),
    ),
    parts(first, now),
  );
}

function others(apps: SmartApp[]): HTMLElement {
  return h("div", { class: "footnote" }, apps.map((a) => T.smart.other(T.smart.apps[a.id] ?? a.id, ends(a)[1].score)).join(" · "));
}

function score(d: Smart): HTMLElement[] {
  const [main, ...rest] = d.apps;
  if (!main) return [h("div", { class: "panel empty" }, d.counting ? T.smart.counting : T.smart.none)];
  const weeks = main.weeks;
  return [
    head(main, d.now),
    ...(weeks.length > 1 ? [line(T.smart.chart(T.smart.apps[main.id] ?? main.id), weeks.map((w) => w.week), weeks.map((w) => w.score), "score", T.smart.tip)] : []),
    ...(rest.length ? [others(rest)] : []),
    h("div", { class: "footnote" }, T.smart.how),
  ];
}

function cell(r: CompareRow | undefined): HTMLElement {
  return h("td", { class: r?.ok ? "good" : "bad" }, r ? `${r.ok ? "✓" : "✗"} ${short(r.tokens)} · ${lasting(r.ms)}` : "–");
}

function result(run: CompareRun): HTMLElement {
  const [a, b] = [total(run.with), total(run.without)];
  const row = (label: string, x: number, y: number, show: (n: number) => string, less: boolean) => {
    const pct = change(y, x);
    return h("tr", { class: "sum" }, h("td", {}, label), h("td", {}, show(x)), h("td", {}, show(y)), h("td", { class: tone(pct, less) }, pct === null ? "–" : `${signed(pct)} %`));
  };
  const count = run.with.length;
  const names = run.with.map((r) => h("tr", {}, h("td", {}, T.smart.tasks[r.task] ?? r.task), cell(r), cell(run.without.find((o) => o.task === r.task)), h("td", {})));
  return h(
    "div",
    {},
    h(
      "table",
      { class: "smart-table" },
      h("tr", {}, h("th", {}, T.smart.ran(new Date(run.at * 1000).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" }))), h("th", {}, T.smart.with), h("th", {}, T.smart.without), h("th", {}, "")),
      row(T.smart.solved, a.solved, b.solved, (n) => `${n} / ${count}`, false),
      row(T.smart.used, a.tokens, b.tokens, short, true),
      row(T.smart.time, a.ms, b.ms, lasting, true),
    ),
    h("details", {}, h("summary", {}, T.smart.each), h("table", { class: "smart-table" }, names)),
  );
}

function compare(c: Compare, act: (word: string) => void, problem: string): HTMLElement {
  const last = c.runs[c.runs.length - 1];
  const plan = c.plan ? T.smart.plan(Math.round(c.plan.pct), Math.round(c.plan.age / 60)) : T.smart.noPlan;
  const stopped = problem || c.why || (c.blocked ?? "");
  const button = c.running
    ? h("button", { disabled: c.stopping, onclick: () => act("stop") }, c.stopping ? T.smart.stopping : T.smart.stop)
    : h("button", { class: "primary", disabled: !!c.blocked, onclick: () => act("start") }, T.smart.start);
  return h(
    "section",
    { class: "panel smart-compare" },
    h("h2", { class: "row" }, h("span", { class: "grow" }, T.smart.compare), button),
    h("div", { class: "sub" }, T.smart.compareSub),
    h("div", { class: "note" }, c.running ? T.smart.progress(c.done, c.total) : plan),
    c.running ? h("progress", { max: c.total, value: c.done }) : null,
    stopped && !c.running ? h("div", { class: "error" }, stopped) : null,
    last ? result(last) : null,
  );
}

/** The weekly score and the comparison; they ask again on their own while something is being counted. */
export function smart(box: HTMLElement): () => void {
  const [top, below] = [h("div", {}), h("div", {})];
  let live = true;
  let counting = 0;
  const failed = (where: HTMLElement, e: unknown) => live && mount(where, h("div", { class: "error" }, (e as Error).message));
  const week = async () => {
    try {
      const d = await board<Smart>("smart");
      if (!live) return;
      mount(top, ...score(d));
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
      mount(below, compare(c, (word) => void runs(word), problem));
      if (c.running) again();
    } catch (e) {
      failed(below, e);
    }
  };
  mount(box, top, below);
  void week();
  void runs();
  return () => {
    live = false;
    window.clearTimeout(counting);
    window.clearTimeout(asking);
  };
}
