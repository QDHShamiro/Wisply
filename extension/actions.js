import * as C from "./cdp.js";
import * as T from "./tabs.js";
import * as I from "./input.js";
import { cfg, page, trunc, blockedHost, risky, FRAME_REF, tabOf, guard, LOAD_MS, LOADING_WAIT_MS, PAGE_FILES } from "./pagecall.js";

function header(tabId, res) {
  let h = "[t" + T.sid(tabId) + "] " + trunc(res.title || "(no title)", 70) + " - " + T.short(res.url || "", 80);
  if (res.scroll !== undefined) h += " (scroll " + res.scroll + "%)";
  if (res.loading) h += " (still loading)";
  return h;
}

const heads = new Map();

function sameHead(tabId, res, lines) {
  const bare = lines.map((l) => (/^e\d+ /.test(l) ? l.replace(/^e\d+ /, "").replace(/ ->\S*$/, "").replace(/ \*$/, "") : null));
  let origin = "";
  try {
    origin = new URL(res.url).origin;
  } catch (e) {}
  const prev = heads.get(tabId);
  heads.set(tabId, { origin, bare: bare.slice(0, 60), url: res.url });
  if (!prev || prev.origin !== origin || prev.url === res.url) return lines;
  let n = 0;
  while (n < lines.length && bare[n] !== null && bare[n] === prev.bare[n]) n++;
  if (n < 6) return lines;
  const first = lines[0].split(" ")[0], last = lines[n - 1].split(" ")[0];
  return [first + "-" + last + " same header as the last page (" + n + " items, wisply snap --all)"].concat(lines.slice(n));
}

function formatSnap(tabId, res, limit, whole) {
  if (res.error) throw new Error(res.error);
  if (res.unchanged) return header(tabId, res) + "\nunchanged since last snap (refs still valid)";
  const out = [header(tabId, res)];
  for (const n of res.notes || []) out.push(n);
  if (res.said) out.push("text: " + res.said);
  if (res.delta) {
    const d = res.delta;
    // "tokens -> wisply", not "tokens: wisply": the daemon's secret scrub reads "tokens: x" as a secret.
    const all = " (all " + d.total + " lines" + (d.chars ? ", ~" + Math.round(d.chars / 4).toLocaleString("en-US") + " tokens" : "") + " -> wisply snap --full)";
    out.push(res.lines.length || d.gone ? "changed since your last snap: +" + res.lines.length + (d.gone ? ", -" + d.gone + " gone" : "") + all : "no change since your last snap" + all);
    out.push(...res.lines);
    return out.join("\n");
  }
  let lines = res.lines || [];
  if (!whole && res.removed === undefined) lines = sameHead(tabId, res, lines);
  let cut = 0;
  if (limit) {
    let n = 0;
    for (let chars = 0; n < lines.length && n < limit && chars + lines[n].length <= cfg.navChars; n++) chars += lines[n].length + 1;
    n = Math.max(n, Math.min(lines.length, 1));
    cut = lines.length - n;
    lines = lines.slice(0, n);
  }
  out.push(...lines);
  if (!lines.length && !res.searched) {
    if (res.removed !== undefined) out.push("(nothing new)");
    else if (res.peek) out.push("(no controls in view)" + (res.said ? "" : " text: " + res.peek));
    else if (res.peek === "") out.push("(nothing drawn yet: some pages only draw in a visible window -> try: wisply shot)");
    else out.push("(no interactive elements in view)");
  }
  if (res.removed) out.push("-" + res.removed + " gone");
  if (cut) out.push("... +" + cut + " more (wisply snap)");
  const more = [];
  if (res.below) more.push(res.below + " below");
  if (res.above) more.push(res.above + " above");
  if (more.length) out.push("more: " + more.join(", ") + " (scroll or snap --all)");
  return out.join("\n");
}

function dialogText(d) {
  return "dialog open: " + d.type + ' "' + trunc(d.message, 80) + '" -> wisply dialog accept|dismiss';
}

