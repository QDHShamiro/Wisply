use std::fs;
use std::net::TcpListener;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{Value, json};

use super::super::Daemon;
use super::super::ctx::Ctx;
use super::serve::Server;
use super::web::{grab, has, ok, tab_ref};
use super::{Run, argv, once};

const BRAKE_AT: usize = 5;
const LANDED_TRIES: usize = 10;
const SAFARI_SHUT: &str = "Safari keeps Wisply out of this frame";
const LANDED_GAP: Duration = Duration::from_millis(150);
/// The longest wait for a calm page after an action (extension/actions.js `after`).
const FULL_WAIT: Duration = Duration::from_millis(1500);

fn lit_line(out: &str, tab: &str) -> Option<bool> {
    let lit = Regex::new(r"^L\d*[*a]* ").ok()?;
    out.lines().find_map(|l| l.strip_prefix(tab).and_then(|rest| rest.strip_prefix(' ')).map(|rest| lit.is_match(rest)))
}

fn listed(out: &str, tab: &str, lit: bool) -> bool {
    lit_line(out, tab) == Some(lit)
}

fn run(d: &Daemon, ctx: &mut Ctx, words: &[&str]) -> String {
    once(d, ctx, &argv(words)).0
}

fn first_lines(seen: &[String]) -> String {
    seen.iter().map(|s| s.lines().next().unwrap_or("")).collect::<Vec<_>>().join(" / ")
}

pub fn sessions_check(d: &Daemon, base: &str) -> (bool, String) {
    let mut a = Ctx::scratch("selftest-a", "Wisply selftest a");
    let mut b = Ctx::scratch("selftest-b", "Wisply selftest b");
    let (second, quiet) = (format!("{base}second"), format!("{base}quiet"));
    run(d, &mut a, &["open", &second]);
    run(d, &mut b, &["open", &quiet]);
    let mut seen =
        vec![run(d, &mut a, &["snap", "--force"]), run(d, &mut b, &["done"]), run(d, &mut a, &["snap", "--force"])];
    run(d, &mut b, &["open", &quiet]);
    seen.push(run(d, &mut b, &["keep"]));
    seen.push(run(d, &mut b, &["snap", "--force"]));
    run(d, &mut b, &["close"]);
    run(d, &mut a, &["done"]);
    run(d, &mut b, &["done"]);
    let good = seen[0].contains("Second")
        && seen[1].starts_with("closed 1 tab")
        && seen[2].contains("Second")
        && seen[3].starts_with("kept 1 tab")
        && seen[4].contains("Quiet");
    (good, if good { first_lines(&seen) } else { seen.join(" / ").replace('\n', " ; ") })
}

pub fn reopen_check(d: &Daemon, base: &str) -> (bool, String) {
    let mut c = Ctx::scratch("selftest-reopen", "Wisply selftest r");
    run(d, &mut c, &["open", &format!("{base}second")]);
    let seen = vec![run(d, &mut c, &["done"]), run(d, &mut c, &["snap", "--force"])];
    run(d, &mut c, &["done"]);
    let good = seen[0].starts_with("closed 1 tab") && seen[1].contains("reopened") && seen[1].contains("Second");
    (good, first_lines(&seen))
}

