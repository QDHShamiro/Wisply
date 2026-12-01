use std::fs;
use std::path::Path;

use super::{Fact, Job, Row, Tool, said};
use crate::daemon::Daemon;
use crate::daemon::ctx::Ctx;

const CRATES: [&str; 10] =
    ["serde", "tokio", "regex", "hyper", "rusqlite", "clap", "anyhow", "tracing", "bytes", "futures"];
const MODS: [&str; 8] = ["cart", "checkout", "inventory", "pricing", "user", "coupon", "tax", "shipping"];
const DEPS: usize = 140;
const TESTS: usize = 320;
const HEAD: [&str; 14] = [
    "   Compiling shop v0.4.2 (/work/shop)",
    "warning: unused variable: `discount`",
    "  --> src/cart.rs:88:9",
    "   |",
    "88 |     let discount = price * 0.1;",
    "   |         ^^^^^^^^ help: if this is intentional, prefix it with an underscore: `_discount`",
    "   |",
    "   = note: `#[warn(unused_variables)]` (part of `#[warn(unused)]`) on by default",
    "",
    "warning: `shop` (lib test) generated 1 warning (run `cargo fix --lib -p shop --tests` to apply 1 suggestion)",
    "    Finished `test` profile [unoptimized + debuginfo] target(s) in 41.87s",
    "     Running unittests src/lib.rs (target/debug/deps/shop-5f0c1a2b3c4d5e6f)",
    "",
    "running 320 tests",
];
const RUSTC: &str = "/rustc/58cf8f9c35b355199727627d07ae34a4e2846d67/library";
const PANIC: [Frame; 2] = [
    ("std::panicking::panic_handler", "std/src/panicking.rs:679"),
    ("core::panicking::panic_fmt", "core/src/panicking.rs:75"),
];
const CALLED: Frame = ("core::ops::function::FnOnce::call_once", "core/src/ops/function.rs:250");
const THREAD: usize = 19_000;
const RTK_LOG: &str = "rtk log <file>";
const TAIL: [&str; 4] = [
    "",
    "test result: FAILED. 318 passed; 2 failed; 0 ignored; 0 measured; 0 filtered out; finished in 3.42s",
    "",
    "error: test failed, to rerun pass `--lib`",
];
const OMITTED: &str = "note: Some details are omitted, run with `RUST_BACKTRACE=full` for a verbose backtrace.";
const FACTS: [&str; 9] = [
    "pricing::tests::rounds_half_up",
    "coupon::tests::expired_coupon_is_rejected",
    "src/pricing.rs:212",
    "src/coupon.rs:77",
    "left: 1049",
    "right: 1050",
    "system time before epoch",
    "318 passed; 2 failed",
    "unused variable",
];

type Frame = (&'static str, &'static str);

struct Failing {
    at: usize,
    name: &'static str,
    file: &'static str,
    line: usize,
    column: usize,
    opens: usize,
    via: &'static [Frame],
    said: &'static [&'static str],
}

const FAILS: [Failing; 2] = [
    Failing {
        at: 57,
        name: "pricing::tests::rounds_half_up",
        file: "src/pricing.rs",
        line: 212,
        column: 9,
        opens: 209,
        via: &[
            ("core::panicking::assert_failed_inner", "core/src/panicking.rs:448"),
            ("core::panicking::assert_failed", "core/src/panicking.rs:403"),
        ],
        said: &["assertion `left == right` failed", "  left: 1049", " right: 1050"],
    },
    Failing {
        at: 203,
        name: "coupon::tests::expired_coupon_is_rejected",
        file: "src/coupon.rs",
        line: 77,
        column: 14,
        opens: 75,
        via: &[("core::result::unwrap_failed", "core/src/result.rs:1867")],
        said: &["called `Result::unwrap()` on an `Err` value: Clock(\"system time before epoch\")"],
    },
];

