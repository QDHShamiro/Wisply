import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const source = readFileSync(new URL("../src/views/setup-logic.ts", import.meta.url), "utf8");
const { code } = transformSync(source, { loader: "ts", format: "esm" });
const m = await import("data:text/javascript," + encodeURIComponent(code));

const item = (key, level, act, left = false) => ({ key, area: "works", level, say: key, fix: "", act, left });
const s = {
  done: [{ at: 1, key: "a", say: "first", back: "x" }, { at: 2, key: "b", say: "b", back: null }, { at: 3, key: "a", say: "second", back: "y" }],
  result: { points: 80, areas: [], items: [item("fine", "ok", "none"), item("ask", "warn", "ask"), item("safe", "fail", "safe"), item("hand", "warn", "hand"), item("left", "warn", "ask", true)] },
};
const keys = (list) => list.map((i) => i.key);
assert.deepEqual(keys(m.fixable(s)), ["ask", "safe"]);
assert.deepEqual(keys(m.byHand(s)), ["hand"]);
assert.deepEqual(keys(m.kept(s)), ["left"]);
assert.deepEqual(m.repairs(s, 5).map((d) => d.say), ["second", "b"]);
assert.deepEqual(m.repairs(s, 1).map((d) => d.say), ["second"]);
assert.deepEqual([m.fixable({ done: [], result: null }), m.kept({ done: [], result: null })], [[], []]);
assert.deepEqual([100, 95, 94, 70, 69].map(m.look), ["good", "good", "same", "same", "bad"]);
console.log("setup ok");
