import { board, call, plain, type TokenData } from "../api";
import { h, mount, pick } from "../dom";
import { heading, partTabs } from "../guide";
import { askTheme, newLook, setLook, type Theme, THEMES } from "../look";
import { colorRow } from "./color";
import { setSteps, stepsOn, type Steps } from "./session-chat";
import { sessionsOn, setSessions } from "./session-data";
import { T } from "../text";
import { savers } from "./savers";
import { skillsSection } from "./seen";

type Lesson = { sig: string; cmd: string; target: string; kind: string; fix: string; ups: number; downs: number };
type Field = { key: string; kind: "bool" | "text" | "pick" | "path"; options?: string[] };

const FIELDS: Field[] = [
  { key: "agents_notify", kind: "bool" },
  { key: "news", kind: "bool" },
  { key: "gemini", kind: "bool" },
  { key: "gemini_model", kind: "text" },
  { key: "memory", kind: "bool" },
  { key: "memory_learn", kind: "bool" },
  { key: "learn", kind: "bool" },
  { key: "brain", kind: "bool" },
  { key: "cleanup", kind: "bool" },
  { key: "pointer", kind: "bool" },
  { key: "window", kind: "bool" },
  { key: "focus", kind: "pick", options: ["never", "away", "idle"] },
  { key: "browser", kind: "pick", options: ["auto", "brave", "chrome", "edge"] },
  { key: "vault", kind: "path" },
  { key: "vault_inbox", kind: "path" },
];

const SECTIONS: [string, string[]][] = [
  ["memory", ["memory", "memory_learn", "learn", "brain", "gemini", "gemini_model"]],
  ["browser", ["browser", "window", "cleanup", "pointer", "focus"]],
  ["vault", ["vault", "vault_inbox"]],
];

const RANGES = ["today", "7", "30", "all"] as const;
type Range = (typeof RANGES)[number] | "claude";
const RANGE_KEY = "wisply.tokens";
const GROUPS = ["day", "week", "month"] as const;
const GROUP_KEY = "wisply.tokens.by";

export function short(n: number): string {
  for (const [size, unit] of [[1e9, "B"], [1e6, "M"], [1e3, "k"]] as const) {
    if (n >= size) return `${(n / size).toFixed(n >= 10 * size ? 0 : 1)}${unit}`;
  }
  return String(Math.round(n));
}

export function pct(part: number, whole: number): number {
  return whole > 0 ? Math.round((100 * part) / whole) : 0;
}

export function stat(label: string, value: string, note: string, tone = ""): HTMLElement {
  return h("div", { class: `stat ${tone}` }, h("div", { class: "label" }, label), h("div", { class: "value" }, value), h("div", { class: "note" }, note));
}

function days(d: TokenData, range: Range): TokenData["series"] {
  const n = range === "today" ? 1 : Number(range);
  if (d.by !== "day" || !n) return d.series;
  const have = new Map(d.series.map((p) => [p.date, p]));
  const out: TokenData["series"] = [];
  for (let i = n - 1; i >= 0; i--) {
    const t = new Date();
    t.setDate(t.getDate() - i);
    const date = `${t.getFullYear()}-${String(t.getMonth() + 1).padStart(2, "0")}-${String(t.getDate()).padStart(2, "0")}`;
    out.push(have.get(date) ?? { date, used: 0, saved: 0 });
  }
  return out;
}

function chart(d: TokenData, range: Range): HTMLElement {
  const series = days(d, range);
  const top = Math.max(1, ...series.map((p) => p.used + p.saved));
  const step = Math.ceil(series.length / 14);
  const cols = series.map((p, i) => {
    const day = d.by === "month" ? p.date.slice(0, 7) : p.date.slice(5).replace("-", "/");
    return h(
      "div",
      { class: "col", title: T.tokens.tip(day, short(p.used), short(p.saved)) },
      h("div", { class: "stack" }, h("div", { class: "saved", style: `height:${(100 * p.saved) / top}%` }), h("div", { class: "used", style: `height:${(100 * p.used) / top}%` })),
      h("div", { class: "day", style: step > 1 ? "overflow:visible" : "" }, i % step === 0 ? day : "\u00a0"),
    );
  });
  return h(
    "section",
    { class: "panel" },
    h("div", { class: "row" }, h("h2", { class: "grow", style: "margin:0" }, T.tokens.by[d.by]), h("span", { class: "key saved" }, T.tokens.saved), h("span", { class: "key used" }, T.tokens.used)),
    cols.length ? h("div", { class: "bars" }, cols) : h("div", { class: "faint" }, T.tokens.none),
  );
}

