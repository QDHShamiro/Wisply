// Firefox: the JSON calls of a watched tab and what they bring back, kept so `wisply net` can show it.
import { fire } from "./gecko-bus.js";

const KEPT = 30;
const ONE_MAX = 2000000;
const ALL_MAX = 8000000;
const tabs = new Map();

function trim(calls) {
  let all = 0;
  for (const call of calls.values()) all += call.size;
  for (const [id, call] of calls) {
    if (calls.size <= KEPT && all <= ALL_MAX) return;
    all -= call.size;
    calls.delete(id);
  }
}

// The answer runs through here on its way to the page, always to its end: letting go of it in the middle
// (`disconnect`) can lose data of the page in Firefox before 157 (bug 2065230).
function read(calls, id, mime, over) {
  const call = { mime, size: 0, chunks: [] };
  const f = chrome.webRequest.filterResponseData(id);
  calls.set(id, call);
  f.ondata = (e) => {
    f.write(e.data);
    call.size += e.data.byteLength;
    if (call.size <= ONE_MAX) return void call.chunks.push(e.data);
    call.chunks = [];
    calls.delete(id);
  };
  f.onstop = () => {
    f.close();
    trim(calls);
    over(call.size);
  };
  f.onerror = () => calls.delete(id);
}

export function listenTo(tabId) {
  if (tabs.has(tabId)) return;
  const calls = new Map();
  const filtered = new Set();
  const stops = [];
  const at = { urls: ["<all_urls>"], types: ["xmlhttprequest"], tabId };
  // A function of its own for every tab: the same one twice is ignored.
  const add = (event, fn, ...extra) => {
    const quiet = (d) => void fn(d);
    chrome.webRequest[event].addListener(quiet, at, ...extra);
    stops.push(() => chrome.webRequest[event].removeListener(quiet));
  };
  add("onBeforeRequest", (d) => fire(tabId, "Network.requestWillBeSent", { requestId: d.requestId, type: "XHR", request: { method: d.method, url: d.url } }));
  // Firefox waits for this one, so the filter is in place before the first piece, and only JSON gets one.
  add("onHeadersReceived", (d) => {
    if (d.statusCode >= 300 && d.statusCode < 400) return;   // the answer itself is still to come
    const head = (d.responseHeaders || []).find((x) => /^content-type$/i.test(x.name));
    const mime = (head && head.value) || "";
    fire(tabId, "Network.responseReceived", { requestId: d.requestId, response: { url: d.url, status: d.statusCode, mimeType: mime } });
    if (d.method !== "GET" || d.statusCode >= 300 || !/json/i.test(mime)) return;
    filtered.add(d.requestId);
    read(calls, d.requestId, mime, (size) => fire(tabId, "Network.loadingFinished", { requestId: d.requestId, encodedDataLength: size }));
  }, ["blocking", "responseHeaders"]);
  // A filtered answer tells of its end itself, with its size.
  add("onCompleted", (d) => {
    if (!filtered.delete(d.requestId)) fire(tabId, "Network.loadingFinished", { requestId: d.requestId, encodedDataLength: 0 });
  });
  add("onErrorOccurred", (d) => {
    calls.delete(d.requestId);
    filtered.delete(d.requestId);
    fire(tabId, "Network.loadingFailed", { requestId: d.requestId, errorText: d.error });
  });
  tabs.set(tabId, { calls, stop: () => stops.forEach((f) => f()) });
}

export function unlisten(tabId) {
  const t = tabs.get(tabId);
  if (!t) return;
  t.stop();
  tabs.delete(tabId);
}

export function body(tabId, requestId) {
  const t = tabs.get(tabId);
  const call = t && t.calls.get(requestId);
  if (!call) throw new Error("no answer kept for this call");
  const all = new Uint8Array(call.size);
  let at = 0;
  for (const part of call.chunks) {
    all.set(new Uint8Array(part), at);
    at += part.byteLength;
  }
  const charset = /charset=["']?([\w-]+)/i.exec(call.mime || "");
  let decoder;
  try {
    decoder = new TextDecoder(charset ? charset[1] : "utf-8");
  } catch (e) {
    decoder = new TextDecoder();
  }
  return { body: decoder.decode(all), base64Encoded: false };
}
