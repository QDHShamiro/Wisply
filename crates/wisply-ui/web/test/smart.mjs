import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const source = readFileSync(new URL("../src/views/smart-logic.ts", import.meta.url), "utf8");
const { code } = transformSync(source, { loader: "ts", format: "esm" });
const m = await import("data:text/javascript," + encodeURIComponent(code));

const row = (ok, tokens, ms) => ({ task: "log", ok, tokens, ms, steps: 1, cost: 0 });
assert.deepEqual(m.total([row(true, 100, 5), row(false, 50, 6)]), { solved: 1, tokens: 150, ms: 11 });
assert.deepEqual(m.total([]), { solved: 0, tokens: 0, ms: 0 });

assert.equal(m.change(200, 150), -25);
assert.equal(m.change(0, 5), null);
assert.equal(m.tone(-25, true), "good");
assert.equal(m.tone(-25, false), "bad");
assert.equal(m.tone(25, true), "bad");
assert.equal(m.tone(2, true), "same");
assert.equal(m.tone(null, true), "same");

assert.equal(m.change(null, 5), null);
assert.equal(m.change(5, null), null);
assert.equal(m.change(200, 0), -100);

const week = (day) => ({ week: day, score: 100 });
assert.deepEqual(m.ends({ weeks: [week("2026-12-07"), week("2026-12-14"), week("2026-12-21")] }).map((w) => w.week), ["2026-12-07", "2026-12-21"]);
assert.deepEqual(m.ends({ weeks: [week("2026-12-07")] }).map((w) => w.week), ["2026-12-07", "2026-12-07"]);

const run = (at, tasks, ok, version = "7.5.2") => ({ at, version, model: "haiku", with: tasks.map((task) => ({ ...row(ok, 10, 2), task })), without: tasks.map((task) => ({ ...row(true, 20, 1), task })) });
const runs = [run(1, ["log"], true), run(2, ["log", "bug"], true), run(3, ["log", "bug"], false)];
assert.deepEqual(m.alike(runs).map((r) => r.at), [2, 3]);
assert.deepEqual(m.alike([run(1, ["log"], true, "7.5.1"), run(2, ["log"], true), run(3, ["log"], true)]).map((r) => r.at), [2, 3]);
const untold = [run(1, ["log"], true), run(2, ["log"], true)].map(({ version, ...rest }) => rest);
assert.deepEqual(m.alike(untold).map((r) => r.at), [2]);
assert.deepEqual(m.alike([]), []);
assert.deepEqual(m.perTask(m.alike(runs)), ["log", "bug"].map((task) => ({ task, times: 2, with: { solved: 1, tokens: 20, ms: 4 }, without: { solved: 2, tokens: 40, ms: 2 } })));
assert.deepEqual(m.perTask([]), []);

assert.deepEqual([m.short(950), m.short(2150), m.short(116920), m.short(1_400_000)], ["950", "2.1k", "117k", "1.4M"]);
assert.deepEqual([m.lasting(4200), m.lasting(65_000)], ["4 s", "1 min 5 s"]);
console.log("smart ok");