function kinds(d: TokenData): HTMLElement {
  const most = Math.max(1, ...d.groups.map((g) => g.without ?? g.used));
  return h(
    "section",
    { class: "panel" },
    h("h2", { style: "margin-top:0" }, T.tokens.byKind),
    h(
      "div",
      { class: "krows" },
      h("div", { class: "krow head" }, h("span", {}, T.tokens.kind), h("span", {}, T.tokens.runs), h("span", {}, T.tokens.used), h("span", {}, T.tokens.without), h("span", {}, T.tokens.saved), h("span", {})),
      d.groups.map((g) =>
        h(
          "div",
          { class: "krow" },
          h("span", { class: "name" }, g.name.charAt(0).toUpperCase() + g.name.slice(1)),
          h("span", {}, g.runs.toLocaleString("en-US")),
          h("span", {}, short(g.used)),
          h("span", { class: "faint" }, g.without === null ? "–" : short(g.without)),
          h("span", { class: g.saved ? "good" : "faint" }, g.saved === null ? "–" : `${short(g.saved)} · ${pct(g.saved, g.without ?? 0)}%`),
          h("span", { class: "meter" }, h("span", { class: "used", style: `width:${(100 * g.used) / most}%` }), g.saved ? h("span", { class: "saved", style: `width:${(100 * g.saved) / most}%` }) : null),
        ),
      ),
    ),
  );
}

function commands(d: TokenData): HTMLElement | null {
  if (!d.cmds?.length) return null;
  const most = Math.max(1, ...d.cmds.map((c) => c.without ?? c.used));
  return h(
    "section",
    { class: "panel" },
    h("h2", { style: "margin-top:0" }, T.tokens.every),
    h(
      "div",
      { class: "krows" },
      h("div", { class: "krow head" }, h("span", {}, T.tokens.cmd), h("span", {}, T.tokens.runs), h("span", {}, T.tokens.used), h("span", {}, T.tokens.without), h("span", {}, T.tokens.saved), h("span", {})),
      d.cmds.map((c) =>
        h(
          "div",
          { class: "krow" },
          h("code", { class: "name" }, c.cmd),
          h("span", {}, c.runs.toLocaleString("en-US")),
          h("span", {}, short(c.used)),
          h("span", { class: "faint" }, c.without === null ? "–" : short(c.without)),
          h("span", { class: c.saved ? "good" : "faint" }, c.saved === null ? "–" : `${short(c.saved)} · ${pct(c.saved, c.without ?? 0)}%`),
          h("span", { class: "meter" }, h("span", { class: "used", style: `width:${(100 * c.used) / most}%` }), c.saved ? h("span", { class: "saved", style: `width:${(100 * c.saved) / most}%` }) : null),
        ),
      ),
    ),
  );
}

function extras(d: TokenData): HTMLElement | null {
  const lines = [
    d.routines ? T.tokens.routines(d.routines.runs, short(d.routines.saved)) : "",
    d.brain ? T.tokens.brain(d.brain.snaps, short(d.brain.saved)) : "",
    d.trimmed ? T.tokens.trimmed(short(d.trimmed.tokens), d.trimmed.since?.slice(5) ?? "") : "",
  ].filter(Boolean);
  if (!d.top.length && !lines.length) return null;
  return h(
    "section",
    { class: "panel" },
    d.top.length ? h("h2", { style: "margin-top:0" }, T.tokens.top) : null,
    d.top.length ? h("div", { class: "chips" }, d.top.map((t) => h("span", { class: "chip" }, h("code", {}, t.cmd), " ", h("span", { class: "good" }, short(t.saved))))) : null,
    lines.length ? h("ul", { class: "facts" }, lines.map((l) => h("li", {}, l))) : null,
  );
}

