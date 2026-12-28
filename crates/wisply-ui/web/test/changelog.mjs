import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const { code } = transformSync(read("../src/views/changelog-data.ts"), { loader: "ts", format: "esm" });
const m = await import("data:text/javascript," + encodeURIComponent(code));

const log = "# Changelog\n\nWords.\n\n## [Unreleased]\n\n- soon\n\n## [2.1.0] - 2026-12-01\n\n### Added\n\n- `a`\n\n## [2.0.0] - unreleased\n\n- b\n";
assert.deepEqual(m.releasesOf(log), [
  { version: "2.1.0", date: "2026-12-01", body: "### Added\n\n- `a`" },
  { version: "2.0.0", date: "", body: "- b" },
]);
assert.deepEqual(m.releasesOf(log.replaceAll("\n", "\r\n")), m.releasesOf(log));
assert.deepEqual(m.releasesOf(""), []);
const all = m.releasesOf(read("../../../../CHANGELOG.md"));
assert.equal(all.length, read("../../../../CHANGELOG.md").match(/^## \[\d/gm).length);
assert.ok(all.every((r) => r.body), "every version says what changed");

const now = { version: "2.1.0", next: null, from: "2.0.0" };
assert.ok(m.isNew(now, null) && m.isNew(now, "2.0.0") && !m.isNew(now, "2.1.0"));
assert.ok(!m.isNew({ ...now, from: null }, null) && !m.isNew(undefined, null));
assert.equal(m.newerThan("2.0.0", "2.1.0"), "2.1.0");
for (const [mine, installed] of [["2.1.0", "2.1.0"], [undefined, "2.1.0"], ["2.1.0", undefined]]) assert.equal(m.newerThan(mine, installed), "");

const o = { mine: "2.0.0", installed: "2.1.0", tried: null, idle: true, asks: false };
assert.ok(m.mayRenew(o) && m.mayRenew({ ...o, tried: "2.0.0" }));
for (const not of [{ mine: "2.1.0" }, { tried: "2.1.0" }, { idle: false }, { asks: true }]) assert.ok(!m.mayRenew({ ...o, ...not }));
