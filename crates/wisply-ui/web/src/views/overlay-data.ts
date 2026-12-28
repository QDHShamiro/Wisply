import { SOUNDS, type SoundName } from "../sounds";
import type { Plan, Session } from "./session-data";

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
  /** So many minutes a finished session stays after the user looked at it. */
  stay: number;
  agents: boolean;
  folder: boolean;
  last: boolean;
  time: boolean;
  flash: boolean;
  sound: boolean;
  doneSound: SoundName | "none";
  askSound: SoundName | "none";
  volume: number;
  games: boolean;
  keys: string;
  locked: boolean;
  spot: Spot | null;
};

export const RANGES = { size: [80, 150, 5], solid: [40, 100, 5], width: [220, 420, 10], rows: [1, 12, 1], stay: [0, 60, 5], volume: [10, 100, 10] } as const;
const HEARD = ["none", ...Object.keys(SOUNDS)];
const CHOICES: Partial<Record<keyof Settings, readonly string[]>> = { look: ["wisply", "dark", "light"], chat: ["small", "medium", "large"], doneSound: HEARD, askSound: HEARD };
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
  doneSound: "chime",
  askSound: "glass",
  volume: 60,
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

/** `read` is over and was looked at. */
export type Row = { s: Session; tone: Tone; read: boolean; pin: boolean };

/** What stands on the card: who asks comes first, then what works, then what is over: until a while after the user looked at it, which `looked` tells in seconds. With `typed` text that was not sent it stays. What is pinned always stands there, below who asks: `pinned` tells its place, or -1. */
export function rowsOf(all: Session[], now: number, set: Settings, looked: (s: Session) => number | null, typed: (s: Session) => boolean = () => false, pinned: (s: Session) => number = () => -1): Row[] {
  // The session that started an agent answers it, as long as it still goes on itself.
  const answered = (s: Session) => all.some((p) => p.id === s.parent && p.id !== s.id && (p.status === "running" || p.waits !== ""));
  const shown = (s: Session, tone: Tone): boolean => {
    if (s.hidden) return false;
    if (s.agent && !set.agents) return tone === "asks" && !answered(s);
    if (tone === "asks") return true;
    if (tone === "works") return set.works;
    const at = looked(s);
    return set.done && now - s.since < RECENT_S && (at === null || now - at < set.stay * 60 || typed(s));
  };
  return all
    .flatMap((s): Row[] => {
      const pin = pinned(s) >= 0;
      const tone = toneOf(s) ?? (pin ? "done" : null);
      return tone && (pin ? !s.hidden : shown(s, tone)) ? [{ s, tone, read: tone !== "asks" && tone !== "works" && looked(s) !== null, pin }] : [];
    })
    .sort((a, b) => Number(b.tone === "asks") - Number(a.tone === "asks") || Number(b.pin) - Number(a.pin) || (a.pin ? pinned(a.s) - pinned(b.s) : 0) || ORDER.indexOf(a.tone) - ORDER.indexOf(b.tone) || (a.tone === "works" ? a.s.id.localeCompare(b.s.id) : b.s.since - a.s.since));
}

/** The first rows of the card. What is pinned is always among them and takes no place from the others. */
export function firstOf(rows: Row[], most: number): Row[] {
  let left = most;
  return rows.filter((r) => r.pin || left-- > 0);
}

/** Who just began to ask or came to an end since the last look. Nobody on the first one. */
export function news(before: Map<string, Tone> | null, all: Session[]): Set<string> {
  if (!before) return new Set();
  return new Set(all.filter((s) => { const t = toneOf(s); return t !== null && t !== "works" && before.has(s.id) && before.get(s.id) !== t; }).map((s) => s.id));
}

export type Limit = { id: string; ai: string; key: string; name: string; used?: number; reset?: number };
const FIRST = ["day", "week"];
/** The limits to choose from: those of Claude, what the programs tell now, and what they told before. */
export function limitsOf(plans: Plan[], known: Limit[]): Limit[] {
  const usual: Limit[] = [...FIRST.map((key) => [key, ""]), ["model Fable", "Fable"]].map(([key, name]) => ({ id: `claude/${key}`, ai: "claude", key, name }));
  const told = plans.flatMap((p) => p.parts.map((x) => ({ id: `${p.ai}/${x.key}`, ai: p.ai, ...x })));
  const all = new Map([...usual, ...known, ...told].map((l) => [l.id, l]));
  return [...all.values()].sort((a, b) => a.ai.localeCompare(b.ai));
}

/** Claude does not name every limit in each answer. One it left out still counts until it starts anew. */
export function whole(plans: Plan[], known: Limit[], now: number): Plan[] {
  const rank = (key: string) => (FIRST.indexOf(key) + FIRST.length + 1) % (FIRST.length + 1);
  return plans.map((p) => {
    const left = known.filter((k) => k.ai === p.ai && (k.reset ?? 0) > now && !p.parts.some((x) => x.key === k.key));
    const parts = [...p.parts, ...left.map(({ key, name, used = 0, reset = 0 }) => ({ key, name, used, reset }))];
    return { ...p, parts: parts.sort((a, b) => rank(a.key) - rank(b.key)) };
  });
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
