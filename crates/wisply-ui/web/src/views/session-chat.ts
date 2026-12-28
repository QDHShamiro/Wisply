import { h, mount } from "../dom";
import { render } from "../md";
import { enter, follow } from "../motion";
import { T, type Words } from "../text";
import type { Item } from "./session-data";
import { chip, nameOf, split } from "./session-files";
import { isPicture, load, photo, picturesIn, whenSeen } from "./session-pics";

const NEAR_END = 80;
/** So far below the top edge a message of the user lands when the talk jumps to it. */
const LAND = 12;
/** More new lines than that at once is catching up, not something to watch. */
const ENTER_MAX = 6;
const SEND_MS = 260;
const COPIED_MS = 1500;
const TURN_MIN_S = 5;
const KINDS: Record<string, keyof typeof T.sessions.did> = {
  Bash: "ran",
  PowerShell: "ran",
  Read: "read",
  Edit: "edited",
  Write: "edited",
  NotebookEdit: "edited",
  Grep: "searched",
  Glob: "searched",
  WebFetch: "web",
  WebSearch: "web",
  Agent: "helper",
  Task: "helper",
};

/** What stands open in every talk from the start, as the settings say. */
export type Steps = "commands" | "thoughts";
const STEPS: Record<Steps, string> = { commands: "wisply.steps", thoughts: "wisply.thoughts" };
export const stepsOn = (what: Steps): boolean => localStorage.getItem(STEPS[what]) === "on";
export function setSteps(what: Steps, on: boolean): void {
  if (on) localStorage.setItem(STEPS[what], "on");
  else localStorage.removeItem(STEPS[what]);
}

/** Where the user reads above the end: this block of the talk, so far from the top edge. */
export type Place = { block: number; past: number; top: number };

type Tool = { item: Item; out?: Item; el: HTMLElement; body: HTMLElement; drawn: boolean; pics?: HTMLElement; group?: Group };
type Group = { label: HTMLElement; list: HTMLElement; pics: HTMLElement; tools: Tool[] };

