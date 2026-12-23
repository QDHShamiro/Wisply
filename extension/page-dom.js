// Input without a debugger, for Firefox: real-looking DOM events at a point or on the focused field.
// The same moves as the Wisply browser makes on macOS and Linux (crates/wisply-browser/js/driver.js).
(() => {
  const L = globalThis.__lt;
  if (!L || L.dom) return;
  const FOCUSABLE = 'a[href], button, input, select, textarea, [tabindex], [contenteditable=""], [contenteditable="true"]';

  function deepAt(x, y) {
    let el = document.elementFromPoint(x, y);
    while (el && el.shadowRoot) {
      const inner = el.shadowRoot.elementFromPoint(x, y);
      if (!inner || inner === el) break;
      el = inner;
    }
    return el;
  }

  function deepActive() {
    let el = document.activeElement;
    while (el && el.shadowRoot && el.shadowRoot.activeElement) el = el.shadowRoot.activeElement;
    return el && el !== document.body && el !== document.documentElement ? el : null;
  }

  // The recorder keeps the user's events and these, not the ones a page makes itself.
  const made = new WeakSet();
  function fire(el, event) {
    made.add(event);
    return el.dispatchEvent(event);
  }

  function mouse(el, type, x, y, more) {
    const init = Object.assign({ bubbles: true, cancelable: true, composed: true, view: window, clientX: x, clientY: y, button: 0, buttons: 0 }, more || {});
    const Kind = /^pointer/.test(type) && window.PointerEvent ? PointerEvent : MouseEvent;
    return fire(el, new Kind(type, Object.assign(init, Kind === MouseEvent ? {} : { pointerId: 1, pointerType: "mouse", isPrimary: true })));
  }

  const FINAL = { 0: "click", 1: "auxclick", 2: "contextmenu" };

  function press(el, down) {
    if (!down) return;
    const f = el.closest ? el.closest(FOCUSABLE) : null;
    if (f && f !== deepActive()) f.focus({ preventScroll: true });
    else if (!f && deepActive()) deepActive().blur();
  }

  function clickAt(x, y, button, count) {
    const el = deepAt(x, y);
    if (!el) return { none: true };
    const btn = { left: 0, middle: 1, right: 2 }[button || "left"] || 0;
    const held = { 0: 1, 1: 4, 2: 2 }[btn];
    mouse(el, "pointermove", x, y);
    mouse(el, "mousemove", x, y);
    for (let i = 1; i <= (count || 1); i++) {
      mouse(el, "pointerdown", x, y, { button: btn, buttons: held, detail: i });
      press(el, mouse(el, "mousedown", x, y, { button: btn, buttons: held, detail: i }));
      mouse(el, "pointerup", x, y, { button: btn, detail: i });
      mouse(el, "mouseup", x, y, { button: btn, detail: i });
      mouse(el, FINAL[btn], x, y, { button: btn, detail: i });
    }
    if (btn === 0 && count === 2) mouse(el, "dblclick", x, y, { detail: 2 });
    return { ok: true };
  }

  function hover(x, y) {
    const el = deepAt(x, y);
    if (!el) return { none: true };
    for (const t of ["pointerover", "pointerenter", "mouseover", "mouseenter", "pointermove", "mousemove"]) mouse(el, t, x, y, /enter$/.test(t) ? { bubbles: false } : {});
    return { ok: true };
  }

  function scrollerAt(x, y) {
    for (let el = deepAt(x, y); el && el !== document.documentElement; el = el.parentElement || (el.getRootNode() || {}).host) {
      const s = getComputedStyle(el);
      if (/(auto|scroll)/.test(s.overflowY) && el.scrollHeight > el.clientHeight + 1) return el;
    }
    return document.scrollingElement || document.documentElement;
  }

  function wheel(x, y, dy) {
    const el = deepAt(x, y) || document.body;
    const go = fire(el, new WheelEvent("wheel", { bubbles: true, cancelable: true, composed: true, clientX: x, clientY: y, deltaY: dy, deltaMode: 0 }));
    if (go) scrollerAt(x, y).scrollBy({ top: dy, behavior: "instant" });
    return { ok: true };
  }

  const textual = (el) => el && (el.tagName === "TEXTAREA" || (el.tagName === "INPUT" && !/^(checkbox|radio|button|submit|reset|file|image|range|color)$/i.test(el.type)));

  function setNative(el, value) {
    const proto = el.tagName === "TEXTAREA" ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    const d = Object.getOwnPropertyDescriptor(proto, "value");
    if (d && d.set) d.set.call(el, value);
    else el.value = value;
  }

  function insert(text) {
    const el = deepActive();
    if (!el) return { none: true };
    text = String(text);
    if (textual(el)) {
      let a = el.selectionStart, b = el.selectionEnd;
      if (typeof a !== "number") {
        // Email and number fields hide their selection, only the browser's own insert keeps to it.
        if (/^(email|number)$/i.test(el.type) && document.execCommand("insertText", false, text)) return { ok: true };
        a = b = el.value.length;
      }
      if (!fire(el, new InputEvent("beforeinput", { bubbles: true, cancelable: true, composed: true, inputType: "insertText", data: text }))) return { ok: true };
      setNative(el, el.value.slice(0, a) + text + el.value.slice(b));
      try {
        el.setSelectionRange(a + text.length, a + text.length);
      } catch (e) {}
      fire(el, new InputEvent("input", { bubbles: true, composed: true, inputType: "insertText", data: text }));
      return { ok: true };
    }
    if (el.isContentEditable) {
      if (document.execCommand("insertText", false, text)) return { ok: true };
      fire(el, new InputEvent("beforeinput", { bubbles: true, cancelable: true, composed: true, inputType: "insertText", data: text }));
      return { ok: true };
    }
    return { none: true };
  }

  function erase(el, forward) {
    if (!textual(el)) return;
    let a = el.selectionStart, b = el.selectionEnd;
    if (typeof a !== "number") return void document.execCommand(forward ? "forwardDelete" : "delete");
    if (a === b) {
      if (forward) b = Math.min(el.value.length, b + 1);
      else a = Math.max(0, a - 1);
    }
    setNative(el, el.value.slice(0, a) + el.value.slice(b));
    try {
      el.setSelectionRange(a, a);
    } catch (e) {}
    fire(el, new InputEvent("input", { bubbles: true, composed: true, inputType: forward ? "deleteContentForward" : "deleteContentBackward" }));
  }

  function tabNext(back) {
    const all = [...document.querySelectorAll(FOCUSABLE)].filter((e) => e.tabIndex >= 0 && !e.disabled && e.getClientRects().length);
    if (!all.length) return;
    const at = all.indexOf(deepActive());
    all[(at + (back ? -1 : 1) + all.length) % all.length].focus();
  }

  const clickable = (el, re) => el !== document.body && re.test(el.tagName);
  const toggle = (el) => el.tagName === "INPUT" && /^(checkbox|radio)$/i.test(el.type);

  function enter(el) {
    if (el.tagName === "TEXTAREA" || (el.isContentEditable && el !== document.body)) insert("\n");
    else if (el.tagName === "INPUT" && el.form) {
      if (typeof el.form.requestSubmit === "function") el.form.requestSubmit();
      else el.form.submit();
    } else if (clickable(el, /^(A|BUTTON|SUMMARY)$/)) el.click();
  }

  function page(k) {
    const s = document.scrollingElement || document.documentElement;
    if (k === "Home") s.scrollTo({ top: 0, behavior: "instant" });
    else if (k === "End") s.scrollTo({ top: s.scrollHeight, behavior: "instant" });
    else s.scrollBy({ top: (k === "PageUp" ? -1 : 1) * innerHeight * 0.9, behavior: "instant" });
  }

  // What a plain key does when the page does not stop it.
  const DEFAULTS = {
    Enter: (el) => enter(el),
    " ": (el, k) => (clickable(el, /^(BUTTON|SUMMARY)$/) || toggle(el) ? el.click() : insert(k.text)),
    Tab: (el, k) => tabNext(!!(k.mods & 8)),
    Backspace: (el) => erase(el, false),
    Delete: (el) => erase(el, true),
    Escape: () => {},
    PageUp: (el, k) => textual(el) || page(k.key),
    PageDown: (el, k) => textual(el) || page(k.key),
    Home: (el, k) => textual(el) || page(k.key),
    End: (el, k) => textual(el) || page(k.key),
  };

  // k: { key, code, vk, text, mods } with mods bits alt 1, ctrl 2, meta 4, shift 8.
  function key(k) {
    const el = deepActive() || document.body;
    const init = { key: k.key, code: k.code, keyCode: k.vk, which: k.vk, bubbles: true, cancelable: true, composed: true, altKey: !!(k.mods & 1), ctrlKey: !!(k.mods & 2), metaKey: !!(k.mods & 4), shiftKey: !!(k.mods & 8) };
    const go = fire(el, new KeyboardEvent("keydown", init));
    if (go && !(k.mods & 7)) {
      const act = DEFAULTS[k.key];
      if (act) act(el, k);
      else if (k.text && k.text !== "\r") insert(k.text);
    } else if (go && k.mods === 2 && /^a$/i.test(k.key) && textual(el)) el.select();
    fire(el, new KeyboardEvent("keyup", init));
    return { ok: true, prevented: !go };
  }

  function metrics() {
    const v = window.visualViewport;
    const s = document.scrollingElement || document.documentElement;
    const view = { pageX: scrollX, pageY: scrollY, clientWidth: v ? v.width : innerWidth, clientHeight: v ? v.height : innerHeight, scale: v ? v.scale : 1, zoom: 1 };
    return { cssVisualViewport: view, cssLayoutViewport: { pageX: scrollX, pageY: scrollY, clientWidth: innerWidth, clientHeight: innerHeight }, cssContentSize: { x: 0, y: 0, width: s.scrollWidth, height: s.scrollHeight } };
  }

  L.dom = { made, clickAt, hover, wheel, insert, key, metrics };
})();
