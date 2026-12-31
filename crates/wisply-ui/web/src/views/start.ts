import { every, go, h, icon, mount } from "../dom";
import { about, areaOf, hrefOf, PAGES } from "../guide";
import { T } from "../text";
import { agentsGet, sessionsOn, type Session, type Sessions } from "./session-data";
import { setup } from "./setup";

const POLL_MS = 5000;
/** The page does not wait longer than this for the list. */
const WAIT_MS = 200;
/** A newer list is on its way then. */
const MORE_MS = 700;
const NEEDS_MAX = 5;
let entered = false;

/** A session that nobody has written to yet is ready, it does not wait for an answer. */
const waitsForYou = (s: Session) => s.waits !== "" || (s.status === "waiting" && s.context > 0);

export async function start(view: HTMLElement): Promise<() => void> {
  const say = h("h1", { "aria-live": "polite" });
  const rows = h("div", { class: "start-rows" });
  const needs = h("section", { hidden: true }, h("h2", {}, T.guide.start.needs), rows);
  const pages = PAGES.map((n) => h("a", { class: "start-page", href: hrefOf(n), "data-area": areaOf(n) }, icon(n), h("b", {}, T.nav[n]), h("span", {}, about(n).what)));
  const moved = h(
    "details",
    { class: "start-moved" },
    h("summary", {}, T.guide.start.moved),
    h("dl", {}, T.guide.start.moves.flatMap(([was, now, href, name]) => [h("dt", {}, was), h("dd", {}, `${now} `, href ? h("a", { href }, name) : null)])),
  );
  const card = h("section", { class: "panel start-setup", hidden: true });
  let left = false;
  let kept = "";
  let asking = false;
  let soon = 0;
  const draw = async () => {
    if (asking) return;
    asking = true;
    const data = await agentsGet<Sessions>("sessions").catch(() => null);
    asking = false;
    if (left) return;
    clearTimeout(soon);
    if (data?.more) soon = window.setTimeout(() => void draw(), MORE_MS);
    const seen = data?.rows.filter((s) => !s.hidden) ?? [];
    const waiting = seen.filter(waitsForYou);
    const unknown = !data || (data.warn && !data.rows.length);
    const now = () => T.guide.start.now(seen.filter((s) => s.status === "running" && !s.waits).length, waiting.length);
    const text = unknown ? T.guide.start.unknown : data.partial ? T.guide.start.loading : now();
    const shown = waiting.slice(0, NEEDS_MAX).map((s) => [s.id, s.name || s.id, s.dir_short, s.last_line.replace(/\*\*|`/g, "")]);
    const next = JSON.stringify([text, shown]);
    if (next === kept) return;
    kept = next;
    if (say.textContent !== text) say.textContent = text;
    needs.hidden = !shown.length;
    mount(rows, ...shown.map(([id, name, dir, line]) => h("a", { href: `#/agents/${id}` }, h("b", { class: "ellipsis" }, name), h("small", {}, dir), h("span", { class: "ellipsis" }, line))));
  };
  await Promise.race([draw(), new Promise((r) => setTimeout(r, WAIT_MS))]);
  if (!kept) say.textContent = T.guide.start.loading;
  const top = h("div", { class: "row head" }, h("div", { class: "grow" }, say, h("p", { class: "muted" }, T.guide.start.about)), sessionsOn() ? h("button", { type: "button", class: "primary", onclick: () => go("#/agents/new") }, T.sessions.newSession) : null);
  mount(view, h("div", { class: `page start${entered ? "" : " enter"}` }, top, needs, card, h("section", {}, h("h2", {}, T.guide.start.pages), h("div", { class: "start-pages" }, pages)), moved));
  entered = true;
  const still = setup(card);
  const stop = every(() => void draw(), POLL_MS);
  return () => {
    left = true;
    clearTimeout(soon);
    stop();
    still();
  };
}
