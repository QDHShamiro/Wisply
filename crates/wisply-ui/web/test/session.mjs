import assert from "node:assert/strict";
import { fileURLToPath } from "node:url";
import { build } from "esbuild";

const contents = `
export * from "./src/views/session-files";
export * from "./src/views/session-menu";
export { render } from "./src/md";
export { start } from "./src/views/start";
export { choices, composer, setter } from "./src/views/session-input";
export { doing } from "./src/views/session-keys";
export { fit, next } from "./src/grip";
export { picturesIn } from "./src/views/session-pics";
export { question, withTicked } from "./src/views/session-card";
export { clock, did, setSteps, stepsOn } from "./src/views/session-chat";
export { accountChoices, accountOf, usedOf } from "./src/views/session-accounts";
export { programs, watchAis } from "./src/views/session-ais";
export { wordsOf } from "./src/text";
export { drafts } from "./src/views/session-drafts";
export { pins } from "./src/views/session-pins";
export { current } from "./src/views/session-data";
export { lines } from "./src/views/session-work";
export { ended } from "./src/views/session-mic";`;
const { outputFiles } = await build({
  stdin: { contents, resolveDir: fileURLToPath(new URL("..", import.meta.url)), loader: "ts" },
  bundle: true,
  format: "esm",
  write: false,
});
globalThis.window ??= { addEventListener() {}, clearTimeout() {} };
Object.defineProperty(globalThis, "navigator", { value: { userAgent: "Windows" } });
globalThis.localStorage ??= { getItem: () => null, setItem() {} };
class Node {
  constructor() {
    Object.assign(this, { kids: [], attrs: {}, dataset: {}, style: {}, on: {}, value: "", hidden: false, scrollHeight: 0, up: null });
    const names = () => new Set((this.attrs.class ?? "").split(" ").filter(Boolean));
    const put = (set) => (this.attrs.class = [...set].join(" "));
    this.classList = { add: (n) => put(names().add(n)), remove: (n) => put([...names()].filter((x) => x !== n)), contains: (n) => names().has(n) };
  }
  setAttribute(k, v) {
    this.attrs[k] = v;
    if (k === "hidden") this.hidden = true;
  }
  removeAttribute(k) {
    delete this.attrs[k];
  }
  addEventListener(name, f) {
    (this.on[name] ??= []).push(f);
  }
  removeEventListener() {}
  append(...kids) {
    for (const kid of kids) {
      kid.up?.kids.splice(kid.up.kids.indexOf(kid), 1);
      if (kid instanceof Node) kid.up = this;
      this.kids.push(kid);
    }
  }
  replaceChildren(...kids) {
    for (const kid of this.kids) if (kid instanceof Node) kid.up = null;
    this.kids = [];
    this.append(...kids);
  }
  get children() {
    return this.kids.filter((k) => k instanceof Node);
  }
  get all() {
    return this.children.flatMap((k) => [k, ...k.all]);
  }
  get textContent() {
    return this.kids.map((k) => (k instanceof Node ? k.textContent : k)).join("");
  }
  set textContent(text) {
    this.kids = [text];
  }
  is(css) {
    return css.startsWith(".") ? this.classList.contains(css.slice(1)) : css.startsWith("[") ? `[data-kind="${this.dataset.kind}"]` === css : this.tag === css;
  }
  querySelectorAll(css) {
    const [outer, inner] = css.split(" > ");
    return this.all.filter((k) => (inner ? k.is(inner) && k.up.is(outer) : k.is(outer)));
  }
  querySelector(css) {
    return this.querySelectorAll(css)[0] ?? null;
  }
  closest(css) {
    return this.is(css) ? this : (this.up?.closest(css) ?? null);
  }
  contains(other) {
    return this === other || this.all.includes(other);
  }
  setSelectionRange(from, to) {
    Object.assign(this, { selectionStart: from, selectionEnd: to });
  }
  scrollIntoView() {}
  getBoundingClientRect() {
    return { top: 0, bottom: 0 };
  }
  setRangeText(text, from, to) {
    this.value = this.value.slice(0, from) + text + this.value.slice(to);
    this.setSelectionRange(from + text.length, from + text.length);
  }
  focus() {
    const old = document.activeElement;
    if (old === this) return;
    document.activeElement = this;
    for (let up = old; up; up = up.up) for (const f of up.on.focusout ?? []) f({ relatedTarget: this });
  }
  fire(name, more = {}) {
    let kept = false;
    let over = false;
    const e = { target: this, preventDefault: () => (kept = true), stopImmediatePropagation: () => (over = true), ...more };
    for (let up = this; up; up = up.up) for (const f of up.on[name] ?? []) over || f(e);
    return kept;
  }
  click() {
    this.fire("click");
  }
}
globalThis.Node = Node;
globalThis.document ??= {
  createElement: (tag) => Object.assign(new Node(), { tag }),
  createElementNS: (_, tag) => Object.assign(new Node(), { tag }),
  addEventListener() {},
  removeEventListener() {},
  documentElement: { dataset: {} },
  querySelector: () => null,
};
const { accountChoices, accountOf, choices, clock, composer, current, did, doing, drafts, ended, find, fit, fits, group, join, lines, modelName, modelOf, nameOf, next, picturesIn, pins, programs, question, render, setSteps, setter, slash, split, start, stepsOn, usedOf, withTicked, wordsOf } = await import("data:text/javascript;base64," + Buffer.from(outputFiles[0].contents).toString("base64"));

