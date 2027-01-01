import type { Version } from "../api";

export type Release = { version: string; date: string; body: string; film: string };
export type Changelog = Version & { mode: string; managed: boolean; ready: boolean; checked: number | null; held?: boolean; latest?: string | null; back?: string | null; last: { from: string; to: string; at: number; ok: boolean; why: string } | null; changes: string };

/** The address of a film on a line of its own: GitHub shows a player there, and so does the window. */
const FILM = /^https:\/\/github\.com\/user-attachments\/assets\/[\w-]+$/m;

/** The versions of CHANGELOG.md, newest first. What is not released yet stays out. */
export function releasesOf(changes: string): Release[] {
  return changes
    .replace(/\r/g, "")
    .split(/^## (?=\[)/m)
    .slice(1)
    .flatMap((part) => {
      const [, version, date] = /^\[([^\]]+)\](?: - (\S+))?/.exec(part) ?? [];
      if (!version || !/^\d/.test(version)) return [];
      const text = part.slice(part.indexOf("\n") + 1);
      const film = FILM.exec(text)?.[0] ?? "";
      return [{ version, date: /^\d{4}-/.test(date ?? "") ? date : "", body: text.replace(FILM, "").trim(), film }];
    });
}

/** Older versions have no archive with every program. */
const OLDEST = 5;
/** Written down and built, but never published. */
const UNPUBLISHED = ["7.2.2"];

/** If the window can change to this version. A browser page cannot, there is no program around it. */
export function canGet(r: Release, d: Pick<Changelog, "version">, mine: string | undefined): boolean {
  return !!mine && !!r.date && r.version !== d.version && Number(r.version.split(".")[0]) >= OLDEST && !UNPUBLISHED.includes(r.version);
}

/** How a change goes on: the daemon is away for a moment, then it says which version answers. */
export function moved(d: Changelog | null, to: string, since: number): "waits" | "done" | "failed" {
  if (!d) return "waits";
  if (d.version === to) return "done";
  return d.last && !d.last.ok && d.last.to === to && d.last.at >= since ? "failed" : "waits";
}

/** True when a is a later version than b. */
export function later(a: string, b: string): boolean {
  const [x, y] = [a, b].map((v) => v.split(".").map(Number));
  const at = x.findIndex((n, i) => n !== y[i]);
  return at >= 0 && x[at] > y[at];
}

/** If the version came by an update and its changes were not looked at yet. */
export function isNew(v: Version | undefined, seen: string | null): boolean {
  return !!v?.from && seen !== v.version;
}

/** The installed version, if the program around the page still is another one. */
export function newerThan(mine: string | undefined, installed: string | undefined): string {
  return mine && installed && mine !== installed ? installed : "";
}

/** If the overlay may start again for a new version now: nobody uses it or is asked something, and only once for each. */
export function mayRenew(o: { mine: string | undefined; installed: string | undefined; tried: string | null; idle: boolean; asks: boolean }): boolean {
  const to = newerThan(o.mine, o.installed);
  return !!to && o.tried !== to && o.idle && !o.asks;
}
