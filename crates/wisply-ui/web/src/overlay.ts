import { apply, fit, PRESETS } from "./accent";
import { call } from "./api";
import { every, h, icon, mount } from "./dom";
import { enter } from "./motion";
import { T } from "./text";
import { play, SOUNDS, type SoundName } from "./sounds";
import { tips } from "./tips";
import { type Colored, firstOf, keysOf, type Limit, limitsOf, news, RANGES, type Row, rowsOf, type Settings, settingsOf, type Spot, type Tone, toneOf, whole } from "./views/overlay-data";
import { mayRenew } from "./views/changelog-data";
import { drafts } from "./views/session-drafts";
import { agentsDo, agentsGet, type Session, type Sessions } from "./views/session-data";
import { PINNED, pinButton, pins } from "./views/session-pins";
import { nameOf, SEEN, seen, session } from "./views/sessions";
import { markup } from "./views/shot";

const KEY = "wisply.overlay";
const LOOK_MS = 3000;
const DRAG_PX = 4;
const HIGH = 80;
const FULL = 96;
const CHATS = { small: [340, 440], medium: [400, 560], large: [480, 700] } as const;
const SETTINGS = [330, 520] as const;
const EDGE = 24;
const USUAL: Record<Colored, { dark: string; light: string }> = {
  works: { dark: "#2fe38b", light: "#0b7a45" },
  asks: { dark: "#ffb84d", light: "#8a5200" },
  done: { dark: PRESETS[0].hex, light: "#1f45d8" },
};
const AI_NAMES: Record<string, string> = { claude: "Claude", codex: "Codex" };
const W = T.overlay;

const root = document.documentElement;
const card = document.getElementById("card") as HTMLElement;
let set = settingsOf(localStorage.getItem(KEY));
let data: Sessions = { rows: [], older: 0, now: 0, writes: false };
let failed = "";
let before: Map<string, Tone> | null = null;
const lit = new Set<string>();
let all = false;
let page: "list" | "settings" | "chat" = "list";
let chat: { row: Session; view: ReturnType<typeof session>; head: HTMLElement; dot: HTMLElement; name: HTMLElement } | null = null;
let auto = false;
/** When the chat of a session was left: what it said until then was read, also if the list learns of it later. */
const read = new Map<string, number>();
const wasRead = (s: Session) => s.since <= (read.get(s.id) ?? 0);
/** When the user looked at the end of a session, here or in the window of Wisply. */
const looked = new Map<string, { since: number; at: number }>();
const lookedAt = (s: Session): number | null => (seen.has(s) ? Math.max(s.since, (looked.get(s.id)?.since === s.since && looked.get(s.id)?.at) || 0) : null);
const rowsNow = () => rowsOf(data.rows, data.now, set, lookedAt, (s) => drafts.has(s.id), pins.at);
/** Remembers since when what is over was looked at. What was so at the start is old news. */
function noteLooked(now: number): void {
  for (const s of data.rows) if (toneOf(s) !== "works" && seen.has(s) && looked.get(s.id)?.since !== s.since) looked.set(s.id, { since: s.since, at: now });
}
let keysBad = "";

/** What only the window can do: its place, its keys, its start with Windows. */
async function win(what: string, ...rest: string[]): Promise<string> {
  const r = await call(["overlay", what, ...rest]);
  if (r.code !== 0) throw new Error(r.out.replace(/^err: /, ""));
  return r.out;
}
const quietly = (what: string, ...rest: string[]): Promise<string> => win(what, ...rest).catch(() => "");

function dress(): void {
  const wisply = localStorage.getItem("wisply.theme") === "light" ? "light" : "dark";
  const theme = set.look === "wisply" ? wisply : set.look;
  root.dataset.theme = theme;
  apply();
  const tone = (c: Colored) => (set.colors[c] ? fit(set.colors[c], theme) : USUAL[c][theme]);
  for (const c of ["works", "asks", "done"] as const) root.style.setProperty(`--t-${c}`, tone(c));
  root.style.setProperty("--solid", `${page === "list" ? set.solid : Math.max(set.solid, FULL)}%`);
  card.style.setProperty("zoom", String(set.size / 100));
  const room = (px: number, most: number) => Math.min(px, (most - EDGE) / (set.size / 100));
  const [w, tall] = page === "chat" ? CHATS[set.chat] : page === "settings" ? SETTINGS : [set.width, 0];
  card.style.width = `${room(w, screen.availWidth)}px`;
  card.style.height = tall ? `${room(tall, screen.availHeight)}px` : "";
  card.style.maxHeight = `${room(screen.availHeight, screen.availHeight)}px`;
}

