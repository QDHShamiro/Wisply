import { h, mount } from "../dom";
import { T, wordsOf } from "../text";
import { agentsGet } from "./session-data";
import { type Kind, type Now, refill, setter } from "./session-input";
import { type Offer, offer } from "./session-menu";
import type { Shown } from "./session-term";

export type Ai = {
  id: string;
  name: string;
  /** unknown: installed, but nothing tells if someone is signed in. */
  state: "ready" | "signin" | "missing" | "unknown";
  asking: boolean;
  /** Added by the user. */
  own: boolean;
  set: Now;
  can: Record<Deed, boolean>;
  where: string;
};
export type Ais = { default: string; asking: boolean; ais: Ai[] };
type Deed = "install" | "login" | "update";

const ASK_MS = 700;
const TRIES = 30;
const ARM_MS = 4000;
const KINDS: Kind[] = ["model", "effort", "mode"];
const W = T.sessions.programs;
let known: Ais | null = null;

export const knownAis = (): Ais | null => known;
export const works = (a: Ai): boolean => a.state === "ready" || a.state === "unknown";

/** The programs as `agents ai` answers. The answer to an older question never covers a newer one. */
let asked = 0;
async function askAis(...argv: string[]): Promise<Ais> {
  const mine = ++asked;
  const got = await agentsGet<Ais>("ai", ...argv);
  return mine === asked || !known ? (known = got) : known;
}

/** Shows the programs at once and again until each has told if someone is signed in. */
export function watchAis(show: (a: Ais) => void, onError: (e: Error) => void, fresh = false): () => void {
  let alive = true;
  const run = async () => {
    for (let i = 0; alive && i < TRIES; i++) {
      const got = await askAis(...(fresh && !i ? ["--fresh"] : []));
      if (alive) show(got);
      if (!got.asking) return;
      await new Promise((r) => setTimeout(r, ASK_MS));
    }
  };
  void run().catch((e: Error) => alive && onError(e));
  return () => {
    alive = false;
  };
}

type Row = { el: HTMLDetailsElement; draw: (a: Ai, usual: boolean) => void; close: () => void };

type Term = { what: Deed; shown: Shown | null };

