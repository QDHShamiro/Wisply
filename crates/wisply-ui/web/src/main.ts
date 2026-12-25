import { apply } from "./accent";
import { board, call, plain, type Pulse, type Side } from "./api";
import { enc, every, go, h, icon, mount } from "./dom";
import { grip } from "./grip";
import { about, areaOf, entryOf, heading, hrefOf, PAGES, PARTS, type PageName } from "./guide";
import { hashParts } from "./hash";
import { askTheme, fade, newLook, setLook, type Theme, THEMES } from "./look";
import { T } from "./text";
import { agents } from "./views/agents";
import { blind } from "./views/blind";
import { headroom } from "./views/headroom";
import { home } from "./views/home";
import { improve } from "./views/improve";
import { badgeOf, findPrompt, groupLinks } from "./views/insight-logic";
import { news } from "./views/news";
import { intel } from "./views/intel";
import { list, type ListTab, TABS } from "./views/list";
import { live } from "./views/live";
import { memory } from "./views/memory";
import { project, type Tab } from "./views/project";
import { search } from "./views/search";
import { sessionsOn } from "./views/session-data";
import { help } from "./views/session-keys";
import { sessions } from "./views/sessions";
import { learned, settings, tokens } from "./views/side";
import { speed } from "./views/speed";
import { start } from "./views/start";

const STATUS_MS = 5000;
const THEME_KEY = "wisply.theme";
let theme: Theme = THEMES.find((t) => t === localStorage.getItem(THEME_KEY)) ?? "dark";
const root = document.documentElement;
root.dataset.theme = theme;
apply();
setLook(newLook());
void call(["theme", theme]);
const side = document.getElementById("side") as HTMLElement;
const view = document.getElementById("view") as HTMLElement;
const status = h("div", { id: "status" });
let cleanup: () => void = () => {};
let turn = 0;
let at = "";

const still = window.matchMedia("(prefers-reduced-motion: reduce)");
for (const [event, by] of [["pointerdown", "pointer"], ["keydown", "keys"]]) window.addEventListener(event, () => (root.dataset.by = by), true);
window.addEventListener("storage", () => apply());
view.addEventListener("scroll", () => view.toggleAttribute("data-scrolled", view.scrollTop > 20), { passive: true });

