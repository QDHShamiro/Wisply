//! `wisply refactor`: a new name in every place that means it, and whole functions replaced, added or deleted.

use std::path::{Path, PathBuf};

use wisply_code::{Ask, No, Rename};
use wisply_core::{Call, Fail};

use super::ctx::Ctx;
use super::{Daemon, web};

const USAGE: &str = "wisply refactor rename <name|Type.name> <new> | replace|insert|delete <name> | undo";
const CHARS: usize = 6000;

/// The project the caller stands in. Never the last used one: this command writes.
fn root(ctx: &Ctx, c: &Call) -> Result<PathBuf, Fail> {
    let place = c.val("project").unwrap_or(&ctx.cwd);
    wisply_memory::root_of(Path::new(place)).ok_or_else(|| {
        Fail::hint(format!("no project here ({place})"), "run it inside a project folder, or add --project <path>")
    })
}

/// The new code: as an argument, or from stdin.
fn code<'a>(c: &'a Call, name: &str) -> Result<&'a str, Fail> {
    let sub = &c.pos[0];
    let given = match c.pos.get(2..).unwrap_or_default() {
        [] => c.val("input"),
        [dash] if dash == "-" => c.val("input"),
        [text] => Some(text.as_str()),
        _ => return Err(Fail::hint("the code is one argument", format!("wisply refactor {sub} {name} \"<code>\""))),
    };
    given.ok_or_else(|| Fail::hint("the code is missing", format!("wisply refactor {sub} {name} <<'END' (code) END")))
}

fn fail(no: No) -> Fail {
    Fail::hint(no.what, no.hint)
}

pub fn run(d: &Daemon, ctx: &mut Ctx, c: &Call) -> Result<String, Fail> {
    let sub = c.pos.first().map(|w| w.to_lowercase()).unwrap_or_default();
    let name = c.pos.get(1).map(String::as_str).unwrap_or_default();
    if sub != "undo" && name.is_empty() {
        return Err(Fail::hint("what should change?", USAGE));
    }
    let root = root(ctx, c)?;
    let ask = Ask { home: &d.home, root: &root, name, file: c.val("file"), yes: c.on("yes") };
    let done = match (sub.as_str(), c.pos.len()) {
        ("rename", 3) => {
            let also: Vec<String> = c.val("also").into_iter().flat_map(|v| v.split(',')).map(String::from).collect();
            wisply_code::rename(&ask, &Rename { to: &c.pos[2], all: c.on("all"), also: &also, dry: c.on("dry") })
        }
        ("rename", _) => return Err(Fail::hint("a rename takes the old and the new name", USAGE)),
        ("replace", _) => wisply_code::replace(&ask, code(c, name)?),
        ("insert", _) => wisply_code::insert(&ask, code(c, name)?, c.on("before")),
        ("delete", 2) => wisply_code::delete(&ask),
        ("undo", 1) => wisply_code::undo(&d.home, &root),
        _ => return Err(Fail::hint(format!("refactor {}?", c.pos.join(" ")), USAGE)),
    };
    let text = done.map_err(fail)?;
    Ok(web::capped(d, ctx, &text, "refactor", None, CHARS))
}
