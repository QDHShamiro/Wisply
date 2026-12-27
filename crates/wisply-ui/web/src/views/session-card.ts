import { h, icon } from "../dom";
import { render } from "../md";
import { T, type Words } from "../text";
import { details } from "./session-chat";
import type { Question } from "./session-data";

/** The choice for own words on Claude's screen. Here the input below takes them. */
const OWN_WORDS = /^(Type something|Tell Claude what to change)/;

const title = (q: Question, W: Words): string => {
  if (q.kind === "tool") return W.asksTool(q.title ?? "");
  if (q.kind === "plan") return W.asksPlan;
  return q.step ? W.asksStep(...q.step) : W.asks;
};

const about = (q: Question): HTMLElement | null => {
  if (q.kind === "plan") {
    const plan = h("div", { class: "md" });
    plan.innerHTML = render(q.text);
    return plan;
  }
  if (q.item) return h("div", { class: "ses-body" }, q.item.what ? h("p", {}, q.item.what) : null, ...details(q.item));
  if (q.text) return h(q.text.includes("\n") ? "pre" : "p", {}, q.text);
  return q.needs ? h("p", {}, q.needs) : null;
};

/** Own words with ticked choices. Where Claude has no line for own words they go as a message, so it names the ticked ones. */
export const withTicked = (q: Question, picked: Set<number>, own: string): string => {
  if (q.key || !q.many || q.options.some((o) => OWN_WORDS.test(o))) return own;
  return [...[...picked].sort((a, b) => a - b).map((n) => q.options[n - 1]), own].join(", ");
};

/** What Claude asks, with its choices. `picked` holds the ticked ones, `answer` sends one, or the ticked ones without a number. `write` leads to the input for own words. */
export function question(q: Question, can: boolean, picked: Set<number>, answer: (n?: number) => void, stop: () => void, write: () => void, W: Words = T.sessions): (HTMLElement | null)[] {
  const options = can ? q.options : [];
  const go = h("button", { class: "primary", type: "button", disabled: !picked.size, onclick: () => answer() }, T.sessions.send) as HTMLButtonElement;
  let writes = false;
  const tick = (n: number, b: HTMLElement) => {
    if (!picked.delete(n)) picked.add(n);
    b.setAttribute("aria-pressed", String(picked.has(n)));
    go.disabled = !picked.size && !writes;
  };
  const choice = (label: string, i: number) => {
    if (OWN_WORDS.test(label)) return null;
    const n = i + 1;
    const hint = q.hints?.[i];
    const b = h("button", { type: "button", onclick: () => (q.many ? tick(n, b) : answer(n)) }, h("span", { class: "n" }, String(n)), h("span", {}, label, hint && hint !== label ? h("small", {}, hint) : null));
    if (q.many) b.setAttribute("aria-pressed", String(picked.has(n)));
    return b;
  };
  const own = can && q.own ? h("button", { class: "ses-own", type: "button", onclick: () => ((writes = true), (go.disabled = false), write()) }, icon("edit"), h("span", {}, W.ownChoice[q.kind ?? "question"])) : null;
  return [
    h("b", {}, title(q, W)),
    about(q),
    options.length || own ? h("div", { class: `ses-options${q.many ? " many" : ""}` }, options.map(choice), own) : null,
    options.length && q.many ? h("div", { class: "ses-many" }, h("small", { class: "faint grow" }, T.sessions.asksMany), go) : null,
    can && q.key && q.kind === "question" ? h("button", { class: "ses-quiet", type: "button", title: W.haltHelp, onclick: stop }, T.sessions.halt) : null,
  ];
}
