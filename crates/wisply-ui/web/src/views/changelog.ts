import { board, call } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { render } from "../md";
import { T } from "../text";
import { canGet, type Changelog, isNew, later, moved, newerThan, type Release, releasesOf } from "./changelog-data";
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

const ASK_MS = 2000;
/** An update that is not through by then has failed. */
const GIVE_UP_MS = 240_000;
/** Only one change at a time, whatever is pressed. */
let changing = false;

/** Changes the version and waits until the new daemon answers. Says what went wrong, or nothing. */
async function change(argv: string[], to: string, say: (text: string) => void): Promise<string> {
  const since = Math.floor(Date.now() / 1000);
  say(C.loading(to));
  const r = await call(argv);
  if (r.code !== 0) return r.out.replace(/^err: /, "");
  say(C.installing(to));
  for (const end = Date.now() + GIVE_UP_MS; Date.now() < end; await new Promise((ok) => window.setTimeout(ok, ASK_MS))) {
    const d = await board<Changelog>("changelog").catch(() => null);
    const now = moved(d, to, since);
    if (now === "done") return "";
    if (now === "failed") return C.failed(to, d?.last?.why ?? "");
  }
  return C.silent(to);
}

/** A button that changes the version. Before an older one it asks once more. */
function mover(label: string, argv: string[], to: string, older: boolean, strong = false): HTMLElement {
  const box = h("div", { class: "ver-move" });
  const line = h("p", { class: "faint", role: "status" });
  const go = async () => {
    if (changing) return;
    changing = true;
    mount(box, line);
    const wrong = await change(argv, to, (text) => (line.textContent = text)).catch((e: Error) => e.message);
    changing = false;
    if (!wrong) return void window.dispatchEvent(new Event("version"));
    mount(box, start, h("p", { class: "error" }, wrong));
  };
  const ask = () => mount(box, h("p", {}, C.sure(to)), h("button", { type: "button", class: "primary", onclick: () => void go() }, C.yes(to)), h("button", { type: "button", onclick: () => mount(box, start) }, C.no));
  const start = h("button", { type: "button", class: strong ? "primary" : "", onclick: () => (older ? ask() : void go()) }, label);
  mount(box, start);
  return box;
}

function movers(d: Changelog): HTMLElement[] {
  if (!window.wisply) return [];
  const next = d.latest ?? d.next;
  return [
    ...(next ? [mover(C.update(next), ["update"], next, false, true)] : []),
    ...(d.back ? [mover(C.back(d.back), ["update", "--rollback"], d.back, true)] : []),
  ];
}

function ahead(d: Changelog): string {
  if (d.held) return C.held;
  if (d.last && !d.last.ok && d.next === d.last.to) return C.failed(d.last.to, d.last.why);
  if (d.next) return d.mode === "notify" ? C.byHand(d.next) : d.ready ? C.ready(d.next) : C.found(d.next);
  if (d.mode === "off") return C.off;
  return d.managed && d.checked ? C.checked(T.ago(Math.max(0, Date.now() / 1000 - d.checked))) : "";
}

function state(d: Changelog): HTMLElement {
  const now = newerThan(window.wisply, d.version);
  if (now) return h("div", { class: "log-state" }, h("p", {}, C.old(now, window.wisply ?? "")), reopen(C.reopen));
  const came = d.from && d.last ? (later(d.from, d.version) ? C.went : C.came)(d.from, dayOf(new Date(d.last.at * 1000))) : "";
  return h("div", { class: "log-state" }, h("p", {}, h("b", {}, C.have(d.version)), " ", [came, ahead(d)].filter(Boolean).join(" ")), ...movers(d));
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

/** What a closed version is about, in one line. */
const gist = (r: Release) => brief(partsOf(r.body)[0]?.items[0] ?? "").map((b) => b.text).join("");

function entry(r: Release, d: Changelog, fresh: boolean): HTMLElement {
  const mine = r.version === d.version;
  const body = h("div", { class: "ver" });
  const fill = () => {
    if (!box.open || body.hasChildNodes()) return;
    const get = canGet(r, d, window.wisply) ? mover(C.get(r.version), ["update", r.version], r.version, later(d.version, r.version)) : null;
    mount(body, ...short(r), ...(get ? [get] : []));
  };
  const box: HTMLDetailsElement = h(
    "details",
    { open: mine, ontoggle: fill },
    h("summary", {}, h("h2", {}, r.version), mine ? h("em", {}, fresh ? C.fresh : C.yours) : null, h("span", { class: "ver-gist" }, gist(r)), r.film ? h("em", { class: "ver-film" }, C.hasFilm) : null, h("time", { datetime: r.date || undefined }, r.date ? dayOf(new Date(`${r.date}T12:00`)) : "")),
    body,
  );
  fill();
  return box;
}

export async function changelog(view: HTMLElement): Promise<void> {
  window.addEventListener("version", () => view.querySelector(".log") && void changelog(view), { once: true });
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
