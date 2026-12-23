// Firefox: dialogs and console lines of the tabs Wisply works in. page-early.js stands in every frame there before the
// page's own scripts. A dialog asks for an address that does not exist and waits for it: the request is held here until
// Wisply has an answer, so the page stands still as with a real dialog.
import { fire } from "./gecko-bus.js";

const URLS = ["https://wisply.invalid/*"];
const FILE = "/page-early.js";
const ALL = { allFrames: true, matchAboutBlank: true, runAt: "document_start" };
// How long one half of a question (the page's message, the held request) waits for the other.
const PAIR_MS = 2000;
// A dialog nobody answers goes to the user when its tab is in front of them.
const FRONT_MS = 20000;
const SAME_PAGE_MS = 3000;
const watched = new Map();
const asked = new Map();
const waiting = new Map();
const queues = new Map();
let script = null;

const answerUrl = (query) => ({ redirectUrl: chrome.runtime.getURL("answer.txt?" + query) });
const own = () => answerUrl("own=1");
const said = (ok, text) => answerUrl("ok=" + (ok ? 1 : 0) + "&t=" + encodeURIComponent(text));
const queueOf = (tabId) => queues.get(tabId) || [];

function told(key) {
  const dialog = asked.get(key);
  if (dialog) {
    asked.delete(key);
    return dialog;
  }
  return new Promise((done) => {
    waiting.set(key, done);
    setTimeout(() => waiting.delete(key) && done(null), PAIR_MS);
  });
}

async function hold(d) {
  if (d.tabId !== -1) return { cancel: true };   // the page itself asks: it learns nothing
  const dialog = await told(new URL(d.url).search.slice(1));
  if (!dialog) return { cancel: true };
  if (!watched.has(dialog.tabId)) return own();
  return new Promise((answer) => {
    Object.assign(dialog, { answer, requestId: d.requestId });
    const q = queueOf(dialog.tabId);
    queues.set(dialog.tabId, q);
    if (q.push(dialog) === 1) show(dialog);
  });
}

function show(dialog) {
  dialog.timer = setTimeout(() => front(dialog), FRONT_MS);
  fire(dialog.tabId, "Page.javascriptDialogOpening", { type: dialog.type, message: dialog.message, defaultPrompt: dialog.preset, url: dialog.url });
}

async function front(dialog) {
  const tab = await chrome.tabs.get(dialog.tabId).catch(() => null);
  const win = tab && tab.active ? await chrome.windows.get(tab.windowId).catch(() => null) : null;
  if (!queueOf(dialog.tabId).includes(dialog)) return;
  if (win && win.focused) {
    dialog.front = true;
    dialog.answer(own());
  } else dialog.timer = setTimeout(() => front(dialog), FRONT_MS);
}

function over(dialog, answer) {
  const q = queueOf(dialog.tabId);
  const at = q.indexOf(dialog);
  if (at < 0) return;
  q.splice(at, 1);
  clearTimeout(dialog.timer);
  dialog.answer(answer);
  if (!q.length) queues.delete(dialog.tabId);
  if (at) return;
  fire(dialog.tabId, "Page.javascriptDialogClosed", {});
  if (q.length) setTimeout(() => q[0] && !q[0].timer && show(q[0]), 0);
}

export function answerDialog(tabId, params) {
  const dialog = queueOf(tabId)[0];
  if (!dialog) {
    fire(tabId, "Page.javascriptDialogClosed", {});
    throw new Error("no dialog open");
  }
  if (dialog.front) throw new Error("the user has this dialog in front of them now, so they answer it");
  over(dialog, said(params.accept, String(params.promptText === undefined ? dialog.preset || "" : params.promptText)));
  return {};
}

export async function watch(tabId) {
  if (watched.has(tabId)) return;
  watched.set(tabId, { console: false });
  if (!script) script = chrome.contentScripts.register(Object.assign({ matches: ["<all_urls>"], js: [{ file: FILE }] }, ALL)).catch(() => null);
  await Promise.all([script, chrome.tabs.executeScript(tabId, Object.assign({ file: FILE }, ALL)).catch(() => {})]);
}

export function unwatch(tabId) {
  if (!watched.delete(tabId)) return;
  for (const dialog of [...queueOf(tabId)]) over(dialog, own());
  chrome.tabs.sendMessage(tabId, { lt: "early", off: true }).catch(() => {});
  if (watched.size || !script) return;
  const was = script;
  script = null;
  was.then((r) => r && r.unregister());
}

// What the pages kept so far comes now, the rest by message.
export async function speak(tabId) {
  const w = watched.get(tabId);
  if (w) w.console = true;
  const code = "globalThis.__ltEarly ? __ltEarly.speak() : []";
  const kept = await chrome.tabs.executeScript(tabId, Object.assign({ code }, ALL)).catch(() => []);
  for (const line of kept.flat()) if (line) fire(tabId, line.method, line.params);
  return {};
}

function heard(m, sender) {
  if (!m || m.lt !== "early" || !sender.tab) return;
  const tabId = sender.tab.id;
  if (m.hello) return Promise.resolve({ on: watched.has(tabId), console: !!(watched.get(tabId) || {}).console });
  for (const line of m.lines || []) fire(tabId, line.method, line.params);
  if (m.closed) {
    const dialog = queueOf(tabId).find((x) => x.key === m.closed);
    if (dialog) over(dialog, own());
  }
  if (!m.dialog) return;
  const top = sender.frameId ? sender.tab.url : sender.url;
  const dialog = { key: m.dialog, tabId, type: m.type, message: m.message, preset: m.preset, url: sender.url, top, at: Date.now() };
  const done = waiting.get(m.dialog);
  if (done) {
    waiting.delete(m.dialog);
    done(dialog);
    return;
  }
  asked.set(m.dialog, dialog);
  setTimeout(() => asked.delete(m.dialog), PAIR_MS);
}

export function start() {
  chrome.webRequest.onBeforeRequest.addListener(hold, { urls: URLS }, ["blocking"]);
  chrome.webRequest.onErrorOccurred.addListener((d) => {
    for (const q of [...queues.values()]) {
      const dialog = q.find((x) => x.requestId === d.requestId);
      if (dialog && !dialog.front) over(dialog, { cancel: true });
    }
  }, { urls: URLS });
  // The page of a held dialog is gone.
  chrome.webNavigation.onCommitted.addListener((d) => {
    if (d.frameId) return;
    for (const dialog of [...queueOf(d.tabId)]) {
      if (dialog.top !== d.url || Date.now() - dialog.at > SAME_PAGE_MS) over(dialog, { cancel: true });
    }
  });
  chrome.runtime.onMessage.addListener(heard);
}