async function dispatch(tabId, promise) {
  const t0 = Date.now();
  let done = false;
  promise.then(() => (done = true), () => (done = true));
  while (!done) {
    const d = C.dialog(tabId);
    if (d) return dialogText(d);
    if (Date.now() - t0 > 15000) throw new Error("the page did not react within 15s");
    await T.sleep(20);
  }
  const d = C.dialog(tabId);   // first: in Firefox the page call itself fails with the open dialog
  if (d) return dialogText(d);
  await promise;
  return null;
}

async function point(tabId, x, y) {
  if (!cfg.pointer) return;
  await page(tabId, "act.pointer", [x, y], 0, 2000).catch(() => {});
}

function leavesPage(r, before) {
  if (!r.href || r.blank || /^javascript:/i.test(r.href)) return false;
  return r.href.split("#")[0] !== String(before || "").split("#")[0];
}

async function titleChange(tabId, title, ms) {
  const t0 = Date.now();
  while (Date.now() - t0 < ms) {
    const t = await chrome.tabs.get(tabId).catch(() => null);
    if (!t || t.title !== title) return;
    await T.sleep(50);
  }
}

// New lines an action shows before "+N more": enough for a dialog or menu that opened, so no snap is needed after it.
const ACT_LINES = 10;
// How long an action waits while the page says it is still at work ("Saving ..."). Same in wisply-browser cmds.rs.
const BUSY_MS = 5000;
const HINT_MS = 2000;

async function after(tabId, nav, beforeUrl, extra, mark, startBudget, beforeTitle, target) {
  const quiet = page(tabId, "act.settle", [100, 1500], 0, 8000).catch(() => null);
  const st = await nav.wait(startBudget || 100, LOAD_MS);
  if (mark) mark("nav");
  const navigated = st.started || st.dcl;
  if (navigated || st.spa) {
    if (!navigated) await quiet;
    if (st.spa && !navigated && beforeTitle !== undefined) await titleChange(tabId, beforeTitle, 3000);
    await page(tabId, "act.settle", [250, 3000], 0, 8000).catch(() => {});
  } else {
    await quiet;
  }
  if (mark) mark("settle");
  let tab = null;
  try {
    tab = await chrome.tabs.get(tabId);
  } catch (e) {
    return "ok" + (extra || "") + " (tab closed)";
  }
  const busy = await page(tabId, "act.calm", [BUSY_MS], 0, BUSY_MS + 3000).catch(() => null);
  if (busy && busy.note) extra = (extra || "") + busy.note;
  if (navigated || (tab.url && tab.url !== beforeUrl)) {
    const res = await page(tabId, "snap", [{ force: true, say: "start" }]).catch(() => null);
    const tail = res ? "\n" + formatSnap(tabId, res, cfg.navLines) : "";
    return "ok" + (extra || "") + " -> " + T.short(tab.url, 80) + (st.error ? " (" + st.error + ")" : "") + tail;
  }
  let d = await page(tabId, "diff", []).catch(() => null);
  if (d && !d.added.length && !d.removed && !d.text && target) {
    const now = await page(tabId, "act.lineOf", [target.ref]).catch(() => null);
    if (now && now !== target.line) return "ok" + (extra || "") + " -> " + now;
    await page(tabId, "act.settle", [150, 2000, 500], 0, 8000).catch(() => {});
    d = await page(tabId, "diff", []).catch(() => null);
  }
  return "ok" + (extra || "") + diffText(d);
}

export function diffText(d) {
  if (!d) return "";
  const words = d.text ? "\nnew text: " + d.text : "";
  if (!d.added.length && !d.removed) return words;
  if (!d.added.length) return " (-" + d.removed + " gone)" + words;
  const shown = [];
  let chars = 0;
  for (const line of d.added) {
    if (shown.length >= ACT_LINES || (shown.length && chars + line.length > cfg.navChars)) break;
    shown.push(line);
    chars += line.length + 1;
  }
  let s = " (+" + d.added.length + " new" + (d.removed ? ", -" + d.removed + " gone" : "") + ")\n" + shown.join("\n");
  if (d.added.length > shown.length) s += "\n... +" + (d.added.length - shown.length) + " more (wisply snap --diff)";
  return s + words;
}

