import type { Version } from "../api";

export type Release = { version: string; date: string; body: string };
export type Changelog = Version & { mode: string; managed: boolean; ready: boolean; checked: number | null; last: { from: string; to: string; at: number; ok: boolean; why: string } | null; changes: string };

/** The versions of CHANGELOG.md, newest first. What is not released yet stays out. */
export function releasesOf(changes: string): Release[] {
  return changes
    .replace(/\r/g, "")
    .split(/^## (?=\[)/m)
    .slice(1)
    .flatMap((part) => {
      const [, version, date] = /^\[([^\]]+)\](?: - (\S+))?/.exec(part) ?? [];
      if (!version || !/^\d/.test(version)) return [];
      return [{ version, date: /^\d{4}-/.test(date ?? "") ? date : "", body: part.slice(part.indexOf("\n") + 1).trim() }];
    });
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
