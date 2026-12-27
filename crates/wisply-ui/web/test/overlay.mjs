import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const out = await build({ entryPoints: [fileURLToPath(new URL("../src/views/overlay-data.ts", import.meta.url))], bundle: true, format: "esm", write: false, logLevel: "silent" });
const m = await import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));

assert.deepEqual(m.settingsOf(null), m.BASIC);
for (const broken of ["{", "null", "5", '{"rows":"x","look":"neon","colors":5,"spot":{"screen":1},"games":"no"}']) assert.deepEqual(m.settingsOf(broken), m.BASIC, broken);
const own = m.settingsOf('{"rows":99,"solid":1,"look":"light","colors":{"asks":"#FF0000","works":"red","x":"#000000"},"noUsage":["claude/week",3],"spot":{"screen":"A","right":true,"x":4,"y":5},"keys":""}');
assert.deepEqual([own.rows, own.solid, own.look, own.colors, own.noUsage, own.keys], [12, 40, "light", { asks: "#FF0000" }, ["claude/week"], ""]);
assert.deepEqual(own.spot, { screen: "A", right: true, bottom: false, x: 4, y: 5 });

const now = 1_000_000;
const row = (id, status, more = {}) => ({ id, status, waits: "", context: 5, hidden: false, agent: false, since: now - 10, ...more });
const all = [
  row("work", "running"),
  row("done", "done"),
  row("seen", "done", { since: now - 16 * 60 }),
  row("seen-just-now", "done", { since: now - 60 }),
  row("read", "done"),
  row("old", "done", { since: now - 90_000 }),
  row("ask", "running", { waits: "permission", since: now - 500 }),
  row("empty", "waiting", { context: 0 }),
  row("hidden", "running", { hidden: true }),
  row("helper", "running", { agent: true }),
  row("helper-asks", "waiting", { agent: true }),
  row("limit", "limit"),
];
const seen = (s) => s.id.startsWith("seen");
const read = (s) => s.id === "read";
const ids = (change = {}) => m.rowsOf(all, now, { ...m.BASIC, ...change }, seen, read).map((r) => r.s.id);
assert.deepEqual(ids(), ["helper-asks", "ask", "limit", "work", "done", "seen-just-now"]);
assert.ok(!ids({ stay: 0 }).includes("seen-just-now"));
assert.deepEqual(ids({ works: false, done: false }), ["helper-asks", "ask"]);
assert.ok(ids({ agents: true }).includes("helper"));

assert.equal(m.news(null, all).size, 0);
const before = new Map([["done", "works"], ["ask", "works"], ["limit", "bad"], ["work", "done"]]);
assert.deepEqual([...m.news(before, all)], ["done", "ask"]);

const press = (code, ...mods) => m.keysOf({ code, ctrlKey: mods.includes("c"), altKey: mods.includes("a"), shiftKey: mods.includes("s"), metaKey: false });
assert.equal(press("KeyO", "c", "a"), "Ctrl+Alt+O");
assert.equal(press("F9"), "F9");
assert.equal(press("Digit3", "s"), "");
assert.equal(press("KeyO"), "");
assert.equal(press("ControlLeft", "c"), "");

console.log("overlay ok");
