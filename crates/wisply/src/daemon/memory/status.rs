use wisply_core::{Call, Fail};
use wisply_memory::{now, oneline};

use super::super::ctx::Ctx;
use super::super::route::later;
use super::super::{Daemon, config, game};
use super::{chain, embed, first, index, learner, projects, with_store};

const MEMORY_HELP: &str = "wisply memory [learn | on | off | before | lessons | unlearn <n> | tidy [--apply] | bench | slim [--dry|--undo]] | search: wisply recall \"words\"";
const FIX_CHARS: usize = 80;

pub fn memory(d: &Daemon, ctx: &Ctx, c: &Call) -> Result<String, Fail> {
    let sub = c.pos.first().map(|s| s.to_lowercase()).unwrap_or_default();
    match sub.as_str() {
        "" => status(d),
        "on" | "off" => {
            config::command(&d.home, &["memory".into(), sub.clone()])?;
            Ok(format!("memory {sub}"))
        }
        "lessons" => lessons(d),
        "unlearn" => unlearn(d, c),
        "tidy" => tidy(d, c),
        "learn" => learn(d),
        "before" => first::before(d, ctx),
        "slim" => projects::slim(d, ctx, c),
        "search" | "find" | "recall" => {
            super::recall(d, ctx, &Call { name: "recall".into(), pos: c.pos[1..].to_vec(), flags: c.flags.clone() })
        }
        "import" | "model" => Err(later(&format!("memory {sub}"))),
        _ => Err(Fail::hint(format!("unknown memory command '{sub}'"), MEMORY_HELP)),
    }
}

fn status(d: &Daemon) -> Result<String, Fail> {
    let on = config::on(&config::load(&d.home), "memory");
    let (c, indexed, learned) = with_store(d, |s| Ok((s.counts()?, s.meta("vault_indexed")?, s.lessons()?.len())))?;
    let mut lines = vec![format!(
        "memory {}: {} notes ({} with vectors), {} open to-dos, {} session summaries, {} sessions to learn",
        if on { "on" } else { "off" },
        c.notes,
        c.vecs,
        c.todos,
        c.summaries,
        c.queued
    )];
    lines.push(format!("model: {}", embed::status(&d.home)));
    lines.push("learns with, in this order (wisply config memory_chain):".into());
    lines.extend(chain::report(&d.home));
    let private = chain::private_words(&d.home).len();
    if private > 0 {
        lines.push(format!("{private} private words: those sessions learn only on this PC (memory_private)"));
    }
    let st = learner::state();
    if !st.last.is_empty() {
        lines.push(format!("last: {} ({} notes learned since the start)", st.last, st.learned));
    }
    if !st.error.is_empty() {
        lines.push(format!("learner problem: {}", super::chain::brief(&st.error)));
    }
    let learning = c.queued > 0 && only_local(&d.home);
    let game = if learning { game::running() } else { String::new() };
    if learning && !game.is_empty() {
        lines.push(format!("learning waits: {game} runs"));
    }
    let stop = index::embed_stop();
    if c.vecs < c.notes && !stop.is_empty() {
        lines.push(format!("vectors wait: {stop}"));
    }
    if let Some(t) = indexed.and_then(|v| v.parse::<f64>().ok()) {
        lines.push(format!("vault and Claude memory indexed {} ago", wisply_core::ago((now() - t).max(0.0) as u64)));
    }
    let problem = index::problem();
    if !problem.is_empty() {
        lines.push(format!("problem: {problem}"));
    }
    if learned > 0 {
        lines.push(format!("{learned} learned fixes (wisply memory lessons)"));
    }
    let db = d.home.join("memory").join("memory.db");
    lines.push(format!("kept on this PC only ({}) | {MEMORY_HELP}", db.display().to_string().replace('\\', "/")));
    Ok(lines.join("\n"))
}

fn only_local(home: &std::path::Path) -> bool {
    let links = chain::links(home);
    links.iter().any(|p| p.local) && !links.iter().any(|p| !p.local && chain::blocked(home, p).is_none())
}

fn learn(d: &Daemon) -> Result<String, Fail> {
    with_store(d, |s| s.sessions_retry_all())?;
    let queued = with_store(d, |s| s.counts())?.queued;
    let local = queued > 0 && only_local(&d.home);
    let game = if local { game::running() } else { String::new() };
    if !game.is_empty() {
        return Ok(format!(
            "{queued} sessions wait: {game} runs and the model is on this computer (wisply memory shows the state)"
        ));
    }
    index::learn_now();
    Ok(format!("learning {queued} sessions in the background (wisply memory shows the state)"))
}

fn lessons(d: &Daemon) -> Result<String, Fail> {
    let all = with_store(d, |s| s.lessons())?;
    if all.is_empty() {
        return Ok("no learned fixes yet (one is kept when a command fails and another works right after)".into());
    }
    let mut lines = vec![format!("{} learned fixes (wisply memory unlearn <n> drops one):", all.len())];
    for (i, l) in all.iter().enumerate() {
        let place = if l.target.is_empty() { String::new() } else { format!(" on {}", l.target) };
        let times = if l.ups > 1 { format!(", {}x", l.ups) } else { String::new() };
        let fix = oneline(&l.fix, FIX_CHARS);
        lines.push(format!("  {} {}{place}: {} -> `wisply {fix}`{times}", i + 1, l.cmd, l.kind));
    }
    Ok(lines.join("\n"))
}

fn unlearn(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let all = with_store(d, |s| s.lessons())?;
    let pick = c.pos.get(1).and_then(|n| n.parse::<usize>().ok()).filter(|n| (1..=all.len()).contains(n));
    let Some(n) = pick else {
        let which: String =
            if all.is_empty() { "no learned fixes to drop".into() } else { format!("which fix? 1 to {}", all.len()) };
        return Err(Fail::hint(which, "wisply memory lessons"));
    };
    let l = &all[n - 1];
    with_store(d, |s| s.unlearn(&l.sig))?;
    Ok(format!("dropped fix {n}: {} {} -> `wisply {}`", l.cmd, l.kind, oneline(&l.fix, FIX_CHARS)))
}

fn tidy(d: &Daemon, c: &Call) -> Result<String, Fail> {
    let apply = c.on("apply");
    let t = with_store(d, |s| s.tidy_projects(apply))?;
    let verb = if apply { "got" } else { "would get" };
    let tail = if apply { "" } else { " (wisply memory tidy --apply writes it)" };
    Ok(format!(
        "{} projectless notes {verb} a project from the files they touched, {} stay global{tail}",
        t.derived, t.global
    ))
}
