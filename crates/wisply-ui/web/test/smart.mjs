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

const at = (day) => Date.parse(`${day}T12:00:00Z`) / 1000;
assert.equal(m.open("2026-12-21", at("2026-12-23")), true);
assert.equal(m.open("2026-12-21", at("2026-12-28")), false);
assert.equal(m.open("2026-12-28", at("2027-01-03")), true);

assert.deepEqual([m.short(950), m.short(2150), m.short(116920), m.short(1_400_000)], ["950", "2.1k", "117k", "1.4M"]);
assert.deepEqual([m.lasting(4200), m.lasting(65_000)], ["4 s", "1 min 5 s"]);
console.log("smart ok");