export async function tokens(view: HTMLElement): Promise<void> {
  let range = (localStorage.getItem(RANGE_KEY) as Range | null) ?? "7";
  let group = GROUPS.find((g) => g === localStorage.getItem(GROUP_KEY));
  const body = h("div", { class: "tokens" });
  const seg = h("div", { class: "seg" });
  const by = h("div", { class: "seg" });
  const groups = (on?: TokenData["by"]) =>
    mount(
      by,
      ...GROUPS.map((g) =>
        h(
          "button",
          {
            class: g === on ? "on" : "", "aria-pressed": String(g === on),
            onclick: () => {
              group = g;
              localStorage.setItem(GROUP_KEY, g);
              void draw();
            },
          },
          T.tokens.by[g],
        ),
      ),
    );
  const draw = async () => {
    localStorage.setItem(RANGE_KEY, range);
    by.style.display = range === "claude" ? "none" : "";
    groups(group);
    mount(
      seg,
      ...[...RANGES, "claude" as const].map((r) =>
        h(
          "button",
          {
            class: r === range ? "on" : "", "aria-pressed": String(r === range),
            onclick: () => {
              range = r;
              void draw();
            },
          },
          T.tokens.ranges[r],
        ),
      ),
    );
    mount(body, h("div", { class: "faint", style: "padding:24px 0" }, range === "claude" ? T.tokens.slow : T.tokens.loading));
    if (range === "claude") {
      const text = await plain("tokens", "claude", "7").catch((e: Error) => e.message);
      mount(body, h("pre", { class: "out" }, text));
      return;
    }
    let d: TokenData;
    try {
      d = await board<TokenData>("tokens", range, ...(group ? [group] : []));
    } catch (e) {
      mount(body, h("div", { class: "error" }, (e as Error).message));
      return;
    }
    groups(d.by);
    const who = savers(range);
    if (!d.runs) {
      mount(body, h("div", { class: "empty" }, T.tokens.none), who);
      return;
    }
    mount(
      body,
      h(
        "div",
        { class: "stats" },
        stat(T.tokens.saved, short(d.saved), T.tokens.savedNote(pct(d.saved, d.without)), "good"),
        stat(T.tokens.used, short(d.used), T.tokens.usedNote),
        stat(T.tokens.without, short(d.without), T.tokens.withoutNote),
        stat(T.tokens.commands, d.runs.toLocaleString("en-US"), d.title.replace(/^Wisply tokens, /, "")),
      ),
      d.gap ? h("p", { class: "faint" }, `Note: ${d.gap}`) : null,
      who,
      chart(d, range),
      kinds(d),
      extras(d),
      commands(d),
      h("p", { class: "footnote" }, T.tokens.how(d.page.toLocaleString("en-US"), d.screenshot.toLocaleString("en-US"), d.video.toLocaleString("en-US"))),
    );
  };
  mount(view, h("div", { class: "page" }, h("div", { class: "row head" }, heading("tokens", T.tokens.title, T.tokens.sub), h("div", { style: "display:flex;flex-direction:column;align-items:flex-end;gap:6px;margin-left:auto" }, seg, by)), body, h("p", { class: "footnote" }, h("a", { href: "#/headroom", class: "link" }, T.tokens.headroom))));
  await draw();
}

export async function learned(view: HTMLElement): Promise<void> {
  const [{ lessons }, skills] = await Promise.all([board<{ lessons: Lesson[] }>("lessons"), skillsSection()]);
  const redraw = () => void learned(view);
  mount(
    view,
    h(
      "div",
      { class: "page" },
      heading("learned", T.learned.title, T.learned.sub),
      partTabs("learned"),
      h(
        "div",
        { class: "list" },
        lessons.length
          ? lessons.map((l) =>
              h(
                "div",
                { class: "item todo lesson" },
                h("span", { class: "kind" }, l.cmd),
                h("span", { class: "grow" }, l.target ? `${l.target}: ` : "", l.kind, h("span", { class: "muted" }, " → "), h("code", {}, `wisply ${l.fix}`)),
                h("span", { class: "when" }, T.learned.score(l.ups, l.downs)),
                h("span", { class: "acts" }, h("button", { class: "danger", onclick: async () => { await board("unlearn", l.sig); redraw(); } }, T.learned.forget)),
              ),
            )
          : h("div", { class: "empty" }, T.learned.none),
      ),
      skills,
    ),
  );
}

