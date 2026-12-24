import type { CompareRow, SmartApp, SmartWeek } from "../api";

export type Sum = { solved: number; tokens: number; ms: number };
export type Tone = "good" | "bad" | "same";

/** Changes below this many percent are the usual up and down. */
const SAME = 3;

export const total = (rows: CompareRow[]): Sum => rows.reduce((s, r) => ({ solved: s.solved + (r.ok ? 1 : 0), tokens: s.tokens + r.tokens, ms: s.ms + r.ms }), { solved: 0, tokens: 0, ms: 0 });

/** How far `now` is from `then` in percent, null when there is nothing to compare with. */
export const change = (then: number, now: number): number | null => (then > 0 ? Math.round(((now - then) / then) * 100) : null);

export function tone(pct: number | null, lessIsBetter: boolean): Tone {
  if (pct === null || Math.abs(pct) < SAME) return "same";
  return pct < 0 === lessIsBetter ? "good" : "bad";
}

/** The week that is still running, when it is the last one. */
export function open(week: string, now: number): boolean {
  const [y, m, d] = week.split("-").map(Number);
  return now * 1000 < Date.UTC(y, m - 1, d + 7);
}

export const ends = (app: SmartApp): [SmartWeek, SmartWeek] => [app.weeks[0], app.weeks[app.weeks.length - 1]];

export const short = (n: number): string => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(Math.round(n)));

export const lasting = (ms: number): string => (ms < 60_000 ? `${Math.round(ms / 1000)} s` : `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`);
