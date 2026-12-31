import { board } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { T } from "../text";
import { newsTabs } from "./changelog";

type Item = { source: string; url: string; title: string; text: string; at: number; found: number; de_title: string; de_text: string; important: boolean };
type News = { on: boolean; items: Item[]; busy: boolean; got: number; seen: number; failed: string[] };

const BUSY_MS = 2000;
const REST_MS = 60_000;
const MAKERS: Record<string, string> = { anthropic: "anthropic", "claude-code": "anthropic", openai: "openai", codex: "openai", google: "google", deepmind: "google" };

const nameOf = (source: string) => T.news.sources[source] ?? source;

function dayOf(at: number): string {
  const day = (t: number) => new Date(t).setHours(0, 0, 0, 0);
  const past = Math.round((day(Date.now()) - day(at * 1000)) / 86_400_000);
  if (past <= 0) return T.news.today;
  if (past === 1) return T.news.yesterday;
  return new Date(at * 1000).toLocaleDateString("en-GB", { day: "numeric", month: "short" });
}

function entry(item: Item, fresh: boolean): HTMLElement {
  const lang = item.de_title ? "de" : "en";
  const text = item.de_title ? item.de_text : item.text;
  return h(
    "a",
    { class: "news-item", href: item.url, target: "_blank", rel: "noopener noreferrer", "data-maker": MAKERS[item.source] ?? "", title: item.title },
    h("div", { class: "news-from" }, h("b", {}, nameOf(item.source)), h("span", {}, dayOf(item.at)), fresh ? h("em", {}, T.news.fresh) : null, h("span", { class: "news-link" }, `${new URL(item.url).hostname.replace(/^www\./, "")} ↗`)),
    h("h3", { lang }, item.de_title || item.title),
    text ? h("p", { lang }, text) : null,
  );
}

export async function news(view: HTMLElement): Promise<() => void> {
  const body = h("div", { class: "news" }, h("div", { class: "empty" }, T.news.loading));
  const state = h("p", { class: "news-state", role: "status" });
  mount(view, h("div", { class: "page" }, heading("news"), newsTabs("makers"), state, body));
  let gone = false;
  let timer = 0;
  let open = false;
  let drawn = "";
  /* What was new when the page opened stays marked while it is open. */
  let since = -1;

  const draw = (data: News) => {
    const key = JSON.stringify([data.items, data.busy, data.on]);
    if (key === drawn) return;
    drawn = key;
    const top = data.items.filter((i) => i.important);
    const rest = data.items.filter((i) => !i.important);
    if (!data.on || !data.items.length) {
      mount(body, h("div", { class: "empty" }, !data.on ? [T.news.off, " ", h("a", { href: "#/settings" }, T.news.offFix)] : data.busy ? T.news.loading : T.news.offline));
      return;
    }
    const item = (i: Item) => entry(i, i.found > since);
    if (!data.items.some((i) => i.de_title)) {
      mount(body, h("p", { class: "news-raw" }, data.busy ? T.news.sorting : T.news.unsorted), h("div", { class: "news-top" }, ...rest.map(item)));
      return;
    }
    const more = h("details", { open, ontoggle: () => (open = more.open) }, h("summary", {}, T.news.rest(rest.length)), ...rest.map(item));
    mount(body, top.length ? h("div", { class: "news-top" }, ...top.map(item)) : h("div", { class: "empty" }, T.news.quiet), rest.length ? more : null);
  };

  const look = async () => {
    const data = await board<News>("news").catch(() => null);
    if (gone) return;
    if (data) {
      if (since < 0) since = data.seen || Infinity;
      draw(data);
      const failed = data.failed.map(nameOf);
      const got = data.got ? T.news.got(new Date(data.got * 1000).toLocaleTimeString("en-GB", { hour: "2-digit", minute: "2-digit" }), dayOf(data.got)) : "";
      state.textContent = !data.on || !data.items.length ? "" : data.busy ? T.news.busy : [got, failed.length ? T.news.failed(failed.join(", ")) : ""].filter(Boolean).join(" ");
      if (data.on && data.items.length && !data.busy) void board("news-seen").catch(() => null);
    } else if (!drawn) mount(body, h("div", { class: "error" }, T.news.broken));
    timer = window.setTimeout(() => void look(), data?.busy ? BUSY_MS : REST_MS);
  };
  await look();
  return () => {
    gone = true;
    window.clearTimeout(timer);
  };
}