const links = (): [string, string, string][] => PAGES.filter((n) => entryOf(n) === n).map((n) => [hrefOf(n), n, T.nav[n]]);
const nav = h("nav", { id: "nav" });
const marker = h("i", { class: "nav-mark", "aria-hidden": "true", hidden: true });
const badges = new Map<string, HTMLElement>();
function drawNav(): void {
  const fresh = newLook();
  mount(
    nav,
    fresh ? h("a", { href: "#/", title: `${T.guide.start.name}\n${T.guide.start.what}` }, icon("start"), h("span", {}, T.guide.start.name)) : null,
    ...groupLinks(links()).flatMap((g) => [
      h("div", { class: "group" }, T.groups[g.title as keyof typeof T.groups] ?? g.title),
      ...g.links.map(([href, name, text]) => {
        const badge = h("em", { class: "badge", hidden: "" });
        badges.set(name, badge);
        return h("a", { href, title: fresh ? `${text}\n${about(name as PageName).what}` : text, "data-area": areaOf(name) }, icon(name), h("span", {}, text), badge);
      }),
    ]),
    fresh ? marker : null,
  );
}
drawNav();
new ResizeObserver(() => place(false)).observe(nav);
const nowBox = h("div", { id: "now" });
const light = h("div", { id: "light" });
const actions = h("div", { id: "actions" });
let sideData: Side | null = null;
const FIND_MS = 250;
let finding = 0;
/** While typing the results take the place of the ones before, so that Back leaves the search at once. */
const seek = () => {
  clearTimeout(finding);
  const q = find.value.trim();
  if (q.length < 2) return;
  const hash = `#/search/${enc(q)}`;
  if (location.hash.startsWith("#/search/")) location.replace(hash);
  else go(hash);
};
const find: HTMLInputElement = h("input", {
  type: "search",
  placeholder: T.find,
  oninput: () => {
    clearTimeout(finding);
    finding = window.setTimeout(seek, FIND_MS);
  },
  onkeydown: (e: Event) => (e as KeyboardEvent).key === "Enter" && seek(),
});
const themes = h("div", { class: "themes", role: "group", "aria-label": T.theme.label });
function drawThemes(): void {
  mount(
    themes,
    ...THEMES.map((t) =>
      h(
        "button",
        {
          type: "button",
          class: t === theme ? "on" : "",
          title: `${T.theme.label}: ${T.theme[t]}`,
          "aria-label": T.theme[t],
          "aria-pressed": String(t === theme),
          onclick: () => askTheme(t),
        },
        icon(t),
      ),
    ),
  );
}
drawThemes();
window.addEventListener("theme", (e) => {
  const t = (e as CustomEvent<Theme>).detail;
  if (t === theme) return;
  theme = t;
  localStorage.setItem(THEME_KEY, t);
  void call(["theme", t]);
  fade(() => {
    root.dataset.theme = t;
    apply();
    const held = themes.contains(document.activeElement);
    drawThemes();
    if (held) themes.querySelector<HTMLElement>(".on")?.focus();
    void route();
  });
});
mount(
  side,
  h("a", { class: "brand", href: "#/" }, h("img", { src: "icon.svg", alt: "" }), h("span", {}, T.app)),
  h("div", { class: "search" }, icon("search"), find, h("kbd", {}, "Ctrl K")),
  nav,
  nowBox,
  actions,
  light,
  h("div", { class: "foot" }, status, themes),
  grip(side, { key: "side", label: T.sideWidth, min: 180, max: 420, rest: 600, icons: 64 }),
);
window.addEventListener("keydown", (e) => {
  if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
    e.preventDefault();
    find.focus();
    find.select();
  }
  if (e.key === "F1" && !document.querySelector("dialog[open]")) {
    e.preventDefault();
    help();
  }
});

/** Puts the marker of the side bar on the open page. */
function place(slide: boolean): void {
  const on = nav.querySelector<HTMLElement>("a.on");
  marker.hidden = !on?.offsetHeight;
  if (!on || marker.hidden) return;
  marker.classList.toggle("slide", slide);
  marker.dataset.area = on.dataset.area ?? "";
  marker.style.height = `${on.offsetHeight}px`;
  marker.style.transform = `translateY(${on.offsetTop}px)`;
}

/** The line under the open tab comes from where it was on the page before. */
function slideTab(before: Element | undefined, now: Element): void {
  const from = before?.querySelector(".tabs a.on")?.getBoundingClientRect();
  const tab = now.querySelector(".tabs a.on");
  const to = tab?.getBoundingClientRect();
  if (!from || !tab || !to?.width) return;
  const easing = getComputedStyle(root).getPropertyValue("--ease");
  tab.animate([{ transform: `translateX(${from.left - to.left}px) scaleX(${from.width / to.width})` }, { transform: "none" }], { pseudoElement: "::after", duration: 200, easing });
}

function lit(href: string, hash: string): boolean {
  if (href === "#/") return hash === "#/" || (!newLook() && hash.startsWith("#/l/"));
  if (href === "#/l/open") return hash.startsWith("#/l/");
  if (href === "#/projects") return hash === href || hash.startsWith("#/p/");
  if (href === "#/tokens" && hash.startsWith("#/headroom")) return true;
  if (href === "#/improve" && newLook()) return PARTS.some((n) => hash.startsWith(hrefOf(n)));
  return hash.startsWith(href);
}

function mark(hash: string, slide: boolean): void {
  for (const a of nav.querySelectorAll("a")) {
    const on = lit(a.getAttribute("href") ?? "", hash);
    a.classList.toggle("on", on);
    if (on) a.setAttribute("aria-current", "page");
    else a.removeAttribute("aria-current");
  }
  place(slide);
}

