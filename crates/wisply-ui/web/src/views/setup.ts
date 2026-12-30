import { board, type Setup, type SetupItem } from "../api";
import { every, h, mount } from "../dom";
import { T } from "../text";
import { byHand, fixable, items, kept, look, repairs } from "./setup-logic";

const RUNNING_MS = 1500;
const CALM_MS = 60_000;
const DONE_MAX = 8;

type Act = (...words: string[]) => void;

function row(i: SetupItem, ...buttons: (HTMLElement | null)[]): HTMLElement {
  return h("li", {}, h("div", { class: "grow" }, h("b", {}, i.say), i.fix ? h("small", {}, i.fix) : null), ...buttons);
}

function button(label: string, act: () => void, busy: boolean, look = ""): HTMLElement {
  return h("button", { type: "button", class: look, disabled: busy, onclick: act }, label);
}

function group(title: string, rows: HTMLElement[], look = ""): HTMLElement | null {
  return rows.length ? h("section", {}, h("h3", {}, title), h("ul", { class: `setup-list ${look}` }, rows)) : null;
}

function details(s: Setup, act: Act, open: boolean, toggled: (open: boolean) => void): HTMLElement {
  const stay = (i: SetupItem) => button(T.setup.leave, () => act("leave", i.key), s.running);
  const areas = (s.result?.areas ?? []).filter((a) => a.points !== null);
  const box = h(
    "details",
    { open },
    h("summary", {}, T.setup.details),
    h("dl", { class: "setup-areas" }, areas.flatMap((a) => [h("dt", {}, T.setup.areas[a.area] ?? a.area), h("dd", {}, T.setup.of(a.points ?? 0, a.of), h("progress", { max: a.of, value: a.points ?? 0 }))])),
    group(T.setup.open, fixable(s).map((i) => row(i, button(T.setup.fix, () => act("fix", i.key), s.running), stay(i)))),
    group(T.setup.hand, byHand(s).map((i) => row(i, stay(i)))),
    group(T.setup.kept, kept(s).map((i) => row(i, button(T.setup.again, () => act("ask", i.key), s.running)))),
    group(T.setup.done, repairs(s, DONE_MAX).map((d) => h("li", {}, h("div", { class: "grow" }, h("b", {}, d.say), h("small", {}, new Date(d.at * 1000).toLocaleString("en-US", { dateStyle: "medium", timeStyle: "short" }))), d.back ? button(T.setup.undo, () => act("undo", d.key), s.running) : null))),
    group(T.setup.fine, items(s).filter((i) => i.level === "ok").map((i) => row(i)), "fine"),
    h("p", { class: "row" }, h("span", { class: "grow muted" }, s.on ? T.setup.daily : T.setup.off), button(T.setup.check, () => act("check"), s.running)),
  );
  box.addEventListener("toggle", () => toggled(box.open));
  return box;
}

/** What one click on the button does, in words: nobody should have to guess what they say yes to. */
function promise(todo: SetupItem[]): HTMLElement | null {
  return todo.length ? h("ul", { class: "setup-will" }, todo.map((i) => h("li", {}, i.fix))) : null;
}

/** Fills the card of the setup: how many points it has, one button, and the rest behind "Details". */
export function setup(card: HTMLElement): () => void {
  let live = true;
  let asking = 0;
  let open = false;
  let before = "";
  const draw = (s: Setup, problem: string) => {
    const state = JSON.stringify([s, problem]);
    if (state === before) return;
    before = state;
    const points = s.result?.points ?? null;
    const [todo, hand] = [fixable(s), byHand(s)];
    const say = s.running ? T.setup.running : points === null ? T.setup.never : T.setup.say(todo.length, hand.length);
    const first = points === null ? button(T.setup.check, () => void ask("check"), s.running, "primary") : todo.length ? button(T.setup.repair, () => void ask("fix", "all"), s.running, "primary") : null;
    const wrong = problem || (s.running ? "" : s.why);
    mount(
      card,
      h("div", { class: "row" }, points === null ? null : h("strong", { class: look(points), title: T.setup.help }, points, h("small", {}, T.setup.outOf)), h("div", { class: "grow" }, h("h2", {}, T.setup.title), h("p", { "aria-live": "polite" }, say)), first),
      s.running ? null : promise(todo),
      wrong ? h("div", { class: "error" }, wrong) : null,
      points === null ? null : details(s, (...words) => void ask(...words), open, (now) => void (open = now)),
    );
    card.hidden = false;
  };
  const ask = async (...words: string[]) => {
    window.clearTimeout(asking);
    let problem = "";
    try {
      const s = await board<Setup>("setup", ...words).catch((e: Error) => {
        if (!words.length) throw e;
        problem = e.message;
        return board<Setup>("setup");
      });
      if (!live) return;
      draw(s, problem);
      if (s.running) asking = window.setTimeout(() => void ask(), RUNNING_MS);
    } catch {
      // A daemon from before this version does not know the word yet; the page works without the card.
      if (live && !before) card.hidden = true;
    }
  };
  void ask();
  const stop = every(() => void ask(), CALM_MS);
  return () => {
    live = false;
    window.clearTimeout(asking);
    stop();
  };
}
