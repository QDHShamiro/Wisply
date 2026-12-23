//! The page side of the browser errors (extension/page-act.js) and the wait for a calm page (extension/page.js,
//! extension/page-read.js), run in QuickJS on a made-up page.
//! Both browsers load this file, so what it answers holds for the extension and for Wisply's own browser.

use rquickjs::{Context, Runtime};

const PAGE: &str = r##"
const el = (name, attrs, inside) => {
    const n = { name, attrs: attrs || {}, parentElement: inside || null };
    n.getAttribute = (a) => n.attrs[a] || null;
    n.getRootNode = () => ({});
    n.getBoundingClientRect = () => ({});
    n.matches = (sel) => (sel.startsWith("dialog") ? n.attrs.role === "dialog" : !!n.attrs.control);
    n.closest = () => (n.attrs.control ? n : null);
    n.contains = (o) => o === n || (!!o && n.contains(o.parentElement));
    return n;
};
const body = el("");
const target = el("Place order", { control: 1 }, body);
const layer = el("", { position: "fixed" }, body);
const box = el("", {}, layer);
const page = { hit: box, modal: null, inside: new Map(), there: [] };
const control = (name, attrs, inView) => ({ el: el(name, attrs), role: "button", name, inView: inView !== false });
globalThis.getComputedStyle = (n) => ({ position: n.attrs.position || "static" });
globalThis.CSS = { escape: (s) => s };
globalThis.document = {
    querySelector: (sel) => {
        if (sel.includes("[[")) throw new Error("not a selector");
        return page.there.includes(sel) ? {} : null;
    },
};
globalThis.__lt = {
    S: {},
    read: {},
    CONTROL: "control",
    get: () => target,
    nameOf: (n) => n.name,
    roleOf: () => "button",
    hintOf: (n) => n.attrs.id || "",
    trunc: (s, n) => (s.length > n ? s.slice(0, n - 3) + "..." : s),
    line: (n, role, name) => role + ' "' + name + '"',
    covered: (n) => (n === target ? page.hit : n.attrs.under ? box : null),
    modalOf: () => page.modal,
    candidates: (root) => page.inside.get(root) || [],
};
"##;

fn answer(script: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        let act = include_str!("../../../extension/page-act.js");
        ctx.eval::<(), _>(format!("{PAGE}\n{act}")).unwrap();
        ctx.eval::<String, _>(script).unwrap()
    })
}

fn over(names: &str) -> String {
    answer(&format!("page.inside.set(layer, {names}); __lt.act.over('e1')"))
}

#[test]
fn a_covered_control_names_what_lies_on_top_and_ways_to_close_it_first() {
    let all = r#"[control("Show drafts"), control("Delete all drafts"), control("Close account"), control("Next"),
        control("Got it", {}, false), control("More"), control("", {class: "btn-close"}), control("")]"#;
    assert_eq!(
        over(all),
        "button \"\" (close)\nbutton \"Got it\"\nbutton \"Show drafts\"\nbutton \"Delete all drafts\"\nbutton \"Close account\""
    );
    let long = over(&format!("[control('{}')]", "a".repeat(200)));
    assert_eq!(long.chars().count(), 60, "{long}");
}

#[test]
fn only_a_whole_name_closes_a_layer() {
    let first = |name: &str| over(&format!("[control('Other'), control('{name}')]")).starts_with("button \"Other\"");
    for closes in ["Close", "close dialog", "Dismiss this message", "No, thanks", "×", "Schließen", "Menü schließen"]
    {
        assert!(!first(closes), "{closes}");
    }
    for keeps in ["Close account", "Cancel subscription", "OK", "Accept", "Hide my profile", "Delete"] {
        assert!(first(keeps), "{keeps}");
    }
}

#[test]
fn a_bare_backdrop_falls_back_to_its_dialog_and_never_to_the_whole_page() {
    let dialog = "const dialog = el('', {role: 'dialog'}, body); page.modal = dialog; \
                  page.inside.set(dialog, [control('Close')]); page.inside.set(body, [control('Page')]);";
    assert_eq!(answer(&format!("{dialog} __lt.act.over('e1')")), "button \"Close\"");
    assert_eq!(answer(&format!("{dialog} target.parentElement = dialog; __lt.act.over('e1')")), "");
    assert_eq!(answer("page.inside.set(body, [control('Page')]); page.hit = body; __lt.act.over('e1')"), "");
    assert_eq!(
        answer("page.hit = el('Open product', {control: 1}, body); __lt.act.over('e1')"),
        "button \"Open product\""
    );
}