function program(first: Ai, dir: string, tell: (...argv: string[]) => Promise<void>): Row {
  let ai = first;
  let usual = false;
  let has: Offer = { commands: [], models: [], modes: [] };
  let stopOffer = () => {};
  let offered = false;
  let term = null as Term | null;
  let drawn = "";
  let alive = true;
  let armed = 0;
  const words = wordsOf(first.name);
  const state = h("small", {});
  const dot = h("span", { class: "ses-dot" });
  const mark = h("small", { class: "ses-usual" }, W.default);
  const about = h("p", {});
  const acts = h("div", { class: "row" });
  const fields = h("div", { class: "ses-prog-sets" });
  const boxes = KINDS.map((kind) => {
    const el = h("div", {});
    return { kind, el, line: h("div", { class: "ses-field" }, h("div", {}, h("b", {}, words[kind]), h("small", {}, words[`${kind}Help`])), el) };
  });
  fields.append(h("h4", {}, W.settings), ...boxes.map((b) => b.line));
  const note = h("p", { class: "faint" });
  const termBox = h("div", { class: "ses-term" });
  const panel = h("div", { hidden: true }, h("div", { class: "row" }, h("span", { class: "grow" }, note), h("button", { type: "button", onclick: () => void shut() }, W.closeTerm)), termBox);
  const error = h("div", { class: "error", role: "alert" });
  const el = h("details", { class: "ses-prog" }, h("summary", {}, dot, h("b", { class: "ellipsis" }, first.name), mark, state), h("div", { class: "ses-prog-in" }, about, acts, panel, error, fields));
  const say = (e: unknown) => {
    error.textContent = e instanceof Error ? e.message : String(e ?? "");
  };
  const ask = async (...argv: string[]) => {
    say("");
    await tell(ai.id, ...argv).catch(say);
  };

  const drawSets = () => {
    for (const { kind, el: box, line } of boxes) {
      const claude = ai.id === "claude";
      refill(box, () => {
        const field = setter(kind, ai.set, has.models, true, (v) => void ask(`--${kind}=${v}`), claude ? undefined : has.modes ?? [], words);
        line.hidden = field.hidden;
        box.replaceChildren(field);
      });
    }
    fields.hidden = ai.state === "missing" || boxes.every((b) => b.line.hidden);
  };
  /** Only for an open row: another program has to start to tell what it offers. */
  const load = () => {
    if (offered || !el.open || !works(ai) || !dir) return;
    offered = true;
    stopOffer = offer(dir, (o) => {
      has = o;
      if (o.error) say(o.error);
      drawSets();
    }, false, ai.id);
  };

  const shut = async () => {
    const was = term;
    if (!was) return;
    term = null;
    panel.hidden = true;
    await was.shown?.close();
    termBox.replaceChildren();
    if (!alive) return;
    draw(ai, usual);
    await ask("--check");
  };
  const run = async (what: Deed) => {
    if (term) return;
    say("");
    const mine: Term = { what, shown: null };
    term = mine;
    note.textContent = W.doing[what];
    panel.hidden = false;
    draw(ai, usual);
    try {
      const { terminal } = await import("./session-term");
      const shown = await terminal(termBox, `ai-${what}-${ai.id}`, () => void ended(mine), () => {});
      if (term === mine) mine.shown = shown;
      else await shown.close();
    } catch (e) {
      say(e);
      await shut();
    }
  };
  /** The line is through. What it printed stays to be read, unless it did what it was for. */
  const ended = async (mine: Term) => {
    if (term !== mine) return;
    note.textContent = W.over;
    await ask("--check");
    const done = mine.what === "login" ? ai.state === "ready" : mine.what === "install" && ai.state !== "missing";
    if (done && term === mine) await shut();
  };

  const deed = (what: Deed, primary: boolean) => (ai.can[what] ? h("button", { type: "button", class: primary ? "primary" : "", onclick: () => void run(what) }, W.does[what]) : null);
  const remove = () => {
    const b = h("button", { type: "button", class: "danger" }, W.remove);
    b.addEventListener("click", () => {
      if (armed) {
        clearTimeout(armed);
        say("");
        void tell("remove", ai.id).catch(say);
        return;
      }
      b.textContent = W.sure;
      b.classList.add("armed");
      armed = window.setTimeout(() => {
        armed = 0;
        b.textContent = W.remove;
        b.classList.remove("armed");
      }, ARM_MS);
    });
    return b;
  };
  function draw(next: Ai, isUsual: boolean): void {
    if (next.state !== ai.state) offered = false;
    ai = next;
    usual = isUsual;
    // Asked again and again while a check runs: what has not changed keeps its focus.
    const now = JSON.stringify([{ ...ai, asking: false }, usual, !!term]);
    if (now === drawn) return;
    drawn = now;
    dot.className = `ses-dot s-${ai.state === "ready" ? "running" : ai.state === "signin" ? "waiting" : "done"}`;
    state.textContent = W.states[ai.state];
    mark.hidden = !usual;
    const byHand = ai.state === "missing" && !ai.can.install;
    mount(about, ai.own ? null : W.about[ai.state], byHand && ai.where ? ` ${W.site(ai.where)}` : ai.own ? ` ${W.byHand}` : null);
    const use = works(ai) && !usual ? h("button", { type: "button", onclick: () => void ask("--default") }, W.makeDefault) : null;
    acts.hidden = !!term;
    if (!armed)
      mount(
        acts,
        ai.state === "missing" ? deed("install", true) : null,
        ai.state === "signin" ? deed("login", true) : null,
        use,
        ai.state === "unknown" ? deed("login", false) : null,
        ai.state === "missing" ? null : deed("update", false),
        ai.own ? remove() : null,
      );
    drawSets();
    load();
  }
  el.addEventListener("toggle", load);
  return {
    el,
    draw,
    close() {
      alive = false;
      clearTimeout(armed);
      stopOffer();
      void term?.shown?.close();
      term = null;
    },
  };
}

const ID_MAX = 30;
const idOf = (name: string) => name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-+|-+$/g, "").slice(0, ID_MAX);

