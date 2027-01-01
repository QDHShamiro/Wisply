import { board, call, plain } from "../api";
import { h, mount, pick } from "../dom";
import { heading, partTabs } from "../guide";
import { askTheme, type Theme, THEMES } from "../look";
import { colorRow } from "./color";
import { setSteps, stepsOn, type Steps } from "./session-chat";
import { sessionsOn, setSessions } from "./session-data";
import { T } from "../text";
import { skillsSection } from "./seen";

type Lesson = { sig: string; cmd: string; target: string; kind: string; fix: string; ups: number; downs: number };
type Field = { key: string; kind: "bool" | "text" | "pick" | "path"; options?: string[] };

const FIELDS: Field[] = [
  { key: "agents_notify", kind: "bool" },
  { key: "agents_claude", kind: "bool" },
  { key: "agents_switch", kind: "pick", options: ["auto", "ask", "off"] },
  { key: "news", kind: "bool" },
  { key: "gemini", kind: "bool" },
  { key: "gemini_model", kind: "text" },
  { key: "memory", kind: "bool" },
  { key: "memory_learn", kind: "bool" },
  { key: "learn", kind: "bool" },
  { key: "brain", kind: "bool" },
  { key: "cleanup", kind: "bool" },
  { key: "setup_check", kind: "bool" },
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

export async function learned(view: HTMLElement): Promise<void> {
  const [{ lessons }, skills] = await Promise.all([board<{ lessons: Lesson[] }>("lessons"), skillsSection()]);
  const redraw = () => void learned(view);
  mount(
    view,
    h(
      "div",
      { class: "page" },
      heading("learned"),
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

function overlayRow(): HTMLElement | undefined {
  if (!navigator.userAgent.includes("Windows")) return undefined;
  const state = h("div", { class: "state bad" });
  const show = async () => {
    const r = await call(["overlay", "show"]);
    state.textContent = r.code === 0 ? "" : r.out;
  };
  return h("div", { class: "setting" }, h("div", { class: "grow" }, h("div", {}, T.settings.overlay), h("div", { class: "help" }, T.settings.overlayHelp), state), h("button", { type: "button", onclick: show }, T.settings.overlayShow));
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

export async function settings(view: HTMLElement): Promise<() => void> {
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
    const help = T.guide.settings.help[f.key] || T.settings.help[f.key];
    const head = h("div", { class: "grow", title: `wisply config ${f.key}` }, h("div", {}, T.settings.labels[f.key] ?? f.key), help ? h("div", { class: "help" }, help) : null, f.key === "agents_notify" && cfg.notify_muted ? h("div", { class: "help warn" }, T.settings.muted) : null);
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
  const page = (...parts: Node[]) => mount(view, h("div", { class: "page" }, heading("settings"), ...parts));
  const rows = (keys: string[]) => keys.flatMap((k) => FIELDS.filter((f) => f.key === k)).map(row);
  const [body, stop] = sections([
    ["look", [themeRow(), colorRow()]],
    ["agents", [sessionsRow(), overlayRow(), stepsRow("thoughts"), stepsRow("commands"), ...rows(["agents_switch", "agents_claude", "agents_notify", "news", "setup_check"])]],
    ...SECTIONS.map(([group, keys]): [string, Node[]] => [group, rows(keys)]),
  ]);
  page(body);
  return stop;
}