#[test]
fn an_empty_call_gets_the_first_five_controls_that_can_be_reached() {
    let list = "[control('A'), control(''), control('B', {under: 1}), control('C'), control('D'), control('E'), control('F'), control('G')]";
    assert_eq!(
        answer(&format!("page.inside.set(null, {list}); __lt.act.first()")),
        "button \"A\"\nbutton \"C\"\nbutton \"D\"\nbutton \"E\"\nbutton \"F\""
    );
}

const NULL: &str = "TypeError: Cannot read properties of null (reading 'click')";

fn lost(said: &str, code: &str) -> String {
    answer(&format!("page.there = ['#here', '.row']; __lt.act.lost({said:?}, {code:?})"))
}

#[test]
fn a_null_in_a_script_names_the_selectors_that_match_nothing() {
    let code = r##"document.querySelector("#here").x; document.querySelector('.gone').click(); document.getElementById( `b` )"##;
    assert_eq!(lost(NULL, code), "finds nothing now: .gone | #b");
    let firefox = "TypeError: document.querySelector(...) is null";
    assert_eq!(lost(firefox, "document.querySelector('.gone').click()"), "finds nothing now: .gone");
    let many: String = (0..9).map(|n| format!("document.querySelector('#n{n} {}');", "x".repeat(90))).collect();
    let said = lost(NULL, &many);
    assert_eq!(said.matches(" | ").count(), 4, "{said}");
    assert!(said.chars().count() <= 285, "{said}");
}

#[test]
fn a_script_error_without_a_lost_literal_stays_as_it_was() {
    for code in [
        "document.querySelector('#here').a.b",
        "document.querySelector(sel).click()",
        "document.querySelector(`#row-${n}`).click()",
        "document.querySelectorAll('.gone')[0].click()",
        "document.querySelector('[[').click()",
        "host.shadowRoot.querySelector('.gone').click()",
    ] {
        assert_eq!(lost(NULL, code), "", "{code}");
    }
    assert_eq!(lost("ReferenceError: foo is not defined", "foo(document.querySelector('.gone'))"), "");
    assert_eq!(lost("TypeError: x.click is not a function", "document.querySelector('.gone')"), "");
}

/// A page with a clock moved by hand: `plan` says which element changes when, `wait` runs until `settle` answers.
const LIVELY: &str = r##"
let clock = 0, feed = null, plan = [];
const timers = [];
Date.now = () => clock;
globalThis.setInterval = (f, every) => timers.push({ f, every, next: clock + every });
globalThis.clearInterval = (id) => (timers[id - 1] = null);
globalThis.Promise = class { constructor(f) { f((value) => (this.value = value)); } };
globalThis.MutationObserver = class { constructor(f) { feed = f; } observe() {} };
globalThis.document = { addEventListener() {}, readyState: "complete" };
const el = () => ({ nodeType: 1, closest: () => null });
const attr = (target, attributeName) => ({ type: "attributes", target, attributeName });
const words = (target) => ({ type: "characterData", target });
const nodes = (target, added, removed) =>
    ({ type: "childList", target, addedNodes: Array(added).fill({}), removedNodes: Array(removed).fill({}) });
const every = (ms, from, till, make) => plan.push({ ms, from, till, make });
const run = (ms) => {
    for (const end = clock + ms; clock < end; ) {
        clock += 5;
        for (const p of plan) if (clock >= p.from && clock <= p.till && (clock - p.from) % p.ms === 0) feed([p.make()]);
        for (const t of timers) if (t && clock >= t.next) (t.next += t.every), t.f();
    }
};
const wait = (quiet, max, first, loaded, live) => {
    const p = __lt.read.settle(quiet, max, first, loaded, live);
    while (!p.value) run(5);
    return p.value.ms + (p.value.changed ? " changed" : " calm");
};
const it = el(), other = el(), END = 1e9;
"##;