let sent = "";
let shooting = false;
/** The window is as big as the card. */
async function fitWindow(): Promise<void> {
  if (shooting) return;
  const box = card.getBoundingClientRect();
  const want = JSON.stringify({ w: Math.ceil(box.width), h: Math.ceil(box.height), spot: set.spot });
  if (want === sent || !box.height) return;
  sent = want;
  await quietly("place", want);
}

const painted = () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
/** A picture of the screen without the card, drawn on by the user. The window covers the screen until that is done. */
async function shoot(): Promise<File | null> {
  shooting = true;
  root.classList.add("shooting");
  try {
    await painted();
    for (let what = "now"; ; what = "next") {
      const screens = Number(await win("shot", what));
      const got = await markup(`shot.bmp?${Date.now()}`, screens);
      if (got !== "next") return got;
    }
  } finally {
    shooting = false;
    sent = "";
    // The card only comes back once the window is small again.
    await fitWindow();
    root.classList.remove("shooting");
  }
}

function save(change: Partial<Settings>): void {
  set = { ...set, ...change };
  localStorage.setItem(KEY, JSON.stringify(set));
  dress();
  fitWindow();
}

const button = (name: string, label: string, run: () => void, extra = "") => h("button", { type: "button", class: `ov-icon ${extra}`, title: label, "aria-label": label, onclick: run }, icon(name));

/** Moves the window with the mouse. The window follows the pointer by itself, the page only says when. */
function draggable(el: HTMLElement): HTMLElement {
  let from: { x: number; y: number } | null = null;
  let moving = false;
  let due = 0;
  el.addEventListener("pointerdown", (e) => {
    if (e.button || set.locked || (e.target as Element).closest("button")) return;
    from = { x: e.screenX, y: e.screenY };
    el.setPointerCapture(e.pointerId);
  });
  el.addEventListener("pointermove", (e) => {
    if (!from) return;
    if (!moving && Math.hypot(e.screenX - from.x, e.screenY - from.y) >= DRAG_PX) {
      moving = true;
      quietly("grab");
    }
    if (moving && !due) due = requestAnimationFrame(() => ((due = 0), moving && quietly("move")));
  });
  const end = () => {
    if (moving) void win("drop").then((spot) => save({ spot: JSON.parse(spot) as Spot }), () => "");
    from = null;
    moving = false;
  };
  el.addEventListener("pointerup", end);
  el.addEventListener("pointercancel", end);
  return el;
}

const partName = (p: { key: string; name: string }) => W.parts[p.key] ?? (p.name || T.sessions.usage.limit);
const until = (t: number) => new Date(t * 1000).toLocaleString("en-GB", { weekday: "short", hour: "2-digit", minute: "2-digit" });

const hear = (name: SoundName | "none") => name !== "none" && void play(name, set.volume).catch(() => {});

const LIMITS = "wisply.overlay.limits";
/** All limits seen so far: one that is not told right now can still be switched. */
function knownLimits(): Limit[] {
  try {
    const got: unknown = JSON.parse(localStorage.getItem(LIMITS) ?? "[]");
    if (Array.isArray(got)) return got.filter((l) => typeof l?.id === "string" && typeof l.ai === "string" && typeof l.key === "string" && typeof l.name === "string");
  } catch {
    // Then only what is told now.
  }
  return [];
}
function limits(): Limit[] {
  const known = knownLimits();
  const now = limitsOf(data.plans ?? [], known);
  const text = JSON.stringify(now);
  if (text !== localStorage.getItem(LIMITS)) localStorage.setItem(LIMITS, text);
  return now;
}