// "nothing matches" with the closest controls, so the next call can use a ref instead of guessing the text again.
export function missText(text, near) {
  const parts = String(text).split(" ");
  const word = parts.find((w) => w.length >= 3 && /\p{L}/u.test(w)) || parts[0] || text;
  if (!near || !near.length) return 'nothing matches "' + text + '" -> try: wisply snap -f "' + word + '"';
  return 'nothing matches "' + text + '", closest: ' + near.map((n) => n.line).join(" | ") + ' -> try: the ref of the right one, or wisply snap -f "' + word + '"';
}

// What the page adds to an error. It only helps, so a page that does not answer adds nothing.
export async function hint(tabId, fn, args) {
  return String((await page(tabId, fn, args, 0, HINT_MS).catch(() => "")) || "");
}

export function coveredText(ref, by, over) {
  const head = ref + " is covered by " + by + " -> try: wisply dismiss, press Escape, ";
  return head + (over ? "click --force, or a control on top:\n" + over : "or click --force");
}

export function listText(ref, options) {
  return "ok, nothing clicked: " + ref + " is a list (" + options + ") -> wisply select " + ref + ' "<option>"';
}

export function emptyText(first) {
  return 'the argument is empty, probably an unset variable -> try: a ref (e12) or "text"' + (first ? ", in view now:\n" + first : "");
}

async function resolveRef(tabId, a) {
  if (a.ref) return { ref: a.ref };
  if (a.focused) {
    const f = await page(tabId, "act.focusedRef", []);
    if (f.frame) throw new Error("the focused field is inside a frame -> try: wisply snap, then wisply type f1.e3 \"text\"");
    if (!f.ref) throw new Error("nothing on the page has the focus -> try: wisply click <field>, then wisply type focused \"text\"");
    return f;
  }
  if (typeof a.text !== "string") throw new Error("need a ref (e12) or \"text\"");
  if (!a.text.trim()) throw new Error(emptyText(await hint(tabId, "act.first", [])));
  const f = await page(tabId, "act.find", [a.text, { role: a.role, first: a.first }]);
  if (f.none) throw new Error(missText(a.text, f.near));
  if (f.ambiguous) throw new Error('"' + a.text + '" matches several:\n' + f.ambiguous.join("\n") + "\n-> use a ref");
  return f;
}