const files = ["C:/a b/x.png", "/tmp/y.txt"];
assert.equal(join("  look  ", ["C:\\a b\\x.png"]), 'look\n@"C:/a b/x.png"');
assert.equal(join("/fix now", files), '/fix now @"C:/a b/x.png" @"/tmp/y.txt"');
assert.equal(join("", []), "");
for (const text of ["look", "/fix now", "two\nlines", ""]) assert.deepEqual(split(join(text, files)), { text, files });
assert.deepEqual(split('say @"hello" to him'), { text: 'say @"hello" to him', files: [] });
assert.equal(nameOf("C:/x/1798006881706-one.png"), "one.png");
assert.equal(nameOf("C:/x/2026-one.png"), "2026-one.png");

const command = (name, about = "", alias = []) => ({ name, about, args: "", from: "claude", alias });
const all = [command("autocompact"), command("compact", "Free up context"), command("usage", "", ["cost"]), command("caveman:commit")];
assert.deepEqual(find(all, "com").map((c) => c.name), ["compact", "caveman:commit", "autocompact"]);
assert.deepEqual(find(all, "cost").map((c) => c.name), ["usage"]);
assert.deepEqual(find(all, "free").map((c) => c.name), ["compact"]);
assert.deepEqual(find(all, "zzz"), []);
assert.equal(find(all, "").length, 4);
assert.equal(fits(all[1], "compact"), 0);
assert.deepEqual(slash("/fix"), { lead: "", query: "fix" });
assert.deepEqual(slash("look at /web"), { lead: "look at ", query: "web" });
assert.deepEqual(slash("two\n/"), { lead: "two\n", query: "" });
for (const text of ["C:/x", "and/or", "/fix now", ""]) assert.equal(slash(text), null);
assert.deepEqual(find([command("wisply:status"), command("statusline"), command("status")], "status").map((c) => c.name), ["status", "wisply:status", "statusline"]);
assert.notEqual(group("plugin caveman"), group("claude"));

assert.deepEqual(find([{ ...command("status"), about: "own", shell: true }, command("status")], "status").map((c) => !!c.shell), [false, true]);

const model = (value, name, efforts) => ({ value, name, about: "", efforts, more: false });
const models = [model("opus", "Opus 5.6", ["low", "high", "max"]), model("haiku", "Haiku 5.5", [])];
for (const name of ["opus", "claude-opus-5-6", "opus-5-6", "Opus 5.6"]) assert.equal(modelOf(models, name)?.value, "opus", name);
assert.equal(modelOf(models, ""), undefined);
for (const [raw, name] of [["haiku-4-5-20251001", "Haiku 4.5"], ["claude-opus-5-6", "Opus 5.6"], ["fable-5", "Fable 5"], ["gpt-5-codex", "gpt-5-codex"], ["", ""]]) assert.equal(modelName(raw), name);
const now = { model: "claude-opus-5-6", effort: "high", mode: "default" };
assert.equal(choices("model", now, models, false).value, "opus");
assert.deepEqual(choices("effort", now, models, false).list.map((c) => c.value), ["low", "high", "max"]);
assert.equal(choices("model", { ...now, model: "other" }, models, false).list[0].value, "other");
assert.equal(choices("model", { model: "", effort: "", mode: "" }, models, true).list[0].value, "");
assert.ok(!choices("mode", now, models, false).list.some((c) => c.value === "bypassPermissions"));

