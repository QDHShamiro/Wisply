import { board, plain, type Savers, type TokenData } from "../api";
import { every, h, mount } from "../dom";
import { heading } from "../guide";
import { T } from "../text";
import { niceDay, stacked } from "./chart";
import { models, rows } from "./savers";
import { pct, short, stat } from "./side";
import { dollars, filled, less, money, RANGES, type Range, sum, sums } from "./token-logic";

const RANGE_KEY = "wisply.tokens";
/** The numbers go up while the page is open. */
const FRESH_MS = 30_000;
const W = T.tokens;

const roughly = (d: Savers): string => (d.rows.some((r) => !r.exact && r.saved) ? W.about : "");

/** The answer of the page: what was used, what that saved, and both in one bar. */
function sumUp(d: Savers): HTMLElement {
  const { used, saved } = sums(d.days, d.savers.length);
  const all = sum(saved);
  const about = roughly(d);
  const usd = d.price === null ? 0 : dollars(all, d.price);
  const big = (kind: string, label: string, value: string, note: string, help = "") => h("div", { class: `sum-part ${kind}`, title: help }, h("h2", {}, h("i", { class: `s-${kind}` }), label), h("b", {}, value), h("p", {}, note));
  const wide = (n: number) => `flex-grow:${n}`;
  return h(
    "section",
    { class: "panel sum-up" },
    h("div", { class: "sum-parts" }, big("used", W.used, short(used), W.usedBy, W.usedHelp), big("saved", W.saved, `${about}${short(all)}`, usd >= 0.01 ? W.worth(money(usd)) : W.savedBy, W.worthHelp)),
    used + all ? h("div", { class: "sum-bar", role: "img", "aria-label": W.bar(short(used), short(all)) }, used ? h("span", { class: "s-used", style: wide(used) }) : null, all ? h("span", { class: "s-saved", style: wide(all) }) : null) : null,
    h("p", { class: "sum-say" }, all ? W.say(`${about}${short(used + all)}`, less(used, all)) : W.nothing),
  );
}

function perDay(d: Savers, range: Range): HTMLElement | null {
  if (range === "today") return null;
  const days = filled(d.days, d.today, range, d.savers.length);
  return stacked(W.perDay, days.map((x) => x.date), { used: days.map((x) => x.used), saved: days.map((x) => sum(x.saved)) }, ["used", "saved"], { used: W.used, saved: W.saved }, short);
}

/** What the savings come from, the biggest first. */
function sources(d: Savers): HTMLElement | null {
  const { saved } = sums(d.days, d.savers.length);
  const list = d.savers.map((id, i) => ({ id, n: saved[i], exact: d.rows.find((r) => r.id === id)?.exact ?? false })).filter((s) => s.n > 0).sort((a, b) => b.n - a.n);
  if (!list.length) return null;
  return h(
    "section",
    { class: "panel" },
    h("h2", {}, W.sources),
    list.map((s) => h("div", { class: "source" }, h("div", {}, h("b", {}, W.savers[s.id]?.[0] ?? s.id), h("small", {}, W.savers[s.id]?.[1] ?? "")), h("span", { class: "source-bar" }, h("span", { class: "s-saved", style: `width:${(100 * s.n) / list[0].n}%` })), h("span", { class: "source-n" }, `${s.exact ? "" : W.about}${short(s.n)}`))),
  );
}

type Row = { runs: number; used: number; without: number | null; saved: number | null };
function table(title: string, label: string, list: (Row & { name: HTMLElement })[]): HTMLElement {
  const most = Math.max(1, ...list.map((r) => r.without ?? r.used));
  return h(
    "section",
    { class: "panel" },
    h("h2", {}, title),
    h(
      "div",
      { class: "krows" },
      h("div", { class: "krow head" }, h("span", {}, label), h("span", {}, W.runs), h("span", {}, W.used), h("span", {}, W.without), h("span", {}, W.saved), h("span", {})),
      list.map((r) =>
        h(
          "div",
          { class: "krow" },
          r.name,
          h("span", {}, r.runs.toLocaleString("en-US")),
          h("span", {}, short(r.used)),
          h("span", { class: "faint" }, r.without === null ? "–" : short(r.without)),
          h("span", { class: r.saved ? "good" : "faint" }, r.saved === null ? "–" : `${short(r.saved)} · ${pct(r.saved, r.without ?? 0)}%`),
          h("span", { class: "meter" }, h("span", { class: "used", style: `width:${(100 * r.used) / most}%` }), r.saved ? h("span", { class: "saved", style: `width:${(100 * r.saved) / most}%` }) : null),
        ),
      ),
    ),
  );
}

