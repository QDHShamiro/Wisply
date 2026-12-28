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
  row("seen", "done", { since: now - 5000 }),
  row("seen-just-now", "done", { since: now - 5000 }),
  row("old", "done", { since: now - 90_000 }),
  row("ask", "running", { waits: "permission", since: now - 500 }),
  row("empty", "waiting", { context: 0 }),
  row("hidden", "running", { hidden: true }),
  row("helper", "running", { agent: true }),
  row("helper-asks", "waiting", { agent: true }),
  row("limit", "limit"),
];
const looked = (s) => (s.id === "seen" ? now - 16 * 60 : s.id === "seen-just-now" ? now - 60 : null);
const ids = (change = {}) => m.rowsOf(all, now, { ...m.BASIC, ...change }, looked).map((r) => r.s.id);
assert.deepEqual(ids(), ["helper-asks", "ask", "limit", "work", "done", "seen-just-now"]);
assert.ok(!ids({ stay: 0 }).includes("seen-just-now"));
assert.ok(m.rowsOf(all, now, { ...m.BASIC, stay: 0 }, looked, (s) => s.id === "seen-just-now").some((r) => r.s.id === "seen-just-now"), "with typed text it stays");
assert.deepEqual(ids({ works: false, done: false }), ["helper-asks", "ask"]);
{
  const list = ["work", "old", "seen", "hidden", "empty", "helper"].filter((id) => all.some((s) => s.id === id));
  const rows = m.rowsOf(all, now, { ...m.BASIC, works: false, done: false }, looked, undefined, (s) => list.indexOf(s.id));
  const shown = list.filter((id) => !all.find((s) => s.id === id).hidden);
  assert.deepEqual(rows.map((r) => r.s.id), ["helper-asks", "ask", ...shown], "pinned ones stand below who asks, in the order they were pinned");
  assert.deepEqual(m.firstOf(rows, 1).map((r) => r.s.id), ["helper-asks", ...shown], "and are never cut off");
}
assert.ok(ids({ agents: true }).includes("helper"));
{
  const asks = (parent, change = {}) => m.rowsOf([...parent, row("a", "waiting", { agent: true, parent: "p", waits: "permission" })], now, { ...m.BASIC, ...change }, looked).some((r) => r.s.id === "a");
  assert.ok(!asks([row("p", "running")]), "a session that works answers its agent itself");
  assert.ok(!asks([row("p", "waiting", { waits: "permission" })]), "and goes on once the user answered it");
  assert.ok(asks([row("p", "running")], { agents: true }));
  assert.ok(asks([row("p", "done")]) && asks([]), "nobody else answers it");
}

assert.deepEqual(m.rowsOf(all, now, m.BASIC, looked).filter((r) => r.read).map((r) => r.s.id), ["seen-just-now"]);
assert.equal(m.settingsOf('{"doneSound":"horn","askSound":"none"}').doneSound + m.settingsOf('{"askSound":"none"}').askSound, "chimenone");

const plan = [{ ai: "codex", name: "Codex", parts: [{ key: "primary", name: "30 d" }] }];
const before5h = [{ id: "claude/model Fable", ai: "claude", key: "model Fable", name: "Fable" }];
assert.deepEqual(m.limitsOf(plan, before5h).map((l) => l.id), ["claude/day", "claude/week", "claude/model Fable", "codex/primary"]);
const claude = [{ ai: "claude", name: "Claude", parts: [{ key: "week", name: "", used: 78, reset: 900 }] }];
const old = [{ id: "claude/model Fable", ai: "claude", key: "model Fable", name: "Fable", used: 3, reset: 900 }, { id: "claude/day", ai: "claude", key: "day", name: "", used: 9, reset: 900 }];
assert.deepEqual(m.whole(claude, old, 800)[0].parts.map((x) => x.key), ["day", "week", "model Fable"]);
assert.deepEqual(m.whole(claude, old, 901)[0].parts.map((x) => x.key), ["week"]);

assert.equal(m.news(null, all).size, 0);
const before = new Map([["done", "works"], ["ask", "works"], ["limit", "bad"], ["work", "done"]]);
assert.deepEqual([...m.news(before, all)], ["done", "ask"]);

const press = (code, ...mods) => m.keysOf({ code, ctrlKey: mods.includes("c"), altKey: mods.includes("a"), shiftKey: mods.includes("s"), metaKey: false });
assert.equal(press("KeyO", "c", "a"), "Ctrl+Alt+O");
assert.equal(press("F9"), "F9");
assert.equal(press("Digit3", "s"), "");
assert.equal(press("KeyO"), "");
assert.equal(press("ControlLeft", "c"), "");

const shot = await build({ entryPoints: [fileURLToPath(new URL("../src/views/shot.ts", import.meta.url))], bundle: true, format: "esm", write: false, logLevel: "silent" });
const p = await import("data:text/javascript;base64," + Buffer.from(shot.outputFiles[0].text).toString("base64"));
const mark = (tool, ...at) => ({ tool, color: "#ffffff", at });
assert.deepEqual(p.rectOf([[90, 80], [-20, 10]], 100, 50), { x: 0, y: 10, w: 90, h: 40 });
assert.deepEqual(p.cut([mark("pen", [1, 1])], 100, 50), { x: 0, y: 0, w: 100, h: 50 });
assert.deepEqual(p.cut([mark("area", [0, 0], [50, 50]), mark("area", [20, 10], [60, 30]), mark("box", [1, 1], [9, 9])], 100, 50), { x: 20, y: 10, w: 40, h: 20 });
assert.deepEqual([mark("pen", [1, 1]), mark("box", [1, 1], [3, 3]), mark("arrow", [1, 1], [30, 1]), mark("area", [1, 1], [30, 2]), { ...mark("text", [1, 1]), text: " " }].map((m) => p.counts(m, 1)), [true, false, true, false, false]);

console.log("overlay ok");