// Another AI: only what it names itself, and its own modes.
const luna = [model("gpt-6-luna", "GPT-6 Luna", ["minimal", "high"]), model("gpt-6", "GPT-6", ["high", "ultra"])];
const ask = [{ value: "ask", name: "Ask", about: "" }];
const none = { model: "", effort: "", mode: "" };
assert.deepEqual(choices("effort", { ...none, model: "gpt-6" }, luna, false, []).list.map((c) => c.value), ["", "high", "ultra"]);
assert.deepEqual(choices("effort", none, luna, true, []).list.map((c) => c.value), ["", "minimal", "high", "ultra"]);
assert.deepEqual(choices("mode", { ...none, mode: "x" }, luna, false, ask).list.map((c) => c.value), ["x", "ask"]);
assert.equal(setter("effort", none, [], true, () => {}, []).hidden, true);
assert.equal(setter("mode", none, [], true, () => {}, ask).hidden, false);

assert.equal(render("In C:\\Users\\me\\.claude\\_a_b_.txt now").trim(), "<p>In C:\\Users\\me\\.claude\\_a_b_.txt now</p>");
assert.equal(render("a \\*b\\* **c**").trim(), "<p>a *b* <strong>c</strong></p>");

const codex = wordsOf("Codex");
assert.equal(codex.write, "Write to Codex…");
assert.equal(codex.asksTool("Bash"), "Codex wants to run a command");
assert.equal(codex.asksTool("Odd"), "Codex wants to use Odd");
assert.equal(codex.usualHint, "What you have set in Codex");
assert.equal(codex.removeFile("Claude.png"), "Remove Claude.png");
assert.equal(wordsOf("A$&B").write, "Write to A$&B…");
assert.equal(wordsOf(), wordsOf("Claude"));
assert.ok(!JSON.stringify([codex.modelHelp, codex.doing, codex.actions]).includes("Claude"));
const card = (more, can = true) => question({ text: "", options: ["Yes", "Type something else"], needs: "", waits: "", kind: "tool", title: "Bash", key: "1", ...more }, can, new Set(), { text: "", open: false }, () => {}, () => {}, codex).filter(Boolean);
assert.equal(card({ many: true }).length, card({}).length + 1);
assert.equal(card({}, false).length, card({}).length - 1);
const choicesOf = (more) => card(more).find((el) => el.attrs.class?.startsWith("ses-options"))?.children ?? [];
assert.equal(choicesOf({ own: true }).at(-1).attrs.class, "ses-own");
assert.equal(choicesOf({}).length, 1);
assert.equal(choicesOf({ own: true, options: [] }).length, 1);
{
  const sent = [];
  const typed = (own, more = {}) => question({ text: "", options: ["A", "B"], needs: "", waits: "", kind: "question", key: "1", own: true, ...more }, true, new Set(more.many ? [2] : []), own, (...x) => sent.push(x), () => {}).filter(Boolean).flatMap((el) => [el, ...el.all]);
  const enter = (els) => els.find((el) => el.tag === "textarea").on.keydown[0]({ key: "Enter", preventDefault() {}, stopPropagation() {} });
  enter(typed({ text: "  ", open: true }));
  enter(typed({ text: " /mine ", open: true }));
  enter(typed({ text: "mine", open: true }, { many: true }));
  assert.deepEqual(sent, [[undefined, "/mine"], [undefined, "mine"]]);
  assert.ok(!typed({ text: "kept", open: false }).some((el) => el.tag === "textarea"));
}
const ticked = (more) => withTicked({ options: ["A", "B", "C"], many: true, ...more }, new Set([3, 1]), "mine");
assert.equal(ticked({}), "A, C, mine");
assert.equal(ticked({ key: "1" }), "mine");
assert.equal(ticked({ options: ["A", "B", "C", "Type something"] }), "mine");
const seen = (text) => picturesIn(text, "C:/p");
assert.deepEqual(seen("Done: `out/a b.png` and (C:\\x\\y.JPG)."), ["C:/p/out/a b.png", "C:/x/y.JPG"]);
assert.deepEqual(seen("see C:/x/a.png, C:/x/a.png and /c/x/b.svg."), ["C:/x/a.png", "C:/x/b.svg"]);
assert.deepEqual(seen("`./one.webp`"), ["C:/p/one.webp"]);
assert.deepEqual(seen("![x](https://a.b/c.png) https://a.b/d.png a chart.png in a sentence, C:/x/a.png.bak"), []);
assert.deepEqual(picturesIn("`a.gif` /home/x/b.png", "/home/x"), ["/home/x/a.gif", "/home/x/b.png"]);