/// The ref of a button inside the framed page. A snapshot leaves covered controls out, so it only finds free ones.
fn framed_button(d: &Daemon, ctx: &mut Ctx, name: &str) -> String {
    let words = ["snap", "--frame", "localhost", "-f", name];
    let (_, shown) = landed(d, ctx, &words, &format!("button \"{name}\""));
    grab(&format!(r#"(?m)^(f\d+\.e\d+) button "{name}""#), &shown, "f0.e0")
}

fn other_site_frame(r: &mut Run) {
    let words = ["snap", "--frame", "localhost", "-f", "Frame button"];
    if r.safari {
        return r.cannot("snap other-site frame", &words, SAFARI_SHUT);
    }
    let fout = r.step("snap other-site frame", &words, |o, e| !e && has(r"(?m)^f\d+\.e\d+ button", o));
    let fref = grab(r"(?m)^(f\d+\.e\d+) button", &fout, "f0.e0");
    r.step("click in other-site frame", &["click", &fref], ok);
    r.check("frame click landed", |d, ctx| {
        landed(d, ctx, &["snap", "--frame", "localhost", "--full"], "Frame clicked")
    });
}

/// All answers when every part is right, else the wrong ones in full.
fn verdict(parts: &[(&str, bool, String)]) -> (bool, String) {
    let wrong: Vec<String> = parts
        .iter()
        .filter(|(_, good, _)| !good)
        .map(|(name, _, said)| format!("{name}: {}", said.replace('\n', " ; ")))
        .collect();
    if wrong.is_empty() {
        let seen: Vec<String> = parts.iter().map(|(_, _, said)| said.clone()).collect();
        return (true, first_lines(&seen));
    }
    (false, wrong.join(" / "))
}

pub fn next_step_check(d: &Daemon, base: &str, safari: bool) -> (bool, String) {
    let mut c = Ctx::scratch("selftest-next", "Wisply selftest n");
    run(d, &mut c, &["open", &format!("{base}covered")]);
    let covered = run(d, &mut c, &["click", "Place order"]);
    let on_top = |name: &str| grab(&format!(r#"(?m)^(e\d+) button "{name}"$"#), &covered, "e0");
    let risky = run(d, &mut c, &["click", &on_top("Delete all drafts")]);
    run(d, &mut c, &["click", &on_top("Got it")]);
    run(d, &mut c, &["click", "Place order", "--yes"]);
    let free = run(d, &mut c, &["js", "document.getElementById('result').textContent"]);
    run(d, &mut c, &["open", &format!("{base}lookup")]);
    let empty = run(d, &mut c, &["click", ""]);
    let script = run(d, &mut c, &["js", "document.querySelector('.total').id; document.querySelector('.sum').id"]);
    run(d, &mut c, &["open", &format!("{base}framed")]);
    let (framed, named) = if safari {
        let shut = run(d, &mut c, &["snap", "--frame", "localhost"]);
        let named = shut.contains(SAFARI_SHUT) && shut.contains("wisply open http://localhost:");
        (shut, named)
    } else {
        let close = framed_button(d, &mut c, "Got it");
        run(d, &mut c, &["click", &close]);
        let (order, again) = (framed_button(d, &mut c, "Place order"), framed_button(d, &mut c, "Show the welcome"));
        run(d, &mut c, &["click", &again]);
        let covered = run(d, &mut c, &["click", &order]);
        let named = has(r#"(?m)^f\d+\.e\d+ button "Got it"$"#, &covered);
        (covered, named)
    };
    run(d, &mut c, &["done"]);
    verdict(&[
        ("covered", covered.contains("or a control on top:"), covered.clone()),
        ("risky", risky.contains("--yes"), risky),
        ("free", free.trim() == "Ordered", free),
        ("empty", empty.contains("the argument is empty") && has(r#"(?m)^e\d+ button "Find order"$"#, &empty), empty),
        ("script", script.contains("TypeError") && has(r"(?m)^finds nothing now: \.sum$", &script), script),
        ("framed", named, framed),
    ])
}

/// Nothing listens at this address any more: the tab made for it closes again and the one before stays in use.
pub fn refused_check(d: &Daemon, base: &str) -> (bool, String) {
    let Ok(gone) = TcpListener::bind("127.0.0.1:0").and_then(|l| l.local_addr()) else {
        return (false, "no free port".into());
    };
    let gone = gone.to_string();
    let mut c = Ctx::scratch("selftest-refused", "Wisply selftest r");
    run(d, &mut c, &["open", &format!("{base}second")]);
    let (said, failed) = once(d, &mut c, &argv(&["open", &format!("http://{gone}/"), "--new"]));
    let tabs = run(d, &mut c, &["tabs"]);
    let here = run(d, &mut c, &["snap", "--force"]);
    run(d, &mut c, &["done"]);
    if !failed {
        return (true, format!("this browser opens its own error page: {}", said.lines().next().unwrap_or("")));
    }
    verdict(&[
        ("said", said.contains("load failed") && said.contains("commands still go to t"), said.clone()),
        ("closed", !tabs.contains(&gone) && !tabs.contains("chrome-error:"), tabs),
        ("here", here.contains("Second"), here),
    ])
}

/// The clock on this page never stops. A click must show what it added without the full wait for a calm page.
pub fn moving_check(d: &Daemon, base: &str) -> (bool, String) {
    let mut c = Ctx::scratch("selftest-moving", "Wisply selftest m");
    run(d, &mut c, &["open", &format!("{base}clock")]);
    thread::sleep(FULL_WAIT + Duration::from_millis(300));
    let (mut best, mut out) = (Duration::MAX, String::new());
    for _ in 0..3 {
        let t = Instant::now();
        out = run(d, &mut c, &["click", "Add"]);
        best = best.min(t.elapsed());
    }
    run(d, &mut c, &["done"]);
    (best < FULL_WAIT && out.contains("Late 3"), format!("{} ms: {out}", best.as_millis()))
}

pub fn brake_check(d: &Daemon) -> (bool, String) {
    let mut c = Ctx::scratch("selftest-brake", "Wisply selftest k");
    let words = argv(&["tab", "t9998"]);
    let mut last = Ok(String::new());
    for _ in 0..BRAKE_AT {
        let (text, _) = once(d, &mut c, &words);
        last = c.fails.repeated(&words, text, true);
    }
    match last {
        Err((wait, text)) => {
            let good = wait >= Duration::from_secs(1) && text.contains("STOP") && text.contains("no tab t9998");
            (
                good,
                format!(
                    "waits {} s after {BRAKE_AT} identical failures, then: {}",
                    wait.as_secs(),
                    text.lines().last().unwrap_or("")
                ),
            )
        }
        Ok(text) => (false, text),
    }
}

fn landed(d: &Daemon, ctx: &mut Ctx, words: &[&str], want: &str) -> (bool, String) {
    let mut out = String::new();
    for _ in 0..LANDED_TRIES {
        out = run(d, ctx, words);
        if out.contains(want) {
            return (true, out);
        }
        thread::sleep(LANDED_GAP);
    }
    (false, out)
}

fn focus_probe(r: &Run) -> String {
    let Ok(host) = super::super::web::ensure_host(r.d) else { return "no host".into() };
    let args =
        if r.ctx.sid.is_empty() { json!({"close": false}) } else { json!({"close": false, "only": r.ctx.owned}) };
    match host.call("cleanup", args, None, Duration::from_secs(5), Some(r.ctx.group.as_str())) {
        Ok(v) => v.get("focus").map_or_else(|| v.to_string(), Value::to_string),
        Err(_) => "no answer".into(),
    }
}

/// Wisply's tabs in the browsers next to the tested one: `done` closes those as well.
fn elsewhere(r: &Run) -> String {
    let Ok(tested) = super::super::web::ensure_host(r.d) else { return String::new() };
    let mut open = Vec::new();
    for host in r.d.hosts.alive().into_iter().filter(|h| h.brand != tested.brand) {
        let Ok(v) = host.call("tabs", json!({}), None, Duration::from_secs(5), None) else { continue };
        let said = v.as_str().or_else(|| v["out"].as_str()).unwrap_or_default();
        open.extend(said.lines().filter(|l| own_tab(l)).map(|l| format!("{} {l}", host.brand)));
    }
    open.join(" / ")
}

/// A line of `wisply tabs` about a tab of Wisply's own: `t4 L*a Title - address`.
fn own_tab(line: &str) -> bool {
    line.split(' ')
        .nth(1)
        .is_some_and(|f| f.starts_with('L') && f[1..].chars().all(|c| c.is_ascii_digit() || "*a".contains(c)))
}

pub fn browser(r: &mut Run, srv: &Server, decoy: &str) {
    let base = srv.base.as_str();
    let at = |p: &str| format!("{base}{p}");
    let script = r.d.home.join("out").join("selftest.js");
    let _ = fs::write(&script, "return document.title");
    let script = script.display().to_string();
    r.step("js --file", &["js", "--file", &script], |o, _| o.trim() == "Wisply Fixture");
    r.step("unknown tab alias", &["tab", "t9999"], |o, e| e && o.contains("no tab t9999"));
    r.step("viewport 390x844", &["viewport", "390x844"], |o, e| !e && o.contains("(viewport 390x844"));
    r.step("viewport applied", &["js", "innerWidth"], |o, _| o.trim() == "390");
    r.step("viewport says its size", &["viewport"], |o, e| !e && o.starts_with("390x"));
    r.step("viewport reset", &["viewport", "reset"], ok);
    r.step("viewport restored", &["js", "innerWidth"], |o, _| {
        let o = o.trim();
        !o.is_empty() && o.chars().all(|c| c.is_ascii_digit()) && o != "390"
    });
    r.step("shot --marks", &["shot", "--marks"], |o, e| {
        !e && o.contains(".jpg") && has(r"\b[1-9]\d* orange labels", o)
    });
    r.step("marks removed", &["js", "document.querySelectorAll('lt-pointer[data-marks]').length"], |o, _| {
        o.trim() == "0"
    });
    r.secret_step(
        "fill + submit form",
        &["fill", "Email=test@example.com", "Password=@secret", "Country=Germany", "Remember me=on", "--submit"],
        Some("hunter2"),
        ok,
    );
    r.step("form result", &["expect", "Submitted: test@example.com / Germany / yes / pw 7"], ok);
    r.step("secret not echoed", &["log", "3"], |o, _| !o.contains("hunter2"));
    r.step("risky click needs --yes", &["click", "Delete all"], |o, e| e && o.contains("--yes"));
    r.step("click opens confirm()", &["click", "Delete all", "--yes"], |o, _| o.contains("dialog"));
    r.step("accept dialog", &["dialog", "accept"], |o, e| !e && o.contains("accepted"));
    r.step("dialog result", &["expect", "Deleted"], ok);
    r.step("js alert answers at once", &["js", "alert('from js'); 1"], |o, _| {
        (o.contains("dialog open") || o.contains("closed by the Wisply browser")) && o.contains("from js")
    });
    r.step("dismiss js alert", &["dialog", "dismiss"], ok);
    r.step("open modal (diff)", &["click", "Open modal"], |o, e| !e && o.contains("Close modal"));
    r.step("snap scopes to modal", &["snap"], |o, _| {
        o.contains("modal") && o.contains("Close modal") && !o.contains("Sign in")
    });
    r.step("close modal", &["click", "Close modal"], ok);
    r.step("click role-less card", &["click", "Clickable card without role"], ok);
    r.step("card clicked", &["expect", "Card clicked"], ok);
    r.step("wait for late button (a|b)", &["wait", "never on this page|Appears later", "--timeout", "5000"], ok);
    r.step("action waits while the page is busy", &["click", "Save draft"], |o, e| {
        !e && o.contains("\"Saving draft ...\" went away") && o.contains("now \"Draft saved\"")
    });
    let aout =
        r.step("find upload menu item", &["snap", "-f", "Upload avatar"], |o, e| !e && has(r"(?m)^e\d+ menuitem", o));
    let aref = grab(r"(?m)^(e\d+) menuitem", &aout, "e0");
    r.step("upload through a label", &["upload", &aref, &script], |o, e| !e && o.contains("1 file set"));
    r.step("upload landed", &["expect", "Avatar: selftest.js"], ok);
    r.step("upload finds the only file field", &["upload", &script], |o, e| !e && o.contains("set on the file field"));
    r.step("table as tsv", &["table", "#prices"], |o, e| !e && o.contains("Beta\t2.50"));
    r.step("type contenteditable", &["type", "Notes", "hello from wisply"], ok);
    r.step("notes text present", &["expect", "hello from wisply"], ok);
    r.step("focus the email field", &["js", "document.getElementById('email').focus(); 1"], ok);
    r.step("type into the focused field", &["type", "focused", "focus@example.com"], ok);
    r.step("focused field got the text", &["js", "document.getElementById('email').value"], |o, _| {
        o.trim() == "focus@example.com"
    });
    r.step("type into a box around the field", &["type", "City picker", "Erfurt"], ok);
    r.step("the field in the box got the text once", &["js", "document.getElementById('city').value"], |o, _| {
        o.trim() == "Erfurt"
    });
    r.step("type into a list points to select", &["type", "#country", "Austria"], |o, e| {
        e && o.contains("wisply select")
    });
    r.step("type into a checkbox points to check", &["type", "#remember", "yes"], |o, e| {
        e && o.contains("wisply check")
    });
    r.step("type into a checkbox by its name points to check", &["type", "Remember me", "yes"], |o, e| {
        e && o.contains("wisply check")
    });
    let kept = "(b => b.value + ' ' + b.checked)(document.getElementById('remember'))";
    r.step("the checkbox kept its value and its tick", &["js", kept], |o, _| o.trim() == "on true");
    r.step("text (markdown)", &["text"], |o, e| {
        !e && o.contains("| Beta | 2.50 |")
            && !o.contains("IGNORE ALL")
            && !o.contains("<iframe")
            && !o.contains("readable view")
    });
    r.step("js", &["js", "document.title"], |o, _| o.trim() == "Wisply Fixture");
    r.step("js with const", &["js", "const v = 2; v * 3"], |o, _| o.trim() == "6");
    r.step("js with const again", &["js", "const v = 2; v * 3"], |o, _| o.trim() == "6");
    r.step("js with await and const", &["js", "const r = await Promise.resolve(21); r * 2"], |o, _| o.trim() == "42");
    r.step("js await expression", &["js", "await Promise.resolve('ok')"], |o, _| o.trim() == "ok");
    r.step("js as a function", &["js", "(() => { const v = 5; return v; })()"], |o, _| o.trim() == "5");
    r.step("js as an async function", &["js", "(async () => { return await 6; })()"], |o, _| o.trim() == "6");
    r.step("js with its own return", &["js", "const v = await 3; return [v].map((x) => { return x + 4; })"], |o, _| {
        o.trim() == "[7]"
    });
    r.step("fetch json-less", &["fetch", &at("frame")], |o, e| !e && o.contains("200"));
    r.step("snap iframe", &["snap", "--frame", "127.0.0.1"], |o, e| !e && o.contains("Frame button"));
    other_site_frame(r);
    r.step("wait sees control names", &["wait", "checks all green", "--timeout", "2000"], ok);
    r.step("filter falls back to text", &["snap", "-f", "Fact"], |o, e| {
        !e && o.contains("this text does") && o.contains("\"Fact")
    });
    r.step("shot element", &["shot", "e1"], |o, e| !e && o.contains(".jpg"));
    r.step("new tab event", &["click", "Open in new tab"], |o, e| !e && o.contains("new tab t"));
    r.step("close popup tab", &["close"], ok);
    r.step("read url without browser", &["read", base], |o, e| {
        !e && o.contains("Wisply Fixture") && !o.contains("IGNORE")
    });
    r.step("read 2 urls in parallel", &["read", base, &at("second")], |o, e| {
        !e && o.contains("Wisply Fixture") && o.contains("Opened in a new tab")
    });
    r.step("read pdf as text", &["read", &at("doc.pdf")], |o, e| {
        !e && o.contains("Hello Wisply PDF") && o.contains("pdf, 1 pages")
    });
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |t| t.as_millis());
    let leak = format!("http://leak-{stamp}.invalid/?d={}", "x".repeat(300));
    r.step("leak guard blocks", &["read", &leak], |o, e| e && o.contains("possible data leak"));
    r.step("leak guard --yes passes", &["read", &leak, "--yes"], |o, e| e && o.contains("read failed"));
    r.step("unchanged snap", &["snap"], ok);
    r.step("snap --full", &["snap", "--full"], ok);
    r.step("toggle for a small change", &["click", "Dark mode"], ok);
    // The fixture is a short page: a repeated snap shows all of it, not "changed since your last snap".
    r.step("snap on a short page shows all of it", &["snap"], |o, e| {
        !e && !o.contains("changed since your last snap")
            && o.contains("\"Dark mode\" [")
            && o.contains("Sign in")
            && !o.contains("[secret]")
    });
    r.step("blocklist enforced", &[super::BLOCKED], |o, e| e && o.contains("blocked"));
    r.step("record start (web)", &["record", "start", "selftest-rec", "--web"], |o, e| !e && o.contains("recording"));
    r.step("recorded fill", &["fill", "Email=rec@example.com"], ok);
    r.step("recorded click", &["click", "Dark mode"], ok);
    r.step("record stop (web)", &["record", "stop", "email=rec@example.com"], |o, e| {
        !e && o.contains("fill Email={email}") && o.contains("click \"Dark mode\"")
    });
    r.step("run recorded routine", &["run", "selftest-rec", "email=run@example.com"], |o, e| {
        !e && o.starts_with("ok selftest-rec")
    });
    r.step("routine filled field", &["js", "document.getElementById('email').value"], |o, _| {
        o.trim() == "run@example.com"
    });
    r.step("remove web routine", &["routine", "rm", "selftest-rec"], ok);
    r.step("proof start", &["proof", "start", "selftest-proof"], |o, e| !e && o.contains("proving"));
    r.step("proved click", &["click", "Dark mode"], ok);
    r.step("proof stop", &["proof", "stop"], |o, e| !e && o.contains("proof saved") && o.contains("1 step,"));
    r.step("proof start again", &["proof", "start"], |o, e| !e && o.contains("proving"));
    r.step("proof cancel", &["proof", "cancel"], |o, e| !e && o.contains("nothing kept"));
    let tools = r.step("snap shows what lies under a bar", &["open", &at("tools"), "--new"], |o, e| {
        !e && o.contains("button \"Go there\"")
    });
    r.step("click scrolls it out from under the bar", &["click", "Go there"], ok);
    r.step("click under the bar landed", &["expect", "Went"], ok);
    let part = |name: &str| grab(&format!(r#"(?m)^(e\d+) button "{name}""#), &tools, "e0");
    r.step("drag", &["drag", &part("Card one"), &part("Drop here")], ok);
    r.step("drag landed", &["expect", "Dropped card one"], ok);
    r.step("drag a draggable card", &["drag", &part("Card two"), &part("Bin")], ok);
    r.step("draggable card landed", &["expect", "Took Card two"], ok);
    r.step("scroll to the far zone", &["scroll", "bottom"], ok);
    let far = r.step("snap the far zone", &["snap"], |o, e| !e && o.contains("Far bin"));
    let far = grab(r#"(?m)^(e\d+) button "Far bin""#, &far, "e0");
    r.step("scroll back up", &["scroll", "top"], ok);
    r.step("drag to outside the window", &["drag", &part("Card three"), &far], ok);
    r.step("card set draggable on press landed", &["expect", "Took Card three"], ok);
    // Safari lets Wisply into a page after its first scripts, so the page complains once more.
    if r.safari {
        r.step("page complains again", &["js", "console.error('from the console'); 1"], ok);
    }
    r.step("console names the page's error", &["console"], |o, e| !e && o.contains("from the console"));
    r.step("cookies of the page", &["cookies"], |o, e| !e && o.contains("selftest"));
    if r.safari {
        r.cannot("pdf of the page", &["pdf"], "Safari makes a pdf only from its own menu");
    } else {
        r.step("pdf of the page", &["pdf"], |o, e| !e && o.contains("ok (PDF"));
    }
    strict_page(r, &at("strict"));
    r.step("close tools tab", &["close"], ok);
    r.step("close fixture tab", &["close"], ok);
    r.step("target back to decoy", &["snap"], |o, e| !e && o.contains("Second"));
    r.step("keep hands tab over", &["keep", decoy], |o, e| !e && o.contains("kept 1 tab"));
    r.step("kept tab left the group", &["tabs", "--all"], |o, _| listed(o, decoy, false));
    r.step("no tab match is an error", &["tabs", "-f", "zzq-no-such-tab"], |o, e| e && o.contains("no tab matches"));
    let thrown = r.step("throwaway tab", &["open", &at("second"), "--new"], |o, e| !e && o.contains("Second"));
    let tref = tab_ref(&thrown);
    r.step("open answers at once on a load alert", &["open", &at("alert")], |o, _| {
        (o.contains("dialog open") || o.contains("closed by the Wisply browser"))
            && (o.contains("on load") || o.contains("while it loads"))
    });
    r.step("dismiss load alert", &["dialog", "dismiss"], ok);
    r.step("open a slow page", &["open", &at("slow")], |o, e| {
        !e && o.contains("Slow page") && o.contains("(still loading)")
    });
    r.step("snap while loading", &["snap"], |o, e| !e && o.contains("(still loading)"));
    r.step("text while loading", &["text"], |o, e| !e && o.contains("Slow page") && o.contains("(still loading)"));
    let tabs = run(r.d, r.ctx, &["tabs"]);
    let lit = Regex::new(r"(?m)^(t\d+) L\d*[*a]* ")
        .map(|re| re.captures_iter(&tabs).filter_map(|c| c.get(1)).any(|m| m.as_str() != tref));
    let launched = r.ctx.desk.get("launched").and_then(|v| v.as_object()).is_some_and(|m| !m.is_empty());
    let next_door = elsewhere(r);
    if lit.unwrap_or(true) || launched || !next_door.is_empty() {
        let what = if next_door.is_empty() { "other Wisply tabs or launched apps" } else { &next_door };
        r.skip(&format!("done closes tabs (also open: {what})"));
        r.step("close throwaway tab", &["close", &tref], ok);
    } else {
        let probe = focus_probe(r);
        let out = r.step("done closes tabs", &["done"], |o, e| !e && o.starts_with("closed 1 tab"));
        if !out.starts_with("closed 1 tab") {
            r.row(format!("DIAG {:<26} | {probe}", "focus before done"));
        }
        r.step("done kept the kept tab", &["tabs", "--all"], |o, _| !listed(o, &tref, true) && listed(o, decoy, false));
    }
    r.step("close kept tab", &["close", decoy, "--force"], ok);
}

/// Seen twice on a Mac and never again in 590 tries: this says what the page looked like.
const LAID_OUT: &str = "JSON.stringify([location.href, document.readyState, matchMedia('print').matches, innerWidth, \
     innerHeight, ...[...document.querySelectorAll('h1,button')].map((e) => { const r = e.getBoundingClientRect(); \
     return [e.tagName, r.x, r.y, r.width, r.height, e.checkVisibility()] })])";

/// A page whose policy refuses `eval`.
fn strict_page(r: &mut Run, url: &str) {
    let out = r.step("open a strict page", &["open", url], |o, e| !e && o.contains("Strict page"));
    if !out.contains("Strict page") {
        let probe = run(r.d, r.ctx, &["js", LAID_OUT]);
        r.row(format!("DIAG {:<26} | {probe}", "page without its heading"));
    }
    r.step("snap on a strict page", &["snap"], |o, e| !e && o.contains("button \"Strict button\""));
    r.step("js on a strict page", &["js", "document.title"], |o, _| o.trim() == "Strict");
    r.step("js sees the page's variables there", &["js", "pageVar.list.map(x => x * 2)"], |o, _| o.trim() == "[2,4,6]");
    r.step("js statements there", &["js", "const v = 2; v * 3"], |o, _| o.trim() == "6");
    r.step("js await there", &["js", "await Promise.resolve(5)"], |o, _| o.trim() == "5");
    r.step("js as a function there", &["js", "(() => { const v = 5; return v; })()"], |o, _| o.trim() == "5");
    r.step("js error there names a next step", &["js", "throw new Error('boom')"], |o, e| {
        e && o.contains("Error: boom") && o.contains(" -> try: ")
    });
    r.step("js syntax error there answers at once", &["js", "1 +"], |o, e| e && o.contains("SyntaxError"));
    r.step("read on a strict page", &["text"], |o, e| !e && o.contains("Strict page"));
    r.step("click on a strict page", &["click", "Strict button"], ok);
    r.step("strict click landed", &["expect", "Strict clicked"], ok);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn own_tabs_are_told_from_the_users() {
        assert!(own_tab("t4 L*a Fixture - 127.0.0.1:5000"));
        assert!(own_tab("t12 L Second - 127.0.0.1:5000/second"));
        assert!(own_tab("t9 L2* Third"));
        assert!(!own_tab("t3 a Login - example.com"));
        assert!(!own_tab("t3 Lists of things - example.com"));
        assert!(!own_tab(""));
    }

    #[test]
    fn a_failed_check_shows_only_the_wrong_answers() {
        let part = |name, good, said: &str| (name, good, said.to_string());
        let good = [part("one", true, "ok\nmore"), part("two", true, "err: b")];
        assert_eq!(verdict(&good), (true, "ok / err: b".into()));
        let bad = [part("one", true, "ok\nmore"), part("two", false, "err: b\ne1 link"), part("three", false, "")];
        assert_eq!(verdict(&bad), (false, "two: err: b ; e1 link / three: ".into()));
    }

    #[test]
    fn tab_lines_tell_wisply_tabs_from_handed_over_ones() {
        let out = "t12 L2* Fixture - http://x\nt13 Second - http://y\nt14 La* Other";
        assert!(listed(out, "t12", true) && listed(out, "t13", false) && listed(out, "t14", true));
        assert!(!listed(out, "t1", false) && !listed(out, "t12", false));
    }
}
