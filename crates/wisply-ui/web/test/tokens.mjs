import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const source = readFileSync(new URL("../src/views/token-logic.ts", import.meta.url), "utf8");
const m = await import("data:text/javascript," + encodeURIComponent(transformSync(source, { loader: "ts", format: "esm" }).code));

const days = [
  { date: "2026-12-26", used: 100, saved: [10, 0, 5] },
  { date: "2026-12-28", used: 50, saved: [1, 2, 3] },
];
assert.deepEqual(m.sums(days, 3), { used: 150, saved: [11, 2, 8] });
assert.deepEqual(m.sums([], 2), { used: 0, saved: [0, 0] });

// Every day of the range is there once, today is the last one, and nothing gets lost.
const week = m.filled(days, "2026-12-28", "7", 3);
assert.deepEqual([week.length, week[0].date, week[6].date], [7, "2026-12-22", "2026-12-28"]);
assert.deepEqual(week[5], { date: "2026-12-27", used: 0, saved: [0, 0, 0] });
assert.deepEqual(m.sums(week, 3), m.sums(days, 3));
assert.equal(m.filled(days, "2026-12-28", "all", 3).length, 3);
assert.deepEqual(m.filled(days, "2026-12-28", "today", 3).map((d) => d.date), ["2026-12-28"]);
assert.equal(m.filled([], "2026-12-28", "all", 3).length, 1);
assert.deepEqual(m.filled([], "2027-01-02", "7", 1).map((d) => d.date.slice(5)), ["12-27", "12-28", "12-29", "12-30", "12-31", "01-01", "01-02"]);

assert.deepEqual([m.less(15, 25), m.less(0, 0), m.less(10, 0)], [63, 0, 0]);
assert.equal(m.dollars(2_000_000, 5), 10);
assert.deepEqual([m.money(0.001), m.money(4.5), m.money(1234.4)], ["$0", "$4.50", "$1,234"]);
console.log("tokens ok");