fn panic_of(f: &Failing) -> Vec<String> {
    let own = format!("shop::{}", f.name);
    let library = |(name, at): &Frame| ((*name).to_string(), format!("{RUSTC}/{at}"));
    let mut frames: Vec<(String, String)> = PANIC.iter().chain(f.via).map(library).collect();
    frames.push((own.clone(), format!("./{}:{}", f.file, f.line)));
    frames.push((format!("{own}::{{{{closure}}}}"), format!("./{}:{}", f.file, f.opens)));
    frames.extend([library(&CALLED), library(&CALLED)]);
    let mut out = vec![
        format!("---- {} stdout ----", f.name),
        String::new(),
        format!("thread '{}' ({}) panicked at {}:{}:{}:", f.name, THREAD + f.at, f.file, f.line, f.column),
    ];
    out.extend(f.said.iter().map(|s| (*s).to_string()));
    out.push("stack backtrace:".into());
    for (n, (name, at)) in frames.iter().enumerate() {
        out.push(format!("  {n:>2}: {name}"));
        out.push(format!("             at {at}"));
    }
    out.extend([OMITTED.to_string(), String::new()]);
    out
}

pub fn fixture() -> String {
    let mut out: Vec<String> =
        (0..DEPS).map(|i| format!("   Compiling {}-{i} v1.{}.{}", CRATES[i % CRATES.len()], i % 9, i % 7)).collect();
    out.extend(HEAD.map(String::from));
    out.extend((0..TESTS).map(|i| match FAILS.iter().find(|f| f.at == i) {
        Some(f) => format!("test {} ... FAILED", f.name),
        None => format!("test {}::tests::case_{i:03} ... ok", MODS[i % MODS.len()]),
    }));
    out.extend(["", "failures:", ""].map(String::from));
    out.extend(FAILS.iter().flat_map(panic_of));
    out.push("failures:".into());
    out.extend(FAILS.iter().map(|f| format!("    {}", f.name)));
    out.extend(TAIL.map(String::from));
    out.join("\n") + "\n"
}

pub fn facts() -> Vec<Fact> {
    FACTS.iter().map(|f| Fact::text(f)).collect()
}

fn rtk_rows(rtk: &Tool, path: &str, facts: &[Fact]) -> (Vec<Row>, bool) {
    let print: &[&str] = if cfg!(windows) { &["cmd", "/C", "type"] } else { &["cat"] };
    let mut rows = Vec::new();
    for mode in ["err", "test"] {
        let args: Vec<&str> = [mode].into_iter().chain(print.iter().copied()).chain([path]).collect();
        rows.extend(rtk.row(&format!("rtk {mode} <command>"), &args, None, facts));
    }
    let asked = || rtk.run(&["log", path], None);
    let (first, again) = (asked(), asked());
    let steady = first.as_ref().map(|f| &f.0) == again.as_ref().map(|a| &a.0);
    rows.extend(first.and_then(|(out, ms)| rtk.told(RTK_LOG, &out, ms, facts)));
    (rows, steady)
}

pub fn job(d: &Daemon, ctx: &mut Ctx, base: &Path, alone: bool) -> Job {
    let (text, facts) = (fixture(), facts());
    let input = format!("a cargo test run, {} lines, {} of {TESTS} tests fail", text.lines().count(), FAILS.len());
    let mut job = Job::new("long log", input, facts.len());
    job.rows.push(Row::hand("read the whole log", &text, &facts));
    let file = base.join("cargo-test.log");
    if let Err(e) = fs::write(&file, &text) {
        job.notes.push(format!("could not write {} ({e})", file.display()));
        return job;
    }
    let path = file.to_string_lossy().into_owned();
    let path = if cfg!(windows) { path.replace('/', "\\") } else { path };
    match said(d, ctx, &["squeeze", &path]) {
        Ok((out, ms)) => job.rows.push(Row::wisply("wisply squeeze <file>", &out, ms, &facts)),
        Err(e) => job.notes.push(format!("wisply squeeze failed ({e})")),
    }
    if let Some(rtk) = Tool::find("rtk", alone) {
        let (rows, steady) = rtk_rows(&rtk, &path, &facts);
        job.rows.extend(rows);
        job.notes.push(format!(
            "rtk {} read the printed log here; its own cargo mode needs a real run and is measured in the test run job",
            rtk.version
        ));
        if !steady {
            job.notes.push(format!("{RTK_LOG} gave another answer when asked a second time, so its row moves per run"));
        }
    }
    job
}
