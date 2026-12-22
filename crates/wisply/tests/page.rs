//! The page side of the browser errors (extension/page-act.js), run in QuickJS on a made-up page.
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
