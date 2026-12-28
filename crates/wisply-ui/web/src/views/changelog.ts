import { board, call } from "../api";
import { h, mount } from "../dom";
import { heading } from "../guide";
import { render } from "../md";
import { T } from "../text";
import { type Changelog, isNew, newerThan, type Release, releasesOf } from "./changelog-data";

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

function entry(r: Release, d: Changelog, fresh: boolean): HTMLElement {
  const mine = r.version === d.version;
  const body = h("div", { class: "md" });
  const fill = () => {
    if (box.open && !body.hasChildNodes()) body.innerHTML = render(r.body);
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
    mount(view, h("div", { class: "page" }, heading("changelog"), h("div", { class: "error" }, C.broken)));
    return;
  }
  const fresh = isNew(d, seenVersion());
  localStorage.setItem(SEEN, d.version);
  window.dispatchEvent(new Event("changelog"));
  mount(view, h("div", { class: "page" }, heading("changelog"), h("div", { class: "log" }, state(d), ...releasesOf(d.changes).map((r) => entry(r, d, fresh)))));
}