assert.deepEqual(lines("diff --git a b\n--- a\n+++ b\n@@ -1 +1 @@\n-old\n+new\n same\n"), [
  { kind: "at", text: "@@ -1 +1 @@" },
  { kind: "del", text: "-old" },
  { kind: "add", text: "+new" },
  { kind: "", text: " same" },
]);

const key = (code, held = {}) => doing({ code, ctrlKey: false, metaKey: false, altKey: false, shiftKey: false, ...held });
assert.equal(key("KeyU", { altKey: true }), "ultracode");
assert.equal(key("ArrowDown", { altKey: true }), "next");
assert.equal(key("KeyO", { ctrlKey: true }), "steps");
assert.equal(key("F1"), "help");
assert.equal(key("KeyU"), undefined);
assert.equal(key("KeyE", { ctrlKey: true, altKey: true }), undefined);

const edge = { key: "side", label: "", min: 180, max: 420, rest: 480, icons: 64 };
assert.deepEqual([30, 121, 123, 150, 300.4, 900].map((w) => fit(edge, w, 1600)), [64, 64, 180, 180, 300, 420]);
assert.equal(fit(edge, 400, 800), 320);
assert.equal(fit(edge, 400, 500), 180);
assert.deepEqual([next(edge, 180, -16, 1600), next(edge, 64, 16, 1600), next(edge, 200, -16, 1600), next(edge, 64, -16, 1600)], [64, 180, 184, 64]);
assert.equal(next({ ...edge, icons: undefined }, 180, -16, 1600), 180);

const asks = [];
globalThis.window.ipc = { postMessage: (m) => asks.push(JSON.parse(m)) };
const tick = () => new Promise((r) => setTimeout(r, 1));
const answer = async (list, code = 0) => {
  const { id } = asks.shift();
  window.lt.done(id, code, code ? "err: no answer" : JSON.stringify({ commands: [], models: [], ...list }));
  await tick();
};
const skill = (name) => ({ ...command(name), from: "you" });
const LIST = { commands: [command("compact"), command("model"), skill("review"), skill("polish")] };
let sent = 0;
let stops = 0;
let offers = 0;
const inputFor = (dir, live = true, more = {}) => {
  const box = composer({ ...more, dir: () => dir, rows: 1, placeholder: "", live, onSend: () => sent++, onError() {}, onEscape: () => stops++, onOffer: () => offers++ });
  const menu = box.el.querySelector(".ses-cmds");
  const type = (text, inputType = "insertText", rest = "") => {
    box.area.focus();
    box.area.value = text + rest;
    box.area.setSelectionRange(text.length, text.length);
    box.area.fire("input", { inputType });
  };
  return {
    ...box,
    menu,
    type,
    key: (name, more = {}) => box.area.fire("keydown", { key: name, ...more }),
    names: () => (menu.hidden ? null : menu.querySelectorAll(".ses-cmd").map((r) => r.children[0].textContent)),
    line: () => (menu.hidden || menu.children[0].hidden ? "" : menu.children[0].textContent),
  };
};

let box = inputFor("/one");
box.type("/");
assert.equal(box.line(), "Loading commands…");
await answer(LIST);
assert.deepEqual(box.names().slice(0, 4), ["/compact", "/model", "/review", "/polish"]);
assert.equal(box.line(), "");
box.type("/zzz");
assert.deepEqual([box.names(), box.line()], [[], "No command with this name."]);
assert.equal(box.key("ArrowDown"), false);
assert.equal(box.key("Enter"), true);
assert.equal(sent, 1);
for (const text of ["look /", "one\n/"]) {
  box.type(text);
  assert.deepEqual(box.names(), ["/model", "/review", "/polish"], text);
  assert.equal(box.line(), "Skills, /model and /effort. Other commands work only at the start.");
}
for (const text of ["look at /usr/bin", "C:/x", "on 24/12", "look /zzz"]) {
  box.type(text);
  assert.equal(box.menu.hidden, true, text);
}
box.type("  /comp");
assert.deepEqual(box.names(), ["/compact"]);

box.type("/");
assert.equal(box.key("Escape"), true);
assert.equal(stops, 0);
box.type("/r");
box.area.click();
box.type("/", "deleteContentBackward");
assert.equal(box.menu.hidden, true);
box.type("/r /");
assert.deepEqual(box.names(), ["/model", "/review", "/polish"]);
box.type("/");
assert.equal(box.names().length > 4, true);

let picked = 0;
box.foot.append(setter("model", now, models, false, () => {}));
box.foot.querySelector('[data-kind="model"] > button').addEventListener("click", () => picked++);
box.type("look /mod", "insertText", " now");
box.key("Enter");
await tick();
assert.deepEqual([box.area.value, picked, sent], ["look now", 1, 1]);

