import { far } from "../api";
import { debounce, h, icon, mount, pick } from "../dom";
import { T, type Words } from "../text";
import { agentsGet } from "./session-data";
import { chip, place, split } from "./session-files";
import { mic } from "./session-mic";
import { type Command, find, fits, group, inside, type Mode, type Model, modelOf, type Offer, offer, slash, status } from "./session-menu";

export type Draft = { text: string; files: string[] };
export type Now = { model: string; effort: string; mode: string };
export type Kind = keyof Now;

type Options = {
  dir: () => string;
  /** The program that answers, "" for Claude, and the texts with its name. */
  ai?: () => string;
  words?: () => Words;
  rows: number;
  placeholder: string;
  /** Commands with a screen of their own and shell lines only work in a session that runs. */
  live: boolean;
  onSend: () => void;
  onError: (text: string) => void;
  onChange?: () => void;
  onEscape?: () => void;
  onOffer?: (o: Offer) => void;
  history?: () => string[];
  /** Takes a picture of the screen, `null` when it was given up. */
  shot?: () => Promise<File | null>;
};
type Hit = { label: string; args: string; about: string; badge: string; sure: boolean; take: (run: boolean) => void };

const ROWS_MAX = 10;
const HITS_MAX = 250;
const FILE_MS = 120;
const NAMED = 2;
const LEVELS = ["low", "medium", "high", "xhigh", "max"];
/** Without these words the command makes no sense: `<question>`, but not `<optional instructions>`. */
const NEEDS = /^"?<(?!optional)/;
/** Opened by the buttons below the input. */
const OWN = ["model", "effort"];
const DANGER = "bypassPermissions";
const DEFAULT = "default";
let lists = 0;

/** On a phone the keyboard covers half of the page: it only comes when the user wants it, and its Enter is a new line. */
export const byThumb = (): boolean => !!far() && window.matchMedia("(pointer: coarse)").matches;

/** The name of what Claude Code takes by itself, "" when that is not known. */
function usualName(kind: Kind, models: Model[], is: Partial<Now>, W: Words): string {
  const value = is[kind] ?? "";
  if (kind === "effort") return W.levels[value]?.[0] ?? "";
  if (kind === "mode") return W.modes[value]?.[0] ?? "";
  const one = modelOf(models, value || DEFAULT);
  return one?.value === DEFAULT ? one.about.split(" · ")[0] : (one?.name ?? value);
}

/** Without the entry that only says again what another one is; the older ones of a kind say so. */
function named(models: Model[], now: string): { value: string; label: string; hint: string }[] {
  const kinds = new Set<string>();
  const all = models
    .filter((m) => m.value !== DEFAULT || now === DEFAULT || !models.some((o) => o !== m && m.about.startsWith(o.name)))
    .map((m) => {
      const kind = m.name.split(" ")[0];
      const older = kinds.has(kind);
      kinds.add(kind);
      return { value: m.value, label: m.name, hint: older ? T.sessions.olderModel(m.about) : m.about, older };
    });
  return [...all.filter((m) => !m.older), ...all.filter((m) => m.older)];
}

