//! The script Wisply's own browser puts into every embedded frame on macOS and Linux
//! (crates/wisply-browser/js/frame.js), run in QuickJS in a made-up frame.

use rquickjs::{Context, Promise, Runtime, Value};

const FRAME: &str = r##"
const sent = [];
const work = [];
const top = { length: 2 };
const outer = { parent: top, length: 1 };
const me = { parent: outer, length: 0, top };
top[0] = {};
top[1] = outer;
outer[0] = me;
globalThis.window = me;
globalThis.location = { href: "http://localhost/frame" };
globalThis.crypto = { getRandomValues: (a) => a.fill(7) };
globalThis.setTimeout = () => {};
me.webkit = { messageHandlers: { wframe: { postMessage: (text) => {
    const m = JSON.parse(text);
    sent.push(m);
    return { then: (got) => m.poll && work.length && got(JSON.stringify(work.shift())) };
} } } };
let loads = 0;
const load = () => {
    loads++;
    me.__wcall = (f) => { if (f === "act.bad") throw new Error("no such thing"); return f + " done"; };
};
"##;

fn said(work: &str) -> String {
    let rt = Runtime::new().unwrap();
    let ctx = Context::full(&rt).unwrap();
    let frame = include_str!("../../wisply-browser/js/frame.js");
    ctx.with(|ctx| {
        let run = format!("{FRAME}\nwork.push(...{work});\n(()=>{{\n{frame}\n}})();");
        ctx.eval::<(), _>(run).unwrap();
        // Waiting on a promise of our own runs what the script left in the job queue.
        let later: Promise = ctx.eval("(async () => { for (let i = 0; i < 50; i++) await 0; })()").unwrap();
        later.finish::<Value>().unwrap();
        ctx.eval::<String, _>("JSON.stringify({ sent, loads })").unwrap()
    })
}

#[test]
fn a_frame_says_where_it_is_without_building_the_page_functions() {
    assert_eq!(
        said(r#"[{"w":"1","f":"who","a":[]}]"#),
        r#"{"sent":[{"poll":"7-7-7"},{"poll":"7-7-7"},{"w":"1","ok":true,"result":{"url":"http://localhost/frame","path":[1,0]}}],"loads":0}"#
    );
}

#[test]
fn work_builds_the_page_functions_once_and_errors_come_back() {
    let out = said(r#"[{"w":"1","f":"act.ok","a":[]},{"w":"2","f":"act.bad","a":[]}]"#);
    assert!(out.contains(r#"{"w":"1","ok":true,"result":"act.ok done"}"#), "{out}");
    assert!(out.contains(r#"{"w":"2","ok":false,"error":"no such thing"}"#), "{out}");
    assert!(out.ends_with(r#""loads":1}"#), "{out}");
}