function sessionsRow(): HTMLElement {
  const box = h("input", { type: "checkbox", checked: sessionsOn(), "aria-label": T.settings.sessions, onchange: (e: Event) => setSessions((e.target as HTMLInputElement).checked) });
  return h("div", { class: "setting" }, h("div", { class: "grow" }, h("div", {}, T.settings.sessions), h("div", { class: "help" }, T.settings.sessionsHelp)), box);
}

function stepsRow(what: Steps): HTMLElement {
  const [name, help] = T.settings.steps[what];
  const box = h("input", { type: "checkbox", checked: stepsOn(what), "aria-label": name, onchange: () => setSteps(what, box.checked) });
  return h("div", { class: "setting" }, h("div", { class: "grow" }, h("div", {}, name), h("div", { class: "help" }, help)), box);
}

function themeRow(): HTMLElement {
  const now = document.documentElement.dataset.theme ?? "";
  const names = THEMES.map((t) => ({ value: t, label: T.theme[t] }));
  return h("div", { class: "setting" }, h("div", { class: "grow" }, h("div", {}, T.settings.theme), h("div", { class: "help" }, T.settings.themeHelp)), pick(names, now, (t) => askTheme(t as Theme)));
}

let switched = false;
function lookRow(): HTMLElement {
  const box = h("input", { type: "checkbox", checked: newLook(), "aria-label": T.settings.look, onchange: () => {
    switched = true;
    setLook(box.checked);
  } });
  // The switch draws the page anew: the new one takes the focus, once it is in the page.
  if (switched) queueMicrotask(() => box.focus());
  switched = false;
  return h("div", { class: "setting" }, h("div", { class: "grow" }, h("div", {}, T.settings.look), h("div", { class: "help" }, T.settings.lookHelp)), box);
}

const TITLE_PX = 100;

/** The parts of the page with links beside them. The link of the part in view is marked. */
function sections(parts: [string, (Node | undefined)[]][]): [HTMLElement, () => void] {
  const names = T.guide.settings.groups;
  const scroller = document.getElementById("view") as HTMLElement;
  const off = new AbortController();
  let chosen = false;
  const bodies = parts.map(([id, rows]) => h("section", {}, h("h2", { tabindex: "-1" }, names[id]), h("div", { class: "list" }, rows)));
  const mark = (open: number) => links.forEach((l, i) => (i === open ? l.setAttribute("aria-current", "true") : l.removeAttribute("aria-current")));
  const links = parts.map(([id], i) =>
    h(
      "button",
      {
        type: "button",
        onclick: () => {
          const soft = document.documentElement.dataset.by === "pointer" && !window.matchMedia("(prefers-reduced-motion: reduce)").matches;
          chosen = true;
          mark(i);
          bodies[i].querySelector("h2")?.focus({ preventScroll: true });
          bodies[i].scrollIntoView({ behavior: soft ? "smooth" : "auto" });
        },
      },
      names[id],
    ),
  );
  /* The line that decides moves down with the page, so the last short parts get their turn too. */
  const follow = () => {
    if (chosen) return;
    const { top, height } = scroller.getBoundingClientRect();
    const room = scroller.scrollHeight - scroller.clientHeight;
    const line = top + TITLE_PX + (room > 0 ? scroller.scrollTop / room : 0) * (height - TITLE_PX);
    mark(Math.max(0, bodies.filter((b) => b.getBoundingClientRect().top <= line).length - 1));
  };
  scroller.addEventListener("scroll", follow, { passive: true, signal: off.signal });
  for (const own of ["wheel", "touchmove", "pointerdown", "keydown"]) scroller.addEventListener(own, () => (chosen = false), { passive: true, signal: off.signal });
  mark(0);
  return [h("div", { class: "set" }, h("nav", { class: "set-nav", "aria-label": T.settings.sections }, links), h("div", { class: "set-body" }, bodies)), () => off.abort()];
}

