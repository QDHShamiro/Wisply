import type { SaverDay } from "../api";

export const RANGES = ["today", "7", "30", "all"] as const;
export type Range = (typeof RANGES)[number];

export const sum = (v: number[]): number => v.reduce((a, b) => a + b, 0);

/** What all days together used, and what each saver kept away. */
export function sums(days: SaverDay[], savers: number): { used: number; saved: number[] } {
  const saved = Array.from({ length: savers }, (_, i) => sum(days.map((d) => d.saved[i] ?? 0)));
  return { used: sum(days.map((d) => d.used)), saved };
}

const DAY_MS = 86_400_000;
const number = (day: string) => Date.parse(`${day}T00:00:00Z`) / DAY_MS;
const name = (n: number) => new Date(n * DAY_MS).toISOString().slice(0, 10);

/** Every day of the range up to today, also those without anything. */
export function filled(days: SaverDay[], today: string, range: Range, savers: number): SaverDay[] {
  const have = new Map(days.map((d) => [d.date, d]));
  const to = number(today);
  const first = days[0] ? number(days[0].date) : to;
  const from = range === "all" ? first : range === "today" ? to : to - Number(range) + 1;
  const none = () => Array.from({ length: savers }, () => 0);
  return Array.from({ length: Math.max(1, to - from + 1) }, (_, i) => have.get(name(from + i)) ?? { date: name(from + i), used: 0, saved: none() });
}

/** How many percent less was read than without the savers. */
export const less = (used: number, saved: number): number => (used + saved > 0 ? Math.round((100 * saved) / (used + saved)) : 0);

export const dollars = (tokens: number, price: number): number => (tokens / 1e6) * price;

export function money(usd: number): string {
  if (usd < 0.01) return "$0";
  return `$${usd.toLocaleString("en-US", usd < 100 ? { minimumFractionDigits: 2, maximumFractionDigits: 2 } : { maximumFractionDigits: 0 })}`;
}
