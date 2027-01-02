use std::path::Path;
use std::sync::Arc;

use wisply_core::{
    Call, Fail, Flag, INTERNAL, OUT_CHARS, ago, built_later, listing, parse, same, stats, unknown, wants_help,
};

use super::ctx::Ctx;
use super::{Daemon, Out, VERSION, config, media, route, web};

const HELP: &str = concat!(
    "wisply ",
    env!("CARGO_PKG_VERSION_MAJOR"),
    ".",
    env!("CARGO_PKG_VERSION_MINOR"),
    " <command> [args]   browser, desktop apps, video and memory for AI agents
refs: e12 web element | t77 tab | w3 window | d5 app element

web     open <url> [-n] [-f \"a|b\"] [--text]   snap [-f \"a|b\"] [-s css|ref] [--all] [--full] [--diff] [--links]   text [-f txt] [--links]
        click <ref|\"text\"> [--yes] [--force]   fill \"Label=value\" ... [--submit]   search [site] \"words\"
        read <url|file> [-q \"question\"] [-f \"a|b\"] (a page as clean text, pdf too, mostly without the browser; -q gives only the parts that answer)
        type <ref> <text> [--env VAR] [--append]   press <keys>   select <ref> <option>
        check <ref> [off]   hover <ref>   drag <ref> <ref>   scroll [ref|up|down] [--until \"text\"]
        wait <\"text\"|url:x|ms|ref> [--gone] [--reload 15s --timeout 10m] (\"a|b\" = either)   expect <\"text\"|url:x> [--gone]
        shot [ref] [--marks] [--out page.png] (picture of the tab)   fetch <url> [--pick a.b]   js <code|--file f>
        dismiss   viewport [WxH|reset]
        upload [ref] <file>   tabs [-f x] [--all]   tab <id>   close [id]   back   forward   reload   table <ref|css>
        dialog accept|dismiss [text]   downloads   console   net [n] [-f x] (JSON the page loaded)
        pdf [--out page.pdf] [--landscape]   cookies [url] [--values]   storage [--values] (localStorage and sessionStorage)
        proof start [name] | proof stop | proof status | proof cancel | proof review [folder] [--model opus] (video, a screenshot per step and the page errors of a browser test in one folder; review lets a second AI judge it)
        test start <name> <url> | test stop | test run [name] | test accept <name> (click through a page of your project once, then Wisply checks it after every change: test help)
        tools   call <tool> '{json}' [--yes] (WebMCP)
        research \"question\" [\"same in English\" ...] [--quick|--deep] [--site host] [--since 2026|30d] [--fresh] (the sentences that answer, from the web, code and package sites, no AI)
        docs <library>[@version] [\"question\"] [--from npm|pip|cargo|maven|go] [--max N] [--offline] (in your project's version)
apps    windows   focus <w3|app:Name>   launch <app|uri|file> [--yes]   close <w3>   clip [set \"text\"]   shot w3|screen --seconds 10 (mp4)
        snap|click|type|press|scroll|drag|read|shot ... w3 (or app:Name)   wait \"text\" --on app [--gone]
chats   unread [w5]   inbox <w5|\"@Name\"> [--from name] [--timeout 10m]   reply <w5|\"@Name\"> \"text\" [--wait] [--yes]
video   watch <link|file|e40> [more links] [\"question\"] [--from 1:00 --to 2:00] [--at 0:10,0:20] [--slow] [--region hotbar|10,80,40,20] [--text] [--full] [--count n] [--fps n] [--frames]
        watch <link> <mine.mp4> --compare [--from 7:19,0:00] [--to 7:30] (the same moments of both under each other)
        listen <link|file|e40> [\"question\"] [--from --to] [--live] [--lang de] [--local]   shot --ask \"question\"
memory  recall \"words\" [--all] [--max n] | recall group:<name> [\"words\"] | recall <id> [<id>...]   remember \"fact\" [--kind k] [--group a,b] [--pin] [--replace #id] [--also]   forget <id>
        pins [add|drop <id>] [--suggest] (up to 10 pinned rules per project, shown at session start)
        group | group <name> [<ids> | --match \"words\"] [--drop] (a note can be in several groups, its project folder counts as one; a misspelled name takes the closest group, no hit inside searches everywhere)
        todo [--all] | todo add \"task\" [--list name] [--doing] | todo done|doing|drop|open <id> [note] | todo note <id> \"text\"
        todo add \"task\" [--kind bug|feature|task|idea] [--prio high|mid|low] [--project p] | todo wait <id> restart|you | todo prio|kind <id> <value> | todo undo <id>
        bug add <server> \"what is broken\" [--prio high] | bug [server]   list [--server s] [--kind k] [--warn] [--done] | list servers | list check [server] | list ignore <id> | list accept|reject <id> (one list in wisply ui: bugs, features, tasks, ideas, server logs)
        memory [learn|on|off]   memory lessons | memory unlearn <n> (fixes learned from failed commands)   memory tidy [--apply] (projectless notes get a project)
        memory slim [--dry|--undo] [--dir d] (project lines of Claude's MEMORY.md move to PROJECTS.md, Wisply names the matching ones when a project comes up)
        memory (who learns: config memory_chain gemini,groq,openrouter,local, in order; a busy one pauses, the next takes over)   config memory_private \"word, word\" (those sessions never go to a cloud)
        memory bench [freeze | run | compare <old> <new> | open | judge] (measures the search on a frozen copy)
        wiki [all] | wiki sort (files the clear drafts, joins twins) | wiki accept <n> [folder] | wiki drop <n>|empty | wiki show <n>
        pyramid [\"goal\"] | pyramid ok \"goal | check\" (a new build task: notes, known answers and examples in one call; ok = goal and check agreed; in Claude Code edits wait for research and the user's answers, config pyramid off)   example [\"words\"] | example add <file|url|\"text\"> [\"why\"] | example rm <id> (what a good result looks like to the user; praise keeps one too)
        code <name|\"what it does\"> [--max n] [--project p] | code outline <file> | code body <Type.name> | code callers <name> | code path <from> <to> | code impact [--base main] [--tests] (the code map: where a name is defined and used, one method instead of the file)
        db (the databases this project knows, from its files and settings)   db <which> (tables, columns, row counts)   db <which> <table>   db <which> \"select ...\" [--max n] [--full] [--show] (reads only: SQLite, Postgres, MySQL, MariaDB; Redis: db <which> \"player:*\" | <key> | hget <key> <field>; which = number, name, file or address, not needed when there is one)
        refactor rename <name|Type.name|function.variable> <new> [--file p[:line]] [--all] [--also path:line,...] [--dry] (every place that means it; doubtful ones, comments and texts are listed, not changed)
        refactor replace|insert <name> [\"code\"] [--before] (else the code comes on stdin)   refactor delete <name>   refactor undo (takes the last change back)   [--yes] skips the checks
        ui (a window: projects, notes, to-dos, graph, what each session does; on Windows also in the Start menu as Wisply)
        graph | graph use <name> | graph new <name> [from=<design>] look=hole|galaxy|plain colors=#ff7a1f,#ffe014 accent=#ff6a1a background=#120806 size=1 glow=1.4 motion=1 dust=1 | graph set <name> key=value | graph show|rename|delete <name> (designs of the graph in the window; a new one shows at once and stays on this PC)
keys    keys [site] [-f x]   keys add <site> \"ctrl+k=what\"   keys rm <site> <key>
cleanup done [--quiet]   keep [t]   config cleanup on|off
browser browser [status] | browser show | browser hide | browser use auto|wisply|brave|safari|<name> (Wisply's own light browser runs hidden and closes after 5 idle minutes; show brings its window up)
        browser list (every known browser and where it is) | browser add <name> <program> [extensions-page] (any other Chromium browser, see docs/browsers.md)
        login [url] [--as user] (signs in from the vault, or opens the window so you sign in once and Wisply keeps it) | login list | login sync (copies every login from your open browser at once) | login forget <site> [user] | login import [passwords.csv] (no file: your newest browser password export in Downloads) | login copy <url> (takes the cookies from your open browser)
        bench browsers (own browser against your other one: memory, speed, same results on 10 pages)
system  status   channels   stop   abort   config [key value]   log [n] | log stats [n]   version
        wait ci [--pr N|--branch B|--sha S] [--repo o/r] [--timeout 30m] (one green/red line)   wait until \"<command>\" [--every 5s --timeout 10m]
        archive | archive find \"<words>\" | archive get <n> (every chat, code run and saved output, packed small, kept for good with passwords masked; archive sync, archive move <folder>, config archive off)
        more <ref> (a squeezed tool output in full, --lines a-b, --grep \"word|other\")
        squeeze <file> | <command> 2>&1 | wisply squeeze (keeps the lines of a long output that matter, the rest goes to a file)
        peek <file|folder> ... [--head 10] [--outline] (size, lines and read advice for many files in one call, before reading them)
        progress [<percent> | <done>/<total>] [\"what you are doing\"] | progress show [--color] [--ascii] | progress clear (how far the task is, shown in the status line; plan tools are noted by themselves)
        call ask \"<question>\" [--choices ja,nein] [--wait 300] (rings the user free via ntfy, blocks until the answer, prints it) | call notice \"<text>\" | call away on|off | call briefing | call setup | call hook-config (a free way for any AI to call the user, help: call help)
        local [status] | local get [--only llm|asr|embed|talk] | local stop | local rm [--yes] (small models on this PC: call understands free answers, voice listens without the cloud, embed lets recall search by meaning, talk hears spoken orders at once; about 0.9 GB, runs only while needed)
        kit | kit add <name> \"what it does\" [--file script | --rust file.rs|cargo-folder] [--replace] -- <program> [args with {1} {all} {file} {exe}] | kit run <name> [args] | kit show|rm <name> (tools of your own, kept for this user: every session and every AI runs them)
        skill | skill find <words> [--web] | skill new <name> \"what it does, use when ...\" --file text.md | skill add <folder> | skill get <owner/repo/path> | skill check <folder or name> | skill rm <name> (finds, builds, checks and installs skills for every AI on this PC)
        skill sync [--dry] (the skills Wisply keeps and the ones used 2+ times in 30 days get their newest copy in every AI, a backup first; runs every 10 min, config skill_sync off stops it)
        secure [folder|domain|file.jar|file.apk|file.exe] [--history] [--no-deps] [--json] (keys, vulnerable dependencies, risky code, headers of your own sites; not while a game runs)
        secure allow <domain> [--remove]   secure fix [folder] [--with claude|codex] (FIX.md + branch secure/fix-date, re-checks, never commits)
        slop [folder|file|domain] [--text \"draft\" --as mail|social|readme|doc|slide|web] [--skip id,id] [--fail-on high] [--json] (what makes sites, code, documents, texts, images and videos look AI-made, plus security and speed holes; score 0-100)
        slop <domain> [--perf] [--attack] (live: page, bundles, keys; --attack tests Supabase/Firebase rules and CORS of allowed sites only)   slop rules [word]
        think <step> (finds, fixes and proves improvements without AI; wisply think help lists the steps)
        headless [start|stop|status|install] (a browser without a window for servers and CI; install fetches Chrome for Testing)
        update [<version>|--check|--plugins|--rollback] (installs the newest release, or that version and the Claude/Codex plugin by itself in the background; config update auto|notify|off)
        setup [--manual|--undo|--off [names]] [--no-search] [--no-phone] [--register] [browser] | setup --questions [all] | setup --answers \"name=Max\" \"language=German\" ...   install <app>   uninstall [--purge] (setup: first run on a PC, does it all: daemon, browser extension, MCP entry, Claude Code allow rules + the Wisply block in CLAUDE.md (and AGENTS.md), every AI app it finds, tools, doctor fixes, self-test; --questions prints as JSON what to ask the user first and changes nothing, --answers does the setup with what they said; --undo takes the last setup back, --off lists or switches off other tools that do the same as Wisply, --manual only copies and registers; install adds Wisply to an AI app: claude-desktop, codex, cursor, gemini, vscode, windsurf, cline, roo, lmstudio, antigravity; the user runs install and uninstall in a terminal; setup --models on|off, same as config models, splits Claude Code into Sonnet to code, Opus to advise and Haiku to search)
        doctor [--fix] | doctor ai [<app>] [--fix|--undo] (checks the install, tools and AI apps; --fix repairs what it can)
        doctor score [--fix | yes <key|all> | no <key> | ask <key> | undo <key>] (is everything set up right, 0-100, with what to do for the rest; --fix repairs what is safe, yes what needs the user's yes, no leaves it for good; runs once a day while nobody is there, config setup_check off stops it)
        lean | lean apply <skills|connectors|tools|helpers|memory|effort|compact|cache|texts|all> | lean undo [group] | lean report | lean check (makes Claude Code cheaper from your last 14 days: idle skills and connectors, effort, compact window, long texts; it asks nothing and changes nothing until apply, and undo puts every key back)
        bench | bench --real | bench stack [--alone] [--md] [--net] (tokens and ms of the page commands; stack measures every job by hand, with wisply and with rtk or graphify when installed, and checks which facts each answer keeps)   selftest
        pupil hear <file> [--only speech|sound] | pupil watch|info|captions <YouTube link> | pupil chat|ask|status|stop (local models for video, sound and chat, nothing leaves the PC; wisply pupil lists every part)
        lint|safe \"<prompt>\" [--log] | lint --list (words in a prompt that trip AI filters)   review|analyze \"<goal>\" [--file f] (ideas from a free cloud model, else a local one)
        statusline [on [--force] | off | status | set <segment> on|off | preview [<columns>]] (the Claude Code status line: branch, PR, tokens, limits, task)
        credits [on|off [provider] | key [provider] [--clipboard] | key [provider] rm | budget [provider] <usd> | spent [provider] <usd> | price <provider> <in> <out> | plan <usd>] (use a prepaid API credit first in the runs Wisply starts, up to the monthly budget you set, then your plan; shows what is left and the weekly plan percent; only the user sets keys)
        pc (checks this PC: score and the 3 biggest slowdowns; fix <n>|all, clean [--dry], startup [off|on <n>], game, afk|play|auto, net [host], disk, updates, on|off, log [n])
        insight | insight add \"title | why | proof\" | insight list | insight sessions (reads the command log of AI sessions: errors, slow commands, token eaters, lessons; Wisply apps and one-session loops are named apart; each real finding goes to the user as a proposal in wisply ui under Improvements)
        agents [--all] [--json] (every Claude session: running, waiting, done, limit, tokens, cost estimate; resumes limit-stopped background sessions once after the reset) | agents tidy (sessions waiting over a day, by folder) | agents stop <id>[,<id>] | agents say <id> \"text\"
        agents start <name> --file task.md [--model haiku|sonnet|opus] [--effort low|medium|high] [--dir folder] [--max n] (a helper session of yours, 3 at once) | agents wait [name ...] [--timeout 600] (until done or one asks) | agents screen|ask|yes|pick <name> [\"answer\"|<n>] | agents set <name> [--model m] [--effort e] [--mode plan] [--ultracode on|off] [--account <id>] (one running session, not your defaults; another Claude account keeps the talk, ids: agents ai; at a full limit wisply config agents_switch ask|auto|off) | agents fork <name> (a second session that knows the same talk) | agents tasks|changes <name> | agents hide <name>|--done | agents reopen <name>
        agents ai [--fresh] (the AI programs that can run sessions: Claude, Codex, Kiro and more, ready or not signed in) | agents ai <id> --default|--model=m|--effort=e|--mode=m | agents ai add <id> --name=N --exe=program [--args=\"acp\"] (any program that speaks ACP) | agents ai remove <id> | agents ai account <id> --name=\"Work\" (one more login of the same AI, signed in on the page of the AI programs; a session with it: agents open --ai=<id of the account>) | agents open [\"first message\"] --ai=<id> --dir=<folder> (a session with it)
        fallback [on|off|status|keys|test [provider]] (when the Claude limit hits, answers go on through free cloud models and the local model; a relay on 127.0.0.1 that speaks the Claude API, ANTHROPIC_BASE_URL=http://127.0.0.1:9947; big sessions stay local, private text never leaves the PC)
        remote [<session>] [--json] (your sessions on the phone, live: a QR code and a link that pair the phone the first time; without a session the one this is called from)
        mobile pair [--name handy] | list | revoke <name> | status | on | off (phone API for the Wisply app, localhost and Tailscale only)
        notify event <done|waiting|ci_red|ci_green|limit|resumed|disk|bug> <title> [text] (Windows toast that never takes focus, plus the phone feed)
code    codemode \"<javascript>\" [--yes] [--timeout 5m] [--file f | -] (many shell, file and wisply steps in one call, only the result comes back; wisply codemode help)
        mcp (MCP server on stdin/stdout for any AI: one tool \"wisply\" that takes a command or code mode code)
        run <name|words> [k=v ...] [--yes]   routines [-f word]   routine save|show|rm|rename|forget <name> (tasks done before, replayed in one call)
        go \"<order>\" [--dry] [--yes] [--now] | go --list | go --cancel N | go --teach \"<order>\" | go --unknown [clear] | contacts [word] [--all] | contacts check | contact merge <keep> <other> | contact add <name> discord=<user> whatsapp=<chat> alias=a,b about=\"who that is\" (no AI, German or English: go \"schreib Anna bin gleich da\", go \"spiel Daft Punk\", go \"such auf youtube lofi\", go \"erinner mich in 10 min an Pizza\"; --dry previews; Ctrl+Alt+Space types one)
        who <name> (who a name, nickname or misheard word means and what is known about them; a guess says \"probably\"; the prompt hook names people by itself, \"nein, Oscar ist ...\" corrects one)
        learn [\"<task>\"] | learn save <name> \"<what it does>\" --file run.js --check check.js [k=v] | learn ok|practice|show|drop <name> (skills: taught once, practiced with a check, then one call; send-message, read-form, find-file, pr-ci come with Wisply)
        job \"<task>\" --check \"<command>\" | --done \"a|b\" [--edit dir,dir] [--with claude|codex] [--model haiku|sonnet] [--now|--idle] [--bg] [--steps 12] [--timeout 15m] [--dir d] | job list | job show|wait|stop <id> | job stats (hands a routine job to a cheap helper in the background: a learned kit tool first, then Haiku with one Sonnet retry, Sonnet for a job without a check; only the result and the proof come back; builds and tests wait until the PC is idle; a job that passed with a repeat command becomes a kit tool)
        scout \"<question>\" [--dir d] [--with claude|codex] [--fresh] [--timeout 90s] (where/how something is done in code, in one call, best asked in English: a cheap helper searches in parallel and returns file:line places and key lines checked against the files, with the code and callers of the first place; a short \"where is <name>\" comes from the code map, answers are kept until their files change)
        forge build x.forge [-o x.glb|fbx|obj|stl|3mf] [--png x.png] | forge check|info|mats|grammar (3D models from .forge code in one call, one result line and a 2x2 preview PNG to look at; everything goes 1:1 to wisply-forge; MCP tool forge takes code, path, out, png)
        motion language | motion make x.motion [--sheet x.png] [--render x.mp4] (videos from a short script, one line per layer; edits by hand stay; everything goes 1:1 to wisply-motion, motion --help shows all)

Any action takes -f \"a|b\" to show the matching lines of the result in the same call.
Output is plain text, one line per action. Big results go to a file (path printed).
Tabs Wisply opened close on done (Claude Code runs it after every reply); keep hands one to the user.
Safety: risky clicks and long URL data to new sites need --yes, wisply abort stops everything."
);
const STATS_LINES: usize = 40;
const KEYS_LINES: usize = 60;

pub fn watch(d: &Daemon, ctx: &mut Ctx, argv: &[String], out: &str, ok: bool) {
    super::routines::observe(d, ctx, argv, out, ok);
    super::brain::observe(d, ctx, argv, out, ok);
}

pub fn used(ctx: &mut Ctx, argv: &[String]) -> Vec<String> {
    ctx.retried.take().unwrap_or_else(|| argv.to_vec())
}

/// `-f` without words: the command runs without it and says so. The action itself is clear, and refusing it cost a
/// whole extra call.
fn bare_filter(ctx: &mut Ctx, call: &mut Call) {
    if call.flags.get("f") == Some(&Flag::On) {
        call.flags.remove("f");
        ctx.note("-f had no words to look for, so nothing was filtered (-f \"save|draft\" keeps only those)");
    }
}

/// `fill "A=b"; click "Save"` that arrived as one command: without this the second command is typed into the field.
fn second_command(call: &Call) -> Result<(), Fail> {
    if !matches!(call.name.as_str(), "fill" | "type" | "click" | "select") {
        return Ok(());
    }
    let starts = |w: &str| wisply_core::is_command(w) || w == "wisply";
    match call.pos.windows(2).find(|w| (w[0].ends_with(';') || w[0] == "&&") && starts(&w[1])) {
        Some(w) => Err(Fail::hint(
            format!("this is more than one command ('{}' starts the next one); nothing was done", w[1]),
            "wisply do 'fill \"Name=Ada\"; click \"Save\"', or quotes around a text with a ;",
        )),
        None => Ok(()),
    }
}

pub fn run_one(d: &Daemon, ctx: &mut Ctx, argv: &[String]) -> Result<(Out, String), Fail> {
    let mut call = parse(argv);
    if call.name.is_empty() {
        return Err(Fail::hint("no command", "wisply help"));
    }
    let real = same(&call.name);
    if real.unwrap_or(&call.name) == "remember" && matches!(&call.pos[..], [n] if super::memory::is_ident(n)) {
        ctx.note(&format!("a bare number is a note to show, not one to keep: ran recall {}", call.pos[0]));
        call.name = "recall".into();
    } else if let Some(real) = real {
        ctx.note(&format!("{} is called {real} in wisply, ran that (use {real} next time)", call.name));
        call.name = real.into();
    }
    let asks_help = matches!(call.name.as_str(), "help" | "-h" | "--help");
    if !asks_help && wants_help(argv).is_some() {
        return Ok((Out::Text(help_of(&call.name)?), "help".into()));
    }
    bare_filter(ctx, &mut call);
    second_command(&call)?;
    ctx.last_target = None;
    ctx.retried = None;
    let text = match call.name.as_str() {
        "ping" => "pong".into(),
        "version" => VERSION.into(),
        "stop" => {
            super::routines::close(d, ctx);
            super::brain::save(&d.home);
            return Ok((Out::Stop("wisply daemon stopped".into()), call.name));
        }
        "status" => status(d, ctx),
        "log" => log(d, ctx, &call)?,
        "config" => {
            let (text, changed) = config::command(&d.home, &call.pos)?;
            if changed {
                d.hosts.push_config(&d.home);
            }
            text
        }
        "browser" => web::browser(d, &call)?,
        "login" => web::login(d, ctx, &call)?,
        "done" => web::done(d, ctx, &call)?,
        "keep" => web::keep(d, ctx, &call)?,
        "codemode" if call.pos.first().is_some_and(|w| w == "mark") => {
            ctx.code_mode_at(super::ctx::now());
            "ok".into()
        }
        "codemode" => return Err(old_client()),
        "keys" => {
            let text = web::keys::command(&d.home, ctx, &call)?;
            web::capped(d, ctx, &text, "keys", Some(KEYS_LINES), OUT_CHARS)
        }
        _ if asks_help => help(call.pos.first().map(String::as_str))?,
        _ => {
            let again = call.flags.remove(super::repeat::AGAIN).is_some();
            let key = super::repeat::key(&ctx.sid, argv);
            if !again && let Some(fail) = super::repeat::stuck(&key, &call.name, call.pos.first().map(String::as_str)) {
                return Err(fail);
            }
            let out = match route::route(d, ctx, &call) {
                Ok(out) => {
                    super::repeat::ran(key, None);
                    out
                }
                Err(fail) => match super::brain::retry(d, ctx, &call, &fail) {
                    Some((out, used)) => {
                        super::repeat::ran(key, None);
                        ctx.retried = Some(used);
                        out
                    }
                    None => {
                        let fail = super::brain::hint_for(d, ctx, &call, fail);
                        super::proof::note(d, ctx, &call, Err(&fail.text()));
                        super::repeat::ran(key, Some(&fail));
                        return Err(fail);
                    }
                },
            };
            let said = match &out {
                Out::Text(text) => text.as_str(),
                _ => "",
            };
            super::proof::note(d, ctx, &call, Ok(said));
            return Ok((route::with_view(d, ctx, &call, out), call.name));
        }
    };
    Ok((Out::Text(text), call.name))
}

fn old_client() -> Fail {
    Fail::hint(
        format!(
            "this wisply command is older than the daemon {VERSION} and cannot run code mode, skills or saved scripts"
        ),
        "wisply update, or call the wisply.exe next to wisply-full.exe",
    )
}

const MORE: &str = "more: wisply help <topic> (web, apps ...) | wisply help <command> | wisply help all";

/// Commands without a row of their own in the long help. Asked for by name, they used to print all of it.
const MINOR: &[(&str, &str)] = &[
    (
        "brain",
        "brain (what Wisply learned about pages and apps) | brain forget <site|app:name.exe> | brain reset --yes | config brain off",
    ),
    (
        "contact",
        "contact add <name> discord=<user> whatsapp=<chat> alias=a,b about=\"who that is\" | contact rm <name> | contact merge <keep> <other> | contacts",
    ),
    (
        "contacts",
        "contacts [word] [--all] | contacts check | contact add <name> discord=<user> alias=a,b | contact rm <name>",
    ),
    ("demo", "demo [--fast] [--pause 1.5] (shows the page commands on a test page in the browser)"),
    ("do", "do \"click e3; type e4 hi; press Enter\" [--keep-going] [--quiet] (several steps in one call)"),
    (
        "frames",
        "frames [e40|<link>|<file>] [--count 6] [--every 1500] [--from 1:30 --to 2:00] [--scenes] [--live] (stills of a video on one picture; without a name the video of the page)",
    ),
    (
        "grep",
        "grep <pattern> [folder|file ...] [-i] [-w] [-F] [-l] [-o] [-v] [-m 1] [-C 2] [--glob '*.py'] [--exclude-dir build] [--all]",
    ),
    ("help", "help [web|apps|memory|...] | help <command> | help all"),
    ("improve", "improve [days] (which commands failed most in the last days, and what helps)"),
    (
        "record",
        "record start <name> | record stop [name=value ...] | record cancel | record status (your own clicks as a routine)",
    ),
    (
        "tokens",
        "tokens [days|today|all] [day|week|month] [--cmds] (what your agent read from Wisply and what that saved) | tokens limits | tokens claude (lean finds what a chat pays for and does not need)",
    ),
];

fn topics() -> Vec<(&'static str, Vec<&'static str>)> {
    let mut out: Vec<(&str, Vec<&str>)> = Vec::new();
    for row in HELP.split("\n\n").nth(1).unwrap_or("").lines() {
        let label = row.get(..8).unwrap_or("").trim();
        if !label.is_empty() {
            out.push((label, Vec::new()));
        }
        if let Some(last) = out.last_mut() {
            last.1.push(row.get(8..).unwrap_or("").trim());
        }
    }
    out
}

fn names(rows: &[&'static str]) -> Vec<&'static str> {
    let mut out: Vec<&str> = Vec::new();
    for part in rows.iter().flat_map(|row| row.split("   ")).flat_map(|part| part.split(" | ")) {
        for word in part.trim().split(' ').next().unwrap_or("").split('|') {
            if built_later(word) && !INTERNAL.contains(&word) && !out.contains(&word) {
                out.push(word);
            }
        }
    }
    out
}

fn short() -> String {
    let mut blocks = HELP.split("\n\n");
    let mut out = vec![blocks.next().unwrap_or("").to_string(), String::new()];
    out.extend(topics().iter().map(|(label, rows)| format!("{label:<8}{}", names(rows).join(" "))));
    out.extend([String::new(), MORE.to_string(), String::new()]);
    out.extend(blocks.skip(1).map(String::from));
    out.join("\n")
}

fn topic(name: &str) -> Option<String> {
    let all = topics();
    let (label, rows) = all.iter().find(|(label, _)| *label == name)?;
    let mut out: Vec<String> = rows.iter().map(|row| format!("{:<8}{row}", "")).collect();
    out[0].replace_range(..label.len(), label);
    Some(out.join("\n"))
}

pub fn help(name: Option<&str>) -> Result<String, Fail> {
    let Some(asked) = name.map(str::to_lowercase).filter(|n| !n.is_empty()) else { return Ok(short()) };
    if asked == "all" {
        return Ok(HELP.into());
    }
    if let Some(rows) = topic(&asked) {
        // `code` is a command and the name of a group that does not hold it: its own row comes first.
        let own = about(&asked).filter(|own| !own.lines().all(|row| rows.contains(row)));
        return Ok(own.map_or(rows.clone(), |own| format!("{own}\n\n{rows}")));
    }
    let real = same(&asked);
    let name = real.unwrap_or(&asked);
    if !built_later(name) {
        return Err(unknown(name));
    }
    let text = if name == "codemode" {
        crate::codemode::HELP.trim_end().into()
    } else if name == "archive" {
        crate::archive::HELP.into()
    } else if INTERNAL.contains(&name) {
        format!(
            "{name} is started by Wisply itself (daemon, browser host, voice, launcher); there is nothing to run by hand"
        )
    } else {
        about(name).or_else(|| minor(name)).unwrap_or_else(|| {
            format!("{name} is used by Wisply itself and has no row in the help (all commands: wisply help all)")
        })
    };
    Ok(match real {
        Some(real) => format!(
            "{asked} is called {real} in wisply:
{text}"
        ),
        None => text,
    })
}

/// What `wisply <name> --help` says: the command, never the group that has the same name.
fn help_of(name: &str) -> Result<String, Fail> {
    match about(name).filter(|_| topic(name).is_some()) {
        Some(row) => Ok(row),
        None => help(Some(name)),
    }
}

fn about(name: &str) -> Option<String> {
    let rows = HELP.split("\n\n").nth(1)?;
    let hits: Vec<&str> = rows
        .lines()
        .map(|row| row.get(8..).unwrap_or("").trim())
        .filter(|row| {
            row.split("   ").any(|part| part.trim().split(' ').next().unwrap_or("").split('|').any(|word| word == name))
        })
        .collect();
    (!hits.is_empty()).then(|| hits.join("\n"))
}

fn minor(name: &str) -> Option<String> {
    MINOR.iter().find(|(own, _)| *own == name).map(|(_, row)| (*row).to_string())
}

fn posix(path: &Path) -> String {
    path.to_string_lossy().replace('\\', "/")
}

fn others(found: &[&str], connected: &[&str]) -> Option<String> {
    let rest: Vec<&str> = found.iter().copied().filter(|name| !connected.contains(name)).collect();
    (!rest.is_empty())
        .then(|| format!("browsers also here: {} (not connected -> wisply setup {})", rest.join(", "), rest[0]))
}

fn status(d: &Daemon, ctx: &Ctx) -> String {
    let up = ago(d.started.elapsed().as_secs());
    let mut lines = vec![format!(
        "wisply {VERSION} | daemon pid {} up {up} | hotkey {} | go {}",
        d.pid,
        super::hotkey::label(),
        super::go::hotkey()
    )];
    web::any_browser(d);
    let mut hosts = d.hosts.alive();
    hosts.sort_by(|a, b| b.focused().max(b.connected).total_cmp(&a.focused().max(a.connected)));
    let pick = web::pick(d);
    for h in &hosts {
        let ext = h.info("ext").unwrap_or_default();
        let in_use = if pick.as_ref().is_some_and(|p| Arc::ptr_eq(p, h)) { " | in use" } else { "" };
        let want = wisply_core::ext_version(VERSION);
        let update = match (!ext.is_empty() && ext != want, d.hosts.reloaded(&h.brand)) {
            (false, _) => String::new(),
            (true, true) => format!(" | updating extension to {want}"),
            (true, false) => " | OUTDATED, run: wisply setup".into(),
        };
        let browser = h.info("browserVersion").unwrap_or_else(|| "?".into());
        let ext = if ext.is_empty() { "?".into() } else { ext };
        lines.push(format!("browser {} {browser} | ext {ext}{in_use}{update}", h.brand));
    }
    if hosts.is_empty() {
        lines.push(web::none_line(d));
    }
    let brands: Vec<&str> = hosts.iter().map(|h| h.brand.as_str()).collect();
    if let Some(line) = others(&web::installed_browsers(), &brands) {
        lines.push(line);
    }
    if let Some((kind, name)) = &ctx.target {
        lines.push(format!("target {kind} {name}"));
    }
    let cfg = config::load(&d.home);
    let onoff = |key: &str| if config::on(&cfg, key) { "on" } else { "off" };
    let focus = config::text(&cfg, "focus");
    lines.push(format!(
        "pointer {} | cleanup {} | own window {} | focus {} | browser pref {} | out {}",
        onoff("pointer"),
        onoff("cleanup"),
        onoff("window"),
        if focus.is_empty() { "never" } else { focus.as_str() },
        config::text(&cfg, "browser"),
        posix(&d.home.join("out")),
    ));
    lines.extend(media::usage(&d.home));
    lines.extend(super::pc::status_line(d));
    lines.extend(super::agents::status_line(d));
    lines.extend(super::relay::status_line());
    lines.extend(crate::update::status_line(&d.home));
    lines.push(format!("home {}", posix(&d.home)));
    lines.join("\n")
}

fn log(d: &Daemon, ctx: &mut Ctx, call: &Call) -> Result<String, Fail> {
    let mut pos = call.pos.as_slice();
    let mut counts = call.on("stats");
    if pos.first().is_some_and(|p| p.eq_ignore_ascii_case("stats")) {
        pos = &pos[1..];
        counts = true;
    }
    let n = match pos.first() {
        Some(word) => Some(lines_of(word)?),
        None => None,
    };
    if !counts {
        return Ok(listing(&d.home, n.unwrap_or(15)));
    }
    let Some(text) = stats(&d.home, n.unwrap_or(2000)) else { return Ok("log is empty".into()) };
    Ok(web::capped(d, ctx, &text, "log-stats", Some(STATS_LINES), OUT_CHARS))
}

fn lines_of(word: &str) -> Result<usize, Fail> {
    let digits = !word.is_empty() && word.bytes().all(|b| b.is_ascii_digit());
    word.parse().ok().filter(|_| digits).ok_or_else(|| {
        Fail::hint(format!("log takes a number of lines, not '{word}'"), "wisply log 30 | wisply log stats")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bare_filter_is_left_out_and_the_command_still_runs() {
        for (argv, keeps) in
            [(vec!["snap", "-f"], false), (vec!["click", "Save", "-f"], false), (vec!["snap", "-f", "a|b"], true)]
        {
            let mut ctx = Ctx::scratch("s", "g");
            let mut call = parse(&argv.iter().map(|s| (*s).to_string()).collect::<Vec<_>>());
            bare_filter(&mut ctx, &mut call);
            assert_eq!(call.flags.contains_key("f"), keeps, "{argv:?}");
            assert_eq!(ctx.notes.iter().any(|n| n.contains("nothing was filtered")), !keeps, "{:?}", ctx.notes);
        }
    }

    #[test]
    fn a_second_command_is_never_typed_into_a_field() {
        let check = |line: &str| second_command(&parse(&wisply_proto::words(line).unwrap()));
        for line in ["fill \"Name=Ada\"; click \"Save\"", "fill Name=Ada ; snap", "type e5 hi && wisply press Enter"] {
            assert!(check(line).unwrap_err().msg.contains("nothing was done"), "{line}");
        }
        for line in ["fill \"Note=a; open b\"", "type e5 salt; pepper", "type e5 open the door", "remember a; open b"] {
            assert!(check(line).is_ok(), "{line}");
        }
    }

    #[test]
    fn bare_help_is_a_short_list_of_topics() {
        let text = help(None).unwrap();
        assert!(text.starts_with("wisply "), "{text}");
        assert!(text.contains("\nweb     open snap text click fill search read type press "), "{text}");
        assert!(text.contains("\nchats   unread inbox reply"), "{text}");
        assert!(text.contains(MORE) && text.contains("\nSafety: risky clicks"), "{text}");
        assert!(text.len() * 3 < HELP.len(), "{} of {}", text.len(), HELP.len());
        assert!(!text.contains('<') || text.lines().filter(|l| l.contains('<')).count() <= 2, "{text}");
        assert_eq!(help(Some("all")).unwrap(), HELP);
    }

    #[test]
    fn every_command_of_the_long_help_is_in_the_short_one() {
        let short = help(None).unwrap();
        for (label, rows) in topics() {
            assert!(!names(&rows).is_empty(), "{label}");
            for name in names(&rows) {
                assert!(short.split([' ', '\n']).any(|w| w == name), "{name}");
            }
        }
    }

    #[test]
    fn a_topic_shows_its_rows_in_full() {
        let web = help(Some("web")).unwrap();
        assert!(
            web.starts_with("web     open <url>") && web.contains("research ") && !web.contains("windows"),
            "{web}"
        );
        let chats = help(Some("Chats")).unwrap();
        assert!(chats.starts_with("chats   unread") && chats.lines().count() == 1, "{chats}");
        assert!(help(Some("memory")).unwrap().starts_with("memory  recall "));
    }

    #[test]
    fn status_names_the_browsers_that_are_there_but_not_connected() {
        let line = others(&["brave", "chrome", "edge"], &["brave"]);
        assert_eq!(line.unwrap(), "browsers also here: chrome, edge (not connected -> wisply setup chrome)");
        assert_eq!(others(&["brave"], &["brave"]), None);
        assert_eq!(others(&[], &[]), None);
    }

    #[test]
    fn help_names_one_command_like_2x() {
        assert!(about("tabs").is_some_and(|row| row.starts_with("upload [ref] <file>   tabs [-f x] [--all]")));
        assert!(about("dismiss").is_some_and(|row| row.starts_with("dismiss   viewport [WxH|reset]")));
        assert!(about("shot").is_some_and(|rows| rows.contains("shot [ref] [--marks] [--out page.png]")));
        assert!(about("abort").is_some_and(|row| row.starts_with("status ")));
        assert!(about("listen").is_some_and(|row| row.starts_with("listen <link|file|e40>")));
        assert_eq!(about("voice"), None);
        assert!(about("recall").is_some_and(|row| row.starts_with("recall \"words\"")));
        assert!(about("todo").is_some_and(|row| row.starts_with("todo [--all]")));
        assert!(about("group").is_some_and(|row| row.starts_with("group | group <name>")));
        assert!(about("memory").is_some_and(|row| row.starts_with("memory [learn|on|off]")));
        assert!(about("wiki").is_some_and(|row| row.starts_with("wiki [all] | wiki sort")));
        assert!(about("kit").is_some_and(|row| row.starts_with("kit | kit add <name>")));
        assert!(about("skill").is_some_and(|row| row.starts_with("skill | skill find <words>")));
        assert!(about("wait").is_some_and(|rows| rows.contains("wait ci [--pr N") && rows.contains("wait until")));
        assert!(about("codemode").is_some_and(|row| row.starts_with("codemode \"<javascript>\" [--yes]")));
        assert!(about("mcp").is_some_and(|row| row.starts_with("mcp (MCP server")));
        assert_eq!(help(Some("all")).ok().as_deref(), Some(HELP));
        assert!(help(Some("zzz")).is_err());
        assert!(help(Some("codemode")).is_ok_and(|text| text.starts_with("wisply codemode \"<javascript>\"")));
    }

    #[test]
    fn a_command_with_the_name_of_a_group_shows_its_own_row() {
        assert!(about("read").is_some_and(|rows| rows.starts_with("read <url|file> [-q")));
        assert!(about("code").is_some_and(|row| row.starts_with("code <name|") && !row.contains("codemode")));
        let code = help(Some("code")).unwrap();
        assert!(code.starts_with("code <name|") && code.contains("\n\ncode    codemode"), "{code}");
        assert_eq!(help_of("code").ok(), about("code"));
        assert!(help_of("codemode").is_ok_and(|text| text.starts_with("wisply codemode")));
        assert!(help(Some("browser")).unwrap().starts_with("browser browser [status]"));
    }

    #[test]
    fn no_command_answers_with_the_whole_help() {
        for (name, row) in MINOR {
            assert!(built_later(name) && about(name).is_none(), "{name} has a row in the help by now");
            assert!(row.starts_with(name), "{row}");
            assert_eq!(help(Some(name)).unwrap(), *row);
        }
        for name in ["voice", "hook", "suggest", "board", "autoload", "ping"] {
            assert!(help(Some(name)).unwrap().len() < 200, "{name}");
        }
    }

    #[test]
    fn help_has_a_row_for_the_chat_commands() {
        for name in ["unread", "inbox", "reply"] {
            assert!(about(name).is_some_and(|row| row.starts_with("unread [w5]")), "{name}");
        }
        for name in ["run", "routines", "routine"] {
            assert!(about(name).is_some_and(|row| row.starts_with("run <name|words>")), "{name}");
        }
        assert!(about("learn").is_some_and(|row| row.starts_with("learn [\"<task>\"]")));
    }

    #[test]
    fn log_wants_a_number_of_lines() {
        assert_eq!(lines_of("30").ok(), Some(30));
        let said = lines_of("abc").unwrap_err().text();
        assert_eq!(said, "err: log takes a number of lines, not 'abc' -> try: wisply log 30 | wisply log stats");
        assert!(lines_of("-3").is_err() && lines_of("").is_err());
    }

    #[test]
    fn an_old_client_is_told_to_update() {
        let said = old_client().text();
        assert!(
            said.contains(&format!("older than the daemon {VERSION}"))
                && said.ends_with("-> try: wisply update, or call the wisply.exe next to wisply-full.exe"),
            "{said}"
        );
    }
}
