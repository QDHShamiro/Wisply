import { h, icon } from "./dom";
import { newLook } from "./look";
import { T } from "./text";
import { GROUPS } from "./views/insight-logic";

export type PageName = keyof typeof T.guide.pages;

export const PAGES: PageName[] = GROUPS.flatMap((g) => g.names as PageName[]);

export function hrefOf(name: PageName): string {
  if (name === "todos") return newLook() ? "#/l/open" : "#/";
  return `#/${name}`;
}

/** These pages share one entry in the side bar and show each other as tabs. */
export const PARTS: PageName[] = ["improve", "speed", "learned", "blind"];

export function entryOf(name: PageName): PageName {
  return newLook() && PARTS.includes(name) ? PARTS[0] : name;
}

export function partTabs(name: PageName): HTMLElement | null {
  if (!newLook()) return null;
  return h("nav", { class: "tabs parts", "aria-label": T.groups.improve }, PARTS.map((n) => h("a", n === name ? { href: hrefOf(n), class: "on", "aria-current": "page" } : { href: hrefOf(n) }, T.nav[n])));
}

export function areaOf(name: string): string {
  return GROUPS.find((g) => g.names.includes(name))?.title ?? "work";
}

export function about(name: PageName): { name: string; what: string } {
  return { name: T.nav[name], ...T.guide.pages[name] };
}

/** Pages whose name has the typed words come first, then the ones whose description has them. */
export function findPages(q: string): PageName[] {
  const words = q.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length || !newLook()) return [];
  const rank = (n: PageName) => {
    const { name, what } = about(n);
    const has = (text: string) => words.every((w) => text.toLowerCase().includes(w));
    return has(name) ? 0 : has(`${name} ${what}`) ? 1 : 2;
  };
  return PAGES.map((n) => [n, rank(n)] as const).filter(([, r]) => r < 2).sort((a, b) => a[1] - b[1]).map(([n]) => n);
}

export function heading(name: PageName, title: string, sub: string): HTMLElement {
  if (!newLook()) return h("div", { class: "grow" }, h("h1", {}, title), h("div", { class: "sub" }, sub));
  const page = about(name);
  return h("div", { class: "grow title" }, h("span", { class: "mark", "data-area": areaOf(name) }, icon(name)), h("div", {}, h("h1", {}, page.name), h("div", { class: "sub" }, page.what)));
}

export function hint(text: string | undefined): HTMLElement | null {
  return newLook() && text ? h("p", { class: "hint-line" }, text) : null;
}
