import type { Entry, InsightCmd, Light, Side } from "../api";

export type SortKey = "runs" | "err" | "slow" | "tokens";
export const SORTS: SortKey[] = ["runs", "err", "slow", "tokens"];

/** What the table is sorted by; the bar of a row shows the same number. */
export const SORT_BY: Record<SortKey, (r: InsightCmd) => number> = {
  runs: (r) => r.runs,
  err: (r) => r.err_pct,
  slow: (r) => r.avg_ms,
  tokens: (r) => r.tokens,
};

export function sortCommands(rows: InsightCmd[], key: SortKey): InsightCmd[] {
  const by = SORT_BY[key];
  return [...rows].sort((a, b) => by(b) - by(a) || b.runs - a.runs);
}

export function lapse(ms: number): string {
  if (ms < 1000) return `${Math.round(ms)} ms`;
  if (ms < 60_000) return `${(ms / 1000).toFixed(1)} s`;
  return `${(ms / 60_000).toFixed(1)} min`;
}

/** A folder copy is named after a hash, "73f93db1fb25-shop": the hash says nothing. */
export function plainName(name: string): string {
  return name.replace(/^(?=[a-f]*\d)(?=\d*[a-f])[0-9a-f]{8,}-(?=.)/, "");
}

/** The title without the project in front of it, when the project already stands beside it. */
export function plainTitle(title: string, ...names: string[]): string {
  for (const name of names) {
    if (!name || !title.toLowerCase().startsWith(name.toLowerCase())) continue;
    const rest = title.slice(name.length).replace(/^\s*[:–—-]\s+/, "\u0000");
    if (rest.length > 1 && rest[0] === "\u0000") return rest[1].toUpperCase() + rest.slice(2);
  }
  return title;
}

/** The models that read sessions, without those that are off and without the inner names. */
export function readersOf(chain: string[]): string[] {
  return chain.map((c) => c.trim()).filter((c) => !/^[^:]+: off \(/.test(c)).map((c) => c.replace(/^[^:]+: /, ""));
}

/** If a chart writes the day under column `i`: every few, the last always, and none too close to it. */
export function dayShown(i: number, count: number, every: number): boolean {
  return i === count - 1 || (i % every === 0 && count - 1 - i >= every);
}

export type NavGroup = { title: string; names: string[] };

export const GROUPS: NavGroup[] = [
  { title: "work", names: ["todos", "projects", "agents", "live", "videos"] },
  { title: "knowledge", names: ["memory", "intelligence", "graph", "news"] },
  { title: "improve", names: ["improve", "speed", "tokens", "learned", "blind"] },
  { title: "system", names: ["changelog", "settings"] },
];

export function groupLinks<T extends [string, string, string]>(links: T[], groups: NavGroup[] = GROUPS): { title: string; links: T[] }[] {
  const byName = new Map(links.map((l) => [l[1], l]));
  const out = groups.map((g) => ({ title: g.title, links: g.names.map((n) => byName.get(n)).filter((l): l is T => l !== undefined) }));
  const placed = new Set(groups.flatMap((g) => g.names));
  const rest = links.filter((l) => !placed.has(l[1]));
  if (rest.length) out.push({ title: "more", links: rest });
  return out.filter((g) => g.links.length > 0);
}

export function badgeOf(name: string, side: Pick<Side, "badges"> | null): number {
  if (!side) return 0;
  if (name === "todos") return side.badges.todos;
  if (name === "improve") return side.badges.insight;
  if (name === "news") return side.badges.news ?? 0;
  return 0;
}

export function lightWord(light: Light): "good" | "warn" | "bad" {
  return light.tone;
}

export type Proposals = { waiting: Entry[]; taken: Entry[]; dropped: number };

export function proposalsOf(rows: Entry[]): Proposals {
  const mine = rows.filter((e) => e.origin === "insight");
  return {
    waiting: mine.filter((e) => e.status === "suggested").sort((a, b) => b.updated - a.updated),
    taken: mine.filter((e) => e.status !== "suggested" && e.status !== "dropped").sort((a, b) => b.updated - a.updated),
    dropped: mine.filter((e) => e.status === "dropped").length,
  };
}

export function findPrompt(): string {
  return 'Run `wisply insight`, check every suspicious item against the real code or log, and send each real finding with `wisply insight add "title | why | proof"`. Skip anything you cannot prove.';
}
