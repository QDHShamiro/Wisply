//! `wisply db`: what is in the databases of a project, read and never changed.

use std::path::Path;

use wisply_core::{Call, Fail};
use wisply_db::Ask;

use super::ctx::Ctx;
use super::{Daemon, web};

const CHARS: usize = 8000;

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let cwd = Path::new(c.val("project").unwrap_or(&ctx.cwd)).to_path_buf();
    let max = c.val("max").map(str::parse::<usize>).transpose();
    let ask = Ask {
        cwd: &cwd,
        root: &wisply_db::root_of(&cwd),
        words: &c.pos,
        max: max.map_err(|_| Fail::hint("--max takes a number", "wisply db 1 \"select ...\" --max 100"))?,
        show: c.on("show"),
        full: c.on("full"),
    };
    let text = wisply_db::run(&ask).map_err(|no| Fail::hint(no.what, no.next))?;
    Ok(web::capped(d, ctx, &text, "db", None, CHARS))
}
