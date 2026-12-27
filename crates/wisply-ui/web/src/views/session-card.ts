import { h, icon } from "../dom";
import { render } from "../md";
import { T, type Words } from "../text";
import { details } from "./session-chat";
import type { Question } from "./session-data";

/** The choice for own words on Claude's screen. Here the card has its own field for them. */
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

/** The field for own words on the card. It lives longer than the card, which is drawn anew. */
export type Own = { text: string; open: boolean };

/** What Claude asks, with its choices. `picked` holds the ticked ones, `answer` sends one, or without a number the ticked ones and own words. */
export function question(q: Question, can: boolean, picked: Set<number>, own: Own, answer: (n?: number, own?: string) => void, stop: () => void, W: Words = T.sessions): (HTMLElement | null)[] {
  const options = can ? q.options : [];
  const words = () => (own.open ? own.text.trim() : "");
  const send = () => void ((picked.size || words()) && answer(undefined, words()));
  const go = h("button", { class: "primary", type: "button", onclick: send }, T.sessions.send) as HTMLButtonElement;
  const ready = () => (go.disabled = !picked.size && !words());
  ready();
  const tick = (n: number, b: HTMLElement) => {
    if (!picked.delete(n)) picked.add(n);
    b.setAttribute("aria-pressed", String(picked.has(n)));
    ready();
  };
  const choice = (label: string, i: number) => {
    if (OWN_WORDS.test(label)) return null;
    const n = i + 1;
    const hint = q.hints?.[i];
    const b = h("button", { type: "button", onclick: () => (q.many ? tick(n, b) : answer(n)) }, h("span", { class: "n" }, String(n)), h("span", {}, label, hint && hint !== label ? h("small", {}, hint) : null));
    if (q.many) b.setAttribute("aria-pressed", String(picked.has(n)));
    return b;
  };
  const many = !!options.length && !!q.many;
  const label = W.ownChoice[q.kind ?? "question"];
  /** The line for own words turns into the field right where it was clicked, and back. */
  const turn = (to: boolean) => {
    const old = line;
    own.open = to;
    old.replaceWith((line = ownLine()));
    ready();
    (line.querySelector("textarea") ?? line).focus();
  };
  const ownLine = (): HTMLElement => {
    if (!own.open) return h("button", { class: "ses-own", type: "button", onclick: () => turn(true) }, icon("edit"), h("span", {}, label));
    const area = h("textarea", { rows: 1, placeholder: label, "aria-label": label, oninput: () => ((own.text = area.value), ready()) }) as HTMLTextAreaElement;
    area.value = own.text;
    area.addEventListener("keydown", (e) => {
      if (e.isComposing || (e.key !== "Escape" && (e.key !== "Enter" || e.shiftKey))) return;
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Enter") send();
      else turn(false);
    });
    return h("div", { class: "ses-own" }, icon("edit"), area, many ? null : go);
  };
  let line = ownLine();
  return [
    h("b", {}, title(q, W)),
    about(q),
    options.length || (can && q.own) ? h("div", { class: `ses-options${q.many ? " many" : ""}` }, options.map(choice), can && q.own ? line : null) : null,
    many ? h("div", { class: "ses-many" }, h("small", { class: "faint grow" }, T.sessions.asksMany), go) : null,
    can && q.key && q.kind === "question" ? h("button", { class: "ses-quiet", type: "button", title: W.haltHelp, onclick: stop }, T.sessions.halt) : null,
  ];
}
