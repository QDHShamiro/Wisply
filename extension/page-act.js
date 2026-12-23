(() => {
  const L = globalThis.__lt;
  if (!L || L.act) return;
  const { S, get, ref, nameOf, clean, trunc, q, describe } = L;
  const { visible, text, table, viewSize, frameBox, settle, calm, scrollInfo, scrollBy, visibleText, peek } = L.read;
  const REJECT = /(reject|decline|deny|refuse|necessary only|only necessary|essential only|ablehnen|nur notwendige|nur erforderliche|verweigern)/i;
  const ACCEPT = /(accept all|accept|agree|allow all|got it|okay|^ok$|akzeptieren|zustimmen|einverstanden|alle erlauben|verstanden)/i;
  // The whole name must say it closes: "Cancel subscription" or "Close account" is no way out of a layer.
  const LAYER = "(?:dialog|modal|window|popup|banner|message|notification|menu|panel|overlay|tour|ad|fenster|meldung|menü)";
  const CLOSING = new RegExp("^(?:(?:close|dismiss|hide|skip|cancel)(?: (?:this |the )?" + LAYER + ")?|(?:" + LAYER + " )?(?:schließen|schliessen|ausblenden|überspringen)|abbrechen|not now|no,? thanks|(?:maybe )?later|got it|nicht jetzt|nein,? danke|später|verstanden|[x×✕✖])$", "i");
  const CLOSER = /([cC]lose|[dD]ismiss)(?![a-z])/;
  const LITERAL = /\b(querySelector|getElementById)\(\s*(["'`])((?:(?!\2)[^\\\n])+)\2\s*\)/g;
  // Such a script looks outside this document, so a miss in it says nothing.
  const ELSEWHERE = /shadowRoot|contentDocument|contentWindow|DOMParser/;
  const MOST = 5;
  const IMPLICIT = /^(text|search|url|tel|email|password|date|month|week|time|datetime-local|number)$/;
  const FIELD = 'input:not([type="hidden"]):not([type="button"]):not([type="submit"]):not([type="reset"]):not([type="image"]),textarea,select,[contenteditable=""],[contenteditable="true"],[role="textbox"],[role="combobox"],[role="searchbox"],[role="checkbox"],[role="radio"],[role="switch"]';

  function score(name, ql) {
    const n = name.toLowerCase();
    if (!n) return 0;
    if (n === ql) return 100;
    if (n.startsWith(ql)) return 60;
    if (new RegExp("(^|\\W)" + ql.replace(/[.*+?^${}()|[\]\\]/g, "\\$&") + "(\\W|$)").test(n)) return 45;
    if (n.includes(ql)) return 20;
    return 0;
  }

  function rank(cands, ql, opts) {
    const list = [];
    for (const c of cands) {
      let s = score(c.name, ql);
      if (!s && c.el.value && typeof c.el.value === "string") s = score(clean(c.el.value), ql) / 2;
      if (!s) continue;
      if (c.inView) s += 10;
      if (c.role === "button" || c.role === "link") s += 3;
      if (opts && opts.role && c.role !== opts.role) continue;
      list.push({ c, s });
    }
    return list.sort((a, b) => b.s - a.s);
  }

  function pick(list, opts) {
    const top = list[0].s;
    const same = list.filter((x) => x.s === top && x.c.name.toLowerCase() === list[0].c.name.toLowerCase());
    if (same.length > 1 && !(opts && opts.first)) {
      return { ambiguous: same.slice(0, 4).map((x) => L.line(x.c.el, x.c.role, x.c.name)) };
    }
    const b = list[0].c;
    return { ref: ref(b.el), name: b.name, role: b.role };
  }

  function byHint(h) {
    const v = CSS.escape(h);
    const sel = ["data-e2e", "data-testid", "data-test", "data-qa", "data-cy", "name"].map((a) => "[" + a + '="' + v + '"]').concat("#" + v).join(",");
    let list = [];
    try {
      list = [...document.querySelectorAll(sel)].filter(visible);
    } catch (e) {}
    const el = list.find((x) => x.getBoundingClientRect().top < innerHeight && x.getBoundingClientRect().bottom > 0) || list[0];
    return el ? { ref: ref(el), name: clean(nameOf(el)), role: L.roleOf(el) } : { none: true };
  }

  function words(s) {
    return String(s || "").toLowerCase().normalize("NFKD").replace(/[\u0300-\u036f]/g, "").split(/[^a-z0-9]+/).filter((w) => w.length > 1);
  }

  // Same stem ("absend", "absenden") or one word inside the other, as in compounds ("absenden" holds "senden").
  function alike(a, b) {
    return a.startsWith(b.slice(0, 4)) || b.startsWith(a.slice(0, 4)) || a.includes(b) || b.includes(a);
  }

  // The controls that share the most words with a text that matched nothing, so the caller can pick a ref
  // instead of guessing the text again.
  function near(query, most) {
    const want = words(query);
    if (!want.length) return [];
    const list = [];
    for (const c of L.candidates(null, "")) {
      const el = c.el;
      const have = words([c.name, el.getAttribute("placeholder"), el.getAttribute("aria-placeholder"), el.getAttribute("data-placeholder"), el.getAttribute("title")].join(" "));
      if (!have.length) continue;
      let s = 0;
      for (const w of want) {
        if (have.includes(w)) s += 2;
        else if (w.length >= 4 && have.some((h) => h.length >= 4 && alike(h, w))) s += 1;
      }
      if (!s) continue;
      list.push({ c, s: s + (c.inView ? 0.5 : 0) - Math.abs(have.length - want.length) * 0.05 });
    }
    return list
      .sort((a, b) => b.s - a.s)
      .slice(0, most || 3)
      .map((x) => ({ ref: ref(x.c.el), role: x.c.role, name: x.c.name, line: L.line(x.c.el, x.c.role, x.c.name) }));
  }

  function find(query, opts) {
    const res = findOnly(query, opts);
    if (res.none && !(opts && opts.bare)) res.near = near(query, opts && opts.near);
    return res;
  }

  // The list with an option that says exactly this. A click on the option itself never lands, it is drawn outside the page.
  function optionHit(ql, opts) {
    if (opts && opts.role) return null;
    const hits = [];
    for (const el of document.querySelectorAll("select")) {
      if (el.disabled || !visible(el)) continue;
      const o = [...el.options].find((o) => !o.disabled && clean(o.text).toLowerCase() === ql);
      if (o) hits.push({ el, option: clean(o.text) });
    }
    if (!hits.length) return null;
    if (hits.length > 1) return { ambiguous: hits.slice(0, 4).map((h) => L.line(h.el, L.roleOf(h.el), nameOf(h.el))) };
    return { ref: ref(hits[0].el), name: nameOf(hits[0].el), role: L.roleOf(hits[0].el), option: hits[0].option };
  }

  function findOnly(query, opts) {
    if (/^#[\w:.-]+$/.test(query.trim())) return byHint(query.trim().slice(1));
    const ql = clean(query).toLowerCase();
    if (!ql) return { none: true };
    const needle = ql.replace(/\s+/g, "");
    const quick = rank(L.candidates(null, needle, true), ql, opts);
    if (quick.length && quick[0].s >= 110) return pick(quick, opts);
    const list = rank(L.candidates(null, needle), ql, opts);
    // A weak hit may only be the list itself (its text holds every option) or the box around it.
    const weak = !list.length || list[0].s < 60 || (list[0].s < 100 && list[0].c.el.tagName === "SELECT");
    const option = weak ? optionHit(ql, opts) : null;
    if (option) return option;
    if (list.length) return pick(list, opts);
    const tw = document.createTreeWalker(document.body || document.documentElement, NodeFilter.SHOW_TEXT);
    let t;
    while ((t = tw.nextNode())) {
      if (!t.data || !t.data.toLowerCase().includes(ql)) continue;
      const host = t.parentElement;
      if (!host || !visible(host)) continue;
      const target = host.closest(L.CONTROL) || host;
      return { ref: ref(target), name: trunc(clean(target.innerText || t.data), 60), role: "text" };
    }
    return { none: true };
  }

  function focusFor(r, append) {
    const el = get(r);
    if (!el) return { gone: true };
    el.focus({ preventScroll: false });
    const t = el.tagName;
    if (!append) {
      if ((t === "INPUT" || t === "TEXTAREA") && typeof el.select === "function") {
        try {
          el.select();
        } catch (e) {}
      } else if (el.isContentEditable) {
        const range = document.createRange();
        range.selectNodeContents(el);
        const sel = getSelection();
        sel.removeAllRanges();
        sel.addRange(range);
      }
    }
    return { ok: true, focused: document.activeElement === el || el.contains(document.activeElement), list: t === "SELECT", box: boxOf(el) };
  }

  function boxOf(el) {
    return el.tagName === "INPUT" && (el.type === "checkbox" || el.type === "radio") ? el.type : "";
  }

  function holdsText(el) {
    return !!el && (el.isContentEditable || el.tagName === "INPUT" || el.tagName === "TEXTAREA");
  }

  function fieldOf(el) {
    if (holdsText(el)) return el;
    const active = document.activeElement;
    return holdsText(active) && el.contains(active) ? active : null;
  }

  function valueOf(r) {
    const el = get(r);
    if (!el) return { gone: true };
    const field = fieldOf(el);
    if (!field) return { value: null };
    const v = field.isContentEditable ? field.innerText : field.value;
    return { value: typeof v === "string" ? v : "" };
  }

  function setValue(r, text) {
    const el = get(r);
    if (!el) return { gone: true };
    const field = fieldOf(el);
    if (!field) return { none: true };
    if (field.isContentEditable) {
      field.innerText = text;
    } else {
      const win = (field.ownerDocument && field.ownerDocument.defaultView) || window;
      const proto = field.tagName === "TEXTAREA" ? win.HTMLTextAreaElement.prototype : win.HTMLInputElement.prototype;
      try {
        Object.getOwnPropertyDescriptor(proto, "value").set.call(field, text);
      } catch (e) {
        field.value = text;
      }
    }
    field.dispatchEvent(new Event("input", { bubbles: true }));
    field.dispatchEvent(new Event("change", { bubbles: true }));
    return { ok: true };
  }

  function selectOpt(r, option) {
    const el = get(r);
    if (!el) return { gone: true };
    if (el.tagName !== "SELECT") return { notSelect: true };
    const ol = clean(option).toLowerCase();
    const opts = [...el.options];
    const hit = opts.find((o) => clean(o.text).toLowerCase() === ol) || opts.find((o) => o.value.toLowerCase() === ol) || opts.find((o) => clean(o.text).toLowerCase().includes(ol));
    if (!hit) return { missing: opts.slice(0, 12).map((o) => clean(o.text)) };
    el.value = hit.value;
    el.dispatchEvent(new Event("input", { bubbles: true }));
    el.dispatchEvent(new Event("change", { bubbles: true }));
    return { chosen: clean(hit.text) };
  }

  function checked(r) {
    const el = get(r);
    if (!el) return { gone: true };
    const a = el.getAttribute("aria-checked");
    return { on: el.checked === true || a === "true" };
  }

  function fields(labels) {
    L.read.hear();
    const pool = [...document.querySelectorAll(FIELD)].filter(visible);
    const used = new Set();
    return labels.map((label) => {
      const ll = clean(label).toLowerCase();
      let best = null, bs = 0;
      for (const el of pool) {
        if (used.has(el)) continue;
        let s = score(nameOf(el), ll);
        const attrs = [el.getAttribute("name"), el.id, el.getAttribute("autocomplete")].filter(Boolean).map((x) => x.toLowerCase());
        if (attrs.includes(ll)) s = Math.max(s, 80);
        if (s > bs) {
          bs = s;
          best = el;
        }
      }
      if (!best) return { label, none: true };
      used.add(best);
      const role = L.roleOf(best);
      return { label, ref: ref(best), role, tag: best.tagName, type: (best.type || "").toLowerCase() };
    });
  }

  function submitOf(r) {
    const el = get(r);
    if (!el) return { gone: true };
    const form = el.form || el.closest("form");
    if (!form) return { none: true };
    const btn = form.querySelector('button[type="submit"],input[type="submit"],button:not([type])');
    if (!btn || !visible(btn)) return { form: true, none: true };
    return { ref: ref(btn), name: nameOf(btn) };
  }

  function test(spec) {
    if (spec.ref) {
      const el = get(spec.ref);
      return !!el && visible(el);
    }
    if (spec.css) {
      const el = document.querySelector(spec.css);
      return !!el && visible(el);
    }
    if (spec.text) {
      // "a|b" means either one, the same as -f.
      const terms = spec.text.toLowerCase().split("|").map((s) => s.trim()).filter(Boolean);
      const has = (s) => terms.some((t) => s.toLowerCase().includes(t));
      if (has(document.body ? document.body.innerText : "")) return true;
      for (const el of document.querySelectorAll("[aria-label],[title],img[alt],input[value],input[placeholder]")) {
        const n = el.getAttribute("aria-label") || el.getAttribute("title") || el.getAttribute("alt") || el.value || el.getAttribute("placeholder") || "";
        if (has(n) && visible(el)) return true;
      }
    }
    return false;
  }

  function waitFor(spec, timeout) {
    return new Promise((resolve) => {
      const t0 = Date.now();
      const tick = () => {
        const hit = test(spec);
        if (spec.gone ? !hit : hit) return resolve({ ok: true, ms: Date.now() - t0 });
        if (Date.now() - t0 >= timeout) return resolve({ ok: false, ms: Date.now() - t0 });
        setTimeout(tick, 100);
      };
      tick();
    });
  }

  function marks(on) {
    const old = document.querySelector("lt-pointer[data-marks]");
    if (old) old.remove();
    if (!on) return { n: 0 };
    const host = document.createElement("lt-pointer");
    host.setAttribute("data-marks", "");
    host.style.cssText = "all:initial;position:fixed;left:0;top:0;width:0;height:0;z-index:2147483647;pointer-events:none";
    const sh = host.attachShadow({ mode: "closed" });
    let n = 0;
    for (const r of S.last) {
      const el = get(r);
      if (!el) continue;
      const b = el.getBoundingClientRect();
      const off = L.frameOffset(el.ownerDocument);
      const x = b.left + off.x, y = b.top + off.y;
      if (b.width < 2 || b.height < 2 || y + b.height <= 0 || x + b.width <= 0 || y >= innerHeight || x >= innerWidth) continue;
      const tag = document.createElement("span");
      tag.textContent = r.replace(/^e/, "");
      tag.style.cssText = "position:fixed;left:" + Math.max(0, Math.round(x) - 2) + "px;top:" + Math.max(0, Math.round(y) - 2) + "px;font:bold 11px/13px Arial,sans-serif;color:#fff;background:#ff8a00;border:1px solid #fff;border-radius:3px;padding:0 3px;box-shadow:0 1px 2px rgba(0,0,0,.6)";
      sh.appendChild(tag);
      n++;
    }
    document.documentElement.appendChild(host);
    return { n };
  }

  function pointer(x, y) {
    let host = document.querySelector("lt-pointer:not([data-marks])");
    if (!host) {
      host = document.createElement("lt-pointer");
      const sh = host.attachShadow({ mode: "closed" });
      const ns = "http://www.w3.org/2000/svg";
      const svg = document.createElementNS(ns, "svg");
      svg.setAttribute("width", "22");
      svg.setAttribute("height", "28");
      svg.setAttribute("viewBox", "0 0 22 28");
      const path = document.createElementNS(ns, "path");
      path.setAttribute("d", "M1 1 L1 22 L7 16 L11 26 L15 24 L11 15 L19 15 Z");
      path.setAttribute("fill", "#ff8a00");
      path.setAttribute("stroke", "#ffffff");
      path.setAttribute("stroke-width", "1.5");
      svg.appendChild(path);
      svg.style.cssText = "display:block;filter:drop-shadow(0 1px 2px rgba(0,0,0,.55))";
      sh.appendChild(svg);
      host.style.cssText = "all:initial;position:fixed;left:0;top:0;z-index:2147483647;pointer-events:none;transition:transform .16s ease-out,opacity .35s;opacity:0";
      document.documentElement.appendChild(host);
    }
    host.style.transform = "translate(" + (x - 1) + "px," + (y - 1) + "px)";
    host.style.opacity = "1";
    clearTimeout(host.__t);
    host.__t = setTimeout(() => {
      host.style.opacity = "0";
    }, 1500);
    return { ok: true };
  }

  function buttonsIn(root) {
    return [...root.querySelectorAll('button,a,[role="button"],input[type="button"],input[type="submit"]')];
  }

  function dismiss() {
    const sel = '#onetrust-banner-sdk,#didomi-host,#usercentrics-root,#CybotCookiebotDialog,.cc-window,[id*="cookie" i],[class*="cookie" i],[id*="consent" i],[class*="consent" i],[id*="gdpr" i],[class*="gdpr" i],[aria-label*="cookie" i],[aria-label*="consent" i]';
    const banners = [...document.querySelectorAll(sel)].filter((b) => visible(b) || (b.shadowRoot && b.shadowRoot.childElementCount));
    for (const re of [REJECT, ACCEPT]) {
      for (const b of banners) {
        const pool = buttonsIn(b).concat(b.shadowRoot ? buttonsIn(b.shadowRoot) : []);
        for (const btn of pool) {
          const n = nameOf(btn);
          if (re.test(n) && visible(btn)) {
            btn.click();
            return { clicked: trunc(n, 40), kind: re === REJECT ? "rejected" : "accepted" };
          }
        }
      }
    }
    return { none: true };
  }

  function fileInput(el) {
    const isFile = (x) => x && x.matches && x.matches("input[type=file]");
    if (isFile(el)) return el;
    const label = el.control !== undefined ? el : el.closest("label");
    if (label && isFile(label.control)) return label.control;
    const doc = el.ownerDocument || document;
    const own = el.htmlFor || el.getAttribute("for");
    if (own && isFile(doc.getElementById(own))) return doc.getElementById(own);
    for (let p = el, i = 0; p && i < 4 && p !== doc.body; p = p.parentElement, i++) {
      const inp = p.querySelector("input[type=file]");
      if (inp) return inp;
    }
    const all = doc.querySelectorAll("input[type=file]");
    return all.length === 1 ? all[0] : null;
  }

  function mark(r, id, file) {
    if (!r && file) {
      const all = document.querySelectorAll("input[type=file]");
      if (all.length > 1) return { many: all.length };
      if (!all.length) return { nofile: true };
      all[0].setAttribute("data-lt-mark", id);
      return { ok: true, tag: "INPUT", type: "file" };
    }
    let found;
    if (/^(?:f\d+\.)?e\d+$/.test(r)) found = get(r);
    else {
      try {
        found = document.querySelector(r);
      } catch (e) {
        return { gone: true, css: true };
      }
    }
    if (!found) return { gone: true, css: !/^(?:f\d+\.)?e\d+$/.test(r) };
    const el = file ? fileInput(found) : found;
    if (!el) return { nofile: true };
    el.setAttribute("data-lt-mark", id);
    return { ok: true, tag: el.tagName, type: (el.type || "").toLowerCase() };
  }

  function unmark() {
    for (const el of document.querySelectorAll("[data-lt-mark]")) el.removeAttribute("data-lt-mark");
    return { ok: true };
  }

  function searchField() {
    const SEARCH = /search|such|find|finde|recherche|buscar|cerca|zoek/i;
    let best = null, top = 0;
    for (const el of document.querySelectorAll('input:not([type]),input[type="search"],input[type="text"],[role="searchbox"],[role="combobox"],textarea')) {
      if (!visible(el) || el.disabled || el.readOnly) continue;
      const hay = [el.name, el.id, el.getAttribute("placeholder"), el.getAttribute("aria-label"), el.getAttribute("title"), nameOf(el)].join(" ");
      let s = 0;
      if (el.type === "search" || el.getAttribute("role") === "searchbox") s += 5;
      if (/^(q|query|search|s|k|keyword|search_query)$/i.test(el.name || "")) s += 3;
      if (SEARCH.test(hay)) s += 4;
      if (el.closest('form[role="search"],[role="search"]')) s += 3;
      if (s > top) {
        best = el;
        top = s;
      }
    }
    if (best) return { ref: ref(best) };
    for (const el of document.querySelectorAll('button,[role="button"],a[href]')) {
      if (visible(el) && SEARCH.test(nameOf(el) || "")) return { button: ref(el) };
    }
    return { none: true };
  }

  function lineOf(r) {
    const el = get(r);
    return el ? L.line(el, L.roleOf(el), nameOf(el)) : null;
  }

  function info(r) {
    const el = get(r);
    if (!el) return { gone: true };
    return { name: clean(nameOf(el)), role: L.roleOf(el), tag: el.tagName, desc: describe(el), hint: L.hintOf(el) };
  }

  function closes(c) {
    if (c.name) return CLOSING.test(c.name);
    return ["id", "class", "data-testid", "data-action"].some((a) => CLOSER.test(c.el.getAttribute(a) || ""));
  }

  function brief(list) {
    return list.slice(0, MOST).map((c) => trunc(L.line(c.el, c.role, c.name), 60) + (!c.name && closes(c) ? " (close)" : "")).join("\n");
  }

  const up = (n) => n.parentElement || n.getRootNode().host || null;

  // The outermost dialog or positioned box around what was hit, as long as it does not hold the control itself.
  function layerOf(el, hit) {
    const mine = new Set();
    for (let n = el; n; n = up(n)) mine.add(n);
    if (mine.has(hit)) return null;
    const own = hit.closest(L.CONTROL);
    let layer = own && !mine.has(own) ? own : hit;
    for (let n = hit; n && !mine.has(n); n = up(n)) {
      if (n.matches('dialog,[role="dialog"],[role="alertdialog"],[aria-modal="true"]') || /^(fixed|sticky|absolute)$/.test(getComputedStyle(n).position)) layer = n;
    }
    return layer;
  }

  function controlsOf(layer) {
    const self = layer.matches(L.CONTROL) ? [{ el: layer, role: L.roleOf(layer), name: nameOf(layer), inView: true }] : [];
    const inner = [layer, layer.shadowRoot].filter(Boolean).flatMap((root) => L.candidates(root, ""));
    return self.concat(inner).filter((c) => c.name || L.hintOf(c.el) || closes(c));
  }

  // What can be pressed in the layer that covers a control, the ways to close it first.
  function over(r) {
    const el = get(r);
    const hit = el && L.covered(el, el.getBoundingClientRect());
    if (!hit) return "";
    const layer = layerOf(el, hit);
    let list = layer ? controlsOf(layer) : [];
    // A backdrop often lies beside its dialog and holds nothing itself.
    const modal = list.length ? null : L.modalOf();
    if (modal && !modal.contains(el)) list = controlsOf(modal);
    const weight = (c) => (closes(c) ? 2 : 0) + (c.inView ? 1 : 0);
    return brief(list.sort((a, b) => weight(b) - weight(a)));
  }

  function first() {
    return brief(L.candidates(null, "", true).filter((c) => c.name && !L.covered(c.el, c.el.getBoundingClientRect())));
  }

  // The selectors a failed script used that match nothing, the usual cause of a null in a TypeError.
  function lost(said, code) {
    if (!/TypeError.*\b(null|undefined)\b/.test(said) || ELSEWHERE.test(code)) return "";
    const used = [...code.matchAll(LITERAL)].filter((m) => !m[3].includes("${")).map((m) => (m[1] === "getElementById" ? "#" + CSS.escape(m[3]) : m[3]));
    const gone = [...new Set(used)].slice(0, MOST).filter((sel) => {
      try {
        return !document.querySelector(sel);
      } catch (e) {
        return false;
      }
    });
    return gone.length ? "finds nothing now: " + gone.map((sel) => trunc(sel, 50)).join(" | ") : "";
  }

  function frameHit(x, y) {
    const el = document.elementFromPoint(x, y);
    if (!el) return { covered: "the edge of the window" };
    return { covered: el.tagName === "IFRAME" || el.tagName === "FRAME" ? null : describe(el) };
  }

  function domClick(r) {
    const el = get(r);
    if (!el) return { gone: true };
    el.click();
    return { ok: true };
  }

  function armClick() {
    S.clickedAt = 0;
    document.addEventListener("click", () => {
      S.clickedAt = Date.now();
    }, { capture: true, once: true });
    return { ok: true };
  }

  function clickSeen() {
    return { seen: !!S.clickedAt };
  }

  function armKey() {
    S.keyAt = 0;
    window.addEventListener("keydown", () => {
      S.keyAt = Date.now();
    }, { capture: true, once: true });
    return { ok: true };
  }

  function keySeen() {
    return { seen: S.keyAt === undefined ? null : !!S.keyAt };
  }

  function domEnter(r) {
    const el = get(r);
    if (!el) return { gone: true };
    const form = el.tagName === "INPUT" ? el.form : null;
    if (!form) {
      for (const type of ["keydown", "keypress", "keyup"]) {
        el.dispatchEvent(new KeyboardEvent(type, { key: "Enter", code: "Enter", keyCode: 13, which: 13, bubbles: true, cancelable: true }));
      }
      return { ok: true };
    }
    const els = [...form.elements];
    const btn = els.find((x) => x.type === "submit" && !x.disabled);
    if (btn) btn.click();
    else if (els.filter((x) => x.tagName === "INPUT" && IMPLICIT.test(x.type)).length <= 1) form.requestSubmit();
    else return { none: true };
    return { ok: true };
  }

  function focusedRef() {
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    if (!el || el === document.body || el === document.documentElement) return { none: true };
    if (el.tagName === "IFRAME" || el.tagName === "FRAME") return { frame: true };
    return { ref: ref(el) };
  }

  // Drag and drop without a debugger: events made in the page, one step per call, so no timer of a hidden tab is waited for.
  let held = null;

  // What lies at a point, inside shadow roots and frames of the same site, with the point as that document counts it.
  function deepAt(x, y) {
    let el = document.elementFromPoint(x, y);
    while (el) {
      let inner = null;
      if (el.shadowRoot) inner = el.shadowRoot.elementFromPoint(x, y);
      else if (el.tagName === "IFRAME" || el.tagName === "FRAME") {
        let doc = null;
        try {
          doc = el.contentDocument;
        } catch (e) {}
        if (!doc) return { el, x, y, away: true };
        const r = el.getBoundingClientRect();
        x -= r.left + el.clientLeft;
        y -= r.top + el.clientTop;
        inner = doc.elementFromPoint(x, y);
      }
      if (!inner || inner === el) break;
      el = inner;
    }
    return el ? { el, x, y } : null;
  }

  const windowOf = (el) => (el.ownerDocument && el.ownerDocument.defaultView) || window;

  function fire(el, type, at, more) {
    const win = windowOf(el);
    const pointer = type.startsWith("pointer");
    const Kind = /^(drag|drop)/.test(type) ? win.DragEvent : pointer ? win.PointerEvent : win.MouseEvent;
    const init = { bubbles: true, cancelable: true, composed: true, view: win, clientX: at.x, clientY: at.y, button: 0, buttons: 0 };
    if (pointer) Object.assign(init, { pointerId: 1, pointerType: "mouse", isPrimary: true });
    return el.dispatchEvent(new Kind(type, Object.assign(init, more)));
  }

  // WebKit ignores writes to these two on a DataTransfer that a script made, so they are made plain values there.
  function newData(win) {
    const data = new win.DataTransfer();
    data.dropEffect = "copy";
    if (data.dropEffect !== "copy") {
      for (const [name, value] of [["dropEffect", "none"], ["effectAllowed", "uninitialized"]]) {
        Object.defineProperty(data, name, { value, writable: true, configurable: true });
      }
    } else data.dropEffect = "none";
    return data;
  }

  // Press the button. `draggable` is looked for only afterwards: SortableJS sets it in its pointerdown handler.
  function grab(x, y) {
    held = null;
    const at = deepAt(x, y);
    if (!at) return { none: true };
    if (at.away) return { frame: true };
    const el = at.el;
    fire(el, "pointermove", at);
    fire(el, "mousemove", at);
    // A prevented pointerdown or mousedown keeps a real browser from starting a drag.
    const go = fire(el, "pointerdown", at, { buttons: 1 }) && fire(el, "mousedown", at, { buttons: 1, detail: 1 });
    const focus = go && el.closest('a[href],button,input,select,textarea,[tabindex]');
    if (focus) focus.focus({ preventScroll: true });
    held = { el, at, src: null, data: null, over: null, ok: false };
    let src = go ? el : null;
    while (src && src.draggable !== true) src = up(src);
    if (src) {
      const data = newData(windowOf(src));
      if (fire(src, "dragstart", at, { buttons: 1, dataTransfer: data })) {
        Object.assign(held, { src, data });
        fire(el, "pointercancel", at, { cancelable: false });
      }
    }
    return { ok: true, native: !!held.src };
  }

  function carry(x, y) {
    if (!held) return { none: true };
    const at = deepAt(x, y);
    const to = at && !at.away ? at.el : null;
    if (!held.src) {
      if (to) {
        fire(to, "pointermove", at, { buttons: 1 });
        fire(to, "mousemove", at, { buttons: 1 });
      }
      return { ok: true };
    }
    const data = held.data;
    const where = at || { x, y };
    const init = { buttons: 1, dataTransfer: data };
    fire(held.src, "drag", where, init);
    if (to !== held.over) {
      if (to) fire(to, "dragenter", where, Object.assign({ relatedTarget: held.over }, init));
      if (held.over) fire(held.over, "dragleave", where, Object.assign({ relatedTarget: to, cancelable: false }, init));
      held.over = to;
    }
    held.ok = false;
    if (to) {
      data.dropEffect = /^(copy|all|uninitialized)/.test(data.effectAllowed) ? "copy" : /^link/.test(data.effectAllowed) ? "link" : "move";
      const offered = data.dropEffect;
      // The page takes the drop by cancelling dragover, and refuses it by setting dropEffect to none.
      held.ok = !fire(to, "dragover", where, init) && !(offered !== "none" && data.dropEffect === "none");
    }
    return { ok: true, taken: held.ok };
  }

  function drop(x, y) {
    const h = held;
    if (!h) return { none: true };
    held = null;
    const at = deepAt(x, y);
    const where = at || { x, y };
    if (!h.src) {
      const to = at && !at.away ? at.el : h.el;
      fire(to, "pointerup", where);
      fire(to, "mouseup", where);
      if (to === h.el) fire(to, "click", where, { detail: 1 });
      return { ok: true };
    }
    const init = { dataTransfer: h.data };
    const dropped = h.ok && !!h.over;
    if (dropped) fire(h.over, "drop", where, init);
    else {
      h.data.dropEffect = "none";
      if (h.over) fire(h.over, "dragleave", where, Object.assign({ cancelable: false }, init));
    }
    fire(h.src, "dragend", where, Object.assign({ cancelable: false }, init));
    return { ok: true, dropped };
  }

  L.act = { grab, carry, drop, find, focusedRef, focusFor, valueOf, setValue, selectOpt, checked, fields, submitOf, text, table, waitFor, settle, calm, pointer, marks, dismiss, mark, unmark, scrollInfo, scrollBy, visibleText, peek, searchField, lineOf, info, over, first, lost, viewSize, frameBox, frameHit, domClick, armClick, clickSeen, armKey, keySeen, domEnter };
})();