function listTab(name: string | undefined): ListTab {
  return TABS.find((t) => t === name) ?? "open";
}

type Page = (view: HTMLElement, parts: string[]) => Promise<void | (() => void)>;
const NEEDS_ARG = new Set(["p", "n", "t", "search"]);
const rest = (parts: string[]) => parts.slice(1).join("/");
const VIEWS: Record<string, Page> = {
  p: (view, p) => project(view, p[1], ((p[2] as Tab) || "notes") as Tab, listTab(p[3])),
  n: async (view, p) => (await import("./views/note")).note(view, { id: Number(p[1]) }),
  t: async (view, p) => (await import("./views/note")).note(view, { title: rest(p) }),
  search: (view, p) => search(view, rest(p)),
  projects: (view) => home(view),
  memory: (view) => memory(view),
  intelligence: (view) => intel(view),
  graph: async (view, p) => (await import("./views/graph")).graph(view, p[1] || undefined),
  live: (view) => live(view),
  agents: (view, p) => (sessionsOn() ? sessions(view, p[1], p[2]) : agents(view, p[1])),
  tokens: (view) => tokens(view),
  headroom: (view) => headroom(view),
  improve: (view) => improve(view),
  speed: (view) => speed(view),
  learned: (view) => learned(view),
  blind: (view) => blind(view),
  news: (view) => news(view),
  settings: (view) => settings(view),
};

/** A page that takes longer than this says that it is loading. */
const SLOW_MS = 300;

/** Each page gets an element of its own, so one that loads slowly never lands on top of the next. The old page stays until the new one has something to show. */
async function route(): Promise<void> {
  const hash = location.hash || "#/";
  const mine = ++turn;
  const parts = hashParts(hash);
  const spot = parts.slice(0, NEEDS_ARG.has(parts[0]) ? 2 : 1).join("/");
  const same = spot === at || [spot, at].every((s) => newLook() && PARTS.some((n) => n === s));
  const soft = newLook() && !still.matches && root.dataset.by === "pointer";
  at = spot;
  cleanup();
  cleanup = () => {};
  mark(hash, soft);
  view.scrollTop = 0;
  const shown = [...view.children].find((c) => c.hasChildNodes());
  const box: HTMLElement = h("div", { class: "view-box", onanimationend: (e: Event) => e.target === box && box.classList.remove("arrive") });
  for (const c of [...view.children]) if (c !== shown) c.remove();
  view.append(box);
  new MutationObserver((_, seen) => {
    seen.disconnect();
    if (soft && same) slideTab(shown, box);
    else if (soft) box.classList.add("arrive");
    shown?.remove();
  }).observe(box, { childList: true });
  const key = parts[0] ?? "";
  if (key !== "search" && document.activeElement !== find) find.value = "";
  const name = PAGES.find((n) => n === (key === "l" ? "todos" : key === "p" ? "projects" : key));
  const slow = window.setTimeout(() => {
    if (mine === turn && name && !box.hasChildNodes()) mount(box, h("div", { class: "page" }, h("div", { class: "row head" }, heading(name, T.nav[name], "")), h("p", { class: "muted", role: "status" }, T.sessions.loading)));
  }, SLOW_MS);
  try {
    const page = VIEWS[key] && (parts[1] || !NEEDS_ARG.has(key)) ? VIEWS[key] : null;
    const done = page ? await page(box, parts) : newLook() && !key ? await start(box) : await list(box, listTab(key === "l" ? parts[1] : undefined));
    if (mine === turn && done) cleanup = done;
    else if (done) done();
  } catch (e) {
    mount(box, h("div", { class: "page" }, h("div", { class: "error" }, String((e as Error).message ?? e))));
  } finally {
    clearTimeout(slow);
  }
}