export async function click(a, tab) {
  const t0 = Date.now();
  const marks = [];
  const mark = (n) => marks.push(n + " " + (Date.now() - t0));
  const tabId = await tabOf(tab);
  await guard(tabId, "click");
  mark("guard");
  const f = await resolveRef(tabId, a);
  mark("find");
  if (f.option) return select({ ref: f.ref, option: f.option }, tab);
  const r = await page(tabId, "rect", [f.ref]);
  mark("rect");
  if (r.gone) throw new Error(f.ref + " is gone (page changed) -> try: wisply snap");
  if (r.list && !a.force) return listText(f.ref, r.list);
  if (r.covered && !a.force) throw new Error(coveredText(f.ref, r.covered, await hint(tabId, "act.over", [f.ref])));
  if (!a.yes && risky(r.name)) throw new Error('confirm: "' + trunc(r.name, 50) + '" looks irreversible -> rerun with --yes');
  const bt = await chrome.tabs.get(tabId);
  const before = bt.url;
  const over = FRAME_REF.test(f.ref) && !a.force ? await page(tabId, "act.frameHit", [r.x, r.y], 0).catch(() => null) : null;
  if (over && over.covered) {
    const nav = T.watchNav(tabId);
    const done = await page(tabId, "act.domClick", [f.ref]);
    if (done && done.gone) {
      nav.stop();
      throw new Error(f.ref + " is gone (page changed) -> try: wisply snap");
    }
    return after(tabId, nav, before, (a.text ? " " + f.ref : "") + " (clicked inside the frame: " + over.covered + " lies over it)", null, 100, bt.title, { ref: f.ref, line: r.line });
  }
  await point(tabId, r.x, r.y);
  mark("point");
  const framed = FRAME_REF.test(f.ref) && !a.force && !a.button && !a.count;
  if (framed) await page(tabId, "act.armClick", [f.ref]).catch(() => {});
  const nav = T.watchNav(tabId);
  const dlg = await dispatch(tabId, I.click(tabId, r.x, r.y, { button: a.button, count: a.count }));
  mark("click");
  if (dlg) {
    nav.stop();
    return "ok" + (a.text ? " " + f.ref : "") + ", then " + dlg;
  }
  let missed = "";
  if (framed) {
    let seen = null;
    for (let i = 0; i < 3 && !(seen && seen.seen); i++) {
      if (i) await new Promise((res) => setTimeout(res, 60));
      seen = await page(tabId, "act.clickSeen", [f.ref]).catch(() => null);
    }
    if (seen && !seen.seen) {
      const done = await page(tabId, "act.domClick", [f.ref]).catch(() => null);
      if (done && done.ok) missed = " (the click did not reach the frame, so it was made inside it)";
    }
  }
  const res = await after(tabId, nav, before, (a.text ? " " + f.ref : "") + missed, a.trace ? mark : null, leavesPage(r, before) ? 3000 : 100, bt.title, { ref: f.ref, line: r.line });
  return a.trace ? res + "\ntrace: " + marks.join(", ") + " | input: " + I.timings.join(", ") : res;
}

export async function type(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "type");
  const f = await resolveRef(tabId, a);
  const r = await page(tabId, "rect", [f.ref]);
  if (r.gone) throw new Error(f.ref + " is gone -> try: wisply snap");
  await point(tabId, r.x, r.y);
  const fo = await page(tabId, "act.focusFor", [f.ref, !!a.append]);
  if (fo.list) throw new Error(f.ref + " is a list, not a text field -> try: wisply select " + f.ref + ' "<option>"');
  if (fo.box) throw new Error(f.ref + " is a " + fo.box + ", not a text field -> try: wisply check " + f.ref);
  if (!fo.focused) await I.click(tabId, r.x, r.y);
  const text = String(a.value || "");
  const inside = await I.insertText(tabId, text, f.ref);
  const v = await page(tabId, "act.valueOf", [f.ref]).catch(() => ({ value: text }));
  if (typeof v.value === "string" && text && !v.value.includes(text)) await page(tabId, "act.setValue", [f.ref, a.append ? v.value + text : text]);
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  let lost = inside ? " (the keys did not reach the page, so they were sent inside it)" : "";
  if (a.enter) {
    await page(tabId, "act.armKey", [f.ref]).catch(() => {});
    await I.press(tabId, "Enter", f.ref);
    let seen = null;
    for (let i = 0; i < 3 && !(seen && seen.seen !== false); i++) {
      if (i) await new Promise((res) => setTimeout(res, 60));
      seen = await page(tabId, "act.keySeen", [f.ref]).catch(() => null);
    }
    if (seen && seen.seen === false) {
      const done = await page(tabId, "act.domEnter", [f.ref]).catch(() => null);
      if (done && done.ok) lost = " (the Enter did not reach the page, so it was sent inside it)";
    }
  }
  const shown = a.secret ? text.length + " secret chars" : text.length + " chars";
  return after(tabId, nav, before, " (typed " + shown + ")" + lost);
}

function truthy(v) {
  return /^(1|true|on|yes|x|checked|an|ja)$/i.test(String(v).trim());
}