/** How Claude Code and Wisply tell Claude that the user said no: the step never happened. */
const NO = /^(The user (doesn't want to proceed|does not want this|said no, and)|Rejected\.)/;
/** Claude's own notes for later sessions, not files of the project. */
const NOTE = /[\\/]\.claude[\\/]projects[\\/][^\\/]+[\\/]memory[\\/]/;
const refused = (out?: Item) => !!out?.bad && NO.test(out.text ?? "");

/** What is still `open` waits for a yes, or is at work. */
const OPEN: Partial<Record<keyof typeof T.sessions.did, keyof typeof T.sessions.did>> = { ran: "running", edited: "editing" };

export function did(names: string[], bad: boolean[] = [], open: boolean[] = [], no: boolean[] = []): string {
  const counts = new Map<keyof typeof T.sessions.did, number>();
  for (const [i, n] of names.entries()) {
    const known = n === "note" ? "noted" : KINDS[n] ?? "other";
    // A command that failed still ran, a change that failed was not made.
    const kind = open[i] ? OPEN[known] ?? known : (known === "edited" || known === "noted") && bad[i] ? "kept" : no[i] ? "refused" : known;
    counts.set(kind, (counts.get(kind) ?? 0) + 1);
  }
  const text = [...counts].map(([k, n]) => T.sessions.did[k](n)).join(", ");
  return text.charAt(0).toUpperCase() + text.slice(1);
}

/** What Claude Code notes after a question, `"Which one?"="This one"`, down to the answers. */
export const answers = (s: string) => [...s.matchAll(/"="((?:[^"\\]|\\.)*)"/g)].map((m) => m[1]).join(" · ") || s;

function copier(text: () => string): HTMLElement {
  const b = h("button", { type: "button", class: "ses-copy" }, T.sessions.copy);
  b.addEventListener("click", async () => {
    await navigator.clipboard.writeText(text());
    b.textContent = T.sessions.copied;
    setTimeout(() => (b.textContent = T.sessions.copy), COPIED_MS);
  });
  return b;
}

/** What a step works on: the lines before and after, or the whole command. */
export function details(item: Item): HTMLElement[] {
  const edit = item.old !== undefined || item.new !== undefined;
  return edit ? [...part(T.sessions.before, item.old, "old"), ...part(T.sessions.after, item.new, "new")] : part(T.sessions.input, item.more);
}
const part = (name: string, text: string | undefined, kind = "") => (text ? [h("small", {}, name), h("pre", { class: kind }, text)] : []);

/** Counts the seconds of each turn from the message to Claude's last words, for sessions that note no duration themselves. */
export const clock = () => {
  let start: number | undefined;
  let before: number | undefined;
  let worked = false;
  return (item: Item): number | undefined => {
    const at = Date.parse(item.at ?? "");
    if (item.k === "bad" || item.text === STOPPED) {
      start = before = undefined;
      worked = false;
    } else if (item.k === "you" || item.k === "note") {
      if (!worked) start = at;
    } else if (item.k === "ai" || item.k === "think" || item.k === "tool") {
      // Nobody wrote in between: a hook sent Claude on, it is still the same turn.
      start ??= before;
      worked = true;
      if (!item.end || start === undefined) return undefined;
      before = start;
      start = undefined;
      worked = false;
      return Math.round((at - before) / 1000);
    }
    return undefined;
  };
};

/** When a turn was over: the time, with the day when that was not today. */
const ended = (at?: string) => {
  if (!at) return "";
  const t = new Date(at);
  const day: Intl.DateTimeFormatOptions = t.toDateString() === new Date().toDateString() ? {} : { weekday: "short", day: "numeric", month: "short" };
  return t.toLocaleString("en-GB", { ...day, hour: "2-digit", minute: "2-digit" });
};
const when = (at?: string) => (at ? new Date(at).toLocaleString() : undefined);
const flat = (s: string) => s.split(/\s+/).join(" ").trim();

type Sending = { text: string; el: HTMLElement };
const SLOW_MS = 4000;
const UNSEEN_MS = 20000;
/** What the daemon writes where a turn was interrupted. */
const STOPPED = "Stopped";
/** How long words that are written to the end may stay until the talk has them. */
const KEEP_MS = 1500;
const tell = (s: Sending, text: string) => s.el.querySelector("small")?.replaceChildren(text);

export function talk(onOlder: () => Promise<void>, from: () => { sid: string; dir: string }, back: (text: string) => Promise<unknown> | null, line: HTMLElement, W: Words = T.sessions) {
  let items: Item[] = [];
  let group: Group | null = null;
  let tools = new Map<string, Tool>();
  let queued: { text: string; el: HTMLElement }[] = [];
  let sending: Sending[] = [];
  let said = 0;
  /** Files whose picture stands above already, since the last message to Claude. */
  let pictured = new Set<string>();
  let open = { commands: stepsOn("commands"), thoughts: stepsOn("thoughts") };
  const older = h("button", { type: "button", class: "ses-older", hidden: true, onclick: () => void onOlder() }, W.older);
  const log = h("div", { class: "ses-log" });
  const wait = h("div", { class: "ses-wait" });
  const words = h("div", { class: "md" });
  const thinks = h("small", {}, W.thinks);
  const now = h("div", { class: "ses-ai ses-now", hidden: true }, thinks, words);
  let written = "";
  /** The last words on their way to an answer, until the talk has them or Claude is stopped in the middle. */
  let half = "";
  let gone = 0;
  const inner = h("div", { class: "ses-in" }, older, log, now, wait, line);
  const down = h("button", { type: "button", class: "ses-down", hidden: true, onclick: () => toEnd() }, W.toEnd);
  const up = h("button", { type: "button", class: "ses-up", title: W.toMineHelp, hidden: true, onclick: () => void toMine() }, W.toMine) as HTMLButtonElement;
  const el = h("div", { class: "ses-talk", tabindex: "0", role: "log", "aria-label": W.talk }, inner, h("div", { class: "ses-jumps" }, up, down));

  const atEnd = () => el.scrollHeight - el.scrollTop - el.clientHeight < NEAR_END;
  let stick = true;
  let top = 0;
  let was = "";
  const toEnd = () => {
    stick = true;
    el.scrollTop = el.scrollHeight;
    top = el.scrollTop;
  };
  const mine = () => [...inner.querySelectorAll<HTMLElement>(".ses-you")];
  const off = (m: HTMLElement) => m.getBoundingClientRect().top - el.getBoundingClientRect().top - LAND;
  const above = (m: HTMLElement) => off(m) < -2;
  /** At the end the way up is there once the last message is out of sight, further up as long as there is one before. */
  const jumps = () => {
    if (!el.clientHeight) return;
    down.hidden = stick;
    const all = mine();
    const last = stick && all.at(-1);
    const hide = last ? !above(last) : !(all.length && above(all[0])) && older.hidden;
    if (up.hidden === hide) return;
    up.hidden = hide;
    if (stick) toEnd();
  };
  /** To the last message of the user above what can be seen, also when it is not loaded yet. */
  const toMine = async () => {
    up.disabled = true;
    let to = mine().filter(above).at(-1);
    while (!to && !older.hidden) {
      const had = items.length;
      await onOlder();
      if (items.length === had) break;
      to = mine().filter(above).at(-1);
    }
    up.disabled = false;
    if (!to) return;
    stick = false;
    el.scrollTop += off(to);
    top = el.scrollTop;
    jumps();
  };
  const onScroll = () => {
    if (!el.clientHeight) return;
    // A column that is dragged or a picture that loads moves the talk too, that is not the user on the way up.
    const size = `${el.scrollHeight} ${el.clientHeight}`;
    stick = atEnd() || (stick && (el.scrollTop >= top || size !== was));
    was = size;
    top = el.scrollTop;
    if (stick && !atEnd()) toEnd();
    jumps();
  };
  el.addEventListener("scroll", onScroll, { passive: true });
  // Pictures come later than their message, and the input below grows with files.
  const sized = new ResizeObserver(() => {
    if (stick) toEnd();
    jumps();
  });
  for (const box of [el, inner]) sized.observe(box);

  const same = (path: string) => path.replaceAll("\\", "/").toLowerCase();
  const inTalk = (item: Item, path = "") => (item.pics ?? []).map((at) => photo({ sid: from().sid, at }, nameOf(path) || W.picture));
  const bubble = (all: string, state = "", item?: Item) => {
    const { text, files } = split(all);
    const pics = item ? inTalk(item) : [];
    return h(
      "div",
      { class: `ses-you ${state}`, title: when(item?.at) },
      pics.length ? h("div", { class: "ses-photos" }, pics) : null,
      files.length ? h("div", { class: "ses-chips" }, files.map((f) => chip(f))) : null,
      text ? h("div", { class: "text" }, text) : null,
      state ? h("small", {}, state === "queued" ? W.queued : null) : null,
    );
  };

  const drawTool = (t: Tool) => {
    const { item, out } = t;
    mount(
      t.body,
      ...details(item),
      ...(out ? part(refused(out) ? W.refused : out.bad ? W.failed : W.output, (refused(out) ? W.refusedText : out.text) || W.nothing, out.bad ? "bad" : "") : []),
    );
    t.drawn = true;
  };

  const name = (g: Group) => (g.label.textContent = did(g.tools.map((x) => (KINDS[x.item.name ?? ""] === "edited" && NOTE.test(x.item.path ?? "") ? "note" : x.item.name ?? "")), g.tools.map((x) => !!x.out?.bad), g.tools.map((x) => !x.out), g.tools.map((x) => refused(x.out))));

  const newGroup = (): Group => {
    const label = h("span", {});
    const list = h("div", { class: "ses-tools" });
    const pics = h("div", { class: "ses-photos" });
    log.append(h("div", {}, h("details", { class: "ses-group", open: open.commands }, h("summary", {}, label), list), pics));
    return { label, list, pics, tools: [] };
  };

  const asked = (item: Item) => {
    const box = h("div", { class: "ses-asked" }, ...(item.ask ?? []).map((q) => h("div", {}, h("b", {}, q.question), h("div", { class: "faint" }, (q.options ?? []).map((o) => o.label).join(" · ")))));
    const answer = h("div", { class: "answer" });
    box.append(answer);
    log.append(box);
    tools.set(item.id ?? "", { item, el: box, body: answer, drawn: false });
  };

  /** Files Claude sent to look at. */
  const sent = (item: Item) => {
    const files = (item.files ?? []).map((path) => (isPicture(path) ? photo({ path }, nameOf(path), chip(path)) : chip(path)));
    const body = h("div", { class: "bad" });
    const box = h("div", { class: "ses-sent" }, item.what ? h("p", {}, item.what) : null, h("div", { class: "ses-photos" }, files), body);
    for (const path of item.files ?? []) pictured.add(same(path));
    log.append(box);
    tools.set(item.id ?? "", { item, el: box, body, drawn: false });
  };

  /** Pictures on the disk that Claude names in its text, like a chart it just made. */
  const named = (box: HTMLElement, text: string) => {
    const paths = picturesIn(text, from().dir).filter((p) => !pictured.has(same(p)));
    if (!paths.length) return;
    whenSeen(box, () => {
      const strip = h("div", { class: "ses-photos" });
      box.querySelector(".md")?.after(strip);
      for (const path of paths) load({ path }).then(() => strip.append(photo({ path }, nameOf(path))), () => undefined);
    });
  };

  const drop = <Q extends { text: string; el: HTMLElement }>(from: Q[], text: string, any = false): Q[] => {
    const i = from.findIndex((q) => flat(q.text) === flat(text));
    const at = i < 0 && any ? 0 : i;
    from[at]?.el.remove();
    return from.filter((_, n) => n !== at);
  };

  const still = () => {
    window.clearTimeout(gone);
    gone = 0;
    written = "";
    now.hidden = true;
    mount(words);
  };

  let count = clock();
  let over: HTMLElement | null = null;
  const turnEnd = (item: Item, secs: number) => {
    over?.remove();
    over = secs >= TURN_MIN_S ? h("div", { class: "ses-turn", title: when(item.at) }, W.took(secs, ended(item.at))) : null;
    if (over) log.append(over);
  };

  const put = (item: Item) => {
    const secs = count(item);
    if (item.k === "you" || item.k === "queued") said += 1;
    if (item.k === "out") {
      const t = tools.get(item.id ?? "");
      if (!t) return;
      t.out = item;
      if (t.item.ask) t.body.textContent = NO.test(item.text ?? "") ? W.unanswered : answers(item.text ?? "");
      else if (t.item.files) t.body.textContent = item.bad ? (item.text ?? "") : "";
      else {
        const path = t.item.path ?? "";
        const pics = inTalk(item, path);
        if (!pics.length && !item.bad && t.item.name === "Write" && isPicture(path)) pics.push(photo({ path }, nameOf(path)));
        if (pics.length) pictured.add(same(path));
        t.pics?.append(...pics);
        t.el.classList.remove("busy");
        t.el.classList.toggle("bad", !!item.bad);
        if (t.drawn) drawTool(t);
        if (t.group) name(t.group);
      }
      return;
    }
    if (item.k === "tool" && !item.ask && !item.files) {
      group ??= newGroup();
      const body = h("div", { class: "ses-body" });
      const box = h("details", { class: "ses-tool busy" }, h("summary", {}, h("b", {}, item.name), h("span", { class: "ellipsis" }, item.what)), body);
      const t: Tool = { item, el: box, body, drawn: false, pics: group.pics, group };
      box.addEventListener("toggle", () => {
        if (box.open && !t.drawn) drawTool(t);
      });
      tools.set(item.id ?? "", t);
      group.tools.push(t);
      group.list.append(box);
      name(group);
      return;
    }
    const text = item.text ?? "";
    if (item.k === "unqueued") {
      queued = drop(queued, text, !text);
      return;
    }
    if (item.k === "queued") {
      sending = drop(sending, text);
      const el = bubble(text, "queued");
      const undo = h("button", { class: "ses-quiet", type: "button", title: W.takeBackHelp, onclick: () => ((undo.disabled = true), void back(text)?.finally(() => (undo.disabled = false))) }, W.takeBack) as HTMLButtonElement;
      el.append(undo);
      queued.push({ text, el });
      wait.append(el);
      return;
    }
    group = null;
    if (item.k === "you" || item.k === "note") over = null;
    if (item.k === "turn") {
      if (item.secs !== undefined) turnEnd(item, item.secs);
    } else if (item.k === "tool") (item.ask ? asked : sent)(item);
    else if (item.k === "you") {
      sending = drop(sending, text);
      pictured = new Set();
      half = "";
      log.append(bubble(text, "", item));
    } else if (item.k === "think") {
      if (flat(text).startsWith(flat(written))) still();
      const md = h("div", { class: "md" });
      md.innerHTML = render(text);
      log.append(h("details", { class: "ses-thought", open: open.thoughts }, h("summary", { title: W.thoughtHelp }, W.thought), h("div", { class: "ses-ai ses-aside", title: when(item.at) }, md)));
    } else if (item.k === "ai") {
      if (flat(text).startsWith(flat(half)) || flat(half).startsWith(flat(text))) half = "";
      if (flat(text).startsWith(flat(written))) still();
      const md = h("div", { class: "md" });
      md.innerHTML = render(text);
      for (const pre of md.querySelectorAll("pre")) {
        const box = h("div", { class: "ses-code" });
        pre.replaceWith(box);
        box.append(pre, copier(() => pre.textContent?.trimEnd() ?? ""));
      }
      const box = h("div", { class: "ses-ai", title: when(item.at) }, md, copier(() => text));
      log.append(box);
      named(box, text);
      if (secs !== undefined) turnEnd(item, secs);
    } else {
      if (text === STOPPED) still();
      log.append(h("div", { class: `ses-note ${item.k === "bad" ? "bad" : ""} ${text.includes("\n") ? "lines" : ""}` }, text.includes("\n") ? text : text.replaceAll("`", "")));
    }
  };

  /** Where Claude was stopped in the middle of a sentence, the talk never gets the words it was writing: they stay as they are. */
  const kept = (more: Item[]): Item[] => {
    const at = more.findIndex((i) => i.k === "note" && i.text === STOPPED);
    if (at < 0 || !half || more.slice(0, at).some((i) => i.k === "ai" && flat(i.text ?? "").startsWith(flat(half)))) return more;
    return [...more.slice(0, at), { k: "ai", text: half }, ...more.slice(at)];
  };

  const clear = () => {
    group = null;
    count = clock();
    over = null;
    pictured = new Set();
    tools = new Map();
    queued = [];
    mount(log);
    for (const q of [...wait.children]) if (q.classList.contains("queued")) q.remove();
  };

  return {
    el,
    /** The talk can be seen again: it follows its end, or stays where the user was. */
    shown() {
      if (stick) toEnd();
      else el.scrollTop = top;
    },
    /** What is loaded and where the user reads in it, unless that is the end. */
    place(): { items: Item[]; at: Place } | null {
      if (stick || !items.length) return null;
      const edge = el.getBoundingClientRect().top;
      const blocks = el.clientHeight ? [...log.children] : [];
      const block = blocks.findIndex((b) => b.getBoundingClientRect().bottom > edge);
      return { items, at: { block, past: block < 0 ? 0 : edge - blocks[block].getBoundingClientRect().top, top } };
    },
    goTo({ block, past, top: was }: Place) {
      stick = false;
      const at = log.children[block];
      el.scrollTop = at ? el.scrollTop + at.getBoundingClientRect().top - el.getBoundingClientRect().top + past : was;
      top = el.scrollTop;
      jumps();
    },
    stepsOpen: () => open.commands && open.thoughts,
    /** Shows every step Claude took in this talk, or only what it wrote. */
    showSteps(on: boolean) {
      open = { commands: on, thoughts: on };
      const end = stick;
      for (const g of log.querySelectorAll<HTMLDetailsElement>(".ses-group, .ses-thought")) g.open = on;
      if (end) toEnd();
    },
    /** What was written to Claude here, oldest first. */
    said: () => items.filter((i) => i.k === "you" || i.k === "queued").map((i) => i.text ?? "").filter((t, n, all) => t && t !== all[n - 1]),
    add(got: Item[]) {
      if (!got.length) return;
      const more = kept(got);
      if (!items.length) mount(log);
      items.push(...more);
      const had = log.lastElementChild;
      // What stood here a moment ago, as the message sent or the words written, only changes its place.
      const known = sending.length + Number(!!written);
      more.forEach(put);
      if (stick) toEnd();
      const fresh: Element[] = [];
      for (let el = had ? had.nextElementSibling : log.firstElementChild; el; el = el.nextElementSibling) fresh.push(el);
      if (stick && fresh.length <= ENTER_MAX && known === sending.length + Number(!!written)) for (const el of fresh) enter(el, 4);
    },
    set(all: Item[], hasOlder: boolean, branch = false) {
      if (items.length ? !all.length : all.length && !sending.length) enter(el);
      items = [...all];
      clear();
      if (!all.length) still();
      items.forEach(put);
      older.hidden = !hasOlder;
      if (!items.length && !sending.length) mount(log, h("div", { class: "ses-note" }, branch ? W.emptyBranch : W.empty));
      toEnd();
    },
    prepend(more: Item[], hasOlder: boolean) {
      const from = el.scrollHeight - el.scrollTop;
      items = [...more, ...items];
      clear();
      items.forEach(put);
      older.hidden = !hasOlder;
      el.scrollTop = el.scrollHeight - from;
    },
    /** The words Claude writes right now. They go once the talk has them. */
    writes(text: string, aside = false) {
      if (!text) {
        if (written && !gone) gone = window.setTimeout(still, KEEP_MS);
        return;
      }
      if (text === written) return;
      const last = [...items].reverse().find((i) => i.k === "ai" || i.k === "think");
      if (last && flat(last.text ?? "") === flat(text)) return still();
      window.clearTimeout(gone);
      gone = 0;
      written = text;
      if (!aside) half = text;
      now.classList.toggle("ses-aside", aside);
      thinks.hidden = !aside;
      now.hidden = false;
      follow(words, render(text));
      if (stick) toEnd();
    },
    /** What Claude has not read yet, as the session itself says: the talk names these only later. */
    next(texts: string[]) {
      const left = [...texts];
      queued = queued.filter((q) => {
        const i = left.findIndex((t) => flat(t) === flat(q.text));
        if (i >= 0) return Boolean(left.splice(i, 1));
        // Claude reads it now: it goes when the talk has it.
        tell(q, W.sent);
        q.el.querySelector(".ses-quiet")?.remove();
        sending.push(q);
        window.setTimeout(() => {
          q.el.remove();
          sending = sending.filter((s) => s !== q);
        }, KEEP_MS);
        return false;
      });
      for (const text of left) put({ k: "queued", text });
    },
    /** Claude never took these messages. */
    unsent(texts: string[]) {
      for (const text of texts) {
        sending = drop(sending, text);
        queued = drop(queued, text);
      }
    },
    /** The session was stopped: what Claude has not read by now stays unread. */
    stopped() {
      for (const s of sending) tell(s, W.unread);
    },
    /** If the last turn was interrupted. */
    halted: () => items.at(-1)?.k === "note" && items.at(-1)?.text === STOPPED,
    /** If something was sent that the talk does not show yet. */
    waits: () => sending.length > 0,
    /** Shows a message at once. It goes when the talk has it, or with `gone`. `ended`: Claude may have to start first. */
    sending(text: string, ended = false): { sent: (busy?: () => boolean) => void; gone: () => void } {
      const one: Sending = { text, el: bubble(text, "sending") };
      const gone = () => {
        one.el.remove();
        sending = sending.filter((s) => s !== one);
      };
      sending.push(one);
      wait.append(one.el);
      toEnd();
      // Out of the input below, which ends where the talk ends.
      enter(one.el, el.getBoundingClientRect().bottom - one.el.getBoundingClientRect().top, SEND_MS);
      const slow = window.setTimeout(() => ended && tell(one, W.slow), SLOW_MS);
      return {
        gone: () => (window.clearTimeout(slow), gone()),
        sent(busy) {
          window.clearTimeout(slow);
          tell(one, "");
          const before = said;
          // Something new from the user is in the talk by now: that is this message, in other words.
          const look = () => (said > before ? gone() : busy?.() ? window.setTimeout(look, UNSEEN_MS) : tell(one, W.notSeen));
          window.setTimeout(look, UNSEEN_MS);
        },
      };
    },
  };
}
