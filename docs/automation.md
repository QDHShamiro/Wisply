# Many steps, routine jobs, own tools

[Back to the front page](../README.md)

## Jobs: routine work in the background

`wisply job "<task>" --check "<command>"` hands work with a clear pass check to a cheap helper: build and test until
green, wait for CI, collect data, a repeated chore. Wisply tries a learned kit tool first, then Haiku with one Sonnet
retry; a job without a check command (finding or collecting facts) gets Sonnet, `--with codex` uses Codex. It runs the
check itself and prints one short report, so the build logs never enter your chat. Exit code 0 passed, 1 not passed,
3 still running.

- `--done "a|b"` instead of a check: yes/no items the helper answers. `--edit src,docs` names the folders it may
  change; without it the job only reads. `--bg` returns at once (`wisply job wait j7` later), `--now` skips the wait
  for an idle PC that builds and tests get, `--steps 12`, `--timeout 15m`, `--model haiku|sonnet`, `--dir d`.
- A guard hook counts the helper's steps and stops push, merge, commit, delete, deploy, installs, payments and other
  machines; the report names them as NEEDS-GO for you to decide. A go the job's own check passes without is shown as
  a next step, the job still counts as passed.
- `wisply job list`, `show j7`, `stop j7`, `stats`. A notice comes when a job ends, the status line shows `jobs 1 run
  saved $0.21`, and jobs appear on the agents board. A passed job with a repeat command becomes a kit tool, so the next
  similar job needs no model at all. `wisply config job_idle auto|always|off`, `job_model`, `job_with` and
  `job_notify` change the defaults.

## Tools and skills of your own

An AI that keeps doing the same thing by hand can turn it into a tool. `wisply kit add` keeps a command, with an
optional script, in `~/.wisply/kit` for this user, and every later session of every AI runs it by name.

```
wisply kit add count-lines "Counts the lines of a file" --file count.py -- python {file} {1}
wisply kit run count-lines src/main.rs
wisply kit
```

`wisply skill` does the same for know-how. It looks for a skill on this computer first (the skill folders of
Claude, Codex, Cursor, Gemini, Antigravity, LM Studio and `~/.agents`), then on GitHub, builds a new one that passes
the checks, and installs it for every AI that is here.

```
wisply skill find "pdf forms"
wisply skill find "pdf forms" --web
wisply skill get anthropics/skills/skills/pdf
wisply skill new
wisply skill new pdf-forms "Fills PDF forms from a list of values. Use when a PDF form has to be filled." --file text.md
wisply skill check ./pdf-forms
```

The AI does this alone. It has to ask you first, and repeat the call with `--yes`, in four cases: a tool or script
that deletes or overwrites files, one that loosens what an AI may do, one that touches money, accounts, keys or
uploads, and one that sets up autostart or runs code from the internet. A skill from the internet that brings
scripts or hidden text, or that would overwrite a skill another tool installed, waits for you as well. What you
agreed to is written into the tool or skill. `skill rm` removes only skills Wisply installed.

## Code mode: many steps in one call

Instead of ten tool calls, the AI writes one short JavaScript and Wisply runs it: shell commands, files, every
`wisply` command, loops and `Promise.all`. Only the result comes back, so the output of every step in between never
fills the context. It works from any AI: `wisply codemode` in a shell, or the `code` argument of the MCP tool
(Claude Code, Codex, Gemini, Cursor, any MCP client).

```
wisply codemode --file check.js
```
```js
const [st, log] = await Promise.all([$`git status --short`.lines(), $`git log --oneline -1`.text()]);
let unwraps = 0;
for (const f of await glob("src/**/*.rs")) unwraps += (await read(f)).split("unwrap()").length - 1;
({ changed: st.length, last: log.trim(), unwraps, page: await wisply`snap -f "Sign in"` })
```

It runs in a sandbox (QuickJS, no network, no `require`), up to 8 calls at once, 10 minutes at most. An error names
the line and how many calls already finished. Every step passes the same deny and ask rules as Claude Code, Codex,
Gemini and Cursor, and the four risk classes: a risky step stops the script before it runs, the AI asks you and runs
the same code with `--yes`. Deleting inside the project is fine. It is on by default; `wisply config codemode off`
turns it off. `wisply codemode help` lists every call.

A script also calls the tools of the MCP servers you have set up in Claude Code, Codex, Gemini or Cursor. Their long
answers stay in the script, and the AI reads what a tool can do only when it needs that tool:

