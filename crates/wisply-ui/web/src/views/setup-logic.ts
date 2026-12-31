import type { Setup, SetupItem } from "../api";

const isOpen = (i: SetupItem) => i.level !== "ok" && !i.left;

/** What Wisply can put right after one yes. */
export const fixable = (s: Setup): SetupItem[] => items(s).filter((i) => isOpen(i) && (i.act === "ask" || i.act === "safe"));

/** What only the user can do. */
export const byHand = (s: Setup): SetupItem[] => items(s).filter((i) => isOpen(i) && i.act === "hand");

/** What stays as it is because the user wants it so. */
export const kept = (s: Setup): SetupItem[] => items(s).filter((i) => i.left);

export const items = (s: Setup): SetupItem[] => s.result?.items ?? [];

/** The last repairs, newest first. One that was made twice is there once: only the last can be taken back. */
export function repairs(s: Setup, max: number): Setup["done"] {
  const seen = new Set<string>();
  return [...s.done].reverse().filter((d) => !seen.has(d.key) && !!seen.add(d.key)).slice(0, max);
}

export const look = (points: number): "good" | "same" | "bad" => (points >= 95 ? "good" : points >= 70 ? "same" : "bad");