box = inputFor("/two");
box.type("/");
await answer({}, 1);
assert.equal(box.line(), "Commands could not be loaded.Try again");
assert.equal(box.key("Tab", { shiftKey: true }), false);
const again = box.menu.querySelector("button");
again.focus();
assert.equal(box.menu.hidden, false);
again.click();
assert.equal(box.line(), "Loading commands…");
assert.ok(asks[0].argv.includes("--fresh"));
await answer(LIST);
assert.equal(box.line(), "");
assert.equal(box.names()[0], "/compact");

const marked = () => box.menu.querySelectorAll(".ses-cmd").find((r) => r.attrs["aria-selected"] === "true")?.attrs.id;
box.key("ArrowDown");
assert.ok(marked() && marked() === box.area.attrs["aria-activedescendant"]);
box.key("Escape");
assert.equal(box.area.attrs["aria-activedescendant"], undefined);

// The kept commands still count when only asking again failed.
box = inputFor("/four");
box.type("look at /usr/bin");
await answer({ ...LIST, error: "no answer" });
assert.equal(box.menu.hidden, true);
box.type("look /rev");
assert.deepEqual(box.names(), ["/review"]);

// An open list is drawn anew only when the models changed.
offers = 0;
box = inputFor("/five");
await answer({ ...LIST, models, asking: true });
await new Promise((r) => setTimeout(r, 1600));
await answer({ ...LIST, models });
assert.equal(offers, 1);

box = inputFor("/three", false);
box.type("/");
await answer({});
assert.deepEqual([box.names(), box.line()], [[], "No command with this name."]);
box = inputFor("", false);
box.type("/");
assert.equal(box.line(), "Choose a folder first.");

box = inputFor("/one", true, { ai: () => "codex", words: () => codex });
box.type("/");
assert.equal(box.line(), "Loading commands…");
assert.ok(asks[0].argv.includes("--ai=codex"));
const its = (name, put) => ({ ...command(name), from: "ai", put });
await answer({ commands: [its("compact", ""), its("polish", "$polish")], modes: ask });
assert.deepEqual(box.names(), ["/compact", "/polish"]);
box.type("look /");
assert.deepEqual([box.names(), box.line()], [["/polish"], ""]);
box.key("Enter");
assert.equal(box.area.value, "look $polish ");
box = inputFor("/one", true, { ai: () => "kiro", words: () => wordsOf("Kiro") });
box.type("/");
await answer({ modes: [], error: "Kiro is not signed in." });
assert.equal(box.line(), "Kiro is not signed in.Try again");

asks.length = 0;
const reply = async (list) => {
  const { id } = asks.shift();
  window.lt.done(id, 0, JSON.stringify({ default: "claude", asking: false, ...list }));
  await tick();
};
const ai = (id, state, more = {}) => ({ id, name: id, state, asking: false, own: false, set: none, can: { install: true, login: true, update: true }, where: "", ...more });
const place = programs("", "");
await reply({ ais: [ai("claude", "ready"), ai("codex", "signin"), ai("qwen", "missing"), ai("cursor", "missing", { can: {}, where: "cursor.com" })] });
const inRow = (name) => place.el.querySelectorAll(".ses-prog").find((r) => r.children[0].textContent.startsWith(name));
const buttons = (name) => inRow(name).querySelectorAll("button").filter((b) => !b.up.hidden && !b.up.up.hidden && !b.closest(".pick")).map((b) => b.textContent);
assert.deepEqual(buttons("claude"), ["Update"]);
assert.deepEqual(buttons("codex"), ["Sign in", "Update"]);
assert.deepEqual(buttons("qwen"), ["Install"]);
assert.deepEqual(buttons("cursor"), []);
assert.ok(inRow("cursor").textContent.includes("cursor.com"));
place.close();