export async function settings(view: HTMLElement): Promise<void | (() => void)> {
  const fresh = newLook();
  const cfg = await board<Record<string, unknown>>("settings");
  const row = (f: Field) => {
    const v = cfg[f.key];
    const state = h("div", { class: "state" });
    const say = (text: string, ok: boolean) => {
      state.className = `state ${ok ? "ok" : "bad"}`;
      state.textContent = text;
    };
    const set = async (value: string, input?: HTMLInputElement) => {
      try {
        await plain("config", f.key, value);
        input?.classList.remove("bad");
        say(T.settings.saved, true);
      } catch (e) {
        input?.classList.add("bad");
        say((e as Error).message, false);
      }
    };
    const help = (fresh && T.guide.settings.help[f.key]) || T.settings.help[f.key];
    const head = h("div", { class: "grow", title: fresh ? `wisply config ${f.key}` : undefined }, h("div", {}, T.settings.labels[f.key] ?? f.key), help ? h("div", { class: "help" }, help) : null, f.key === "agents_notify" && cfg.notify_muted ? h("div", { class: "help warn" }, T.settings.muted) : null, fresh ? null : h("div", { class: "key" }, f.key));
    if (f.kind === "bool") {
      const box = h("input", { type: "checkbox", checked: v === true, "aria-label": T.settings.labels[f.key] ?? f.key, onchange: (e: Event) => void set((e.target as HTMLInputElement).checked ? "on" : "off") });
      return h("div", { class: "setting" }, h("div", { class: "grow" }, head, state), box);
    }
    if (f.kind === "pick") {
      const choices = (f.options ?? []).map((o) => ({ value: o, label: T.settings.options[`${f.key}.${o}`] ?? o }));
      return h("div", { class: "setting" }, h("div", { class: "grow" }, head, state), pick(choices, String(v ?? ""), (value) => void set(value)));
    }
    const input = h("input", {
      type: "text",
      value: String(v ?? ""),
      spellcheck: "false",
      placeholder: T.settings.placeholder[f.key] ?? "",
      "aria-label": T.settings.labels[f.key] ?? f.key,
      onkeydown: (e: Event) => {
        if ((e as KeyboardEvent).key === "Enter") (e.target as HTMLInputElement).blur();
      },
      onchange: (e: Event) => void set((e.target as HTMLInputElement).value.trim(), e.target as HTMLInputElement),
    });
    const browse =
      f.kind === "path"
        ? h(
            "button",
            {
              type: "button",
              onclick: async () => {
                const r = await call(["pick-folder", input.value]);
                if (r.code !== 0 || !r.out) return;
                input.value = r.out;
                await set(r.out, input);
              },
            },
            T.settings.browse,
          )
        : null;
    return h("div", { class: "setting stack" }, head, h("div", { class: "field" }, input, browse), state);
  };
  const page = (...parts: Node[]) => mount(view, h("div", { class: "page" }, heading("settings", T.settings.title, T.settings.sub), ...parts));
  if (!fresh) return page(h("div", { class: "list" }, lookRow(), colorRow(), sessionsRow(), stepsRow("thoughts"), stepsRow("commands"), FIELDS.map(row)));
  const rows = (keys: string[]) => keys.flatMap((k) => FIELDS.filter((f) => f.key === k)).map(row);
  const [body, stop] = sections([
    ["look", [themeRow(), colorRow(), lookRow()]],
    ["agents", [sessionsRow(), stepsRow("thoughts"), stepsRow("commands"), ...rows(["agents_notify", "news"])]],
    ...SECTIONS.map(([group, keys]): [string, Node[]] => [group, rows(keys)]),
  ]);
  page(body);
  return stop;
}
