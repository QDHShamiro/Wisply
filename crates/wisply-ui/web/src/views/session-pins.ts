import { far } from "../api";
import { h, icon } from "../dom";
import { T } from "../text";
import type { Session } from "./session-data";

export const PINNED = "wisply.pinned";
const MOST = 50;

type Pin = { id: string; sid: string };
type Of = Pick<Session, "id" | "sid">;

/** A phone has no pins: the PC does not take them from there. */
function read(): Pin[] {
  if (far()) return [];
  try {
    const got: unknown = JSON.parse(localStorage.getItem(PINNED) ?? "[]");
    return Array.isArray(got) ? got.filter((p) => typeof p?.id === "string" && typeof p.sid === "string") : [];
  } catch {
    return [];
  }
}

const write = (all: Pin[]) => localStorage.setItem(PINNED, JSON.stringify(all.slice(-MOST)));
/** A session that goes on elsewhere has another id, but still the same talk. */
const same = (p: Pin, s: Of) => p.id === s.id || (p.sid !== "" && p.sid === s.sid);

/** The sessions the user keeps in sight. The overlay and the big window have the same. */
export const pins = {
  /** The place of a session among the pinned ones, the first pinned first, or -1. */
  at: (s: Of): number => read().findIndex((p) => same(p, s)),
  has: (s: Of): boolean => pins.at(s) >= 0,
  flip(s: Of): void {
    const all = read();
    const rest = all.filter((p) => !same(p, s));
    write(rest.length < all.length ? rest : [...rest, { id: s.id, sid: s.sid }]);
  },
  move(id: string, to: string): void {
    const all = read();
    if (all.some((p) => p.id === id)) write(all.map((p) => (p.id === id ? { ...p, id: to } : p)));
  },
  /** Asks for the pinned sessions too, however old they are. */
  args(): string[] {
    const ids = new Set(read().flatMap((p) => [p.id, p.sid]).filter(Boolean));
    return ids.size ? [`--pinned=${[...ids].join(",")}`] : [];
  },
};

export function pinButton(s: Session, then: () => void): HTMLElement | null {
  if (far()) return null;
  const on = pins.has(s);
  const label = on ? T.sessions.unpin : T.sessions.pin;
  return h("button", { type: "button", class: on ? "ses-pin on" : "ses-pin", title: label, "aria-label": `${label}: ${s.name || s.dir_short}`, "data-id": `pin ${s.id}`, onclick: () => (pins.flip(s), then()) }, icon("pin"));
}