/** What stands on the three buttons below the input, and what each can be changed to. */
export function choices(kind: Kind, now: Now, models: Model[], usual: boolean, modes?: Mode[], W: Words = T.sessions, is: Partial<Now> = {}): { list: { value: string; label: string; hint?: string }[]; value: string } {
  const own = usualName(kind, models, is, W);
  const open = { value: "", label: own ? T.sessions.usualIs(own) : usual ? W.usual : T.sessions.usualOf(W[kind]), hint: W.usualHint };
  if (kind === "model") {
    const on = modelOf(models, now.model);
    const first = usual || !now.model;
    // What is taken as usual stands in the list once.
    const list = named(models, now.model).filter((m) => !first || m.label !== own || m.value === on?.value);
    if (now.model && !on) list.unshift({ value: now.model, label: now.model, hint: "" });
    return { list: first ? [open, ...list] : list, value: on?.value ?? now.model };
  }
  if (kind === "effort") {
    const on = modelOf(models, now.model);
    const can = on?.efforts ?? [];
    // Of another AI only what it names itself, without a model all of them.
    const told = [...new Set([...(on ? can : models.flatMap((m) => m.efforts)), now.effort])].filter(Boolean);
    const levels = modes ? told : LEVELS.filter((l) => !can.length || can.includes(l) || l === now.effort);
    const list = levels.map((l) => ({ value: l, label: W.levels[l]?.[0] ?? l, hint: W.levels[l]?.[1] ?? "" }));
    return { list: usual || !now.effort ? [open, ...list] : list, value: now.effort };
  }
  if (modes) {
    const list = modes.map((m) => ({ value: m.value, label: m.name || m.value, hint: m.about }));
    if (now.mode && !modes.some((m) => m.value === now.mode)) list.unshift({ value: now.mode, label: now.mode, hint: "" });
    return { list: usual || !now.mode ? [open, ...list] : list, value: now.mode };
  }
  const known = Object.entries(W.modes).filter(([m]) => m !== DANGER || now.mode === DANGER);
  const list = known.map(([value, [label, hint]]) => ({ value, label, hint }));
  return { list: usual || !now.mode ? [open, ...list] : list, value: now.mode };
}

export function setter(kind: Kind, now: Now, models: Model[], usual: boolean, onPick: (value: string) => void, modes?: Mode[], W: Words = T.sessions, is?: Partial<Now>): HTMLElement {
  const { list, value } = choices(kind, now, models, usual, modes, W, is);
  const el = pick(list, value, onPick);
  el.dataset.kind = kind;
  const button = el.querySelector("button");
  button?.setAttribute("aria-label", `${W[kind]}: ${list.find((c) => c.value === value)?.label ?? value}`);
  button?.setAttribute("title", W[`${kind}Help`]);
  // Nothing to choose from: this AI has no such thing.
  el.hidden = !!modes && !list.some((c) => c.value);
  return el;
}

/** The switch for ultracode, with its state on it. */
export function ultra(on: boolean, onPick: (value: "on" | "off") => void): HTMLElement {
  return h("button", { type: "button", class: "ses-ultra", "aria-pressed": String(on), title: T.sessions.ultraHelp, onclick: () => onPick(on ? "off" : "on") }, T.sessions.ultra, h("b", {}, on ? T.sessions.on : T.sessions.off));
}

/** Draws the buttons anew with what was just loaded, a list that is open stays open. */
export function refill(el: HTMLElement, draw: () => void): void {
  const open = el.querySelector<HTMLElement>(".pick.open");
  open?.classList.remove("open");
  draw();
  const button = open && el.querySelector<HTMLElement>(`[data-kind="${open.dataset.kind}"] > button`);
  button?.focus();
  button?.click();
}