/// What `wait` says for an action two seconds after the page was opened.
fn after_two_seconds(moves: &str, wait: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    let (page, read) = (include_str!("../../../extension/page.js"), include_str!("../../../extension/page-read.js"));
    ctx.with(|ctx| {
        ctx.eval::<(), _>(format!("{LIVELY}\n{page}\n;{read}")).unwrap();
        ctx.eval::<String, _>(format!("{moves}; run(2000); {wait}")).unwrap()
    })
}

/// A button under one layer or several, in a window 900 high. Scrolled into the middle it is free of the bars.
const LAYERED: &str = r##"
globalThis.window = globalThis;
globalThis.innerHeight = 900;
globalThis.innerWidth = 1200;
globalThis.devicePixelRatio = 1;
globalThis.MutationObserver = class { observe() {} };
globalThis.document = { addEventListener() {}, defaultView: globalThis };
globalThis.getComputedStyle = (n) => ({ position: n.position });
const box = (position, height, inside, top) => {
    const n = { tagName: "DIV", isConnected: true, ownerDocument: document, position, parentElement: inside || null, top: top || 0 };
    n.getBoundingClientRect = () => ({ left: 0, top: n.top, width: 200, height });
    n.getAttribute = () => null;
    n.hasAttribute = () => false;
    n.querySelector = () => null;
    n.contains = (o) => o === n || (!!o && n.contains(o.parentElement));
    return n;
};
const page = box("static", 3000);
const button = box("static", 30, page, 850);
button.innerText = "Go";
let over = [];
button.getRootNode = () => ({
    elementFromPoint: () => over.find((o) => button.top > 700 || o.getBoundingClientRect().height >= 300) || button,
});
button.scrollIntoView = () => (button.top = 435);
const under = (...list) => {
    over = list;
    const layers = list.map((el) => ({ el, x: 0, y: 0, r: 1200, b: 900 }));
    const hidden = __lt.hidden(button, 0, 850, button.getBoundingClientRect(), layers);
    const r = __lt.rect(__lt.ref(button));
    return (hidden ? "hidden" : "shown") + ", " + (r.covered ? "covered" : "free at " + r.y);
};
"##;

fn under(layers: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    let (page, snap) = (include_str!("../../../extension/page.js"), include_str!("../../../extension/page-snap.js"));
    ctx.with(|ctx| {
        ctx.eval::<(), _>(format!("{LAYERED}\n{page}\n;{snap}")).unwrap();
        ctx.eval::<String, _>(format!("under({layers})")).unwrap()
    })
}

#[test]
fn what_lies_under_a_bar_is_shown_and_scrolled_free() {
    assert_eq!(under(""), "shown, free at 865");
    assert_eq!(under("box('fixed', 90, page)"), "shown, free at 450", "a cookie note");
    assert_eq!(under("box('sticky', 60, page)"), "shown, free at 450", "a header that stays");
    assert_eq!(under("box('absolute', 20, box('fixed', 90, page)), box('fixed', 90, page)"), "shown, free at 450");
    assert_eq!(
        under("Object.assign(box('static', 0, page), { shadowRoot: { contains: () => false } })"),
        "hidden, free at 450"
    );
}

#[test]
fn what_scrolling_does_not_free_stays_hidden() {
    let hidden = "hidden, covered";
    assert_eq!(under("box('fixed', 900, page)"), hidden, "a layer over the whole window");
    assert_eq!(under("box('fixed', 90, page), box('fixed', 900, page)"), hidden, "a small box in front of one");
    assert_eq!(under("box('absolute', 400, box('sticky', 60, page))"), hidden, "an open menu of a header");
    assert_eq!(under("box('absolute', 400, page)"), hidden, "an open list");
}

const ACTION: &str = "wait(100, 1500)";

