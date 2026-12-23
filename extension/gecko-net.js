// Firefox: the calls of a watched tab and the JSON they bring back, kept so `wisply net` can show it.
import { fire } from "./gecko-bus.js";

const KEPT = 30;
const ONE_MAX = 2000000;
const ALL_MAX = 8000000;
const tabs = new Map();

// The answer runs through here piece by piece and on to the page. Its type is often known only after the first pieces.
function read(call, id) {
  const f = chrome.webRequest.filterResponseData(id);
  call.chunks = [];
  const wanted = () => call.size <= ONE_MAX && (call.mime === undefined || /json/i.test(call.mime));
  const drop = () => {
    call.chunks = null;
  };
  f.ondata = (e) => {
    f.write(e.data);
    call.size += e.data.byteLength;
    if (wanted()) return void call.chunks.push(e.data);
    drop();
    f.disconnect();
  };
  f.onstop = () => f.close();
  f.onerror = drop;
}

function trim(calls) {
  let all = 0;
  for (const call of calls.values()) all += call.size;
  for (const [id, call] of calls) {
    if (calls.size <= KEPT && all <= ALL_MAX) return;
    all -= call.size;
    calls.delete(id);
  }
}

export function listenTo(tabId) {
  if (tabs.has(tabId)) return;
  const calls = new Map();
  const stops = [];
  const at = { urls: ["<all_urls>"], tabId };
  // A function of its own for every tab: the same one twice is ignored.
  const add = (event, fn, filter, extra) => {
    const quiet = (d) => void fn(d);
    chrome.webRequest[event].addListener(quiet, filter || at, ...(extra ? [extra] : []));
    stops.push(() => chrome.webRequest[event].removeListener(quiet));
  };
  add("onBeforeRequest", (d) => fire(tabId, "Network.requestWillBeSent", { requestId: d.requestId, type: d.type === "xmlhttprequest" ? "XHR" : d.type, request: { method: d.method, url: d.url } }));
  add("onBeforeRequest", (d) => {
    if (d.method !== "GET") return;
    const call = { size: 0 };
    calls.set(d.requestId, call);
    read(call, d.requestId);
  }, Object.assign({ types: ["xmlhttprequest"] }, at), ["blocking"]);
  add("onResponseStarted", (d) => {
    const head = (d.responseHeaders || []).find((x) => /^content-type$/i.test(x.name));
    const mime = (head && head.value) || "";
    const call = calls.get(d.requestId);
    if (call) call.mime = mime;
    fire(tabId, "Network.responseReceived", { requestId: d.requestId, response: { url: d.url, status: d.statusCode, mimeType: mime } });
  }, null, ["responseHeaders"]);
  add("onCompleted", (d) => {
    const call = calls.get(d.requestId);
    if (call && (!call.chunks || !/json/i.test(call.mime || ""))) calls.delete(d.requestId);
    trim(calls);
    fire(tabId, "Network.loadingFinished", { requestId: d.requestId, encodedDataLength: Math.max(d.responseSize || 0, call ? call.size : 0) });
  });
  add("onErrorOccurred", (d) => {
    calls.delete(d.requestId);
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
  if (!call || !call.chunks) throw new Error("no answer kept for this call");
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
