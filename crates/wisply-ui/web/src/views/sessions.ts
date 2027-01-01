import { far } from "../api";
import { every, h, icon, menu, mount, pick } from "../dom";
import { grip } from "../grip";
import { enter, glide, slide, surface } from "../motion";
import { T, wordsOf } from "../text";
import { clock, tokens, type Status } from "./agent-data";
import { accountChoices, accountOf } from "./session-accounts";
import { type Ai, programs, watchAis, works as canRun } from "./session-ais";
import { type Own, question, withTicked } from "./session-card";
import { type Place, talk } from "./session-chat";
import { agentsDo, agentsGet, asRow, can, current, type Item, other, whose, type Piece, type Plan, type Question, type Session, type Sessions, type Turn } from "./session-data";
import { join } from "./session-files";
import { drafts } from "./session-drafts";
import { byThumb, composer, type Draft, dropOn, type Kind, type Now, refill, setter, ultra } from "./session-input";
import { type Doing, doing, help, quoter } from "./session-keys";
import { type Mode, type Model, modelName, modelOf } from "./session-menu";
import { starter } from "./session-new";
import { PINNED, pinButton, pins } from "./session-pins";
import { remote } from "./session-remote";
import type { Shown } from "./session-term";
import { at as clockAt, usageArgs, usageBox } from "./session-usage";
import { changeView, taskList } from "./session-work";

const LIST_MS = 3000;
/** A newer list is on its way then. */
const MORE_MS = 700;
const LOOKS = 3;
const READ_MS = 1200;
const READ_IDLE = 3;
const WARM_MS = 30000;
const HALT_MS = 12000;
const UNDO_MS = 10000;
/** Tools that only ask the user: their names say nothing. */
const ASKS = new Set(["AskUserQuestion", "ExitPlanMode", "EnterPlanMode"]);
/** A session that ended has to start first. */
const STARTS_MS = 25000;
const NOTHING_NEW_MS = 150;
/** A phone may ask 20 times a second, for everything together. */
const FAR_MS = 250;
/** Claude Code says this when one of its own screens is open, like the one behind /config. */
const SCREEN = "dialog open";
const NONE: Draft = { text: "", files: [] };
export const SEEN = "wisply.seen";
const SEEN_MAX = 200;
const LAST = "wisply.last";
/** The place of the AI programs, where else the id of a session stands. */
const PROGRAMS = "programs";
/** The place of a new session. */
const NEW = "new";
/** So many agents of one session stand below it at first. */
const AGENTS_MAX = 8;
/** So many talks the user left further up are kept, with what was loaded of them. */
const PLACES_MAX = 12;
const LISTED = /^(Task(Create|Update)|TodoWrite)$/;
drafts.tidy();
/** What stands in the field on the card, and for which question. */
const owns = new Map<string, Own & { of: string }>();
/** The talks the user left while reading further up, by their id. */
const places = new Map<string, { items: Item[]; at: Place; from: number; to: number }>();
/** Messages that went back into the input, by session, so that they do so only once. */
const given = new Map<string, string>();

const waitsForYou = (s: Session) => s.waits !== "" || s.status === "waiting";
export const works = (s: Session) => s.status === "running" && !s.waits;
export const nameOf = (s: Session) => s.name || s.dir_short || s.id;
/** The session as its own line tells it, which is newer than the list. */
function newest(row: Session, live: Turn | null): Session {
  if (!live || live.state === "off") return row;
  if (live.state === "waiting") return { ...row, status: "waiting", waits: row.waits || T.sessions.states.waiting };
  if (live.state !== "idle") return { ...row, status: "running", waits: "", since: live.since };
  return row.status === "running" || row.waits ? { ...row, status: "done", waits: "" } : row;
}

/** The list as it stood the last time, so that it is there at once. */
function lastList(): Sessions | null {
  try {
    const last = JSON.parse(localStorage.getItem(LAST) ?? "null") as Sessions | null;
    return Array.isArray(last?.rows) ? last : null;
  } catch {
    return null;
  }
}

const message = (e: unknown) => String((e as Error).message ?? e);

/** A model that was picked here and has not answered yet: the talk still names the one before. */
const picked = new Map<string, { was: string; now: string }>();
const modelNow = (s: Session) => {
  const p = picked.get(s.id);
  return p?.was === s.model ? p.now : modelName(s.model);
};

function stateOf(s: Session): { tone: Status; word: string } {
  if (s.waits) return { tone: "waiting", word: T.sessions.states.waiting };
  if (s.status === "waiting" && !s.context) return { tone: "done", word: T.sessions.ready };
  return { tone: s.status, word: T.sessions.states[s.status] };
}

/** Which finished sessions were looked at, by the end of their last turn. The rest stands bold in the list. */
export const seen = {
  all: JSON.parse(localStorage.getItem(SEEN) ?? "null") as { from: number; at: Record<string, number> } | null,
  /** Takes over what was looked at in another window of Wisply. */
  join(): void {
    const theirs = JSON.parse(localStorage.getItem(SEEN) ?? "null") as typeof this.all;
    if (!theirs || !this.all) return void (this.all ??= theirs);
    for (const [id, at] of Object.entries(theirs.at)) this.all.at[id] = Math.max(at, this.all.at[id] ?? 0);
  },
  has(s: Session): boolean {
    return works(s) || s.since <= Math.max(this.all?.from ?? 0, this.all?.at[s.id] ?? 0);
  },
  add(rows: Session[], now: number): void {
    const known = this.all ?? { from: now, at: {} };
    const fresh = rows.filter((s) => !works(s) && (known.at[s.id] ?? 0) < s.since);
    if (this.all && !fresh.length) return;
    for (const s of fresh) known.at[s.id] = s.since;
    known.at = Object.fromEntries(Object.entries(known.at).sort((a, b) => b[1] - a[1]).slice(0, SEEN_MAX));
    this.all = known;
    localStorage.setItem(SEEN, JSON.stringify(known));
  },
};

export type Open = { id: () => string; sid: () => string; update: (s: Session) => void; do: (what: Doing) => void; rename: () => void; inTerm: () => boolean; close: () => void };