const timers = new Map();
const real = [globalThis.setTimeout, globalThis.clearTimeout];
let polls = null;
let ticket = 0;
Object.assign(window, { setTimeout: (f) => (timers.set(++ticket, f), ticket), setInterval: (f) => ((polls = f), 0), clearTimeout: (id) => timers.delete(id) });
globalThis.clearTimeout = (id) => timers.delete(id);
globalThis.clearInterval = () => {};
globalThis.document.createElementNS = globalThis.document.createElement;
globalThis.document.hidden = false;
const settle = () => new Promise((r) => real[0](r, 1));
const board = async (data) => {
  const { id } = asks.shift();
  window.lt.done(id, 0, JSON.stringify({ rows: [], ...data }));
  await settle();
};
asks.length = 0;
const page = new Node();
const opened = start(page);
await board({ more: true, partial: true });
const leave = await opened;
// The setup card asks on its own; a daemon that does not know the word leaves it hidden.
assert.equal(asks.length, 1);
window.lt.done(asks.shift().id, 1, "");
await settle();
const says = () => page.querySelector("h1").textContent;
assert.equal(says(), "Looking for sessions…");
for (let i = 0; i < 5; i++) {
  polls();
  polls();
  assert.equal(asks.length, 1);
  await board({ more: true, warn: "no answer" });
  assert.equal(timers.size, 1);
}
assert.equal(says(), "The sessions cannot be read right now.");
polls();
await board({});
assert.deepEqual([says(), timers.size], ["Nothing runs right now.", 0]);
polls();
await board({ more: true });
leave();
assert.equal(timers.size, 0);
[globalThis.setTimeout, globalThis.clearTimeout] = real;

assert.equal(did(["Edit", "Bash"]), "Changed a file, ran a command");
assert.equal(did(["Bash", "Write"], [], [false, true]), "Ran a command, changing a file");
assert.equal(did(["Bash", "Bash", "Read"], [], [false, true, true]), "Ran a command, running a command, read a file");
assert.equal(did(["Write", "Bash", "Edit"], [true, true, false]), "One change was not made, ran a command, changed a file");
assert.equal(did(["Bash", "note"], [true, false], [], [true, false]), "One step was not run, you said no, saved a note for later");
{
  const many = [["default", "Default (recommended)", "Opus 5.6 · For most"], ["opus", "Opus 5.6", "For most"], ["o55", "Opus 5.5", "For most"]].map(([value, name, about]) => ({ value, name, about, efforts: [], more: false }));
  const empty = { model: "", effort: "", mode: "" };
  assert.deepEqual(choices("model", empty, many, true).list.map((c) => c.label), ["Opus 5.6 (as usual)", "Opus 5.5"]);
  assert.match(choices("model", empty, many, true).list[1].hint, /^Older/);
  assert.deepEqual(choices("model", { ...empty, model: "opus" }, many, false).list.map((c) => c.label), ["Opus 5.6", "Opus 5.5"]);
  assert.equal(choices("effort", empty, many, false, undefined, undefined, { effort: "high" }).list[0].label, "High (as usual)");
  assert.equal(choices("effort", empty, many, false).list[0].label, "Effort: as usual");
}


