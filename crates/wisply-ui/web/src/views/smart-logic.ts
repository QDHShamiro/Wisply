import type { CompareRow, CompareRun, SmartApp, SmartWeek } from "../api";

export type Sum = { solved: number; tokens: number; ms: number };
export type Tone = "good" | "bad" | "same";

/** Changes below this many percent are the usual up and down. */
const SAME = 3;

export const total = (rows: CompareRow[]): Sum => rows.reduce((s, r) => ({ solved: s.solved + (r.ok ? 1 : 0), tokens: s.tokens + r.tokens, ms: s.ms + r.ms }), { solved: 0, tokens: 0, ms: 0 });

/** How far `now` is from `then` in percent, null when there is nothing to compare with. */
export const change = (then: number | null, now: number | null): number | null => (then && now !== null ? Math.round(((now - then) / then) * 100) : null);

export function tone(pct: number | null, lessIsBetter: boolean): Tone {
  if (pct === null || Math.abs(pct) < SAME) return "same";
  return pct < 0 === lessIsBetter ? "good" : "bad";
}

/** The week that is 100, and the newest one. */
export const ends = (app: SmartApp): [SmartWeek, SmartWeek] => [app.weeks[0], app.weeks[app.weeks.length - 1]];

const tasksOf = (run: CompareRun): string => run.with.map((r) => r.task).join(" ");

/** The runs that can be put together: those of the same Wisply and with the same tasks as the newest one. One that does not say its version stands alone. */
export function alike(runs: CompareRun[]): CompareRun[] {
  const last = runs[runs.length - 1];
  return runs.filter((r) => r === last || (!!r.version && r.version === last.version && tasksOf(r) === tasksOf(last)));
}

export type TaskSum = { task: string; times: number; with: Sum; without: Sum };

/** Each task with what it took on both sides, over all these runs. */
export function perTask(runs: CompareRun[]): TaskSum[] {
  const names = runs[0]?.with.map((r) => r.task) ?? [];
  const side = (key: "with" | "without", task: string) => total(runs.flatMap((r) => r[key].filter((x) => x.task === task)));
  return names.map((task) => ({ task, times: runs.length, with: side("with", task), without: side("without", task) }));
}

export const short = (n: number): string => (n >= 1e6 ? `${(n / 1e6).toFixed(1)}M` : n >= 1e4 ? `${Math.round(n / 1e3)}k` : n >= 1e3 ? `${(n / 1e3).toFixed(1)}k` : String(Math.round(n)));

export const lasting = (ms: number): string => (ms < 60_000 ? `${Math.round(ms / 1000)} s` : `${Math.floor(ms / 60_000)} min ${Math.round((ms % 60_000) / 1000)} s`);