function adder(tell: (...argv: string[]) => Promise<void>): HTMLElement {
  const field = (label: string, help: string, holder = "") => {
    const input = h("input", { type: "text", maxlength: "300", placeholder: holder, "aria-label": label, spellcheck: "false" });
    return { input, line: h("div", { class: "ses-field" }, h("div", {}, h("b", {}, label), h("small", {}, help)), input) };
  };
  const [name, exe, args] = [field(W.name, W.nameHelp), field(W.exe, W.exeHelp), field(W.args, W.argsHelp, W.argsPlaceholder)];
  const error = h("div", { class: "error", role: "alert" });
  const save = h("button", { type: "submit", class: "primary" }, W.save);
  const form = h(
    "form",
    {
      class: "ses-prog-in",
      onsubmit: async (e: Event) => {
        e.preventDefault();
        const [called, program, flags] = [name, exe, args].map((f) => f.input.value.trim());
        const id = idOf(called) || idOf(program.split(/[\\/]/).pop() ?? "");
        error.textContent = "";
        if (!called || !program || !id) {
          error.textContent = W.needs;
          return;
        }
        save.disabled = true;
        try {
          await tell("add", id, `--name=${called}`, `--exe=${program}`, `--args=${flags}`);
          for (const f of [name, exe, args]) f.input.value = "";
          box.open = false;
        } catch (x) {
          error.textContent = (x as Error).message;
        }
        save.disabled = false;
      },
    },
    h("p", {}, W.addHelp),
    name.line,
    exe.line,
    args.line,
    error,
    h("div", { class: "row" }, save),
  );
  const box = h("details", { class: "ses-prog" }, h("summary", {}, h("b", {}, W.add)), form);
  return box;
}

/** The page where the programs are installed, signed in and set. `open` names the one to start with. */
export function programs(open: string, dir: string): { el: HTMLElement; close: () => void } {
  const rows = new Map<string, Row>();
  const here = h("div", { class: "ses-ais" }, h("p", { class: "faint" }, W.loading));
  const away = h("div", { class: "ses-ais" });
  const awayName = h("summary", {});
  const more = h("details", { class: "ses-group", hidden: true }, awayName, away);
  const error = h("div", { class: "error", role: "alert" });
  const again = h("button", { type: "button", class: "ses-quiet", onclick: () => look(true) }, W.again);
  let wanted = open;
  let stop = () => {};
  const place = (box: HTMLElement, els: HTMLElement[]) => {
    // Moving an element would close its list and take the focus.
    if (els.length !== box.children.length || els.some((e, i) => box.children[i] !== e)) box.replaceChildren(...els);
  };
  const show = (all: Ais) => {
    error.textContent = "";
    for (const [id, row] of rows)
      if (!all.ais.some((a) => a.id === id)) {
        row.close();
        rows.delete(id);
      }
    for (const a of all.ais) {
      const row = rows.get(a.id) ?? program(a, dir, tell);
      rows.set(a.id, row);
      row.draw(a, a.id === all.default);
    }
    const els = (list: Ai[]) => list.map((a) => (rows.get(a.id) as Row).el);
    const missing = all.ais.filter((a) => a.state === "missing");
    place(here, els(all.ais.filter((a) => a.state !== "missing").sort((a, b) => Number(works(b)) - Number(works(a)))));
    place(away, els(missing));
    more.hidden = !missing.length;
    awayName.textContent = W.missing(missing.length);
    const first = rows.get(wanted);
    if (!first) return;
    wanted = "";
    if (away.contains(first.el)) more.open = true;
    first.el.open = true;
    first.el.scrollIntoView({ block: "nearest" });
  };
  const look = (fresh: boolean) => {
    stop();
    stop = watchAis(show, (e) => (error.textContent = e.message), fresh);
  };
  const tell = async (...argv: string[]) => {
    show(await askAis(...argv));
    look(false);
  };
  if (known) show(known);
  look(false);
  return {
    el: h("div", { class: "ses-new ses-programs" }, h("div", { class: "row" }, h("h2", { class: "grow" }, W.title), again), h("p", { class: "faint" }, W.sub), error, here, more, adder(tell)),
    close() {
      stop();
      for (const row of rows.values()) row.close();
    },
  };
}
