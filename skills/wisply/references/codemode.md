# Code mode (many steps in one call)

`wisply codemode "<js>"`, `--file x.js`, `-` (stdin) or the MCP `code` argument runs one JavaScript in a sandbox
(QuickJS, no network, no require). Only the result and `console.log` lines come back, so the tokens of every step in
between are saved.

```
const [st, tests] = await Promise.all([$`git status --short`.lines(), $`cargo test -q`.nothrow()]);
for (const f of await glob("src/**/*.rs")) if ((await read(f)).includes("todo!")) console.log(f);
({ changed: st.length, tests: tests.ok, page: await wisply`snap -f "Sign in"` })
```

- `` $`cmd ${v}` `` runs in bash (Git Bash on Windows, else PowerShell); values are quoted, arrays become words.
  `.text() .lines() .json() .nothrow() .cwd(d) .env({}) .timeout(ms) .stdin(t)`; a failing exit throws.
- `` wisply`...` `` is any wisply command; `read`, `write`, `edit(path, from, to)`, `glob`, `sleep`; up to 8 calls run
  in parallel; default and maximum time 10 minutes (`--timeout 2m`). `open`, `click`, `fill` and `press` wait for the
  page themselves, a `sleep` after them only costs time.
- `edit(path, from, to)` changes one place; `from` has to be there only once, a part of a line is enough
  (`{all: true}` changes every one). `` write`path `` with the text below it: as typed, no escapes.
- `page(".price")` gives the texts of these elements in the open page, `page("a", "href")` a property, `page("tr", fn)`
  what `fn` makes of each; it waits until they are there. `page(fn, ...values)` runs any code in the page.
  `until("text")` or `until(fn, ms)` waits until it is so.
- `run.prStatus({pr: 101})` runs a saved script or skill inside this one and gives its result, checked like alone.
- `await mcp.server.tool({...})` calls a tool of the MCP servers set up in Claude Code, Codex, Gemini or Cursor. The
  answer stays in the script: loop over it, filter it, hand it to the next tool. `mcp()` lists the servers,
  `mcp("send mail")` finds tools, `mcp.server()` shows one server in short, `mcp.server("tool")` one tool with all
  details. Names work without their signs (`mcp.robloxStudio`), values also by position, pictures come back as paths,
  `.nothrow()` gives `{ok, value, error}`, `.timeout(ms)`. A tool that only reads runs; one that changes something asks
  first, unless a rule of Claude Code or `wisply config codemode_allow server.tool` (also `server`, `server.get*`)
  allows it. A server that needs a sign-in in the browser is not reachable here: call its tools directly.
- `wisply config codemode_private on`: you read `[EMAIL_1]`, `[PHONE_1]`, `[IBAN_1]`, the script works with the real
  values. Write the placeholder in the next script and it becomes the value again (24 hours, only in this session).
- An error names the line, the source and how many calls already finished (they stay done).
- Safety: the deny and ask rules of Claude Code, Codex, Gemini and Cursor and the four risk classes apply to every
  step. Deleting inside the project passes; outside it, keys, rights, money or autostart stop the script before the
  step runs. Ask the user, then run the same code with `--yes` (`"yes": true` over MCP). A denied step never runs.
- Plain form steps without logic can also be one `wisply do "fill Email=a@b.c; click Continue; expect Welcome"`.
- Three single calls within two minutes bring a tip, every time. Off for this PC: `wisply config codemode off`.
- Values: `--arg pr=100` (MCP `args: {"pr": "100"}`) is `args.pr` in the code. Pass changing values this way, never
  paste them into the code, so the same script can be saved and replayed.
- Reuse first: `wisply routines -f <word>` lists saved scripts; a fitting one runs with `wisply run <name> k=v`.
- Name a new script after what it does: `--name pr-status` (MCP `name`). The same name again saves a new version,
  and a named script is never removed by itself.
- Saved: a working script becomes a local routine, once per script (never with secrets, `--yes` never kept). Without
  a name it is named from its first line (`// what it does`), else from the request, and a script for the same task with
  mostly the same code becomes a new version, not a copy `-2`. A value from the request left in the code (e.g. `2026-10`) is saved as
  `args.month`. The reply names it: `wisply run <name> pr=101` replays it in one call,
  `wisply routine show <name>` prints the code. When a saved script fails, fix it and run the fixed one with
  `wisply codemode`; it replaces the routine as a new version (so does a corrected script for the same task in the
  same session). Unused and unnamed: gone after 30 days (90 from 5 runs).
  Off: `wisply config codemode_save off`.
- Heavy or hot work as a Rust tool: `wisply kit add <name> "what it does" --rust tool.rs` (or a Cargo folder),
  built once, rebuilt only when the code changes; `wisply kit run <name> [args]`.