export function composer(o: Options) {
  let files: string[] = [];
  let known: Command[] = [];
  const ai = () => o.ai?.() ?? "";
  const words = () => o.words?.() ?? T.sessions;
  let offered: Offer | null = null;
  let models = "";
  let hits: Hit[] = [];
  let at = 0;
  let moved = false;
  let shut = false;
  let back = 0;
  let asked = 0;
  let placing: Promise<unknown> = Promise.resolve();
  let stopOffer = () => {};

  const listId = `ses-hits-${++lists}`;
  const area = h("textarea", { rows: String(o.rows), maxlength: "20000", placeholder: o.placeholder, "aria-label": o.placeholder, "aria-autocomplete": "list", "aria-controls": listId, spellcheck: "false" });
  const note = h("div", { class: "row faint", role: "status", style: "padding:4px 8px;font-size:13px", onmousedown: (e: Event) => e.preventDefault() });
  const rows = h("div", { role: "listbox", id: listId, "aria-label": T.sessions.hits });
  const menu = h("div", { class: "ses-cmds", hidden: true }, note, rows);
  const chips = h("div", { class: "ses-chips", hidden: true });
  const args = h("small", { class: "ses-args", hidden: true });
  const chooser = h("input", {
    type: "file",
    multiple: true,
    hidden: true,
    onchange: () => {
      add([...(chooser.files ?? [])]);
      chooser.value = "";
    },
  });
  const attach = h("button", { type: "button", class: "ses-plus", title: T.sessions.attachHelp, "aria-label": T.sessions.attach, onclick: () => chooser.click() }, icon("plus"));
  const talk = mic(area, { changed: () => changed(), send: () => o.onSend(), onError: (e) => o.onError(e) });
  const snap = async () => {
    shoot.disabled = true;
    try {
      const file = await o.shot?.();
      if (file) add([file]);
    } catch (e) {
      o.onError((e as Error).message);
    }
    shoot.disabled = false;
    area.focus();
  };
  const shoot = h("button", { type: "button", class: "ses-plus", title: T.overlay.shot.takeHelp, "aria-label": T.overlay.shot.take, onclick: () => void snap() }, icon("shot")) as HTMLButtonElement;
  const heard = h("small", { class: "ses-heard", role: "status" });
  const foot = h("div", { class: "row" }, attach, o.shot ? shoot : null, talk.button, far()?.mic(area, heard));
  const el = h("div", { class: "ses-write" }, menu, chips, area, args, talk.line, far() ? heard : null, foot, chooser);

  /** Closed by hand: stays so until the next `/`, `@` or `!`. */
  const close = () => {
    shut = true;
    hide();
  };
  const hide = () => {
    asked += 1;
    hits = [];
    menu.hidden = true;
    area.removeAttribute("aria-activedescendant");
  };
  const drawChips = () => {
    chips.hidden = !files.length;
    mount(chips, ...files.map((f) => chip(f, () => ((files = files.filter((x) => x !== f)), changed(), area.focus()))));
  };
  const grow = () => {
    area.rows = Math.max(o.rows, Math.min(ROWS_MAX, area.value.split("\n").length));
    area.style.height = "auto";
    if (area.scrollHeight) area.style.height = `${area.scrollHeight + 2}px`;
  };
  const drawArgs = () => {
    const m = /^(\/|!wisply )(\S+)\s/.exec(area.value);
    const c = m && known.find((k) => !!k.shell === (m[1] !== "/") && (k.name === m[2] || k.alias.includes(m[2])));
    args.hidden = !c || !c.args;
    if (c) mount(args, h("b", {}, c.args), ` ${c.about}`);
  };
  const changed = () => {
    drawChips();
    grow();
    drawArgs();
    o.onChange?.();
  };
  const put = (text: string, caret = text.length) => {
    area.value = text;
    area.setSelectionRange(caret, caret);
    area.focus();
    changed();
  };

  const again = h("button", { type: "button", onclick: () => (area.focus(), reload(true), look()) }, T.sessions.slash.again);
  const show = (list: Hit[], named = false, line: ReturnType<typeof status> = "") => {
    hits = list.slice(0, HITS_MAX);
    at = 0;
    moved = false;
    menu.hidden = !hits.length && !line;
    note.hidden = !line;
    mount(note, line && (!o.dir() ? T.sessions.needsDir : line === "failed" && words() !== T.sessions && offered?.error ? offered.error : T.sessions.slash[line]), line === "failed" && again);
    let head = "";
    mount(
      rows,
      ...hits.flatMap((hit, i) => {
        const row = h(
          "div",
          {
            role: "option",
            id: `${listId}-${i}`,
            class: "ses-cmd",
            title: hit.about,
            onmousemove: () => mark(i),
            onmousedown: (e: Event) => {
              e.preventDefault();
              hit.take(false);
            },
          },
          h("b", {}, hit.label),
          h("i", { class: "ellipsis" }, hit.args),
          named || !hit.badge ? null : h("small", {}, hit.badge),
          hit.about ? h("span", { class: "ellipsis" }, hit.about) : null,
        );
        const first = named && hit.badge !== head;
        head = hit.badge;
        return first ? [h("h4", {}, head), row] : [row];
      }),
    );
    menu.scrollTop = 0;
    mark(0);
  };
  const mark = (i: number, scroll = false) => {
    const all = rows.querySelectorAll<HTMLElement>(".ses-cmd");
    all[at]?.setAttribute("aria-selected", "false");
    at = i;
    all[at]?.setAttribute("aria-selected", "true");
    if (all[at]) area.setAttribute("aria-activedescendant", `${listId}-${at}`);
    else area.removeAttribute("aria-activedescendant");
    if (scroll) all[at]?.scrollIntoView({ block: "nearest" });
  };
  /** Later, because a list that opens during a click takes the same click for one beside it. */
  const openPick = (kind: string) =>
    setTimeout(() => {
      const button = (el.closest("form") ?? el).querySelector<HTMLElement>(`[data-kind="${kind}"] > button`);
      button?.focus();
      button?.click();
    });

  const command = (c: Command, query: string, rest: string, lead = ""): Hit => {
    const name = c.shell ? `!wisply ${c.name}` : c.put || `/${c.name}`;
    return {
      label: c.shell ? name : `/${c.name}`,
      args: c.args,
      about: c.about,
      badge: group(c.from, words()),
      sure: !!query && fits(c, query) <= NAMED,
      take(run) {
        hide();
        if (!c.shell && OWN.includes(c.name) && (lead || !o.live)) {
          put(lead + rest.trimStart(), lead.length);
          openPick(c.name);
          return;
        }
        const whole = !NEEDS.test(c.args) || (!c.shell && OWN.includes(c.name));
        if (run && whole && !lead && !rest.trim()) {
          put(name);
          o.onSend();
        } else put(`${lead}${name} ${rest.trimStart()}`, lead.length + name.length + 1);
      },
    };
  };
  const askFiles = debounce(async (query: string, turn: number, from: number) => {
    const list = await agentsGet<string[]>("files", ...query.split(/\s+/).filter((w) => w && !w.startsWith("-")), `--dir=${o.dir()}`).catch(() => []);
    if (turn !== asked) return;
    show(
      list.map((path) => ({
        label: path,
        args: "",
        about: "",
        badge: "",
        sure: true,
        take() {
          hide();
          const before = `${area.value.slice(0, from)}@${/\s/.test(path) ? `"${path}"` : path} `;
          put(before + area.value.slice(area.selectionEnd).trimStart(), before.length);
        },
      })),
    );
  }, FILE_MS);
  /** What works in the middle is only told for Claude. */
  const lineOf = (line: ReturnType<typeof status>) => (line === "middle" && words() !== T.sessions ? "" : line);
  const typing = () => area.value.slice(0, area.selectionStart);
  const look = () => {
    if (shut) return hide();
    const before = typing();
    const rest = area.value.slice(area.selectionEnd);
    const typed = slash(before);
    const shell = o.live ? /^!\s*(?:wisply\s+)?(\S*)$/.exec(before) : null;
    const file = /(?:^|\s)@([^\s"]*)$/.exec(before);
    const query = typed?.query ?? shell?.[1];
    if (query !== undefined) {
      const lead = typed?.lead.trim() ? typed.lead : "";
      const fit = (c: Command) => (shell ? c.shell : lead ? inside(c) || (!c.shell && OWN.includes(c.name)) : o.live || !(c.shell || c.from === "screen"));
      const list = find(known.filter(fit), query).map((c) => command(c, query, rest, lead));
      show(list, !query, typed ? lineOf(status(offered, list.length, !!lead)) : "");
    } else if (file) askFiles(file[1], ++asked, before.length - file[1].length - 1);
    else hide();
  };

  const older = (step: number): boolean => {
    const all = o.history?.() ?? [];
    const next = back + step;
    if (next < 0 || next > all.length) return false;
    back = next;
    put(back ? split(all[all.length - back]).text : "");
    return true;
  };

  function add(list: File[]): void {
    if (!list.length) return;
    chips.hidden = false;
    chips.append(h("small", { class: "faint" }, T.sessions.adding));
    placing = placing
      .then(() => place(list))
      .then(
        (paths) => (files = [...new Set([...files, ...paths])]),
        (e: Error) => o.onError(e.message),
      )
      .then(changed);
    area.focus();
  }

  area.addEventListener("input", (e) => {
    back = 0;
    if (/(?:^|\s)[/@!]$/.test(typing()) && !(e as InputEvent).inputType?.startsWith("delete")) shut = false;
    changed();
    look();
  });
  el.addEventListener("focusout", (e) => {
    const to = e.relatedTarget as Node | null;
    if (to !== area && !menu.contains(to)) hide();
  });
  menu.addEventListener("keydown", (e) => {
    if (e.key === "Escape") area.focus(), close();
  });
  area.addEventListener("click", look);
  area.addEventListener("paste", (e) => {
    const list = [...(e.clipboardData?.files ?? [])];
    if (!list.length || e.clipboardData?.getData("text/plain")) return;
    e.preventDefault();
    add(list);
  });
  area.addEventListener("keydown", (e) => {
    if (e.isComposing) return;
    const step = e.key === "ArrowDown" ? 1 : e.key === "ArrowUp" ? -1 : 0;
    if (!menu.hidden && (hits.length || e.key === "Escape")) {
      const enter = e.key === "Enter" && !e.shiftKey;
      if (!step && !enter && (e.key !== "Tab" || e.shiftKey) && e.key !== "Escape") return;
      e.preventDefault();
      if (step) {
        moved = true;
        mark((at + step + hits.length) % hits.length, true);
      } else if (e.key === "Escape") close();
      else hits[at].take(enter && (moved || hits[at].sure));
      return;
    }
    if (step && (back > 0 || (step < 0 && !area.value))) {
      if (older(-step)) e.preventDefault();
    } else if (e.key === "Escape") o.onEscape?.();
    else if (e.key === "Enter" && !e.shiftKey && !byThumb()) {
      e.preventDefault();
      if (!talk.enter()) o.onSend();
    }
  });

  function reload(anew = false): void {
    stopOffer();
    known = [];
    offered = null;
    if (!o.dir()) return;
    const got = (list: Offer) => {
      offered = list;
      known = list.commands;
      const next = JSON.stringify([list.models, list.modes]);
      if (next !== models) o.onOffer?.(list);
      models = next;
      drawArgs();
      if (document.activeElement === area && /(?:^|\s)\/\S*$|^!\S*$/.test(typing()) && !moved) look();
    };
    stopOffer = offer(o.dir(), got, anew, ai());
  }
  reload();

  return {
    el,
    area,
    foot,
    add,
    grow,
    reload: () => reload(),
    say(text: string) {
      area.placeholder = text;
      area.setAttribute("aria-label", text);
    },
    settled: () => placing,
    /** Whether the talk takes this click on "Send". */
    talks: () => talk.enter(),
    command: (name: string) => known.find((c) => !c.shell && (c.name === name || c.alias.includes(name))),
    draft: (): Draft => ({ text: area.value, files: [...files] }),
    set(d: Draft) {
      talk.drop();
      back = 0;
      files = [...d.files];
      area.value = d.text;
      hide();
      changed();
    },
    close() {
      talk.drop();
      stopOffer();
    },
  };
}

/** Files dropped on a part of the window. */
export function dropOn(el: HTMLElement, take: (files: File[]) => void): void {
  const over = (on: boolean) => el.classList.toggle("ses-drop", on);
  el.addEventListener("dragover", (e) => {
    if (!e.dataTransfer?.types.includes("Files")) return;
    e.preventDefault();
    e.dataTransfer.dropEffect = "copy";
    over(true);
  });
  el.addEventListener("dragleave", (e) => {
    if (!el.contains(e.relatedTarget as Node)) over(false);
  });
  el.addEventListener("drop", (e) => {
    over(false);
    const files = [...(e.dataTransfer?.files ?? [])];
    if (!files.length) return;
    e.preventDefault();
    take(files);
  });
}
