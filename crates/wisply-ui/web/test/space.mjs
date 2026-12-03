import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const entry = `export { HOLE, arrange, net, pose, project } from "./src/views/graph-space-layout";`;
const out = await build({ stdin: { contents: entry, resolveDir: fileURLToPath(new URL("..", import.meta.url)), loader: "ts" }, bundle: true, format: "esm", write: false, logLevel: "silent" });
const m = await import("data:text/javascript;base64," + Buffer.from(out.outputFiles[0].text).toString("base64"));

const group = Array.from({ length: 600 }, (_, i) => (i % 7 === 0 ? "" : `g${i % 30}`));
const links = Array.from({ length: 500 }, (_, i) => [i, (i + 30) % 600]);
const at = m.arrange(group, links);
assert.equal(at.length, group.length * 3);
assert.deepEqual(at, m.arrange(group, links));
for (let i = 0; i < group.length; i++) {
  const d = Math.hypot(at[i * 3], at[i * 3 + 1], at[i * 3 + 2]);
  assert.ok(Number.isFinite(d) && d >= m.HOLE - 1e-3, `node ${i} sits in the hole: ${d}`);
}

const target = [3, 4, 5];
const camera = m.pose(0.7, 0.2, 50, target, 45, 2);
const middle = m.project(camera, new Float32Array(target), 0, 800, 400);
assert.ok(Math.abs(middle[0] - 400) < 1e-3 && Math.abs(middle[1] - 200) < 1e-3 && Math.abs(middle[2] - 50) < 1e-3);
const behind = new Float32Array(camera.pos.map((v, k) => v - camera.fwd[k] * 5));
assert.equal(m.project(camera, behind, 0, 800, 400), null);
const right = new Float32Array(target.map((v, k) => v + camera.right[k] * 5));
assert.ok(m.project(camera, right, 0, 800, 400)[0] > 400);

const among = Array.from({ length: 200 }, (_, i) => i * 3);
const threads = m.net(at, among);
assert.ok(threads.length > 20);
for (const [a, b, alpha] of threads) assert.ok(among.includes(a) && among.includes(b) && a !== b && alpha > 0 && alpha <= 0.23);

console.log("space ok");