```js
const open = (await mcp.tracker.list_issues({ state: "open" })).filter((i) => i.labels.includes("bug"));
for (const i of open) await mcp.notes.add_line({ page: "Bugs", text: `${i.id} ${i.title}` });
`${open.length} bugs noted`
```

What only reads runs at once. A tool that changes something asks you first, unless you allowed it in Claude Code or with
`wisply config codemode_allow notes.add_line` (also `notes`, `notes.get*`, several with a comma). Servers that need a
sign-in in the browser cannot be reached from a script. With `wisply config codemode_private on` the AI reads
`[EMAIL_1]` and `[PHONE_1]` instead of the real values, and the script still works with the real ones.

A script that worked and made at least two calls is kept as a routine on this computer, once per script. The AI
names it after what it does with `--name pr-status` (MCP `name`); the same name again saves a new version, and a named
script stays until you remove it. Without a name the name comes from the request, and a script for the same task with
mostly the same code becomes a new version instead of a copy `-2`. Before writing a new script the AI looks with
`wisply routines -f <word>`. Values go in as data, never into the code: `--arg pr=100` (MCP `args`) is `args.pr` in the
script, and `wisply run <name> pr=101` replays it in one call; the hook offers it when a request in the same project
fits. A value from the request that the script still has in the code (a month like `2026-10`, a PR number) is saved as
an arg (`args.month`), so the replay takes the next one. If a saved script breaks, or the AI corrects it for the same task in that session, the next working script replaces it as a new version. The prompt hook offers it with the values of the new request filled in. `--yes` is
never kept, scripts with secrets are never saved, and an unused unnamed one goes after 30 days (90 days from 5 runs on).
`wisply routines` shows the tokens each one saved, `wisply routine show <name>` the code, and
`wisply config codemode_save off` stops the saving.

For heavy work a kit tool can be Rust: `wisply kit add <name> "what it does" --rust tool.rs` (or a Cargo folder)
builds it once with `rustc -O` or `cargo build --release` and again only when the code changes.

## Proof: show that a test really ran

"Tested, works" is easy to say. `wisply proof` makes it something you can look at:

```
wisply proof start login
wisply open https://shop.example/login
wisply fill "Email=a@b.de" "Password=..."
wisply click "Sign in"
wisply expect "Welcome"
wisply proof stop
```
```
proof saved: C:/Users/you/.wisply/proof/1201-075806-login (0:12, 4 steps, 0 failed, 2 errors)
! 0:09 console: payment widget failed to load
! 0:09 http 404: GET https://shop.example/api/cart
video.mp4 (0.4 MB), steps.md, report.html -> check it: wisply proof review
```

Between start and stop every web step is written down with its result and a screenshot right after it, the tab is
filmed (only when it changes, at most 5 frames a second) and the page's console errors, exceptions and failed
requests are collected. The folder holds `report.html` (video, errors, every step with its picture), `steps.md`,
`errors.md` and `video.mp4`. The AI only gets the few lines above back. Passwords and fields named like a key, PIN or
card are written as `***`. Proofs older than 14 days are removed.

`wisply proof review` hands the folder to a second AI: Wisply starts `claude -p --model opus` hidden, read-only in
that folder, and it answers PASS or FAIL with the step or error each reason rests on (`review.md`). So the model that
did the work is not the one that grades it.

## Headless

`wisply headless` runs a browser with no window, with the Wisply extension loaded, for servers and CI.

- `wisply headless install` downloads Chrome for Testing into `~/.wisply/chrome` (Windows, macOS, Linux x64).
- `wisply headless start` starts it detached with its own profile in `~/.wisply/headless-profile` and waits until the
  extension is connected. After that every normal command (`open`, `snap`, `click`, ...) works as usual.
- On a Linux computer without a screen (server, container) you need no `start`: once it is installed, `open` and every
  other web command start it by themselves, and it ends when nothing used it for 10 minutes.
- `wisply headless stop` ends it, `wisply headless status` says whether it runs.
- It uses `--browser PATH`, `WISPLY_CHROME`, the downloaded Chrome or a `chromium` on the PATH, in that order. In
  containers and CI on Linux it adds `--no-sandbox`; `--no-sandbox` does the same by hand.
- Your own logged-in browser is not touched. The headless profile has no logins.
