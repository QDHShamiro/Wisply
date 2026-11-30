use std::fs;
use std::path::Path;
use std::process::Command;

use super::{Fact, Job, Row, TOOL_WAIT, Tool, said};
use crate::daemon::Daemon;
use crate::daemon::ctx::Ctx;
use crate::daemon::media::tools;

const NAME: &str = "test run";
const AREAS: usize = 6;
const CASES: usize = 50;
const OWN_TESTS: usize = 5;
const FAILING: usize = 2;
const RTK_MODES: [&[&str]; 3] = [&["cargo", "test"], &["test", "cargo", "test"], &["err", "cargo", "test"]];
const MANIFEST: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n";
const HALF_UP: &str = "assert_eq!(round_cents(10495), 1050);";
const REJECTED: &str = "assert!(expired(-1).expect(CLOCK));";
const LIB: &str = r#"pub mod coupon;
pub mod pricing;

pub fn cart_total(price: u64) -> u64 {
    let discount = price / 10;
    price
}

#[cfg(test)]
mod tests {
    #[test]
    fn cart_adds_up() {
        assert_eq!(super::cart_total(10), 10);
    }
}
"#;
const PRICING: &str = r#"pub fn round_cents(tenths: u64) -> u64 {
    tenths / 10
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_down() {
        assert_eq!(round_cents(10494), 1049);
    }

    #[test]
    fn rounds_half_up() {
        assert_eq!(round_cents(10495), 1050);
    }
}
"#;
const COUPON: &str = r#"#[derive(Debug)]
pub enum CouponError {
    Clock(&'static str),
}

pub fn expired(now: i64) -> Result<bool, CouponError> {
    if now < 0 {
        return Err(CouponError::Clock("system time before epoch"));
    }
    Ok(now > 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLOCK: &str = "the clock is readable";

    #[test]
    fn fresh_coupon_is_fine() {
        assert!(!expired(5).expect(CLOCK));
    }

    #[test]
    fn expired_coupon_is_rejected() {
        assert!(expired(-1).expect(CLOCK));
    }
}
"#;

pub fn tests() -> usize {
    AREAS * CASES + OWN_TESTS
}

fn lib() -> String {
    let mods: String = (0..AREAS).map(|n| format!("pub mod area{n};\n")).collect();
    mods + LIB
}

fn area(n: usize) -> String {
    let by = n + 2;
    let tests: String = (0..CASES)
        .map(|i| {
            format!(
                "\n    #[test]\n    fn case_{i:02}() {{\n        assert_eq!(super::scale({i}), {});\n    }}\n",
                i * by
            )
        })
        .collect();
    format!("pub fn scale(n: u64) -> u64 {{\n    n * {by}\n}}\n\n#[cfg(test)]\nmod tests {{{tests}}}\n")
}

pub fn sources() -> Vec<(String, String)> {
    let mut out = vec![
        ("Cargo.toml".to_string(), MANIFEST.to_string()),
        ("src/lib.rs".to_string(), lib()),
        ("src/pricing.rs".to_string(), PRICING.to_string()),
        ("src/coupon.rs".to_string(), COUPON.to_string()),
    ];
    out.extend((0..AREAS).map(|n| (format!("src/area{n}.rs"), area(n))));
    out
}

fn line_of(text: &str, mark: &str) -> usize {
    text.lines().position(|l| l.contains(mark)).map_or(0, |n| n + 1)
}

pub fn facts() -> Vec<Fact> {
    vec![
        Fact::text("pricing::tests::rounds_half_up"),
        Fact::text("coupon::tests::expired_coupon_is_rejected"),
        Fact::place("pricing.rs", line_of(PRICING, HALF_UP)),
        Fact::place("coupon.rs", line_of(COUPON, REJECTED)),
        Fact::text("left: 1049"),
        Fact::text("right: 1050"),
        Fact::text("system time before epoch"),
        Fact::text(&format!("{} passed; {FAILING} failed", tests() - FAILING)),
        Fact::text("unused variable"),
    ]
}

fn write(shop: &Path) -> std::io::Result<()> {
    fs::create_dir_all(shop.join("src"))?;
    sources().iter().try_for_each(|(path, text)| fs::write(shop.join(path), text))
}

fn settled(tool: &Tool, args: &[&str], shop: &Path) -> Command {
    let mut cmd = tool.command(args, Some(shop));
    cmd.env("CARGO_TARGET_DIR", shop.join("target")).env_remove("RUST_BACKTRACE");
    cmd
}

pub fn job(d: &Daemon, ctx: &mut Ctx, base: &Path, alone: bool) -> Job {
    if alone {
        return Job::skip(NAME, "it starts cargo, and --alone starts no other tool");
    }
    let Some(cargo) = Tool::find("cargo", false) else { return Job::skip(NAME, "cargo is not installed") };
    let shop = base.join("shop");
    if let Err(e) = write(&shop) {
        return Job::skip(NAME, format!("could not write the test project ({e})"));
    }
    if let Err(e) = tools::run_cmd(settled(&cargo, &["test"], &shop), TOOL_WAIT) {
        return Job::skip(NAME, e.msg);
    }
    let run = match tools::run_merged(settled(&cargo, &["test"], &shop), TOOL_WAIT) {
        Ok(run) => run,
        Err(e) => return Job::skip(NAME, e.msg),
    };
    let facts = facts();
    let hand = Row::hand("cargo test", &run.out, &facts);
    if !hand.lost.is_empty() {
        return Job::skip(NAME, format!("cargo test printed something else here, without: {}", hand.lost.join(", ")));
    }
    let lines = run.out.lines().count();
    let input = format!(
        "cargo test in a small project, {FAILING} of {} tests fail, {lines} lines (cargo {})",
        tests(),
        cargo.version
    );
    let mut job = Job::new(NAME, input, facts.len());
    job.rows.push(hand);
    let file = base.join("cargo-test-run.log");
    let path = file.to_string_lossy().into_owned();
    let squeezed = fs::write(&file, &run.out)
        .map_err(|e| e.to_string())
        .and_then(|()| said(d, ctx, &["squeeze", &path, "--name=cargo"]));
    match squeezed {
        Ok((out, _)) => job.rows.push(Row { ms: None, ..Row::wisply("wisply squeeze -- cargo test", &out, 0, &facts) }),
        Err(e) => job.notes.push(format!("wisply squeeze failed ({e})")),
    }
    if let Some(rtk) = Tool::find("rtk", false) {
        for mode in RTK_MODES {
            job.rows.extend(rtk.untimed(&format!("rtk {}", mode.join(" ")), settled(&rtk, mode, &shop), &facts));
        }
        job.notes.push(format!("rtk {} ran cargo test again for each of its rows", rtk.version));
    }
    job.notes.push(
        "no ms here: every way holds a whole cargo test run, and that swings by more than the tools differ".into(),
    );
    job.notes.push(
        "a real run: the order of the tests, paths and the Rust version differ per run and computer, so these \
         numbers move a little"
            .into(),
    );
    job
}
