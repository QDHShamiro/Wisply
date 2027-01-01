import { board, call } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { render } from "../md";
import { T } from "../text";
import { type Changelog, isNew, newerThan, type Release, releasesOf } from "./changelog-data";
import { brief, partsOf, POINTS } from "./changelog-logic";

const SEEN = "wisply.changelog";
const C = T.changelog;

export const seenVersion = (): string | null => localStorage.getItem(SEEN);

const dayOf = (at: Date) => at.toLocaleDateString("en-GB", { day: "numeric", month: "long", year: "numeric" });

export function reopen(label: string): HTMLButtonElement {
  const button: HTMLButtonElement = h("button", {
    type: "button",
    onclick: async () => {
      button.disabled = true;
      const r = await call(["reopen"]);
      button.disabled = false;
      if (r.code !== 0) button.title = r.out.replace(/^err: /, "");
    },
  }, label);
  return button;
}

function ahead(d: Changelog): string {
  if (d.last && !d.last.ok && d.next === d.last.to) return C.failed(d.last.to, d.last.why);
  if (d.next) return d.mode === "notify" ? C.byHand(d.next) : d.ready ? C.ready(d.next) : C.found(d.next);
  if (d.mode === "off") return C.off;
  return d.managed && d.checked ? C.checked(T.ago(Math.max(0, Date.now() / 1000 - d.checked))) : "";
}

function state(d: Changelog): HTMLElement {
  const now = newerThan(window.wisply, d.version);
  if (now) return h("div", { class: "log-state" }, h("p", {}, C.old(now, window.wisply ?? "")), reopen(C.reopen));
  const came = d.from && d.last ? C.came(d.from, dayOf(new Date(d.last.at * 1000))) : "";
  return h("div", { class: "log-state" }, h("p", {}, h("b", {}, C.have(d.version)), " ", [came, ahead(d)].filter(Boolean).join(" ")));
}

/** News is about the AI makers and about Wisply, each on its own page. */
export function newsTabs(on: "makers" | "wisply"): HTMLElement {
  const tab = (name: "makers" | "wisply", href: string) => h("a", { href, class: name === on ? "on" : "", "aria-current": name === on ? "page" : undefined }, C.tabs[name]);
  return h("nav", { class: "tabs parts", "aria-label": T.nav.news }, tab("makers", "#/news"), tab("wisply", "#/changelog"));
}

/** The film about a version. Nothing is loaded before someone presses play, and without internet a line says so. */
function film(r: Release): HTMLElement {
  const box = h("div", { class: "film" });
  const play = h("button", {
    type: "button",
    onclick: () => {
      const video = h("video", { src: r.film, controls: true, autoplay: true, playsinline: true });
      video.onerror = () => mount(box, play, h("p", { class: "faint" }, C.filmBroken));
      mount(box, video);
    },
  }, h("img", { src: `film-${r.version}.jpg`, alt: "" }), h("span", {}, C.film(r.version)));
  mount(box, play);
  return box;
}

/** What changed in short lines, and the full text one click away. */
function short(r: Release): HTMLElement[] {
  const parts = partsOf(r.body);
  const text = h("div", { class: "md" });
  const full: HTMLDetailsElement = h(
    "details",
    {
      ontoggle: () => {
        if (full.open && !text.hasChildNodes()) text.innerHTML = render(r.body);
      },
    },
    h("summary", {}, C.full(parts.reduce((n, p) => n + p.items.length, 0))),
    text,
  );
  const point = (item: string) => h("li", {}, brief(item).map((b) => (b.code ? h("code", {}, b.text) : b.text)));
  const rows = parts.map((p) =>
    h(
      "div",
      { class: "ver-part", "data-kind": p.kind.toLowerCase() },
      h("b", {}, C.kinds[p.kind] ?? p.kind),
      h("ul", {}, p.items.slice(0, POINTS).map(point), p.items.length > POINTS ? h("li", { class: "faint" }, C.more(p.items.length - POINTS)) : null),
    ),
  );
  return [...(r.film ? [film(r)] : []), ...rows, full];
}

function entry(r: Release, d: Changelog, fresh: boolean): HTMLElement {
  const mine = r.version === d.version;
  const body = h("div", { class: "ver" });
  const fill = () => {
    if (box.open && !body.hasChildNodes()) mount(body, ...short(r));
  };
  const box: HTMLDetailsElement = h(
    "details",
    { open: mine, ontoggle: fill },
    h("summary", {}, h("h2", {}, r.version), mine ? h("em", {}, fresh ? C.fresh : C.yours) : null, h("time", { datetime: r.date || undefined }, r.date ? dayOf(new Date(`${r.date}T12:00`)) : "")),
    body,
  );
  fill();
  return box;
}

export async function changelog(view: HTMLElement): Promise<void> {
  const d = await board<Changelog>("changelog").catch(() => null);
  if (!d) {
    mount(view, h("div", { class: "page" }, heading("changelog"), newsTabs("wisply"), h("div", { class: "error" }, C.broken)));
    return;
  }
  const fresh = isNew(d, seenVersion());
  localStorage.setItem(SEEN, d.version);
  window.dispatchEvent(new Event("changelog"));
  mount(view, h("div", { class: "page" }, heading("changelog"), newsTabs("wisply"), h("div", { class: "log" }, state(d), ...releasesOf(d.changes).map((r) => entry(r, d, fresh)))));
}