function facts(d: TokenData): HTMLElement | null {
  const lines = [
    d.scripts ? W.scripts(d.scripts.steps, short(d.scripts.kept)) : "",
    d.routines ? W.routines(d.routines.runs, short(d.routines.saved)) : "",
    d.brain ? W.brain(d.brain.snaps, short(d.brain.saved)) : "",
    d.trimmed ? W.trimmed(short(d.trimmed.tokens), d.trimmed.since?.slice(5) ?? "") : "",
    d.about ? W.rough(niceDay(d.about)) : "",
    d.gap ?? "",
  ].filter(Boolean);
  return lines.length ? h("ul", { class: "facts" }, lines.map((l) => h("li", {}, l))) : null;
}

function commands(d: TokenData): (HTMLElement | null)[] {
  if (!d.runs) return [h("div", { class: "empty" }, W.none)];
  const first = (s: string) => s.charAt(0).toUpperCase() + s.slice(1);
  return [
    h("div", { class: "stats" }, stat(W.saved, `${W.about}${short(d.saved)}`, W.savedNote(pct(d.saved, d.without)), "good"), stat(W.used, short(d.used), W.usedNote), stat(W.without, `${W.about}${short(d.without)}`, W.withoutNote), stat(W.commands, d.runs.toLocaleString("en-US"), "")),
    table(W.byKind, W.kind, d.groups.map((g) => ({ ...g, name: h("span", { class: "name" }, first(g.name)) }))),
    d.cmds?.length ? table(W.every, W.cmd, d.cmds.map((c) => ({ ...c, name: h("code", { class: "name" }, c.cmd) }))) : null,
    facts(d),
    h("p", { class: "footnote" }, W.how(d.page.toLocaleString("en-US"), d.screenshot.toLocaleString("en-US"), d.video.toLocaleString("en-US"))),
  ];
}

/** Everything behind the numbers. It is read only once it is opened, and again after the range changed. */
function details(fill: () => Promise<(Node | null)[]>): { el: HTMLDetailsElement; stale(): void } {
  const body = h("div", {});
  let old = true;
  const load = async () => {
    if (!old || !el.open) return;
    old = false;
    mount(body, h("p", { class: "faint" }, W.loading));
    mount(body, ...(await fill().catch((e: Error) => [h("div", { class: "error" }, e.message)])));
  };
  const el = h("details", { class: "fold", ontoggle: () => void load() }, h("summary", {}, W.details), body) as HTMLDetailsElement;
  return { el, stale: () => ((old = true), void load()) };
}

export async function tokens(view: HTMLElement): Promise<() => void> {
  let range = RANGES.find((r) => r === localStorage.getItem(RANGE_KEY)) ?? "7";
  let [ask, drawn] = [0, ""];
  let [gone, asking] = [false, false];
  let newest: Savers | null = null;
  const seg = h("div", { class: "seg" });
  const body = h("div", { class: "tokens" }, h("p", { class: "faint" }, W.loading));
  const more = details(async () => {
    const own = await board<TokenData>("tokens", range);
    const chats = h("button", { type: "button", onclick: async () => {
      mount(sessions, h("p", { class: "faint" }, W.slow));
      const text = await plain("tokens", "claude", range === "today" ? "1" : range === "all" ? "90" : range).catch((e: Error) => e.message);
      mount(sessions, h("pre", { class: "out" }, text));
    } }, W.where);
    const sessions = h("div", {}, chats);
    return [newest ? models(newest) : null, newest ? rows(newest) : null, h("h2", {}, W.own), ...commands(own), sessions, h("p", { class: "footnote" }, h("a", { href: "#/headroom", class: "link" }, W.headroom))];
  });

  const load = async () => {
    const mine = ++ask;
    asking = true;
    try {
      const d = await board<Savers>("savers", range);
      if (gone || mine !== ask) return;
      const key = JSON.stringify([range, d]);
      if (key === drawn) return;
      const first = !newest;
      [drawn, newest] = [key, d];
      body.classList.remove("waits");
      mount(body, sumUp(d), sources(d), perDay(d, range));
      if (first) more.stale();
    } catch (e) {
      if (!gone && mine === ask) mount(body, h("div", { class: "error" }, (e as Error).message));
    } finally {
      if (mine === ask) asking = false;
    }
  };
  const choose = (r: Range) => {
    range = r;
    localStorage.setItem(RANGE_KEY, r);
    mount(seg, ...RANGES.map((x) => h("button", { type: "button", class: x === r ? "on" : "", "aria-pressed": String(x === r), onclick: () => choose(x) }, W.ranges[x])));
    body.classList.add("waits");
    newest = null;
    more.stale();
    void load();
  };
  const stop = every(() => {
    if (!asking) void load();
  }, FRESH_MS);
  mount(view, h("div", { class: "page" }, h("div", { class: "row head" }, heading("tokens"), seg), body, more.el));
  choose(range);
  return () => {
    gone = true;
    stop();
  };
}
