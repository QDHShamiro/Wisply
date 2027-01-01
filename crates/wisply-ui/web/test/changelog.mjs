import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { transformSync } from "esbuild";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");
const { code } = transformSync(read("../src/views/changelog-data.ts"), { loader: "ts", format: "esm" });
const m = await import("data:text/javascript," + encodeURIComponent(code));

const log = "# Changelog\n\nWords.\n\n## [Unreleased]\n\n- soon\n\n## [2.1.0] - 2026-12-01\n\n### Added\n\n- `a`\n\n## [2.0.0] - unreleased\n\n- b\n";
assert.deepEqual(m.releasesOf(log), [
  { version: "2.1.0", date: "2026-12-01", body: "### Added\n\n- `a`", film: "" },
  { version: "2.0.0", date: "", body: "- b", film: "" },
]);
const film = "https://github.com/user-attachments/assets/1a-2b";
const [shown] = m.releasesOf(log.replace("### Added", `${film}\n\n### Added`));
assert.deepEqual([shown.film, shown.body], [film, "### Added\n\n- `a`"]);
assert.equal(m.releasesOf(log.replace("- `a`", `- see ${film}`))[0].film, "", "an address inside a point stays text");
assert.deepEqual(m.releasesOf(log.replaceAll("\n", "\r\n")), m.releasesOf(log));
assert.deepEqual(m.releasesOf(""), []);
const all = m.releasesOf(read("../../../../CHANGELOG.md"));
assert.equal(all.length, read("../../../../CHANGELOG.md").match(/^## \[\d/gm).length);
assert.ok(all.every((r) => r.body), "every version says what changed");
for (const r of all.filter((x) => x.film)) assert.ok(read(`../static/film-${r.version}.jpg`), `${r.version} has a picture for its film`);

const now = { version: "2.1.0", next: null, from: "2.0.0" };
assert.ok(m.isNew(now, null) && m.isNew(now, "2.0.0") && !m.isNew(now, "2.1.0"));
assert.ok(!m.isNew({ ...now, from: null }, null) && !m.isNew(undefined, null));
assert.equal(m.newerThan("2.0.0", "2.1.0"), "2.1.0");
for (const [mine, installed] of [["2.1.0", "2.1.0"], [undefined, "2.1.0"], ["2.1.0", undefined]]) assert.equal(m.newerThan(mine, installed), "");

const o = { mine: "2.0.0", installed: "2.1.0", tried: null, idle: true, asks: false };
assert.ok(m.mayRenew(o) && m.mayRenew({ ...o, tried: "2.0.0" }));
for (const not of [{ mine: "2.1.0" }, { tried: "2.1.0" }, { idle: false }, { asks: true }]) assert.ok(!m.mayRenew({ ...o, ...not }));

const logic = transformSync(read("../src/views/changelog-logic.ts"), { loader: "ts", format: "esm" });
const b = await import("data:text/javascript," + encodeURIComponent(logic.code));
const text = (item) => b.brief(item).map((x) => (x.code ? `[${x.text}]` : x.text)).join("");

assert.equal(text("The window opens faster. It took two seconds before."), "The window opens faster");
assert.equal(text("**Counting**: every request counts once."), "Counting: every request counts once");
assert.equal(text("The token window counts right again: every request once."), "The token window counts right again");
assert.equal(text("`wisply up 1.2` works. More."), "[wisply up 1.2] works");
assert.equal(text("Version 1.5 is out (see notes. All of them) today. Next."), "Version 1.5 is out (see notes. All of them) today");
assert.equal(text("Reads [the docs](https://example.com/a.b) again.\n- one\n- two"), "Reads the docs again");
assert.equal(text("One line\nthat goes on"), "One line that goes on");
assert.equal(
  text("Shows one area of a frame large and sharp, for the menus and for all the small text (hotbar, chat, numbers, names of players, signs) of a game"),
  "Shows one area of a frame large and sharp, for the menus and for all the small text",
);

// Every point of the real changelog gets a short text that is not empty and not long, with whole code marks.
const lines = readFileSync(new URL("../../../../CHANGELOG.md", import.meta.url), "utf8").replaceAll("\r", "").split(/\n(?=- |#|\n)/).map((l) => l.trim()).filter((l) => l.startsWith("- "));
assert.ok(lines.length > 50);
for (const l of lines) {
  const short = b.brief(l.slice(2));
  const said = short.map((x) => x.text).join("");
  assert.ok(said.trim().length > 2 && said.length <= 122, `${said.length}: ${l}`);
  assert.ok(said.endsWith("…") || said.split("(").length === said.split(")").length, `open bracket: ${said}`);
  assert.ok(short.every((x) => x.code || (!x.text.includes("**") && !x.text.includes("`"))), l);
}
assert.deepEqual(b.partsOf("### Fixed\n\n- a\n  b\n- c\n\n### Added\n\n- d"), [{ kind: "Fixed", items: ["a\n  b", "c"] }, { kind: "Added", items: ["d"] }]);
assert.deepEqual(b.partsOf("free text\n"), [{ kind: "", items: ["free text"] }]);
for (const r of all) assert.ok(b.partsOf(r.body).length, `${r.version} has points`);
console.log("changelog ok", lines.length);