export async function fill(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "fill");
  const pairs = a.pairs || [];
  const found = await page(tabId, "act.fields", [pairs.map((p) => p.label)]);
  const done = [];
  let lastRef = null;
  for (let i = 0; i < found.length; i++) {
    const fld = found[i];
    const value = pairs[i].value;
    if (fld.none) throw new Error('no field for "' + fld.label + '" (filled: ' + (done.join(", ") || "none") + ") -> try: wisply snap -f " + fld.label.split(" ")[0]);
    const r = await page(tabId, "rect", [fld.ref]);
    if (fld.role === "checkbox" || fld.role === "radio" || fld.role === "switch") {
      const st = await page(tabId, "act.checked", [fld.ref]);
      if (st.on !== truthy(value) || fld.role === "radio") await I.click(tabId, r.x, r.y);
    } else if (fld.tag === "SELECT") {
      const s = await page(tabId, "act.selectOpt", [fld.ref, value]);
      if (s.missing) throw new Error('"' + value + '" not in ' + fld.label + ": " + s.missing.join(" | "));
    } else {
      await point(tabId, r.x, r.y);
      const fo = await page(tabId, "act.focusFor", [fld.ref, false]);
      if (!fo.focused) await I.click(tabId, r.x, r.y);
      await I.insertText(tabId, String(value), fld.ref);
      const v = await page(tabId, "act.valueOf", [fld.ref]).catch(() => ({ value }));
      if (typeof v.value === "string" && value && !v.value.includes(String(value))) await page(tabId, "act.setValue", [fld.ref, String(value)]);
    }
    done.push(fld.ref + " " + fld.label);
    lastRef = fld.ref;
  }
  let extra = " (filled " + done.join(", ") + ")";
  if (!a.submit || !lastRef) return "ok" + extra;
  const sub = await page(tabId, "act.submitOf", [lastRef]);
  if (sub.ref && !a.yes && risky(sub.name)) throw new Error('filled, but submit "' + trunc(sub.name, 50) + '" looks irreversible -> rerun with --yes, or: wisply click ' + sub.ref + " --yes");
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  let dlg = null;
  if (sub.ref) {
    const r = await page(tabId, "rect", [sub.ref]);
    await point(tabId, r.x, r.y);
    dlg = await dispatch(tabId, I.click(tabId, r.x, r.y));
    extra += ", submitted via " + sub.ref;
  } else {
    dlg = await dispatch(tabId, I.press(tabId, "Enter", lastRef));
    extra += ", submitted with Enter";
  }
  if (dlg) {
    nav.stop();
    return "ok" + extra + ", then " + dlg;
  }
  return after(tabId, nav, before, extra);
}

export async function press(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "press");
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  for (const k of a.keys) {
    const dlg = await dispatch(tabId, I.press(tabId, k));
    if (dlg) {
      nav.stop();
      return "ok, then " + dlg;
    }
  }
  return after(tabId, nav, before);
}

export async function select(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "select");
  const f = await resolveRef(tabId, a);
  const s = await page(tabId, "act.selectOpt", [f.ref, a.option]);
  if (s.gone) throw new Error(f.ref + " is gone -> try: wisply snap");
  if (s.notSelect) throw new Error(f.ref + " is not a <select> -> click it, then click the option text");
  if (s.missing) throw new Error('"' + a.option + '" not found, options: ' + s.missing.join(" | "));
  const before = (await chrome.tabs.get(tabId)).url;
  return after(tabId, T.watchNav(tabId), before, ' (selected "' + s.chosen + '")');
}

export async function check(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "check");
  const f = await resolveRef(tabId, a);
  const st = await page(tabId, "act.checked", [f.ref]);
  if (st.gone) throw new Error(f.ref + " is gone -> try: wisply snap");
  const want = a.on !== false;
  if (st.on === want) return "ok (already " + (want ? "on" : "off") + ")";
  const r = await page(tabId, "rect", [f.ref]);
  await point(tabId, r.x, r.y);
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  await I.click(tabId, r.x, r.y);
  return after(tabId, nav, before, " (" + (want ? "on" : "off") + ")");
}

