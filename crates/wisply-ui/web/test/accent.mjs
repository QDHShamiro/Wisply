import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const source = readFileSync(new URL("../src/accent.ts", import.meta.url), "utf8");
const { code } = transformSync(source, { loader: "ts", format: "esm" });
const saved = new Map();
const inline = new Map();
let fired = 0;
globalThis.localStorage = { getItem: (k) => saved.get(k) ?? null, setItem: (k, v) => saved.set(k, v), removeItem: (k) => saved.delete(k) };
globalThis.document = { documentElement: { dataset: { theme: "dark" }, style: { setProperty: (k, v) => inline.set(k, v), removeProperty: (k) => inline.delete(k) } } };
globalThis.window = { dispatchEvent: (e) => (fired += e.type === "accent" ? 1 : 0) };
const m = await import("data:text/javascript," + encodeURIComponent(code));
const KEY = "wisply.accent";

m.apply();
assert.equal(m.load(), null);
assert.equal(inline.size, 0);
assert.equal(fired, 1);

m.choose("#2DD4BF");
assert.equal(m.load(), "#2dd4bf");
assert.deepEqual([...inline.keys()].sort(), ["--accent", "--accent-soft", "--g-edge-on", "--on-accent"]);
assert.equal(inline.get("--accent"), "#2dd4bf");
assert.equal(inline.get("--accent-soft"), "rgba(45, 212, 191, 0.14)");
assert.equal(inline.get("--on-accent"), "#0a0f22");
document.documentElement.dataset.theme = "light";
m.apply();
assert.notEqual(inline.get("--accent"), "#2dd4bf");
assert.equal(inline.get("--on-accent"), "#ffffff");

for (const bad of ["", "teal", "#fff", "#12345g", "#1234567", "red;--bg:red"]) {
  m.choose(bad);
  assert.equal(m.load(), "#2dd4bf", bad);
  saved.set(KEY, bad);
  m.apply();
  assert.equal(m.load(), null, bad);
  assert.equal(inline.size, 0, bad);
  m.choose("#2dd4bf");
}
m.choose(null);
assert.equal(saved.size + inline.size, 0);
m.choose("#f472b6");
m.choose(m.PRESETS[0].hex);
assert.equal(saved.size + inline.size, 0);

const css = readFileSync(new URL("../static/app.css", import.meta.url), "utf8");
const themes = {
  dark: { surfaces: ["#0f1015", "#0b0c10", "#171920", "#1f222c"], tint: 0.14 },
  light: { surfaces: ["#f5f6fa", "#e7eaf2", "#ffffff", "#e9ecf4"], tint: 0.13 },
  glass: { surfaces: ["#0a0b12", "#2c2e38"], tint: 0.2 },
};
for (const s of [...themes.dark.surfaces, ...themes.light.surfaces]) assert.ok(css.includes(s), `${s} is no longer a surface in app.css`);

const rgb = (hex) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
const shine = (c) => c.map((v) => (v / 255 <= 0.04045 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4)).reduce((sum, v, i) => sum + v * [0.2126, 0.7152, 0.0722][i], 0);
const contrast = (a, b) => (Math.max(shine(a), shine(b)) + 0.05) / (Math.min(shine(a), shine(b)) + 0.05);
assert.equal(Math.round(contrast([0, 0, 0], [255, 255, 255])), 21);
let tried = 0;
for (let i = 0; i < 4096; i++) {
  const hex = "#" + [...i.toString(16).padStart(3, "0")].map((c) => c + c).join("");
  for (const [theme, { surfaces, tint }] of Object.entries(themes)) {
    const out = m.fit(hex, theme);
    const c = rgb(out);
    assert.match(out, /^#[0-9a-f]{6}$/);
    for (const s of surfaces.map(rgb)) {
      assert.ok(contrast(c, s) >= 4.5, `${hex} in ${theme} on ${s}`);
      assert.ok(contrast(c, s.map((v, k) => v + (c[k] - v) * tint)) >= 4.5, `${hex} in ${theme} on its tint over ${s}`);
    }
    assert.ok(contrast(c, rgb(m.ink(out))) >= 4.5, `text on ${hex} in ${theme}`);
    tried++;
  }
}
assert.equal(tried, 4096 * 3);
console.log("accent ok");