function usage(): HTMLElement[] {
  if (!set.usage) return [];
  const plans = data.plans ?? [];
  return plans.flatMap((p) =>
    p.parts
      .filter((x) => !set.noUsage.includes(`${p.ai}/${x.key}`))
      .map((x, _, shown) => {
        const second = !(p.ai in AI_NAMES);
        const name = second ? `${p.name}, ${partName(x)}` : shown.length > 1 || x.key === "day" || x.key.startsWith("model ") ? partName(x) : p.name;
        return h("div", { class: x.used >= HIGH ? "ov-part high" : "ov-part", title: `${p.name}, ${partName(x)}: ${T.sessions.usage.help(x.used, until(x.reset))}` }, h("span", { class: "ellipsis" }, name), h("b", {}, `${Math.round(x.used)}%`), h("progress", { max: 100, value: x.used, "aria-label": name }));
      }),
  );
}

function line({ s, tone, read, pin }: Row): HTMLElement {
  const more = [set.folder ? s.dir_short : "", set.last ? s.last_line : ""].filter(Boolean).join(" · ");
  const since = set.time && tone !== "works" ? T.sessions.since(data.now - s.since) : "";
  const el = h(
    "button",
    { type: "button", class: `ov-row t-${tone}${lit.has(s.id) && set.flash ? " lit" : ""}${read ? " read" : ""}`, "data-id": s.id, title: [nameOf(s), [W.states[tone], tone === "works" ? "" : T.sessions.since(data.now - s.since)].filter(Boolean).join(" · "), s.dir_short, s.last_line.replace(/\*\*|`/g, "")].filter(Boolean).join("\n"), onclick: () => talkTo(s) },
    h("span", { class: "ses-dot" }),
    h("span", { class: "ellipsis name" }, nameOf(s)),
    h("small", {}, [W.states[tone], since].filter(Boolean).join(" · ")),
    more ? h("small", { class: "ellipsis more" }, more) : null,
  );
  el.addEventListener("animationend", () => lit.delete(s.id));
  return h("div", { class: pin ? "ov-item pinned" : "ov-item" }, el, pinButton(s, drawList));
}

let drawn = "";
function drawList(): void {
  if (page !== "list") return;
  const rows = rowsNow();
  const shown = all ? rows : firstOf(rows, set.rows);
  const more = rows.length - firstOf(rows, set.rows).length;
  const parts = usage();
  const state = JSON.stringify([shown.map((r) => [r.s.id, nameOf(r.s), r.tone, r.read, r.pin, T.sessions.since(data.now - r.s.since), r.s.last_line, r.s.dir_short]), rows.length, all, parts.map((p) => p.outerHTML), set, failed, data.now > 0, [...lit]]);
  if (state === drawn) return;
  drawn = state;
  const held = (document.activeElement as HTMLElement | null)?.dataset.id;
  const top = draggable(h("header", { class: set.locked ? "ov-top" : "ov-top free" }, h("div", { class: "ov-usage" }, ...(parts.length ? parts : [h("b", { class: "ov-word" }, T.app)])), button("less", W.off(set.keys), () => quietly("hide")), button("settings", W.settings, () => open("settings"))));
  const none = failed ? W.offline : data.now ? W.quiet : T.sessions.loading;
  mount(
    card,
    top,
    h(
      "div",
      { class: "ov-list" },
      ...shown.map(line),
      rows.length && !failed ? null : h("p", { class: failed ? "ov-none bad" : "ov-none", role: "status" }, none),
      more ? h("button", { type: "button", class: "ov-more", onclick: () => ((all = !all), drawList()) }, all ? W.less : W.more(more)) : null,
    ),
  );
  if (held) card.querySelector<HTMLElement>(`[data-id="${CSS.escape(held)}"]`)?.focus();
  fitWindow();
}

function open(to: typeof page): void {
  if (chat) {
    const now = Date.now() / 1000;
    read.set(chat.row.id, now);
    looked.set(chat.row.id, { since: chat.row.since, at: now });
  }
  chat?.view.close();
  chat = null;
  page = to;
  drawn = "";
  card.className = `ses on-${to}`;
  dress();
  if (to === "settings") drawSettings();
  else if (to === "list") drawList();
  fitWindow();
  enter(card.lastElementChild ?? card, 4);
}

const inWisply = (id: string) => {
  quietly("open", id);
  open("list");
};

function talkTo(s: Session): void {
  lit.delete(s.id);
  open("chat");
  const box = h("div", { class: "ov-chat" });
  const dot = h("span", { class: "ses-dot" });
  const name = h("b", { class: "ellipsis" }, nameOf(s));
  const head = draggable(h("header", { class: set.locked ? "ov-top" : "ov-top free" }, button("back", W.back, () => open("list")), dot, name, button("out", W.open, () => inWisply(chat?.row.id ?? s.id)), button("less", W.off(set.keys), () => quietly("hide"))));
  mount(card, head, box);
  const act = async (argv: string[]) => {
    await agentsDo(argv).catch(() => "");
    await look();
  };
  const view = session(s, box, data.writes, { act, pull: look, form: () => inWisply(s.id), programs: () => inWisply(""), hide: (id) => act(["hide", id]).then(() => open("list")), show: () => {}, shot: shoot, plans: () => data.plans ?? [] }, "");
  chat = { row: s, view, head, dot, name };
  tint();
  seen.add([s], data.now);
  fitWindow();
}

function tint(): void {
  if (!chat) return;
  chat.head.dataset.tone = toneOf(chat.row) ?? "done";
  chat.name.textContent = nameOf(chat.row);
  chat.name.dataset.tip = `${nameOf(chat.row)}\n${chat.row.dir_short}`;
}

const RENEWED = "wisply.overlay.renewed";
/** After an update the card still is the old program. It starts again as soon as nobody needs it. */
function renew(): void {
  const o = { mine: window.wisply, installed: data.version, tried: localStorage.getItem(RENEWED), idle: page === "list" && !document.hasFocus(), asks: rowsNow().some((r) => r.tone === "asks") };
  if (!mayRenew(o)) return;
  localStorage.setItem(RENEWED, data.version ?? "");
  void call(["reopen"]);
}

let asking: Promise<void> | null = null;
/** One question for the list at a time. */
const look = (): Promise<void> => (asking ??= pull().finally(() => (asking = null)));

async function pull(): Promise<void> {
  const without = set.noUsage.filter((id) => !id.includes("/")).map((id) => `-${id}`);
  try {
    const got = await agentsGet<Sessions>("sessions", ...(set.usage ? [`--usage=${["all", ...without].join(",")}`] : []), ...pins.args());
    if (got.partial) got.rows = [...got.rows, ...data.rows.filter((r) => !got.rows.some((n) => n.id === r.id))];
    if (got.plans) got.plans = whole(got.plans, knownLimits(), got.now);
    data = got;
    limits();
    failed = "";
    // Nothing was looked at so far: what ended before today's first look is old news.
    if (!seen.all && !got.partial) seen.add([], got.now);
  } catch (e) {
    failed = String((e as Error).message ?? e);
  }
  if (!failed && !data.partial) {
    seen.add(data.rows.filter(wasRead), data.now);
    noteLooked(before ? data.now : 0);
    const fresh = [...news(before, data.rows)].filter((id) => id !== chat?.row.id && rowsNow().some((r) => r.s.id === id));
    before = new Map(data.rows.map((s) => [s.id, toneOf(s) ?? "works"]));
    for (const id of fresh) lit.add(id);
    if (fresh.length && set.sound) hear(data.rows.some((r) => fresh.includes(r.id) && toneOf(r) === "asks") ? set.askSound : set.doneSound);
  }
  if (chat) {
    const now = data.rows.find((r) => r.id === chat?.row.id) ?? data.rows.find((r) => r.sid && r.sid === chat?.row.sid);
    if (now) {
      chat.row = now;
      chat.view.update(now);
      if (!document.hidden) seen.add([now], data.now);
      tint();
    }
  }
  drawList();
  if (!failed) renew();
}

function drawSettings(): void {
  const flip = (name: string, on: boolean, run: (on: boolean) => void, tip = "", note = "") => h("button", { type: "button", role: "switch", "aria-checked": String(on), title: tip, "data-id": name, onclick: () => (run(!on), again()) }, name, note ? h("small", {}, note) : null);
  const yes = (name: string, k: "usage" | "works" | "done" | "agents" | "folder" | "last" | "time" | "flash" | "sound" | "locked") => flip(name, set[k], (on) => save({ [k]: on }), W.tips[k]);
  const slide = (name: string, k: keyof typeof RANGES, unit: string) => {
    const [min, max, step] = RANGES[k];
    const out = h("output", {}, `${set[k]}${unit}`);
    const input: HTMLInputElement = h("input", { type: "range", min, max, step, value: set[k], "aria-label": name, "data-id": k, oninput: () => ((out.textContent = `${input.value}${unit}`), k !== "size" && save({ [k]: Number(input.value) })), onchange: () => (save({ [k]: Number(input.value) }), k === "volume" && hear(set.doneSound === "none" ? set.askSound : set.doneSound)) });
    return h("label", { class: "ov-slide", title: W.tips[k] }, h("span", {}, name), input, out);
  };
  const oneOf = <V extends string>(name: string, now: V, names: Record<V, string>, run: (v: V) => void) =>
    h("div", { class: "ov-one", role: "group", "aria-label": name }, h("span", {}, name), h("div", {}, ...(Object.entries(names) as [V, string][]).map(([v, label]) => h("button", { type: "button", "aria-pressed": String(v === now), "data-id": `${name} ${v}`, onclick: () => (run(v), again()) }, label))));
  const theme = root.dataset.theme === "light" ? "light" : "dark";
  const color = (c: Colored) => {
    const input: HTMLInputElement = h("input", { type: "color", value: set.colors[c] ?? USUAL[c][theme], "data-id": `color ${c}`, oninput: () => save({ colors: { ...set.colors, [c]: input.value } }), onchange: () => again() });
    return h("label", { title: W.tips.color }, input, W.colors[c]);
  };
  const told = new Set((data.plans ?? []).flatMap((p) => p.parts.map((x) => `${p.ai}/${x.key}`)));
  const limit = (l: Limit) => flip(`${AI_NAMES[l.ai] ?? data.plans?.find((p) => p.ai === l.ai)?.name ?? l.ai}, ${partName(l)}`, !set.noUsage.includes(l.id), (on) => without(l.id, on), told.has(l.id) ? "" : W.tips.noLimit, told.has(l.id) ? "" : W.noLimit);
  const sound = (name: string, k: "doneSound" | "askSound") =>
    h("div", { class: "ov-sounds", role: "group", "aria-label": name }, h("span", {}, name), h("div", {}, ...(["none", ...Object.keys(SOUNDS)] as (SoundName | "none")[]).map((v) => h("button", { type: "button", "aria-pressed": String(v === set[k]), "data-id": `${k} ${v}`, onclick: () => (save({ [k]: v }), hear(v), again()) }, W.sounds[v]))));
  const without = (id: string, on: boolean) => save({ noUsage: on ? set.noUsage.filter((x) => x !== id) : [...set.noUsage, id] });
  const catchKeys: HTMLButtonElement = h("button", { type: "button", class: "ov-keys", "data-id": "keys", title: W.tips.keys, onclick: () => listen() }, set.keys || W.noKeys);
  const listen = () => {
    catchKeys.textContent = W.press;
    // The old keys would hide the card while the new ones are being pressed.
    quietly("keys", "");
    const stop = () => {
      window.removeEventListener("keydown", on, true);
      catchKeys.removeEventListener("blur", back);
    };
    const take = async (keys: string) => {
      stop();
      keysBad = await win("keys", keys).then(() => "", (e: Error) => e.message);
      if (keysBad) quietly("keys", set.keys);
      else save({ keys });
      again();
    };
    const back = () => void take(set.keys);
    const on = (e: KeyboardEvent) => {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === "Escape") return back();
      if (e.key === "Backspace" || e.key === "Delete") return void take("");
      const keys = keysOf(e);
      if (keys) void take(keys);
    };
    window.addEventListener("keydown", on, true);
    catchKeys.addEventListener("blur", back);
  };
  const body = h(
    "div",
    { class: "ov-set" },
    h("h2", {}, W.look),
    oneOf(W.theme, set.look, W.themes, (look) => save({ look })),
    slide(W.size, "size", "%"),
    slide(W.solid, "solid", "%"),
    slide(W.width, "width", ""),
    oneOf(W.chat, set.chat, W.chats, (v) => save({ chat: v })),
    h("div", { class: "ov-colors" }, color("works"), color("asks"), color("done")),
    Object.keys(set.colors).length ? h("button", { type: "button", class: "ov-more", onclick: () => (save({ colors: {} }), again()) }, W.colorsBack) : null,
    h("h2", {}, W.usageHead),
    yes(W.usage, "usage"),
    ...(set.usage ? limits().map((l) => h("div", { class: "inner" }, limit(l))) : []),
    h("h2", {}, W.content),
    yes(W.works, "works"),
    yes(W.done, "done"),
    set.done ? slide(W.stay, "stay", " min") : null,
    yes(W.agents, "agents"),
    slide(W.rows, "rows", ""),
    yes(W.time, "time"),
    yes(W.folder, "folder"),
    yes(W.last, "last"),
    h("h2", {}, W.acts),
    yes(W.flash, "flash"),
    yes(W.sound, "sound"),
    ...(set.sound ? [sound(W.doneSound, "doneSound"), sound(W.askSound, "askSound"), slide(W.volume, "volume", "%")] : []),
    flip(W.games, set.games, (games) => (save({ games }), quietly("games", games ? "over" : "under")), W.tips.games),
    flip(W.auto, auto, (on) => ((auto = on), void win("auto", on ? "on" : "off").catch(() => (auto = !on)).then(again)), W.tips.auto),
    h("div", { class: "ov-one" }, h("span", {}, W.keys), catchKeys),
    keysBad ? h("p", { class: "ov-none bad", role: "alert" }, keysBad) : null,
    h("h2", {}, W.place),
    yes(W.locked, "locked"),
    h("p", { class: "ov-none" }, W.placeHelp),
    set.spot ? h("button", { type: "button", class: "ov-more", title: W.tips.home, onclick: () => (save({ spot: null }), again()) }, W.home) : null,
  );
  const again = () => {
    if (page !== "settings") return;
    const old = card.querySelector(".ov-set");
    const [at, held] = [old?.scrollTop ?? 0, (document.activeElement as HTMLElement | null)?.dataset.id];
    drawSettings();
    const fresh = card.querySelector(".ov-set");
    if (fresh) fresh.scrollTop = at;
    if (held) card.querySelector<HTMLElement>(`[data-id="${CSS.escape(held)}"]`)?.focus();
  };
  mount(card, draggable(h("header", { class: set.locked ? "ov-top" : "ov-top free" }, button("back", W.back, () => open("list")), h("b", { class: "ellipsis" }, W.settings))), body);
}

for (const [event, by] of [["pointerdown", "pointer"], ["keydown", "keys"]]) window.addEventListener(event, () => (root.dataset.by = by), true);
window.addEventListener("keydown", (e) => {
  if (e.key !== "Escape" || e.defaultPrevented || page === "list") return;
  const at = e.target as Element;
  // In the text Escape stops Claude, and nobody loses what was typed.
  if (at.closest(".pick.open, dialog") || (at.matches("textarea, input:not([type=range])") && ((at as HTMLInputElement).value || (chat && toneOf(chat.row) === "works")))) return;
  open("list");
});
window.addEventListener("storage", (e) => {
  if (e.key === SEEN) {
    seen.join();
    noteLooked(before ? Date.now() / 1000 : 0);
  }
  // Pinned in the big window: an old one is not in the list yet.
  if (e.key === PINNED) void look();
  dress();
  drawList();
});
const away = () => root.classList.toggle("away", !document.hasFocus());
for (const e of ["focus", "blur"]) window.addEventListener(e, away);
away();
new ResizeObserver(fitWindow).observe(card);
tips(card);
/** The window came back: the keys, or a second start. */
window.addEventListener("shown", () => void look());

card.className = "ses on-list";
dress();
drawList();
quietly("games", set.games ? "over" : "under");
void win("auto").then((on) => (auto = on === "on"), () => "");
void win("keys", set.keys).catch((e: Error) => (keysBad = e.message));
void look();
every(() => void look(), LOOK_MS);
