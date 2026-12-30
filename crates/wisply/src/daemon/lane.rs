use std::mem;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Instant;

use wisply_core::{Part, QUIET, Row};

use super::ctx::{Contexts, Ctx, now};
use super::{Daemon, Out, Pending, Req, Res, STOPPED, Work, config, panic_text, route, system, web};

const CLOSE_RETRY_S: f64 = 1.0;
const UNTIPPED: &[&str] = &[
    "codemode", "help", "ping", "version", "status", "stop", "abort", "keep", "config", "log", "do", "run", "routine",
    "routines", "learn", "selftest",
];
const TIP: &str = "tip: several steps go in one call: commands joined by ; (wisply fill ...; wisply click ...), or one wisply codemode --file x.js, written with your file tool, when a step depends on what an earlier one showed (wisply help codemode)";

fn logged(name: &str, sid: &str, code: i32) -> bool {
    !(name == "board" && sid == wisply_proto::WINDOW_SID && code == 0)
}

struct Wait {
    pending: Pending,
    req: Req,
    name: String,
}

pub fn work(d: &Daemon, jobs: &Receiver<Work>, mut ctxs: Contexts, main: bool) {
    let mut waits: Vec<Wait> = Vec::new();
    loop {
        let close_at = ctxs.next_closing().map(|t| Instant::now() + web::secs(t - now()));
        let next = waits.iter().map(|w| w.pending.due).chain(close_at).min();
        let got = match next {
            Some(due) => match jobs.recv_timeout(due.saturating_duration_since(Instant::now())) {
                Ok(work) => Some(work),
                Err(RecvTimeoutError::Timeout) => None,
                Err(RecvTimeoutError::Disconnected) => return,
            },
            None => match jobs.recv() {
                Ok(work) => Some(work),
                Err(_) => return,
            },
        };
        if let Some(Work::Job(req)) = got {
            if main && req.generation != d.generation() {
                let _ = req.reply.send(Res::new(1, STOPPED));
            } else {
                if main {
                    d.abort.store(false, Ordering::SeqCst);
                }
                ctxs.note_resets(d.hosts.resets());
                let sid = req.sid.clone();
                waits.extend(run(d, &mut ctxs, *req));
                ctxs.reset_but(d.hosts.resets(), Some(&sid));
            }
        }
        let (t, generation) = (Instant::now(), d.generation());
        let (due, later): (Vec<Wait>, Vec<Wait>) =
            waits.drain(..).partition(|w| w.pending.due <= t || w.req.generation != generation);
        waits = later;
        waits.extend(due.into_iter().filter_map(|w| poll(d, &mut ctxs, w)));
        close_due(d, &mut ctxs, &waits);
        if main {
            ctxs.save(&d.home, &d.hosts.epochs());
        }
    }
}

fn run(d: &Daemon, ctxs: &mut Contexts, mut req: Req) -> Option<Wait> {
    req.started = Instant::now();
    let raw = req.argv.first().cloned().unwrap_or_default();
    let quiet = QUIET.contains(&raw.to_lowercase().as_str());
    let ctx = ctxs.get(&req.sid);
    ctx.begin(req.secret.take(), mem::take(&mut req.cwd));
    if !quiet {
        ctx.closing = 0.0;
    }
    let done = panic::catch_unwind(AssertUnwindSafe(|| system::run_one(d, ctx, &req.argv)));
    ctx.secret = None;
    req.used = ctx.retried.take();
    req.cut += mem::take(&mut ctx.cut);
    let (out, code, name, stop) = match done {
        Ok(Ok((Out::Wait(pending), name))) => {
            ctx.fails.forget(&req.argv);
            return Some(Wait { pending, req, name });
        }
        Ok(Ok((Out::Text(text), name))) => {
            ctx.fails.forget(&req.argv);
            (text, 0, name, false)
        }
        Ok(Ok((Out::Stop(text), name))) => (text, 0, name, true),
        Ok(Err(fail)) if !fail.counted => (fail.text(), 1, raw, false),
        Ok(Err(fail)) => match ctx.fails.repeated(&req.argv, fail.text(), !quiet) {
            Ok(text) => (text, 1, raw, false),
            Err((wait, text)) => return Some(Wait { pending: Pending::said_after(wait, text), req, name: raw }),
        },
        Err(panic) => (format!("err: panic: {}", panic_text(&*panic)), 1, raw, false),
    };
    if name == "suggest" {
        let _ = req.reply.send(Res::new(0, if code == 0 { out } else { String::new() }));
        return None;
    }
    finish(d, ctx, req, &name, out, code, stop);
    None
}

