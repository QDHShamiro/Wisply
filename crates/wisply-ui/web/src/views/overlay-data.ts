import type { Session } from "./session-data";

export type Tone = "asks" | "done" | "works" | "bad";
export type Colored = "works" | "asks" | "done";
/** Where the card stands: how far from the sides of the screen it is closest to. The window keeps it, the page only stores it. */
export type Spot = { screen: string; right: boolean; bottom: boolean; x: number; y: number };
export type Settings = {
  look: "wisply" | "dark" | "light";
  size: number;
  solid: number;
  width: number;
  chat: "small" | "medium" | "large";
  colors: Partial<Record<Colored, string>>;
  /** Limits that do not stand on the card, as "claude/week". */
  noUsage: string[];
  usage: boolean;
  rows: number;
  works: boolean;
  done: boolean;
  /** So many minutes a finished session stays, also when the window of Wisply shows it. */
  stay: number;
  agents: boolean;
  folder: boolean;
  last: boolean;
  time: boolean;
  flash: boolean;
  sound: boolean;
  games: boolean;
  keys: string;
  locked: boolean;
  spot: Spot | null;
};

export const RANGES = { size: [80, 150, 5], solid: [40, 100, 5], width: [220, 420, 10], rows: [1, 12, 1], stay: [0, 60, 5] } as const;
const CHOICES: Partial<Record<keyof Settings, readonly string[]>> = { look: ["wisply", "dark", "light"], chat: ["small", "medium", "large"] };
const HEX = /^#[0-9a-f]{6}$/i;
const RECENT_S = 24 * 3600;
const ORDER: Tone[] = ["asks", "bad", "works", "done"];

export const BASIC: Settings = {
  look: "wisply",
  size: 100,
  solid: 88,
  width: 290,
  chat: "medium",
  colors: {},
  noUsage: [],
  usage: true,
  rows: 6,
  works: true,
  done: true,
  stay: 15,
  agents: false,
  folder: false,
  last: false,
  time: true,
  flash: true,
  sound: false,
  games: true,
  keys: "Ctrl+Alt+O",
  locked: false,
  spot: null,
};

/** The saved settings. What is missing or makes no sense stands as it comes with Wisply. */
export function settingsOf(saved: string | null): Settings {
  let raw: Record<string, unknown> = {};
  try {
    const got: unknown = JSON.parse(saved ?? "{}");
    if (got && typeof got === "object") raw = got as Record<string, unknown>;
  } catch {
    // Broken settings are no settings.
  }
  const out: Record<string, unknown> = { ...BASIC };
  for (const [k, basic] of Object.entries(BASIC)) {
    const v = raw[k];
    const range = RANGES[k as keyof typeof RANGES];
    const choice = CHOICES[k as keyof Settings];
    if (range) out[k] = typeof v === "number" && Number.isFinite(v) ? Math.min(range[1], Math.max(range[0], v)) : basic;
    else if (choice) out[k] = choice.includes(v as string) ? v : basic;
    else if (typeof basic === "boolean" || typeof basic === "string") out[k] = typeof v === typeof basic ? v : basic;
  }
  out.noUsage = Array.isArray(raw.noUsage) ? raw.noUsage.filter((x) => typeof x === "string") : [];
  out.colors = Object.fromEntries(Object.entries((raw.colors as object) ?? {}).filter(([k, v]) => ["works", "asks", "done"].includes(k) && HEX.test(String(v))));
  const spot = raw.spot as Spot | null;
  out.spot = spot && typeof spot.screen === "string" && Number.isFinite(spot.x) && Number.isFinite(spot.y) ? { screen: spot.screen, right: !!spot.right, bottom: !!spot.bottom, x: spot.x, y: spot.y } : null;
  return out as Settings;
}

/** What a session is to the card, null for one that was opened and never used. */
export function toneOf(s: Session): Tone | null {
  if (s.waits) return "asks";
  if (s.status === "waiting") return s.context ? "asks" : null;
  if (s.status === "running") return "works";
  return s.status === "done" ? "done" : "bad";
}

export type Row = { s: Session; tone: Tone };

/** What stands on the card: who asks comes first, then what works, then what is over: until it was read on the card, or seen in Wisply and stood here for a while. */
export function rowsOf(all: Session[], now: number, set: Settings, seen: (s: Session) => boolean, read: (s: Session) => boolean): Row[] {
  const shown = (s: Session, tone: Tone): boolean => {
    if (s.hidden) return false;
    if (tone === "asks") return true;
    if (s.agent && !set.agents) return false;
    if (tone === "works") return set.works;
    return set.done && now - s.since < RECENT_S && !read(s) && !(seen(s) && now - s.since >= set.stay * 60);
  };
  return all
    .map((s) => ({ s, tone: toneOf(s) }))
    .filter((r): r is Row => r.tone !== null && shown(r.s, r.tone))
    .sort((a, b) => ORDER.indexOf(a.tone) - ORDER.indexOf(b.tone) || (a.tone === "works" ? a.s.id.localeCompare(b.s.id) : b.s.since - a.s.since));
}

/** Who just began to ask or came to an end since the last look. Nobody on the first one. */
export function news(before: Map<string, Tone> | null, all: Session[]): Set<string> {
  if (!before) return new Set();
  return new Set(all.filter((s) => { const t = toneOf(s); return t !== null && t !== "works" && before.has(s.id) && before.get(s.id) !== t; }).map((s) => s.id));
}

const MODS = [["ctrlKey", "Ctrl"], ["altKey", "Alt"], ["shiftKey", "Shift"], ["metaKey", "Win"]] as const;

/** The keys of a press as "Ctrl+Alt+O", "" while only half of them are down. */
export function keysOf(e: Pick<KeyboardEvent, "code" | "ctrlKey" | "altKey" | "shiftKey" | "metaKey">): string {
  const key = /^(?:Key([A-Z])|Digit([0-9])|(F(?:[1-9]|1[0-9]|2[0-4])))$/.exec(e.code);
  const name = key?.[1] ?? key?.[2] ?? key?.[3];
  const mods = MODS.filter(([k]) => e[k]).map(([, m]) => m);
  if (!name || (!mods.some((m) => m !== "Shift") && !key?.[3])) return "";
  return [...mods, name].join("+");
}
