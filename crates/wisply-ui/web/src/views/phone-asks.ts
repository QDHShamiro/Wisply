import { every, h, mount } from "../dom";
import { T } from "../text";
import { watch } from "./agent-data";
import { get, post } from "./phone-net";
import { aloud, mic } from "./phone-voice";

export type Ask = {
  id: string;
  state: string;
  kind: "permit" | "question" | "call";
  project?: string;
  helper?: boolean;
  question: string;
  title?: string;
  detail?: string;
  always?: string;
  choices?: string[];
  header?: string;
  multi?: boolean;
  options?: { label: string; text: string }[];
  step?: number;
  of?: number;
};

const POLL_MS = 3000;
const ALLOW = "Allow";
const DENY = "Deny";

function card(ask: Ask, onDone: (word: string) => void): HTMLElement {
  const note = h("div", { class: "ag-note" });
  const permit = ask.kind === "permit";
  const field = h("textarea", { rows: "2", maxlength: "2000", placeholder: permit ? T.phone.asks.instead : T.phone.asks.own }) as HTMLTextAreaElement;
  const picked = new Set<string>();
  const el = h("section", { class: `ph-card k-${ask.kind}` });

  const send = async (answer: string | string[], extra = "") => {
    el.classList.add("busy");
    const r = await post(`/v1/asks/${ask.id}/answer`, { answer, note: extra, step: ask.step });
    el.classList.remove("busy");
    if (r.ok) {
      return onDone(T.phone.asks.done((r.data as { answer?: string }).answer ?? String(answer)));
    }
    if (r.status === 404 || r.status === 409) return onDone(T.phone.asks.past);
    note.textContent = r.status === 0 ? T.phone.offline : T.phone.failed;
  };

  const own = () => {
    const words = field.value.trim();
    if (permit) return words ? void send(DENY, words) : undefined;
    const all = ask.multi ? [...picked, ...(words ? [words] : [])] : words ? [words] : [];
    if (all.length) void send(all);
  };
  const choice = (label: string, text?: string) => {
    const button = h("button", { type: "button", class: label === ALLOW ? "primary" : label === DENY ? "danger" : "" }, h("b", {}, label), text ? h("small", {}, text) : null);
    button.addEventListener("click", () => {
      if (!ask.multi) return void send(label);
      if (!picked.delete(label)) picked.add(label);
      button.classList.toggle("on", picked.has(label));
      button.setAttribute("aria-pressed", String(picked.has(label)));
    });
    return button;
  };
  const options = ask.options ?? (ask.choices ?? []).map((label) => ({ label, text: "" }));
  const read = () => [ask.title ?? ask.question, ...(permit ? [] : options.map((o) => o.label))].join(". ");
  mount(
    el,
    h("div", { class: "ph-from" }, [ask.project, ask.helper ? T.phone.asks.helper : "", ask.header, (ask.of ?? 1) > 1 ? T.phone.asks.of((ask.step ?? 0) + 1, ask.of!) : ""].filter(Boolean).join(" · ")),
    h("h3", {}, ask.title ?? ask.question),
    ask.detail ? h("pre", {}, ask.detail) : null,
    ask.always ? h("div", { class: "ph-always" }, T.phone.asks.always(ask.always)) : null,
    h("div", { class: permit ? "ph-choices row" : "ph-choices" }, ...options.map((o) => choice(o.label, o.text))),
    field,
    h("div", { class: "ph-extras" }, mic(field, note), aloud(read), h("div", { class: "grow" }), h("button", { type: "button", onclick: own }, permit ? T.phone.asks.deny : T.phone.asks.send)),
    note,
  );
  return el;
}

/// Watches for questions all the time, so the number at the tab is right on every page.
export function asks(onCount: (n: number) => void): HTMLElement {
  const cards = new Map<string, HTMLElement>();
  const list = h("div", { class: "ph-cards" });
  const said = h("div", { class: "ag-note", role: "status" });
  const none = h("div", { class: "empty" }, T.phone.asks.none);
  const keyOf = (a: Ask) => `${a.id}/${a.step ?? 0}`;
  let turn = 0;

  const show = (open: Ask[]) => {
    const keep = new Set(open.map(keyOf));
    for (const [key, el] of cards) {
      if (keep.has(key)) continue;
      el.remove();
      cards.delete(key);
    }
    for (const a of open) {
      if (cards.has(keyOf(a))) continue;
      const el = card(a, (word) => {
        said.textContent = word;
        cards.delete(keyOf(a));
        el.remove();
        void pull();
      });
      cards.set(keyOf(a), el);
      const after = open.slice(open.indexOf(a) + 1).find((b) => cards.has(keyOf(b)));
      list.insertBefore(el, after ? cards.get(keyOf(after))! : null);
    }
    none.hidden = cards.size > 0;
    onCount(cards.size);
  };
  // An answer in between makes an older list wrong: it would bring back what was just answered.
  const pull = async () => {
    const mine = ++turn;
    const open = await get<Ask[]>("/v1/asks");
    if (open && mine === turn) show(open);
  };
  every(() => void pull(), POLL_MS);
  watch(() => void pull());
  void pull();
  return h("div", { class: "page ag-page" }, h("h1", {}, T.phone.asks.title), h("div", { class: "sub" }, T.phone.asks.sub), said, list, none);
}
