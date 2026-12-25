const KEY = "wisply.look";

export function newLook(): boolean {
  return localStorage.getItem(KEY) === "new";
}

export function setLook(on: boolean): void {
  if (on) localStorage.setItem(KEY, "new");
  else localStorage.removeItem(KEY);
  document.documentElement.dataset.look = on ? "new" : "";
  window.dispatchEvent(new Event("look"));
}

export const THEMES = ["light", "dark", "glass"] as const;
export type Theme = (typeof THEMES)[number];

/** The frame of the window hears this and changes the colours everywhere. */
export function askTheme(to: Theme): void {
  window.dispatchEvent(new CustomEvent("theme", { detail: to }));
}

/** Only for a click: work with the keyboard stays instant. */
export function fade(change: () => void): void {
  if (!newLook() || document.documentElement.dataset.by !== "pointer" || window.matchMedia("(prefers-reduced-motion: reduce)").matches || !("startViewTransition" in document)) return change();
  document.startViewTransition(change).ready.catch(() => {});
}