export async function sessions(view: HTMLElement, first?: string, ai = ""): Promise<() => void> {
  const joined = (e: StorageEvent) => {
    if (e.key === SEEN) seen.join();
    if (e.key === PINNED) void pull();
  };
  window.addEventListener("storage", joined);
  const last = lastList();
  let data: Sessions = last ?? { rows: [], older: 0, now: 0, writes: false };
  let left = false;
  let kept = "";
  let failed = "";
  let all = false;
  let hidden = false;
  let query = "";
  let open: Open | null = null;
  let closeForm = () => {};
  /** Where there is only room for one, the talk covers the list. */
  const covers = (on: boolean) => box.classList.toggle("in", on);
  /** Asked for by the address, but not in the list yet. */
  let wanted = first && first !== PROGRAMS && first !== NEW ? first : "";
  const list = h("div", { class: "ses-list" });
  const main = h("div", { class: "ses-main" });
  const hint = h("div", { class: "ses-hint error", role: "status" });
  /** Which sessions show their agents, where the user chose that, and which show all of them. */
  const unfolded = new Map<string, boolean>();
  const allOf = new Set<string>();
  const agentsOf = (s: Session): Session[] => {
    const own = [...data.rows.filter((r) => r.agent && r.parent === s.id && r.id !== s.id && !pins.has(r)), ...(s.helpers ?? []).map((a) => asRow(a, s))];
    return own.sort((a, b) => Number(works(b)) - Number(works(a)) || b.since - a.since);
  };
  const find = (id?: string): Session | undefined => {
    if (!id) return undefined;
    const row = data.rows.find((r) => r.id === id);
    const of = row ? undefined : data.rows.find((r) => r.helpers?.some((a) => a.id === id));
    return row ?? (of && agentsOf(of).find((a) => a.id === id));
  };
  const search = h("input", {
    type: "search",
    placeholder: T.sessions.search,
    oninput: (e: Event) => {
      query = (e.target as HTMLInputElement).value.trim().toLowerCase();
      if (query && !all) {
        all = true;
        void pull();
      }
      drawList();
    },
  });

  let asking = 0;
  let soon = 0;
  let looks = 0;
  /** Asks for the list. While other sessions work, a newer one is always on its way: a few quick looks, then the usual pace. */
  const pull = (): Promise<void> => {
    looks = 0;
    return look();
  };
  const look = async (byHand = false) => {
    asking += 1;
    try {
      const every = all;
      const got = await agentsGet<Sessions>("sessions", ...(every ? ["--all"] : pins.args()), ...usageArgs(byHand));
      // Claude Code has not answered yet: what was known of it stays.
      if (got.partial) got.rows = [...got.rows, ...data.rows.filter((r) => !other(r) && !got.rows.some((n) => n.id === r.id))];
      data = got;
      failed = "";
      const now = JSON.stringify(data.rows);
      if (!every && !data.partial && now !== kept) localStorage.setItem(LAST, JSON.stringify({ ...data, more: false }));
      if (!every) kept = now;
    } catch (e) {
      failed = message(e);
    }
    asking -= 1;
    if (left) return;
    clearTimeout(soon);
    if (data.more && looks < LOOKS) {
      looks += 1;
      soon = window.setTimeout(() => asking || left || void look(), MORE_MS);
    }
    const current = find(open?.id()) ?? data.rows.find((r) => r.sid && r.sid === open?.sid());
    if (data.now) seen.add(current && !document.hidden ? [current] : [], data.now);
    drawList();
    usage.draw(data.plans);
    if (wanted) {
      const row = find(wanted);
      if (row) show(row);
      else if (!data.partial) wanted = "";
    }
    if (!current) return;
    open?.update(current);
    if (location.hash !== `#/agents/${current.id}`) at(current.id);
  };

  const act = async (argv: string[]) => {
    hint.textContent = "";
    try {
      await agentsDo(argv);
    } catch (e) {
      hint.textContent = message(e);
    }
    await pull();
  };

  const undo = h("div", { class: "ses-undo", role: "status", hidden: true });
  let undoing = 0;
  /** Takes sessions out of the list, and offers them back for a moment. */
  const hide = async (argv: string[]) => {
    const shown = new Set(data.rows.filter((r) => !r.hidden).map((r) => r.id));
    if (open && argv[1] === open.id()) neighbour();
    await act(["hide", ...argv.slice(1)]);
    const gone = data.rows.filter((r) => r.hidden && shown.has(r.id)).map((r) => r.id);
    if (!gone.length) return;
    const end = () => (undo.hidden = true);
    const back = async () => {
      end();
      for (const id of gone) await act(["reopen", id]);
    };
    mount(undo, h("span", {}, T.sessions.hid(gone.length)), h("button", { type: "button", onclick: () => void back() }, T.sessions.undo));
    undo.hidden = false;
    clearTimeout(undoing);
    undoing = window.setTimeout(end, UNDO_MS);
  };
  const deeds = (s: Session) => {
    if (s.helper) return [];
    const [rename, off, on] = (["rename", "hide", "reopen"] as const).map((k) => T.sessions.actions[k][0]);
    return [
      s.hidden || far() ? null : { label: pins.has(s) ? T.sessions.unpin : T.sessions.pin, run: () => (pins.flip(s), drawList()) },
      data.writes ? { label: rename, run: () => (show(s), open?.rename()) } : null,
      s.hidden ? { label: on, run: () => void act(["reopen", s.id]) } : s.status !== "running" && !waitsForYou(s) ? { label: off, run: () => void hide(["hide", s.id]) } : null,
    ].filter((d) => d !== null);
  };

  const usage = usageBox(async () => {
    await look(true);
    looks = 0;
  });

  const stays = (s: Session): boolean => s.id === open?.id() || pins.has(s) || current(s, data.now) || agentsOf(s).some(stays);

  /** The agents of a session that work or just finished, and all of them once the older ones are shown. */
  const inside = (s: Session, fits: (s: Session) => boolean): HTMLElement | null => {
    const mine = agentsOf(s).filter((a) => !query || fits(a) || fits(s));
    if (!mine.length) return null;
    const now = all || query ? mine : mine.filter(stays);
    if (!now.length) return null;
    const on = unfolded.get(s.id) ?? (mine.some(stays) || !!query);
    const some = allOf.has(s.id) ? mine : now.filter((a, i) => i < AGENTS_MAX || works(a) || a.id === open?.id());
    const fold = () => (unfolded.set(s.id, !on), drawList());
    return h(
      "div",
      { class: "ses-inner" },
      h("button", { type: "button", class: "ses-fold", "aria-expanded": String(on), onclick: fold }, T.sessions.agents(allOf.has(s.id) ? mine.length : now.length, mine.filter(works).length)),
      ...(on ? some.map((a) => row(a, fits)) : []),
      on && some.length < mine.length ? h("button", { type: "button", class: "ses-more", onclick: () => (allOf.add(s.id), drawList()) }, T.sessions.allAgents(mine.length)) : null,
    );
  };

  const row = (s: Session, fits: (s: Session) => boolean): HTMLElement => {
    const { tone, word } = stateOf(s);
    const fresh = !s.helper && !seen.has(s);
    return h(
      "div",
      { class: "ses-item" },
      h(
        "button",
        { type: "button", "data-key": s.id, "data-state": tone, class: `ses-row s-${tone} ${s.id === open?.id() ? "on" : ""} ${fresh ? "fresh" : ""} ${s.hidden ? "covered" : ""}`, "aria-current": s.id === open?.id() ? "true" : undefined, title: `${nameOf(s)}\n${word}${s.last_line ? `\n${s.last_line}` : ""}`, onclick: () => show(s), oncontextmenu: (e: Event) => menu(e as MouseEvent, deeds(s)) },
        h("span", { class: "ses-dot" }),
        h("span", { class: "ellipsis name" }, nameOf(s)),
        h("small", {}, s.status !== "done" || s.waits ? word : fresh ? T.sessions.unseen : T.sessions.since(data.now - s.since)),
        h("small", { class: "ellipsis more" }, [pins.has(s) && s.name ? s.dir_short : "", s.hidden && !s.agent ? T.sessions.hiddenMark : "", s.helper ? T.sessions.helper : s.agent ? T.sessions.agent : "", whose(s), modelNow(s), s.ultracode ? T.sessions.ultra : s.effort].filter(Boolean).join(" · ")),
      ),
      s.helper || s.hidden ? null : pinButton(s, drawList),
      inside(s, fits),
    );
  };

  /** While the user types into the search, the list answers at once. */
  const drawList = () => (query ? fill() : glide(list, fill));
  const fill = () => {
    if (failed && !data.rows.length) return mount(list, h("div", { class: "error" }, failed));
    const fits = (s: Session) => !query || `${s.name} ${s.dir_short} ${s.last_line} ${s.ai_name ?? ""} ${s.account ?? ""}`.toLowerCase().includes(query);
    const deep = (s: Session): boolean => fits(s) || agentsOf(s).some(deep);
    const known = new Map(data.rows.map((s) => [s.id, s]));
    const inList = (s: Session) => hidden || !s.hidden || s.id === open?.id();
    /** An agent stands below its session, also when it is done and hidden. */
    const below = (s: Session): boolean => {
      const of = s.agent && s.parent !== s.id && !pins.has(s) ? known.get(s.parent) : undefined;
      return !!of && (inList(of) || below(of));
    };
    const listed = data.rows.filter((s) => !below(s) && inList(s) && deep(s));
    const seen = all || query ? listed : listed.filter((s) => (hidden && s.hidden) || stays(s));
    const older = data.older + listed.length - seen.length;
    const groups = new Map<string, Session[]>();
    const pinned = seen.filter(pins.has).sort((a, b) => pins.at(a) - pins.at(b));
    if (pinned.length) groups.set(T.sessions.pinned, pinned);
    for (const s of seen) {
      if (pinned.includes(s)) continue;
      const key = s.dir_short || "—";
      groups.set(key, [...(groups.get(key) ?? []), s]);
    }
    const covered = data.rows.filter((s) => s.hidden && !below(s)).length;
    const at = list.scrollTop;
    mount(
      list,
      data.warn ? h("div", { class: "faint pad" }, data.warn) : null,
      ...[...groups].map(([name, rows]) => h("section", {}, h("h3", { "data-key": `in ${name}` }, name), ...rows.map((s) => row(s, fits)))),
      seen.length ? null : h("div", { class: "faint pad" }, query ? T.sessions.noMatch : data.now ? T.sessions.none : T.sessions.loading),
      covered || hidden ? h("button", { type: "button", class: "ses-more", onclick: () => { hidden = !hidden; drawList(); } }, hidden ? T.sessions.coverHidden : T.sessions.showHidden(covered)) : null,
      older || all ? h("button", { type: "button", class: "ses-more", onclick: () => { all = !all; void pull(); } }, all ? T.sessions.onlyRecent : T.sessions.showOlder(older)) : null,
    );
    list.scrollTop = at;
  };

  const at = (id: string) => history.replaceState(null, "", id ? `#/agents/${id}` : "#/agents");

  const leave = () => {
    closeForm();
    closeForm = () => {};
    open?.close();
    open = null;
    toPrograms.removeAttribute("aria-current");
  };
  const welcome = () => {
    leave();
    covers(false);
    at("");
    mount(
      main,
      h(
        "div",
        { class: "ses-welcome" },
        h("h2", {}, T.sessions.welcome),
        h("p", {}, T.sessions.welcomeText),
        h("dl", {}, ...T.sessions.legend.flatMap(([tone, name, what]) => [h("dt", { class: `s-${tone}` }, h("span", { class: "ses-dot" }), name), h("dd", {}, what)])),
      ),
    );
    drawList();
  };

  const showPrograms = (id = "") => {
    if (far()) return void (hint.textContent = T.remote.onPc);
    wanted = "";
    leave();
    covers(true);
    at(id ? `${PROGRAMS}/${id}` : PROGRAMS);
    toPrograms.setAttribute("aria-current", "true");
    const dir = [...data.rows].sort((a, b) => b.since - a.since)[0]?.dir ?? "";
    const box = programs(id, dir);
    closeForm = box.close;
    mount(main, h("div", { class: "ses-scroll" }, box.el));
    drawList();
  };

  const form = (under: Session | null) => {
    wanted = "";
    leave();
    covers(true);
    const box = starter(
      data.rows,
      under,
      async (id, text) => {
        await pull();
        const made = data.rows.find((r) => r.id === id);
        if (made) show(made, text);
        else welcome();
      },
      () => (under ? show(under) : welcome()),
      showPrograms,
    );
    closeForm = box.close;
    mount(main, h("div", { class: "ses-scroll" }, box.el));
    drawList();
  };

  const show = (s: Session, sent = "") => {
    wanted = "";
    if (open?.id() === s.id) return;
    leave();
    covers(true);
    hint.textContent = "";
    at(s.id);
    open = session(s, main, data.writes, { act, form, pull, programs: showPrograms, hide: (id) => hide(["hide", id]), show: (id) => show(find(id) ?? s), back: far() ? welcome : undefined, plans: () => data.plans ?? [] }, sent);
    seen.add([s], data.now);
    drawList();
  };

  let loaded = Promise.resolve();
  // The form offers the folders of the sessions.
  const add = h("button", { type: "button", class: "ses-fresh", onclick: () => void loaded.then(() => form(null)) }, icon("plus"), T.sessions.newSession);
  const toPrograms = h("button", { type: "button", class: "ses-to-ais", title: T.sessions.programs.openHelp, onclick: () => void loaded.then(() => showPrograms()) }, T.sessions.programs.open);
  const side = h("aside", {}, h("div", { class: "ses-tools-top" }, add, search), hint, list, undo, usage.el, far() ? null : toPrograms);
  side.append(grip(side, { key: "chats", label: T.sessions.chatsWidth, min: 180, max: 560, rest: 400 }));
  const box = h("div", { class: "ses" }, side, main);
  mount(view, box);
  const begin = () => {
    const start = find(first);
    if (first === PROGRAMS) showPrograms(ai);
    else if (first === NEW) form(null);
    else if (start) show(start);
    else if (!open) welcome();
  };
  drawList();
  usage.draw(data.plans);
  loaded = pull();
  if (!last) await loaded;
  begin();
  const step = (by: number) => {
    const rows = [...list.querySelectorAll<HTMLElement>(".ses-row")];
    const next = rows[rows.findIndex((r) => r.classList.contains("on")) + by] ?? (open ? undefined : rows[0]);
    next?.click();
    list.querySelector(".ses-row.on")?.scrollIntoView({ block: "nearest" });
  };
  /** To the row below, or above when it is the last one. Never into another project. */
  const neighbour = () => {
    const rows = [...(list.querySelector(".ses-row.on")?.closest("section")?.querySelectorAll<HTMLElement>(".ses-row") ?? [])];
    const at = rows.findIndex((r) => r.classList.contains("on"));
    const next = rows[at + 1] ?? rows[at - 1];
    if (next) next.click();
    else welcome();
  };
  const keys = (e: KeyboardEvent) => {
    const what = doing(e);
    if (!what || open?.inTerm() || document.querySelector("dialog[open]")) return;
    e.preventDefault();
    e.stopPropagation();
    if (what === "help") help();
    else if (what === "fresh") form(null);
    else if (what === "before" || what === "next") step(what === "next" ? 1 : -1);
    else open?.do(what);
  };
  window.addEventListener("keydown", keys, true);
  const stop = every(() => asking || void look(), LIST_MS);
  return () => {
    left = true;
    stop();
    window.removeEventListener("keydown", keys, true);
    window.removeEventListener("storage", joined);
    closeForm();
    open?.close();
  };
}