// The microphone: what is said stands in the input, sending stays with the user.
{
  asks.length = 0;
  sent = 0;
  const box = inputFor("");
  const button = box.el.querySelector(".ses-mic");
  const line = box.el.querySelector(".ses-hear");
  const verbs = () => asks.map((a) => a.argv.slice(1, 3).join(" "));
  const say = async (reply) => {
    const { id, argv } = asks.shift();
    window.lt.done(id, 0, typeof reply === "string" ? reply : JSON.stringify(reply));
    await tick();
    return argv.slice(1).join(" ");
  };
  const wait = (ms) => new Promise((r) => setTimeout(r, ms));
  Object.assign(window, { setTimeout, clearTimeout });
  box.area.focus();
  box.area.value = "see here";
  box.area.setSelectionRange(3, 3);
  button.click();
  assert.equal(await say({ id: 7 }), "hear start");
  assert.equal(await say({ rev: 2, state: "hear", note: "", text: "the button" }), "hear next 7 0");
  assert.equal(box.area.value, "see the button here");
  assert.equal(button.dataset.state, "hear");
  assert.equal(box.key("Enter"), true);
  assert.deepEqual([sent, verbs()], [0, ["hear next", "hear stop"]]);
  await say({ rev: 3, state: "tidy", note: "", text: "the button" });
  await say("ok");
  await say({ rev: 4, state: "done", note: "", text: "The button." });
  assert.deepEqual([box.area.value, sent, line.hidden, verbs()], ["see The button. here", 0, true, ["hear drop"]]);
  asks.length = 0;

  // Enter once more while the last words are written sends them once they are there.
  box.set({ text: "", files: [] });
  button.click();
  await say({ id: 8 });
  box.key("Enter");
  box.key("Enter");
  assert.equal(sent, 0);
  await say({ rev: 9, state: "done", note: "game", text: "Go on." });
  assert.deepEqual([box.area.value, sent, line.textContent.includes("quick version")], ["Go on.", 1, true]);
  asks.length = 0;

  // Typing takes over at once, Escape brings back what was there.
  box.set({ text: "", files: [] });
  button.click();
  await say({ id: 9 });
  await say({ rev: 1, state: "hear", note: "", text: "one two" });
  box.type("one three");
  assert.deepEqual([box.area.value, line.hidden, verbs()], ["one three", true, ["hear next", "hear drop"]]);
  asks.length = 0;
  button.click();
  await say({ id: 10 });
  await say({ rev: 1, state: "hear", note: "", text: "four" });
  assert.equal(box.area.value, "one three four");
  box.key("Escape");
  assert.deepEqual([box.area.value, line.hidden], ["one three", true]);
  asks.length = 0;

  // Space: a tap is a space, held it is the microphone until it is let go.
  box.set({ text: "", files: [] });
  box.area.setSelectionRange(0, 0);
  assert.equal(box.key(" "), true);
  box.area.fire("keyup", { key: " " });
  assert.deepEqual([box.area.value, asks.length], [" ", 0]);
  assert.equal(box.key(" "), false);
  box.set({ text: "", files: [] });
  box.area.setSelectionRange(0, 0);
  box.key(" ");
  await wait(300);
  assert.deepEqual([verbs(), box.key(" ", { repeat: true })], [["hear start"], true]);
  await say({ id: 11 });
  box.area.fire("keyup", { key: " " });
  assert.deepEqual(verbs(), ["hear next", "hear stop"]);
  box.close();
  asks.length = 0;

  // Without its speech model the microphone offers the download itself, no terminal needed.
  const bare = inputFor("");
  const [mic, told] = [bare.el.querySelector(".ses-mic"), bare.el.querySelector(".ses-hear")];
  const ready = (more) => ({ words: false, live: false, mb: 242, busy: false, percent: 0, error: "", ...more });
  mic.click();
  const start = asks.shift();
  window.lt.done(start.id, 1, "err: speech is not set up on this PC yet");
  await tick();
  assert.equal(await say(ready()), "hear ready");
  assert.match(told.textContent, /242 MB/);
  told.querySelectorAll("button")[0].click();
  assert.equal(await say(ready({ busy: true, percent: 40 })), "hear get");
  assert.match(told.textContent, /40%/);
  mic.click();
  assert.deepEqual(verbs(), [], "no talk while it loads");
  told.isConnected = true;
  await wait(750);
  assert.equal(await say(ready({ words: true, live: true })), "hear ready");
  assert.match(told.textContent, /Ready/);
  bare.close();
}
{
  const run = (...items) => {
    const count = clock();
    return items.map(([k, s, more]) => count({ k, at: new Date(s * 1000).toISOString(), ...more })).filter((x) => x !== undefined);
  };
  const end = { end: true };
  assert.deepEqual(run(["you", 0], ["tool", 2], ["you", 5], ["ai", 9, end]), [9]);
  assert.deepEqual(run(["you", 0], ["note", 1], ["you", 100], ["ai", 107, end]), [7]);
  assert.deepEqual(run(["you", 0], ["ai", 6, end], ["ai", 9, end], ["note", 20], ["ai", 30, end]), [6, 9, 10]);
  assert.deepEqual(run(["you", 0], ["ai", 3], ["note", 4, { text: "Stopped" }], ["you", 50], ["ai", 58, end]), [8]);
  assert.deepEqual(run(["ai", 3, end]), []);
}
{
  const now = 1_000_000;
  const row = (status, ago, more) => current({ status, since: now - ago, waits: "", agent: false, ...more }, now);
  const HOUR = 3600;
  assert.deepEqual([row("running", 90 * HOUR), row("waiting", 90 * HOUR), row("done", 90 * HOUR, { waits: "ask" })], [true, true, true]);
  assert.deepEqual([row("done", 23 * HOUR), row("done", 25 * HOUR), row("error", 25 * HOUR)], [true, false, false]);
  assert.deepEqual([row("done", HOUR / 2, { agent: true }), row("done", 2 * HOUR, { agent: true }), row("running", 2 * HOUR, { agent: true })], [true, false, true]);
}
{
  const kept = new Map();
  const before = globalThis.localStorage;
  globalThis.localStorage = { getItem: (k) => kept.get(k) ?? null, setItem: (k, v) => kept.set(k, v), removeItem: (k) => kept.delete(k) };
  assert.deepEqual([stepsOn("commands"), stepsOn("thoughts")], [false, false]);
  setSteps("thoughts", true);
  assert.deepEqual([stepsOn("commands"), stepsOn("thoughts")], [false, true]);
  setSteps("commands", true);
  setSteps("thoughts", false);
  assert.deepEqual([stepsOn("commands"), stepsOn("thoughts")], [true, false]);
  globalThis.localStorage = before;
}
{
  const before = globalThis.localStorage;
  const kept = (globalThis.localStorage = Object.create({
    getItem(k) {
      return Object.hasOwn(this, k) ? this[k] : null;
    },
    setItem(k, v) {
      this[k] = v;
    },
    removeItem(k) {
      delete this[k];
    },
  }));
  const none = { text: "", files: [] };
  drafts.set("a", { text: "half a", files: ["C:/x.png"] });
  assert.deepEqual([drafts.get("a"), drafts.get("b")], [{ text: "half a", files: ["C:/x.png"] }, none]);
  const at = kept["wisply.draft.a"];
  await new Promise((done) => setTimeout(done, 5));
  drafts.set("a", drafts.get("a"));
  assert.equal(kept["wisply.draft.a"], at, "the same text is not written again, or two windows would answer each other for ever");
  drafts.setOwn("a", "q1", "mango");
  assert.deepEqual([drafts.own("a", "q1"), drafts.own("a", "q2")], ["mango", ""]);
  drafts.move("a", "c");
  drafts.move("a", "c");
  assert.deepEqual([drafts.get("a"), drafts.get("c").text, drafts.own("a", "q1")], [none, "half a", ""]);
  drafts.set("c", none);
  assert.deepEqual(Object.keys(kept), []);
  const [one, two] = [{ id: "b1", sid: "talk" }, { id: "b2", sid: "" }];
  assert.deepEqual([pins.has(one), pins.args()], [false, []]);
  pins.flip(one);
  pins.flip(two);
  assert.deepEqual([pins.at(one), pins.at(two), pins.has({ id: "b3", sid: "" }), pins.args()], [0, 1, false, ["--pinned=b1,talk,b2"]]);
  assert.ok(pins.has({ id: "talk", sid: "talk" }), "it goes on in a window of its own");
  pins.move("b2", "b9");
  pins.flip({ id: "talk", sid: "talk" });
  assert.deepEqual([pins.has(one), pins.at({ id: "b9", sid: "new" })], [false, 0]);
  kept["wisply.pinned"] = "broken";
  assert.equal(pins.has(one), false);
  delete kept["wisply.pinned"];
  kept["wisply.draft.x"] = "broken";
  assert.deepEqual(drafts.get("x"), none);
  drafts.set("new", { text: "x", files: [] });
  kept.other = "1";
  drafts.tidy(Date.now() + 29 * 86_400_000);
  assert.deepEqual(Object.keys(kept), ["wisply.draft.new", "other"]);
  drafts.tidy(Date.now() + 31 * 86_400_000);
  assert.deepEqual(Object.keys(kept), ["other"]);
  globalThis.localStorage = before;
}
{
  const ai = (id, account, state = "ready", of = "claude") => ({ id, of, account, name: id, state });
  const plan = (id, used) => ({ ai: id, name: id, at: 5, asking: false, parts: [{ key: "day", name: "", used, reset: 1_800_000_000 }, { key: "week", name: "", used: 7, reset: 1_800_500_000 }] });
  const list = accountChoices([ai("claude", ""), ai("work", "Work"), ai("home", "Home", "signin"), ai("gone", "Gone", "missing"), ai("codex", "", "ready", "codex")], [plan("claude", 40), { ...plan("work", 0), at: null, parts: [] }], "claude");
  assert.deepEqual(list.map((c) => c.value), ["claude", "work", "home", "more"], "only accounts of Claude that are there");
  assert.match(list[0].hint, /^5 hours 40% until .+ · Week 7% until .+/);
  assert.equal(list[1].hint, "No number yet");
  assert.notEqual(list[2].hint, list[1].hint, "it says that nobody is signed in");
  assert.equal(usedOf({ ...plan("x", 1), parts: [] }), "Nothing used", "every window is over");
  assert.deepEqual([accountOf({}), accountOf({ account_id: "" }), accountOf({ account_id: "work" })], ["claude", "claude", "work"]);
}
{
  const says = (note, text) => ended({ note, text });
  assert.equal(says("", "Hallo"), "");
  assert.match(says("", ""), /Nothing heard/);
  assert.match(says("down", ""), /did not start/);
  assert.match(says("game", ""), /game is in front/);
  assert.match(says("down", "Hallo"), /quick version/);
}
console.log("session ok");