fn poll(d: &Daemon, ctxs: &mut Contexts, mut wait: Wait) -> Option<Wait> {
    let ctx = ctxs.get(&wait.req.sid);
    if wait.req.generation != d.generation() {
        finish(d, ctx, wait.req, &wait.name, STOPPED.into(), 1, false);
        return None;
    }
    let last = Instant::now() >= wait.pending.deadline;
    let saved = (ctx.target.clone(), ctx.place.clone(), ctx.last_target.clone());
    ctx.image.clear();
    let polled = panic::catch_unwind(AssertUnwindSafe(|| (wait.pending.poll)(d, ctx, last)));
    (ctx.target, ctx.place, ctx.last_target) = saved;
    wait.req.cut += mem::take(&mut ctx.cut);
    let (out, code) = match polled {
        Ok(Ok(None)) if !last => {
            wait.pending.again();
            return Some(wait);
        }
        Ok(Ok(text)) => (text.unwrap_or_default(), 0),
        Ok(Err(fail)) => (fail.text(), 1),
        Err(panic) => (format!("err: panic: {}", panic_text(&*panic)), 1),
    };
    finish(d, ctx, wait.req, &wait.name, out, code, false);
    None
}

fn close_due(d: &Daemon, ctxs: &mut Contexts, waits: &[Wait]) {
    for sid in ctxs.closing_due(now()) {
        let busy = waits.iter().any(|w| w.req.sid == sid);
        let Some(ctx) = ctxs.find(&sid) else { continue };
        if busy {
            if ctx.closing > 0.0 {
                ctx.closing = now() + CLOSE_RETRY_S;
            } else {
                ctx.used = now();
            }
            continue;
        }
        ctx.closing = 0.0;
        if ctx.sid.is_empty() || !ctx.owned.is_empty() || ctx.launched_apps() {
            let _ = panic::catch_unwind(AssertUnwindSafe(|| web::cleanup_now(d, ctx, true)));
        }
    }
}

pub fn add_notes(d: &Daemon, ctx: &mut Ctx, out: &mut String) {
    let mut extra = mem::take(&mut ctx.notes);
    if !ctx.side {
        for event in d.hosts.take_events() {
            let quoted = event.split('"').nth(1).filter(|q| !q.is_empty() && event.matches('"').count() >= 2);
            if quoted.is_none_or(|q| !out.contains(&format!("\"{q}\""))) {
                extra.push(format!("! {event}"));
            }
        }
    }
    if !extra.is_empty() {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&extra.join("\n"));
    }
}

fn finish(d: &Daemon, ctx: &mut Ctx, req: Req, name: &str, mut out: String, code: i32, stop: bool) {
    if req.sid != wisply_proto::WINDOW_SID && wisply_proto::handoff(&out).is_none() {
        out = wisply_memory::scrub(&out);
    }
    system::watch(d, ctx, req.used.as_deref().unwrap_or(&req.argv), &out, code == 0);
    let lesson = super::memory::learn::after(d, ctx, name, &req.argv, code, &mut out);
    super::memory::warn::after(d, ctx, name, &req.argv, code, lesson, &mut out);
    if code == 0 && route::foreign(name) {
        out = route::ai_note(out);
    }
    // `--json` output is read by a program: a `!` line after it would break the parse.
    let json = code == 0 && req.argv.iter().any(|a| a == "--json");
    if json {
        ctx.notes.clear();
    } else {
        if code == 0
            && !QUIET.contains(&name)
            && !UNTIPPED.contains(&name)
            && ctx.tip_due(now() - req.recv.elapsed().as_secs_f64(), now())
            && codemode_on(d)
        {
            ctx.note(TIP);
        }
        add_notes(d, ctx, &mut out);
    }
    let stages: Vec<(&str, u64)> = ctx.steps.iter().map(|(step, ms)| (step.as_str(), *ms)).collect();
    let row = Row {
        name,
        argv: &req.argv,
        code,
        ms: req.started.elapsed().as_millis() as u64,
        out: &out,
        test: false,
        cut: req.cut,
        sid: &req.sid,
        id: &req.id,
        queued_ms: req.started.duration_since(req.recv).as_millis() as u64,
        stages: &stages,
        part: if req.step { Part::Step } else { Part::Own },
    };
    if logged(name, &req.sid, code) {
        d.log.write(&row);
    }
    let image = if code == 0 { mem::take(&mut ctx.image) } else { String::new() };
    ctx.image.clear();
    let _ = req.reply.send(Res { code, out, image, stop });
}

fn codemode_on(d: &Daemon) -> bool {
    config::on(&config::load(&d.home), "codemode")
}

#[cfg(test)]
mod tests {
    use super::logged;

    #[test]
    fn the_window_asking_for_its_board_stays_out_of_the_log() {
        assert!(!logged("board", wisply_proto::WINDOW_SID, 0));
        assert!(logged("board", wisply_proto::WINDOW_SID, 1));
        assert!(logged("board", "a-session", 0));
        assert!(logged("todo", wisply_proto::WINDOW_SID, 0));
    }
}
