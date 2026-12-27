import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const source = readFileSync(new URL("../src/views/phone-logic.ts", import.meta.url), "utf8");
const { code } = transformSync(source, { loader: "ts", format: "esm" });
const m = await import("data:text/javascript," + encodeURIComponent(code));

// Behind a relay every PC has its own folder and its own token, at home the old key stays.
assert.equal(m.baseOf("/"), "");
assert.equal(m.baseOf("/r/ab12/"), "/r/ab12");
assert.equal(m.keyOf(m.baseOf("/")), "wisply.phone.token");
assert.notEqual(m.keyOf(m.baseOf("/r/a/")), m.keyOf(m.baseOf("/r/b/")));

// Moves run together, a click never moves past them.
const all = [
  { kind: "move", x: 0.1, y: 0.1 },
  { kind: "move", x: 0.2, y: 0.3 },
  { kind: "down" },
  { kind: "move", x: 0.4, y: 0.4 },
  { kind: "up" },
  { kind: "wheel", delta: 2000 },
  { kind: "wheel", delta: 2000 },
  { kind: "nudge", dx: 3, dy: 1 },
  { kind: "nudge", dx: -5, dy: 1 },
  { kind: "click" },
  { kind: "click" },
].reduce(m.queue, []);
assert.deepEqual(all, [
  { kind: "move", x: 0.2, y: 0.3 },
  { kind: "down" },
  { kind: "move", x: 0.4, y: 0.4 },
  { kind: "up" },
  { kind: "wheel", delta: 2400 },
  { kind: "nudge", dx: -2, dy: 2 },
  { kind: "click" },
  { kind: "click" },
]);

// A touched spot is the same spot of the PC, zoomed or not, and the picture never leaves its frame.
const frame = { w: 400, h: 200 };
const flat = { zoom: 1, x: 0, y: 0 };
assert.deepEqual(m.spot(flat, frame, { x: 100, y: 150 }), { x: 0.25, y: 0.75 });
const near = m.zoomAt(flat, frame, { x: 100, y: 150 }, 3);
assert.equal(near.zoom, 3);
const same = m.spot(near, frame, { x: 100, y: 150 });
assert.ok(Math.abs(same.x - 0.25) < 1e-9 && Math.abs(same.y - 0.75) < 1e-9);
assert.deepEqual(m.settle({ zoom: 2, x: 9999, y: -5 }, frame), { zoom: 2, x: 400, y: 0 });
assert.deepEqual(m.settle({ zoom: 0.3, x: 50, y: 50 }, frame), flat);
assert.equal(m.zoomAt(flat, frame, { x: 0, y: 0 }, 99).zoom, m.ZOOM_MAX);
assert.equal(m.widthFor(390, 1, 3), 960);
assert.equal(m.widthFor(390, 4, 3), 2560);
assert.equal(m.speed(1), 1);
assert.ok(m.speed(40) > 100 && m.speed(-40) === -m.speed(40));

// A page or a script from the PC is shown as text.
assert.equal(m.lookOf("a.HTML").kind, "text");
assert.deepEqual(m.lookOf("clip.MP4"), { kind: "video", mime: "video/mp4" });
assert.equal(m.lookOf("README").kind, "none");
assert.equal(m.lookOf("setup.exe").kind, "none");
assert.deepEqual([0, 999, 1000, 1536, 10_485_760, 1023 * 1024, 5e9].map(m.size), ["0 B", "999 B", "1.0 KB", "1.5 KB", "10 MB", "1.0 MB", "4.7 GB"]);

assert.equal(m.soundKind("audio/webm;codecs=opus"), "webm");
assert.equal(m.soundKind("audio/mp4"), "mp4");
assert.equal(m.soundKind("", "Recording 7.M4A"), "m4a");
assert.equal(m.soundKind("audio/3gpp", "x.amr"), "3gp");
assert.equal(m.soundKind("application/pdf", "x.pdf"), "");
assert.equal(m.joined("", "hello"), "hello");
assert.equal(m.joined("Fix it ", "now"), "Fix it now");

// An upload goes on where the PC stopped, and gives up at a refusal or after five tries.
assert.deepEqual(m.nextOffset(200, { at: 20 }, 10, 3), { at: 20, tries: 0 });
assert.deepEqual(m.nextOffset(409, { at: 5 }, 10, 0), { at: 5, tries: 1 });
assert.deepEqual(m.nextOffset(0, null, 10, 4), { at: 10, tries: 5 });
assert.equal(m.nextOffset(0, null, 10, 5), null);
assert.equal(m.nextOffset(507, null, 10, 0), null);
assert.equal(m.nextOffset(403, null, 10, 0), null);

// The link of a session pairs and opens it, a reload keeps it, and nothing odd gets into the address.
assert.deepEqual(m.startOf("#pair=c0de&s=aa-11"), { code: "c0de", session: "aa-11", tab: "agents" });
assert.deepEqual(m.startOf("#pair=c0de"), { code: "c0de", session: "", tab: "agents" });
assert.equal(m.startOf("#pair=c0de&s=../x").session, "");
assert.deepEqual(m.startOf("#/agents/aa-11"), { code: "", session: "aa-11", tab: "agents" });
assert.equal(m.startOf("#asks").tab, "asks");
assert.equal(m.startOf("").tab, "");

console.log("phone ok");