#[test]
fn what_always_moves_does_not_keep_an_action_waiting() {
    let clock = "every(50, 5, END, () => nodes(it, 1, 1))";
    assert_eq!(after_two_seconds("", ACTION), "100 calm");
    assert_eq!(after_two_seconds(clock, ACTION), "100 calm");
    assert_eq!(after_two_seconds(clock, "wait(150, 2000, 500)"), "500 calm");
    let both = "every(50, 5, END, () => words(it)); every(20, 5, END, () => attr(other, 'style'))";
    assert_eq!(after_two_seconds(both, ACTION), "100 calm");
    let answer = format!("{clock}; every(END, 2060, END, () => nodes(other, 1, 0))");
    assert_eq!(after_two_seconds(&answer, ACTION), "175 changed");
}

#[test]
fn what_an_action_sets_in_motion_is_waited_for() {
    let bar = |till: &str| after_two_seconds(&format!("every(50, 2005, {till}, () => attr(it, 'style'))"), ACTION);
    assert_eq!(bar("END"), "1500 changed");
    assert_eq!(bar("2700"), "775 changed");
    let list = "every(50, 5, END, () => nodes(it, 1, 0))";
    assert_eq!(after_two_seconds(list, ACTION), "1500 changed", "a growing list is still loading");
    let class = "every(50, 5, END, () => attr(it, 'style')); every(END, 2050, END, () => attr(it, 'class'))";
    assert_eq!(after_two_seconds(class, ACTION), "150 changed", "another kind of change of the moving element");
    let again = "every(50, 5, 1000, () => attr(it, 'style')); every(50, 4505, 4900, () => attr(it, 'style'))";
    assert_eq!(after_two_seconds(again, &format!("run(2500); {ACTION}")), "475 changed", "a pause starts it anew");
}

#[test]
fn a_loaded_page_needs_less_calm() {
    let open = "wait(300, 1500, 0, 50, true)";
    assert_eq!(after_two_seconds("", open), "50 calm");
    let loads = "document.readyState = 'interactive'; setInterval(() => (document.readyState = 'complete'), 100)";
    assert_eq!(after_two_seconds("", &format!("{loads}; {open}")), "150 calm", "counted from the load on");
    assert_eq!(after_two_seconds("", &format!("{loads}; wait(300, 1500, 0, 50)")), "300 calm", "only if asked for");
}

#[test]
fn a_snap_still_hears_of_every_change() {
    let clock = "every(50, 5, END, () => attr(it, 'style'))";
    let since = |then: &str| {
        let count =
            format!("const m = __lt.S.muts, n = __lt.S.news; {then}; (__lt.S.muts - m) + ' ' + (__lt.S.news - n)");
        after_two_seconds(clock, &count)
    };
    assert_eq!(since("run(500)"), "10 0");
    assert_eq!(since("feed(Array(201).fill(0).map(() => attr(it, 'style')))"), "1 1", "a big change is always news");
}

/// Cards and zones for `act.grab`, `act.carry` and `act.drop`: a card at x 0..100, a zone at x 100..200.
const BOARD: &str = r##"
globalThis.window = globalThis;
const log = [];
class Event { constructor(type, init) { Object.assign(this, init, { type, defaultPrevented: false }); }
    preventDefault() { if (this.cancelable) this.defaultPrevented = true; } }
class DataTransfer { constructor() { this.kept = {}; this.dropEffect = "none"; this.effectAllowed = "uninitialized"; }
    setData(k, v) { this.kept[k] = v; } getData(k) { return this.kept[k] || ""; } }
Object.assign(globalThis, { MouseEvent: Event, PointerEvent: Event, DragEvent: Event, DataTransfer });
const el = (name, more) => {
    const n = Object.assign({ name, tagName: "DIV", parentElement: null, draggable: false, on: {} }, more);
    n.ownerDocument = n.ownerDocument || { defaultView: globalThis };
    n.getRootNode = () => n.root || {};
    n.closest = () => null;
    n.dispatchEvent = (e) => {
        log.push(e.type + " " + name);
        e.target = e.target || n;
        for (let at = n; at; at = at.parentElement || at.getRootNode().host) if (at.on[e.type]) at.on[e.type](e);
        return !e.defaultPrevented;
    };
    return n;
};
const card = el("card"), zone = el("zone");
let under = (x) => (x < 100 ? card : x < 200 ? zone : null);
globalThis.document = { elementFromPoint: (x, y) => under(x, y) };
globalThis.__lt = { S: {}, read: {}, get: () => null };
const takes = (z) => {
    z.on.dragover = (e) => e.preventDefault();
    z.on.drop = (e) => (z.got = e.dataTransfer.getData("text/plain"));
};
const gives = (c) => (c.on.dragstart = (e) => e.dataTransfer.setData("text/plain", c.name));
const move = (from, to) => {
    __lt.act.grab(from, 5);
    for (const x of [(from + to) / 2, to, to]) __lt.act.carry(x, 5);
    return __lt.act.drop(to, 5);
};
const seen = (re) => log.filter((l) => re.test(l)).join(", ");
"##;