export type Tools = { act: (argv: string[]) => Promise<void>; form: (under: Session) => void; pull: () => Promise<void>; programs: (id: string) => void; hide: (id: string) => Promise<void>; show: (id: string) => void; shot?: () => Promise<File | null>; back?: () => void; plans?: () => Plan[] };
type Want = Partial<Now> & { ultracode?: "on" | "off"; account?: string };
type Part = "chat" | "changes" | "term";

export function session(start: Session, main: HTMLElement, writes: boolean, tools: Tools, sent: string): Open {
  let { id } = start;
  /** As the list has it, and with what its own line says. */
  let row = start;
  let s = start;
  let live: Turn | null = null;
  let halting = 0;
  let alive = true;
  let from = 0;
  let to = -1;
  let turn = 0;
  let reading = false;
  let asked = "";
  let handed = 0;
  /** The question that has its answer: the card goes at once, Claude needs a moment to take it. */
  let answered = "";
  /** What stands on the card, with the choices that are ticked. */
  let open: { q: Question; key: string; picked: Set<number> } | null = null;
  let term: Shown | "opening" | null = null;
  let diff = false;
  const W = wordsOf(other(start) ? start.ai_name : undefined);
  // Only Claude's sessions need the terminal of Windows for that.
  const canWrite = () => (writes || other(s)) && s.background;
  /** In a terminal of the user only messages, a stop and another account: the rest is set there. */
  const canType = () => canWrite() || !!s.reach;
  /** The terminal stays on the PC. */
  const canTerm = () => !far() && can(s, "term");
  const toWords = () => byThumb() || input.area.focus();

  const busy = h("div", { class: "ses-busy", hidden: true });
  const log = talk(
    () => older(),
    () => s,
    (text) => (live ? agentsDo(["back", id], text).then(() => (log.unsent([text]), giveBack([text])), say) : null),
    busy,
    W,
  );
  const tasks = taskList(W.tasksHelp);
  const head = h("div", { class: "ses-title" });
  const error = h("div", { class: "error", role: "alert" });
  const card = h("div", { class: "ses-card", hidden: true });
  /** At its limit: where it could go on. */
  const limit = h("div", { class: "ses-card", hidden: true });
  let moving = false;
  const termBox = h("div", { class: "ses-term", hidden: true });
  const say = (e: unknown) => {
    error.textContent = message(e);
    error.classList.toggle("mild", e === W.notRead);
  };
  const mild = (text: string) => {
    error.textContent = text;
    error.classList.add("mild");
  };
  const changed = changeView(say);

  let now: Now = { model: "", effort: "", mode: "" };
  let models: Model[] = [];
  let modes: Mode[] | undefined = other(start) ? [] : undefined;
  let usual: Partial<Now> | undefined;
  /** Chosen and shown, but not yet set in Claude. */
  let changing: Want = {};
  /** What the next change sends. Quick clicks go together. */
  let batch: Want | null = null;
  let closing: Promise<unknown> = Promise.resolve();
  let line: Promise<unknown> = Promise.resolve();
  /** Changes and messages reach Claude in the order they were made. */
  const inLine = <R>(run: () => Promise<R>): Promise<R> => {
    const done = line.then(() => closing).then(run);
    line = done.catch(() => {});
    return done;
  };
  let warmed = 0;
  /** Has the way to Claude ready before the message is written. */
  const warm = () => {
    if (!canWrite() || Date.now() - warmed < WARM_MS) return;
    warmed = Date.now();
    void agentsDo(["warm", id]).catch(() => "");
  };
  let leaving = false;
  const sets = h("div", { class: "ses-sets" });
  const input = composer({
    dir: () => s.dir,
    ai: () => s.ai ?? "",
    words: () => W,
    rows: 1,
    placeholder: W.write,
    live: true,
    onSend: () => void submit(),
    onError: say,
    onChange: () => {
      drafts.set(id, input.draft());
      if (input.draft().text) warm();
    },
    onEscape: () => {
      if (works(s)) interrupt();
    },
    onOffer: (o) => {
      models = o.models;
      if (!other(s)) usual = o.usual;
      if (other(s)) modes = o.modes ?? [];
      refill(sets, drawSets);
    },
    history: () => log.said(),
    shot: tools.shot,
  });
  const send = h("button", { type: "button", class: "primary ses-send", title: W.sendHelp, "aria-label": T.sessions.send, onclick: () => input.talks() || void submit() }, icon("send")) as HTMLButtonElement;
  const halt = h("button", { type: "button", class: "ses-halt", title: W.haltHelp, "aria-label": T.sessions.halt, onclick: () => interrupt() }, icon("halt")) as HTMLButtonElement;
  input.foot.append(sets, h("span", { class: "grow" }), halt, send);
  const write = h("div", { class: "ses-foot" }, input.el, h("small", { class: "faint" }, T.sessions.keys));
  const elsewhere = h("div", { class: "ses-note" });

  const goesOn = () => {
    clearTimeout(halting);
    halting = 0;
  };
  /** Shows at once that Claude is told to stop. */
  const interrupt = () => {
    if (halting) return;
    toWords();
    halting = window.setTimeout(() => (goesOn(), paint()), HALT_MS);
    paint();
    void agentsDo(["break", id]).catch((e) => (goesOn(), say(e), paint()));
  };

  let ais: Ai[] = [];
  const account = () => {
    const now = changing.account ?? accountOf(s);
    const list = accountChoices(ais, tools.plans?.() ?? [], now);
    const el = pick(list, now, (to) => {
      const a = ais.find((x) => x.id === to);
      if (a && canRun(a)) return to === now ? undefined : change({ account: to });
      drawSets();
      tools.programs(a ? to : "claude");
    });
    el.dataset.kind = "account";
    const button = el.querySelector("button");
    button?.setAttribute("aria-label", `${T.sessions.accounts.label}: ${list.find((c) => c.value === now)?.label ?? now}`);
    button?.setAttribute("title", T.sessions.accounts.help);
    return el;
  };
  let plansDrawn = "";
  /** New numbers of the plans go into the list of the accounts, unless someone is in there. */
  const freshPlans = () => {
    const now = JSON.stringify(tools.plans?.());
    if (!ais.length || now === plansDrawn || sets.contains(document.activeElement)) return;
    plansDrawn = now;
    drawSets();
  };
  /** Goes on where the limit stopped it, with another account. */
  const goOn = async (to: NonNullable<Session["offer"]>) => {
    error.textContent = "";
    moving = true;
    paint();
    let bubble: ReturnType<typeof log.sending> | null = null;
    try {
      await inLine(() => agentsDo(["set", id, `--account=${to.id}`]));
      // Claude in a terminal starts again there and goes on by itself.
      if (s.background) {
        warmed = 0;
        if (alive) bubble = log.sending(T.sessions.accounts.goes, true);
        handed = Date.now();
        await inLine(() => agentsDo(["say", id], T.sessions.accounts.goes));
        bubble?.sent(() => works(s));
      }
    } catch (e) {
      bubble?.gone();
      say(e);
    }
    await tools.pull();
    moving = false;
    if (!alive) return;
    paint();
    void read();
  };
  const drawLimit = () => {
    const to = s.offer;
    limit.hidden = !to || !!far() || (s.background && !canWrite()) || works(s) || !!term || diff;
    if (!to || limit.hidden) return limit.replaceChildren();
    const A = T.sessions.accounts;
    const go = h("button", { type: "button", class: "primary", onclick: () => void goOn(to) }, A.goOn(to.name)) as HTMLButtonElement;
    go.disabled = moving;
    mount(limit, h("p", {}, A.full(s.reset_at ? clockAt(s.reset_at) : "")), h("div", { class: "row" }, go, to.used === null ? null : h("small", { class: "faint" }, A.used(to.used))));
  };

  const drawSets = () => {
    if (sets.querySelector(".open")) return;
    if (!canWrite()) return mount(sets, ais.length ? account() : null, changing.account ? h("small", { class: "faint" }, T.sessions.changing) : null);
    const shown = { ...now, ...changing };
    const [model, effort, mode] = (["model", "effort", "mode"] as Kind[]).map((k) => setter(k, shown, models, false, (v) => change({ [k]: v }), modes, W, usual));
    mount(sets, model, effort, can(s, "ultra") ? ultra(changing.ultracode ? changing.ultracode === "on" : s.ultracode, (v) => change({ ultracode: v })) : null, mode);
    if (ais.length) sets.append(account());
    if (Object.keys(changing).length) sets.append(h("small", { class: "faint" }, T.sessions.changing));
  };
  // Another account starts a process of its own: the old one is not needed for that.
  sets.addEventListener("pointerdown", (e) => (e.target as HTMLElement).closest('[data-kind="account"]') || warm());
  sets.addEventListener("keydown", (e) => {
    if (e.key === "Escape") toWords();
  });
  const readSets = async () => {
    if (!canWrite()) return;
    const got = await agentsGet<Now>("setup", id).catch(() => now);
    if (alive) isSet(got);
  };
  const isSet = (got: Now) => {
    now = { model: got.model || s.model, effort: got.effort || s.effort, mode: got.mode };
    drawSets();
  };
  const change = (want: Want) => {
    error.textContent = "";
    Object.assign(changing, want);
    drawSets();
    toWords();
    if (batch) {
      Object.assign(batch, want);
      return;
    }
    const mine: Want = { ...want };
    batch = mine;
    void inLine(async () => {
      if (batch === mine) batch = null;
      const got = JSON.parse(await agentsDo(["set", id, ...Object.entries(mine).map(([k, v]) => `--${k}=${v}`)])) as Now;
      if (mine.account) warmed = 0;
      if (alive && !mine.ultracode) isSet(got);
      if (mine.model && s.context) {
        const name = modelOf(models, got.model)?.name ?? modelName(got.model);
        picked.set(id, { was: row.model, now: name });
        if (alive) mild(T.sessions.fromNext(name));
      }
    })
      .catch(async (e) => {
        say(e);
        await readSets();
      })
      .then(() => (mine.ultracode || mine.account ? tools.pull() : undefined))
      .then(() => {
        for (const k of Object.keys(mine) as (keyof Want)[]) if (changing[k] === mine[k] && !(batch && k in batch)) delete changing[k];
        if (alive) refill(sets, drawSets);
        void tools.pull();
      });
  };

  /** Model and effort are set for this session only. Typed into Claude Code they would count for all new ones. */
  const openSet = (kind: string) => {
    const button = sets.querySelector<HTMLElement>(`[data-kind="${kind}"] > button`);
    button?.focus();
    button?.click();
  };
  const ownCommand = (text: string): boolean => {
    const u = /^\/effort\s+ultracode(?:\s+(on|off))?$/.exec(text);
    if (u && can(s, "ultra")) {
      change({ ultracode: u[1] === "off" ? "off" : "on" });
      return true;
    }
    const m = /^\/(model|effort)(?:\s+(\S+))?$/.exec(text);
    if (!m) return false;
    if (m[2]) change({ [m[1]]: m[2] });
    else openSet(m[1]);
    return true;
  };
  /** The talk that was cleared: what still comes from it is not shown. */
  let cleared = "";
  /** Answers in own words, from the card or the input. */
  const tell = async (to: NonNullable<typeof open>, text: string): Promise<boolean> => {
    const bubble = log.sending(text);
    const taken = await answer(to, undefined, text);
    // An answer stands below its question in the talk. A no with a reason stands there as a message.
    if (taken && to.q.kind !== "question") bubble.sent(() => works(s));
    else bubble.gone();
    return taken;
  };
  const submit = async () => {
    await input.settled();
    const draft = input.draft();
    const text = join(draft.text, draft.files);
    if (!text || !alive) return;
    error.textContent = "";
    input.set(NONE);
    const words = !!open?.q.own && !!s.waits && !/^[/!]/.test(text);
    if (!words && !draft.files.length && canWrite() && ownCommand(text)) return;
    if (diff) go("chat");
    if (open && words) {
      const taken = await tell(open, text);
      if (!taken && alive && !input.draft().text) input.set(draft);
      return;
    }
    const command = input.command(/^\/(\S+)/.exec(text)?.[1] ?? "");
    const bubble = log.sending(text, !works(s));
    handed = Date.now();
    paint();
    goesOn();
    batch = null;
    let screen = false;
    const sid = s.sid;
    try {
      const said = await inLine(() => agentsDo(["say", id], text));
      if (said === "cleared" && alive) {
        cleared = sid;
        log.set([], false);
      }
      screen = said.startsWith("panel") || command?.from === "screen";
      // Commands show up in the talk in other words, or not at all.
      if (/^[/!]/.test(text)) bubble.gone();
      else bubble.sent(() => works(s));
    } catch (e) {
      bubble.gone();
      const next = alive ? input.draft() : drafts.get(id);
      const both = { text: [draft.text, next.text].filter(Boolean).join("\n\n"), files: [...draft.files, ...next.files] };
      if (alive) input.set(both);
      else drafts.set(id, both);
      say(e);
    }
    if (screen && alive && !term && !far()) void toggleTerm();
    void read();
    void tools.pull();
  };

  const parts: [Part, string, string][] = [
    ["chat", W.chat, W.chatTab],
    ["changes", T.sessions.changes, T.sessions.changesTab],
    ["term", W.term, W.termHelp],
  ];
  const part = (): Part => (term ? "term" : diff ? "changes" : "chat");
  const hasTerm = () => !!term || (canWrite() && canTerm());
  let front: Part = "chat";
  /** Another part came to the front since the last look: it comes in, and the mark goes over to its button. */
  const turned = (before?: DOMRect) => {
    if (front === part()) return;
    front = part();
    surface(front === "term" ? termBox : front === "changes" ? changed.el : log.el);
    const button = head.querySelector(".ses-parts [aria-pressed='true']");
    if (before && button) slide(before, button);
  };
  const go = (to: Part) => {
    if (to === part()) return;
    diff = to === "changes";
    if (error.classList.contains("mild")) error.textContent = "";
    if (to === "term" || term) void toggleTerm();
    else paint();
    if (diff) void changed.load(s.sid, s.dir);
    if (to === "chat" && !write.hidden) toWords();
  };
  const fork = async () => {
    error.textContent = "";
    try {
      const made = (JSON.parse(await agentsDo(["fork", id])) as { id: string }).id;
      await tools.pull();
      if (alive) tools.show(made);
    } catch (e) {
      say(e);
    }
  };
  const rename = () => {
    const field = h("input", { type: "text", class: "ses-name", maxlength: "60", value: nameOf(s), "aria-label": T.sessions.name });
    let over = false;
    const end = (take: boolean) => {
      const name = field.value.trim();
      // Taking the field away is a blur too.
      if (over) return;
      over = true;
      field.remove();
      if (take && name && name !== nameOf(s)) {
        row = { ...row, name };
        s = { ...s, name };
        void agentsDo(["say", id], `/rename ${name}`).catch(say).then(() => read());
      }
      paint();
    };
    field.addEventListener("keydown", (e) => {
      e.stopPropagation();
      if (e.key === "Enter" || e.key === "Escape") end(e.key === "Enter");
    });
    field.addEventListener("blur", () => end(true));
    head.querySelector("h2")?.replaceWith(field);
    field.select();
  };
  const steps = () => {
    log.showSteps(!log.stepsOpen());
    paint();
  };
  const deeds: Record<string, () => void> = {
    agent: () => tools.form(s),
    fork: () => void fork(),
    rename,
    window: () => void tools.act(["window", id]),
    steps,
    fewer: steps,
    stop: () => void stopAll(),
    hide: () => void tools.hide(id),
    reopen: () => void tools.act(["reopen", id]),
    help,
  };
  const more = () => {
    const rests = s.status !== "running" && !waitsForYou(s);
    const able = [writes && !s.agent && can(s, "under") && "agent", canWrite() && can(s, "fork") && "fork", canWrite() && !term && "rename", canWrite() && !far() && !term && !works(s) && !s.waits && s.can?.window && "window", log.stepsOpen() ? "fewer" : "steps", canWrite() && !rests && "stop", rests && !s.helper && (s.hidden ? "reopen" : "hide"), !far() && "help"].filter((d): d is string => !!d);
    const list = able.map((value) => ({ value, label: W.actions[value][0], hint: W.actions[value][1] }));
    const box = pick(list, T.sessions.more, (v) => {
      paint();
      deeds[v]();
    });
    box.classList.add("ses-deeds");
    return box;
  };
  const stopAll = async () => {
    await tools.act(["stop", id]);
    if (!works(s)) log.stopped();
  };

  /** The terminal on its way. The session can get another id by it, so leaving early waits for it too. */
  let coming: Promise<Shown> | null = null;
  const leaveTerm = (shown: Promise<Shown | null>) => {
    leaving = true;
    closing = shown
      .then((t) => t?.close())
      .then(() => tools.pull())
      .catch(say)
      .then(() => {
        leaving = false;
        if (!alive) return;
        paint();
        warmed = 0;
        warm();
      });
  };
  const toggleTerm = async () => {
    error.textContent = "";
    if (term) {
      leaveTerm(term === "opening" ? coming!.catch(() => null) : Promise.resolve(term));
      term = null;
      void closing.then(readSets);
    } else {
      termBox.hidden = false;
      term = "opening";
      paint();
      const over = (why: string) => {
        say(why);
        if (term) void toggleTerm().then(() => say(why));
      };
      const mine = closing.then(async () => (await import("./session-term")).terminal(termBox, id, over, moved));
      coming = mine;
      try {
        const shown = await mine;
        if (coming === mine && term) {
          if (alive) term = shown;
          else void shown.close();
        }
      } catch (e) {
        if (coming === mine) term = null;
        say(e);
      }
    }
    if (!term) {
      termBox.hidden = true;
      termBox.replaceChildren();
    }
    paint();
    if (!term && !write.hidden) toWords();
  };

  /** Takes over what was typed for this session in the other window. */
  const theirs = (of: string) => {
    if (of === id && !document.hasFocus()) input.set(drafts.get(id));
  };

  /** The session goes on under another id. */
  const moved = (to: string) => {
    if (to === id) return;
    drafts.move(id, to);
    pins.move(id, to);
    owns.delete(id);
    id = to;
    theirs(id);
    void tools.pull();
  };

  const screenCard = () => {
    asked = SCREEN;
    wordsFor(null);
    const shut = h("button", { type: "button", onclick: () => void ((shut.disabled = true), agentsDo(["close", id, "--panel"]).catch(say).then(() => tools.pull())) }, T.sessions.closeScreen);
    const go = h("button", { type: "button", class: "primary", onclick: () => void toggleTerm() }, T.sessions.openTerm);
    mount(card, h("p", {}, far() ? T.remote.screenOpen : T.sessions.screenOpen), h("div", { class: "row" }, far() ? null : go, shut));
  };
  const ask = async () => {
    if (s.waits === SCREEN && canWrite()) {
      if (asked !== SCREEN) screenCard();
      return;
    }
    const q = await agentsGet<Question>("question", id).catch(() => null);
    if (!alive || !s.waits) return;
    const key = JSON.stringify([q, canWrite()]);
    if (key === asked) return;
    asked = key;
    if (!q) return;
    const of = JSON.stringify([q.key, q.kind, q.title, q.text, q.step, q.options]);
    const typed = drafts.own(id, of);
    const kept = owns.get(id) ?? (typed ? { of, text: typed, open: true } : undefined);
    const same = kept?.of === of;
    const own = same ? kept : { of, text: "", open: false };
    owns.set(id, own);
    const now: NonNullable<typeof open> = { q, key, picked: (!q.on?.length && same && open?.picked) || new Set(q.on ?? []) };
    open = now;
    wordsFor(q);
    if (!card.hasChildNodes()) enter(card, 8);
    // The field loses the focus while its answer is on the way: when it comes back, typing goes on.
    const typing = own.open && (document.activeElement === document.body || card.contains(document.activeElement));
    const give = (n?: number, words?: string) => void (words ? tell(now, words) : answer(now, n));
    mount(card, ...question(q, canWrite(), now.picked, own, give, interrupt, W));
    if (typing) card.querySelector("textarea")?.focus();
    if (answered) {
      answered = "";
      paint();
    }
  };
  /** The input takes own words for what is asked, or a message. */
  const wordsFor = (q: Question | null) => {
    if (!q) open = null;
    input.say(q?.own ? W.ownWords[q.kind ?? "question"] : W.write);
  };
  const answer = async ({ q, key, picked }: NonNullable<typeof open>, n?: number, own = ""): Promise<boolean> => {
    for (const b of card.querySelectorAll<HTMLButtonElement | HTMLTextAreaElement>("button, textarea")) b.disabled = true;
    error.textContent = "";
    const again = () => {
      if (asked === key) asked = answered = "";
      if (alive) paint();
    };
    answered = key;
    paint();
    const chosen = n ? String(n) : q.many ? [...picked].sort().join(",") : "";
    try {
      await agentsDo(["pick", id, chosen || "own", ...(q.key ? [`--key=${q.key}`] : [])], own && withTicked(q, picked, own) || undefined);
      // Without a direct line the buttons stay off until Claude's screen shows something new, or the click got lost.
      if (!q.key) setTimeout(again, 5000);
      else owns.delete(id);
      drafts.setOwn(id, "", "");
      return true;
    } catch (e) {
      again();
      say(e);
      return false;
    } finally {
      void tools.pull();
    }
  };

  /** A message is on its way and Claude has not begun: the line below says so from the first moment. */
  const starts = () => !works(s) && log.waits() && Date.now() - handed < STARTS_MS;
  const doingNow = (): string => {
    const words = W.doing;
    if (halting || live?.state === "stopping") return words.stopping;
    if (s.waits && answered) return words.answered;
    if (starts()) return W.sending;
    if (!works(s)) return T.sessions.behind(live?.tasks ?? 0);
    const again = /^retry (\d+)\/(\d+)$/.exec(live?.doing ?? "");
    const step = live?.doing === "thinking" ? words.thinking : live?.doing === "compacting" ? words.compacting : again ? words.retry(again[1], again[2]) : live?.doing && !ASKS.has(live.doing) ? words.tool(live.doing) : live?.text ? words.writing : T.sessions.working;
    return `${live?.state === "starting" ? words.starting : step} ${clock(Date.now() / 1000 - s.since)}`;
  };

  const paint = () => {
    if (!works(s)) goesOn();
    // On the way back from the terminal its screen closes by itself.
    const waits = leaving && s.waits === SCREEN ? "" : s.waits;
    const { tone, word: state } = stateOf(s);
    const word = tone === "done" && log.halted() ? T.sessions.halted : state;
    const mark = head.querySelector(".ses-parts [aria-pressed='true']")?.getBoundingClientRect();
    // A name that is typed or a list that is open stays as it is.
    if (!head.querySelector(".ses-name, .pick.open")) {
      const name = canWrite() && !term ? h("button", { type: "button", title: T.sessions.renameHelp, onclick: rename }, nameOf(s)) : nameOf(s);
      mount(
        head,
        tools.back ? h("button", { type: "button", class: "ses-back", "aria-label": T.remote.back, onclick: tools.back }, icon("back")) : null,
        h("span", { class: `ses-dot s-${tone}` }),
        h("div", { class: "grow" }, h("h2", { class: "ellipsis" }, name), h("div", { class: "faint ellipsis" }, [word, whose(s), s.dir_short, ...(canWrite() ? [] : [modelName(s.model), s.effort, s.ultracode ? T.sessions.ultra : ""])].filter(Boolean).join(" · "), s.context ? h("span", { title: `${T.sessions.contextHelp}\n${T.sessions.soFar(tokens(s.tokens), s.cost_est.toFixed(2))}` }, ` · ${T.sessions.context(s.context)}`) : null)),
        h("div", { class: "ses-parts" }, parts.filter(([p]) => p !== "term" || hasTerm()).map(([p, label, title]) => h("button", { type: "button", title, "aria-pressed": String(p === part()), onclick: () => go(p) }, label))),
        far() || s.helper ? null : h("button", { type: "button", class: "ses-remote", title: T.remote.help, onclick: () => remote(id, nameOf(s)) }, icon("phone"), T.remote.name),
        more(),
      );
    }
    drawLimit();
    const covered = log.el.hidden;
    log.el.hidden = !!term || diff;
    if (covered && !log.el.hidden) log.shown();
    changed.el.hidden = !!term || !diff;
    turned(mark);
    const away = write.hidden;
    write.hidden = !canType() || !!term || (!canWrite() && !!waits);
    if (!waits) wordsFor(null), owns.delete(id);
    if (away && !write.hidden) input.grow();
    elsewhere.hidden = canWrite();
    elsewhere.textContent = s.helper ? T.sessions.helperOnly : s.reach && !waits ? T.sessions.typedThere : T.sessions.elsewhere;
    halt.hidden = !works(s);
    halt.disabled = !!halting || live?.state === "stopping";
    const done = !!waits && !!answered && answered === asked;
    card.hidden = !waits || !!term || done;
    log.el.classList.toggle("asks", !card.hidden && canWrite());
    const active = works(s) || done || starts();
    busy.hidden = !(active || (live?.tasks && !waits)) || (!!waits && !done);
    busy.classList.toggle("on", active);
    busy.textContent = doingNow();
    if (waits) void ask();
    else if (asked) {
      asked = answered = "";
      card.replaceChildren();
    }
  };

  const giveBack = (texts: string[]) => {
    const draft = input.draft();
    // The other window may have put them there already.
    input.set({ ...draft, text: [...texts.filter((t) => !draft.text.includes(t)), draft.text].filter(Boolean).join("\n\n") });
  };

  const hear = (next: Turn | null) => {
    const old = live;
    live = next;
    if (next?.rev === old?.rev) return;
    const before = JSON.stringify(s);
    const worked = works(s);
    s = newest(row, live);
    log.writes(live?.text ?? "", live?.aside);
    if (live && live.state !== "off") log.next(live.next);
    const lost = live?.lost ?? [];
    if (lost.length && given.get(id) !== live?.lost_key) {
      given.set(id, live?.lost_key ?? "");
      log.unsent(lost);
      giveBack(lost);
      if (!live?.error) say(W.notRead);
    }
    if (live?.error && live.error !== old?.error) {
      say(live.error);
      const fix = T.sessions.fix[live.fix ?? ""];
      if (fix && !far()) error.append(" ", h("button", { type: "button", onclick: () => tools.programs(s.account_id || (s.ai ?? "")) }, fix));
    }
    if (before !== JSON.stringify(s) || live?.state !== old?.state || live?.tasks !== old?.tasks || s.waits) paint();
    else busy.textContent = doingNow();
    if (worked !== works(s) || live?.state !== old?.state) {
      if (diff && worked && !works(s)) void changed.load(s.sid, s.dir);
      void tools.pull();
    }
  };

  /** Reads what is new. With a direct line it asks on and on: each time the daemon answers as soon as there is something. */
  const read = async () => {
    if (reading || !alive || !s.sid) return;
    reading = true;
    const sid = s.sid;
    const rev = live?.rev;
    let next = -1;
    try {
      const piece = await agentsGet<Piece>("read", sid, ...(to < 0 ? [] : [`--from=${to}`, ...(live ? ["--wait", `--rev=${rev}`] : [])]));
      if (alive && sid === s.sid && sid !== cleared) {
        if (piece.from !== undefined) {
          from = piece.from;
          if (to < 0 || piece.items.length) log.set(piece.items, from > 0, piece.branch);
        } else log.add(piece.items);
        if (to < 0 || piece.items.some((i) => LISTED.test(i.name ?? ""))) void tasks.load(sid);
        to = piece.to;
        hear(piece.live ?? null);
        if (live) next = piece.items.length || live.rev !== rev ? 0 : NOTHING_NEW_MS;
        if (far() && next >= 0) next = FAR_MS;
      }
    } catch (e) {
      if (alive) say(e);
    }
    reading = false;
    if (sid !== s.sid) next = 0;
    if (next >= 0) window.setTimeout(() => void read(), next);
  };

  const older = async () => {
    const [sid, before] = [s.sid, from];
    const piece = await agentsGet<Piece>("read", sid, `--before=${before}`).catch(() => null);
    if (!piece || !alive || sid !== s.sid || before !== from) return;
    from = piece.from ?? 0;
    log.prepend(piece.items, from > 0);
  };

  const box = h("div", { class: "ses-open" }, head, log.el, changed.el, termBox, card, limit, error, tasks.el, write, elsewhere);
  dropOn(box, (files) => {
    if (!canType()) return;
    if (term && term !== "opening") term.add(files);
    else if (!write.hidden) input.add(files);
  });
  mount(main, box);
  surface(box);
  const noQuote = quoter([log.el, changed.el], (text) => {
    if (write.hidden) return;
    const draft = input.draft();
    const said = text.split("\n").map((l) => `> ${l}`).join("\n");
    input.set({ ...draft, text: `${draft.text ? `${draft.text.trimEnd()}\n\n` : ""}${said}\n\n` });
    toWords();
  });
  paint();
  const left = places.get(s.sid);
  if (left && !sent) {
    ({ from, to } = left);
    log.set(left.items, from > 0);
    log.goTo(left.at);
    void tasks.load(s.sid);
  }
  places.delete(s.sid);
  input.set(drafts.get(id));
  const stopDrafts = drafts.watch((of) => theirs(of));
  card.addEventListener("input", () => {
    const own = owns.get(id);
    if (own) drafts.setOwn(id, own.of, own.text);
  });
  void readSets();
  const stopAis =
    far() || other(start) || start.helper
      ? () => {}
      : watchAis(
          (got) => {
            ais = got.ais;
            refill(sets, drawSets);
          },
          () => {},
        );
  if (sent) {
    log.sending(sent);
    handed = Date.now();
    paint();
  }
  void read();
  const stopRead = every(() => {
    turn += 1;
    if (works(s)) busy.textContent = doingNow();
    else if (busy.classList.contains("on") && !starts()) paint();
    if (works(s) || log.waits() || turn % READ_IDLE === 0) void read();
  }, READ_MS);
  if (canType()) toWords();

  return {
    id: () => id,
    sid: () => s.sid,
    inTerm: () => termBox.contains(document.activeElement),
    rename: () => void (canWrite() && !term && rename()),
    do(what) {
      if (what === "steps") steps();
      else if (what === "changes") go(diff ? "chat" : "changes");
      else if (!canWrite()) return;
      else if (what === "term") canTerm() && go(term ? "chat" : "term");
      else if (write.hidden) return;
      else if (what === "ultracode") can(s, "ultra") && change({ ultracode: (changing.ultracode ? changing.ultracode === "on" : s.ultracode) ? "off" : "on" });
      else openSet(what);
    },
    update(from) {
      if (from.id !== id) moved(from.id);
      if (from.sid !== s.sid) [to, live] = [-1, null];
      row = from;
      const next = newest(row, live);
      const other = JSON.stringify(next) !== JSON.stringify(s);
      if (diff && works(s) && !works(next)) void changed.load(next.sid, next.dir);
      s = next;
      if (other || s.waits) paint();
      freshPlans();
      if (other) {
        void read();
        void readSets();
      }
    },
    close() {
      const read = s.sid !== cleared && to >= 0 ? log.place() : null;
      if (read) places.set(s.sid, { ...read, from, to });
      for (const [old] of [...places].slice(0, -PLACES_MAX)) places.delete(old);
      alive = false;
      stopAis();
      goesOn();
      stopRead();
      stopDrafts();
      input.close();
      noQuote();
      if (warmed) void agentsDo(["cool", id]).catch(() => "");
      if (term && term !== "opening") void term.close();
    },
  };
}