export async function hover(a, tab) {
  const tabId = await tabOf(tab);
  const f = await resolveRef(tabId, a);
  const r = await page(tabId, "rect", [f.ref]);
  if (r.gone) throw new Error(f.ref + " is gone -> try: wisply snap");
  await point(tabId, r.x, r.y);
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  await I.move(tabId, r.x, r.y);
  return after(tabId, nav, before);
}

export async function drag(a, tab) {
  const tabId = await tabOf(tab);
  await guard(tabId, "drag");
  const r1 = await page(tabId, "rect", [a.from]);
  const r2 = await page(tabId, "rect", [a.to, { noScroll: true }]);
  if (r1.gone || r2.gone) throw new Error("a ref is gone -> try: wisply snap");
  await point(tabId, r1.x, r1.y);
  const before = (await chrome.tabs.get(tabId)).url;
  const nav = T.watchNav(tabId);
  const aim = async () => {
    const v = await page(tabId, "act.viewSize", []);
    if (r2.x >= 0 && r2.y >= 0 && r2.x < v.w && r2.y < v.h) return r2;
    const r = await page(tabId, "rect", [a.to]);
    if (r.gone) throw new Error("a ref is gone -> try: wisply snap");
    return r;
  };
  await I.drag(tabId, r1, aim);
  return after(tabId, nav, before);
}

export async function scroll(a, tab) {
  const tabId = await tabOf(tab);
  const info = await page(tabId, "act.scrollInfo", []);
  let x = Math.round(info.vw / 2), y = Math.round(info.vh / 2);
  if (a.ref) {
    const r = await page(tabId, "rect", [a.ref, { noScroll: true }]);
    if (r.gone) throw new Error(a.ref + " is gone -> try: wisply snap");
    x = r.x;
    y = r.y;
  }
  const dir = a.dir || "down";
  const end = dir === "up" || dir === "top" ? "top" : "end";
  const move = async (dy, to) => {
    const s = await page(tabId, "act.scrollBy", [x, y, dy, to]);
    if (s.moved || s.scrollable) return s;
    await I.wheel(tabId, x, y, to === "top" ? -info.h : to === "bottom" ? info.h : dy);
    return null;
  };
  let last = null;
  if (dir === "top" || dir === "bottom") {
    last = await move(0, dir);
  } else if (a.until) {
    const max = a.max || 12;
    for (let i = 0; i < max; i++) {
      if (cfg.abort) throw new Error("stopped by hotkey");
      const v = await page(tabId, "act.visibleText", [a.until]);
      if (v.ok) return 'found "' + trunc(a.until, 40) + '" after ' + i + " scrolls";
      last = await move((dir === "up" ? -1 : 1) * Math.round(info.vh * 0.8));
      if (last && !last.moved) throw new Error('"' + a.until + '" not found (reached the ' + end + " after " + i + " scrolls)");
      await page(tabId, "act.settle", [150, 1200]).catch(() => {});
    }
    throw new Error('"' + a.until + '" not found after ' + max + " scrolls");
  } else {
    const px = a.delta ? Number(a.delta) : Math.round(info.vh * 0.8);
    last = await move(dir === "up" ? -px : px);
  }
  await page(tabId, "act.settle", [150, 1500]).catch(() => {});
  if (last) return "ok (scroll " + last.pct + "%" + (last.moved ? "" : ", already at the " + end) + ")";
  const now = await page(tabId, "act.scrollInfo", []);
  const pct = Math.round((now.y / Math.max(1, now.h - now.vh)) * 100);
  return "ok (scroll " + Math.max(0, Math.min(100, pct)) + "%)";
}

export { cfg, page, formatSnap, header, guard, tabOf, blockedHost, trunc, LOAD_MS, LOADING_WAIT_MS, PAGE_FILES };
