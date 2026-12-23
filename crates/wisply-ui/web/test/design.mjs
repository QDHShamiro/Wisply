import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

globalThis.WebGL2RenderingContext = { UNSIGNED_BYTE: 5121 };
const entry = `
export { BASIC, active, copyName, dark, order, paint } from "./src/views/graph-design";
export { shade } from "./src/views/graph-hole";
export { halo, guard } from "./src/views/graph-glow";
export { crownOptions, stageOptions } from "./src/views/graph-style";
`;
const out = await build({ stdin: { contents: entry, resolveDir: fileURLToPath(new URL("..", import.meta.url)), loader: "ts" }, bundle: true, format: "esm", write: false, logLevel: "silent" });
const m = await import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));

const own = { ...m.BASIC.designs[1], name: "Lava", accent: "#ff0000", background: "#100000", own: true };
const looks = { ...m.BASIC, designs: [...m.BASIC.designs, own] };
assert.equal(m.active(looks, false).look, "hole");
assert.equal(m.active(looks, true).look, "plain");
assert.equal(m.active({ ...looks, active: "Lava" }, true), own);
assert.equal(m.active({ ...looks, active: "gone" }, false).look, "hole");
assert.ok(m.order("hole") < m.order("galaxy") && m.order("galaxy") < m.order("plain"));

assert.equal(m.paint(m.BASIC.designs[1]), "");
assert.equal(m.paint(own).split(";")[0], "--g-sky:#100000");
assert.ok(m.paint(own).includes("--g-ring:rgba(255, 0, 0, 0.6)"));
assert.ok(m.dark("#120806") && !m.dark("#ffffff"));
assert.equal(m.copyName(looks, "My Lava"), "My Lava");
assert.equal(m.copyName(looks, "lava"), "lava 2");

const plain = m.shade("", "");
assert.deepEqual([plain.uSky, plain.uDisk, plain.uRing], [[0.01, 0.01, 0.011], [0.95, 0.56, 0.24], [1, 0.85, 0.65]]);
const blue = m.shade("#0000ff", "#204060");
assert.ok(blue.uDisk[2] > blue.uDisk[0] && blue.uHaze[2] > blue.uHaze[0]);
const film = (x) => Math.pow((x * 1.15 * (2.51 * x * 1.15 + 0.03)) / (x * 1.15 * (2.43 * x * 1.15 + 0.59) + 0.14), 1 / 2.2);
[0x20, 0x40, 0x60].forEach((v, i) => assert.ok(Math.abs(film(blue.uSky[i]) - v / 255) < 0.01));

assert.equal(m.halo().glsl, m.halo(1).glsl);
assert.notEqual(m.halo(2).glsl, m.halo(1).glsl);
assert.ok(!/NaN|undefined/.test(m.halo(0).glsl));
const tones = { label: "#fff", dim: "#222", edge: "#333", edgeOn: "#fff", back: "#000", backLine: "#111", shadow: "#000" };
for (const options of [m.stageOptions, m.crownOptions]) {
  assert.ok(options(tones, 2, 0).primitives.nodes);
  assert.equal(options(tones, 2, null).primitives.nodes, undefined);
}
m.guard.trip();
m.guard.reset();
assert.equal(m.guard.plain, false);

console.log("design ok");