async function pulse(): Promise<void> {
  const data = await board<Pulse>("pulse").catch(() => null);
  if (!data) {
    mount(status, h("span", {}, h("span", { class: "dot off" }), T.status.offline));
    return;
  }
  mount(
    status,
    h("span", {}, h("span", { class: "dot on" }), T.status.running),
    h("span", {}, T.status.working(data.working)),
    h("span", {}, T.status.queued(data.queued)),
    data.drafts ? h("span", {}, T.status.drafts(data.drafts)) : null,
    h("span", {}, T.status.notes(data.notes)),
    data.problem ? h("span", { class: "error", style: "padding:0" }, data.problem) : null,
  );
  status.title = [...status.children].map((x) => x.textContent).join("\n");
}

const rememberText = () => (newLook() ? T.guide.remember : T.side.remember);
const remember = h("input", {
  type: "text",
  title: T.guide.rememberHelp,
  placeholder: rememberText(),
  onkeydown: async (e: Event) => {
    const k = e as KeyboardEvent;
    const input = k.target as HTMLInputElement;
    const text = input.value.trim();
    if (k.key !== "Enter" || !text) return;
    input.value = "";
    input.placeholder = await plain("remember", text).then(() => T.side.remembered).catch((x: Error) => x.message);
    window.setTimeout(() => (input.placeholder = rememberText()), 2500);
  },
});
const finder = h("button", {
  type: "button",
  onclick: async () => {
    const ok = await navigator.clipboard.writeText(findPrompt()).then(() => true, () => false);
    finder.textContent = ok ? T.side.findDone : T.side.findFail;
    window.setTimeout(() => (finder.textContent = T.side.find), 2500);
    go("#/improve");
  },
}, T.side.find);
const pauser = h("button", {
  type: "button",
  onclick: async () => {
    const next = sideData?.memory === false ? "on" : "off";
    await plain("config", "memory", next).catch(() => "");
    void sidebar();
  },
});
mount(actions, h("div", { class: "group" }, T.side.actions), finder, remember, pauser);

function drawSide(data: Side | null): void {
  sideData = data;
  for (const [name, el] of badges) {
    const n = badgeOf(name, data);
    el.textContent = String(n);
    el.hidden = n === 0;
  }
  if (!data) {
    mount(nowBox);
    mount(light);
    return;
  }
  actions.dataset.memory = String(data.memory);
  nav.querySelector<HTMLElement>(`a[href="${hrefOf(entryOf("speed"))}"]`)?.setAttribute("data-tone", data.light.tone);
  pauser.textContent = data.memory ? T.side.pause : T.side.resume;
  mount(
    nowBox,
    h("div", { class: "group" }, T.side.live),
    ...(data.live.length
      ? data.live.map((r) => h("a", { class: "run", href: "#/live", title: r.title || r.cmd }, h("span", { class: "dot on" }), h("span", {}, r.title || r.cmd), r.project ? h("small", {}, r.project) : null))
      : [h("div", { class: "faint idle" }, T.side.idle)]),
    data.working > data.live.length ? h("div", { class: "faint idle" }, T.side.working(data.working)) : null,
  );
  mount(light, h("a", { href: "#/speed", class: `lamp ${data.light.tone}`, title: T.side.lightNote(data.light.err_pct, data.light.avg_ms, data.light.runs) }, h("span", { class: "dot" }), h("span", {}, T.side.light[data.light.tone])));
}

async function sidebar(): Promise<void> {
  drawSide(await board<Side>("side").catch(() => null));
}

window.addEventListener("hashchange", () => void route());
const away = () => document.documentElement.classList.toggle("away", !document.hasFocus());
for (const e of ["focus", "blur"]) window.addEventListener(e, away);
away();
window.addEventListener("look", () => {
  remember.placeholder = rememberText();
  drawNav();
  drawSide(sideData);
  void route();
});
void route();
void pulse();
void sidebar();
every(() => {
  void pulse();
  void sidebar();
}, STATUS_MS);