fn board(script: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    ctx.with(|ctx| {
        let act = include_str!("../../../extension/page-act.js");
        ctx.eval::<(), _>(format!("{BOARD}\n{act}")).unwrap();
        ctx.eval::<String, _>(script).unwrap()
    })
}

#[test]
fn a_draggable_card_is_dropped_with_its_data_and_told_the_end() {
    let script = "card.draggable = true; gives(card); takes(zone); let effect; \
                  card.on.dragend = (e) => (effect = e.dataTransfer.dropEffect); \
                  const r = move(10, 150); [r.dropped, zone.got, effect, seen(/^(dragstart|drop|dragend|mouseup)/)].join('|')";
    assert_eq!(board(script), "true|card|copy|dragstart card, drop zone, dragend card");
}

#[test]
fn the_end_is_told_where_the_engine_keeps_drop_effect_shut() {
    // Like WebKit: on a DataTransfer made by a script both setters do nothing.
    let script = "for (const [k, v] of [['dropEffect', 'none'], ['effectAllowed', 'uninitialized']]) \
                  Object.defineProperty(DataTransfer.prototype, k, { get: () => v, set() {} }); \
                  card.draggable = true; gives(card); takes(zone); let effect; \
                  card.on.dragend = (e) => (effect = e.dataTransfer.dropEffect); move(10, 150); effect";
    assert_eq!(board(script), "copy");
}

#[test]
fn draggable_set_on_pointerdown_counts() {
    let script = "card.on.pointerdown = () => (card.draggable = true); gives(card); takes(zone); \
                  move(10, 150); String(zone.got)";
    assert_eq!(board(script), "card");
}

#[test]
fn a_zone_that_does_not_cancel_dragover_gets_no_drop() {
    let script = "card.draggable = true; let effect; card.on.dragend = (e) => (effect = e.dataTransfer.dropEffect); \
                  const r = move(10, 150); [r.dropped, effect, seen(/^(drop|dragleave zone|dragend)/)].join('|')";
    assert_eq!(board(script), "false|none|dragleave zone, dragend card");
}

#[test]
fn without_a_draggable_it_is_a_mouse_drag() {
    let script = "move(10, 150); seen(/^(pointerdown|mousedown|dragstart|mousemove|mouseup|click)/)";
    assert_eq!(
        board(script),
        "mousemove card, pointerdown card, mousedown card, mousemove card, mousemove zone, mousemove zone, mouseup zone"
    );
    let stopped = "card.draggable = true; card.on.mousedown = (e) => e.preventDefault(); move(10, 150); seen(/^drag/)";
    assert_eq!(board(stopped), "");
}

#[test]
fn a_card_in_a_shadow_root_or_a_frame_of_the_same_site_is_reached() {
    let shadow = "const host = el('host'); card.root = { host }; card.draggable = true; gives(card); takes(zone); \
                  host.shadowRoot = { elementFromPoint: () => card }; under = (x) => (x < 100 ? host : zone); \
                  move(10, 150); String(zone.got)";
    assert_eq!(board(shadow), "card");
    let frame = "card.draggable = true; gives(card); takes(zone); \
                 const frame = el('frame', { tagName: 'IFRAME', clientLeft: 0, clientTop: 0, \
                     getBoundingClientRect: () => ({ left: 300, top: 0 }), \
                     contentDocument: { elementFromPoint: (x) => (x < 100 ? card : zone) } }); \
                 under = () => frame; move(310, 450); String(zone.got)";
    assert_eq!(board(frame), "card");
}
