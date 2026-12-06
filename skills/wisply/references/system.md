# Wisply: settings, logs, own tools and trouble

## Status, config, logs
- `wisply status` shows the daemon, connected browsers and the current target.
- `wisply config` lists settings (`browser`, `pointer`, `ocr_lang`, `shot_width`, ...); `config <key> on|off|<value>` sets one.
- `wisply log [n]` shows the last actions (typed text and secrets are never logged). `log stats` sums them up per command: runs, error rate, time, output tokens and how often a `snap` followed an action.
- `wisply tokens [today|<days>|all] [day|week|month]` shows the tokens used and saved, grouped per day, week or month. `--stats` after any command prints its time and token estimate.
- Big outputs are cut and the full text is saved to `~/.wisply/out/` (path printed): search that file instead of running the command again.
- The status line shows how far the task is. With a plan tool (TodoWrite, TaskCreate/TaskUpdate, `update_plan`) that happens by itself; without one say it: `wisply progress 3/8 "what you are doing"` or `wisply progress 40`, and `wisply progress clear` when the task is over.

## Own tools and skills
- A step you keep repeating by hand becomes a tool: `wisply kit add <name> "what it does" [--file script | --rust file.rs|cargo-folder] -- <program> [args]` (`{1}`..`{9}`, `{all}`, `{file}`, `{exe}` stand for arguments, the script and the built Rust program; with `--rust` the program part can be left out), then `wisply kit run <name> [args]` in every session. `wisply kit` lists them.
- Know-how: `wisply skill find <words>` (this computer first, `--web` for GitHub), `skill get <owner/repo/path>` installs one for every AI here, `skill new` explains and builds one.
- An answer that says "ask them first" means the user decides (deleting, AI permissions, money/accounts/keys/uploads, autostart or code from the internet): ask, and only repeat the call with `--yes` after they agreed.

## Before a commit, and improving work
- `wisply secure` checks keys, risky code and dependencies of the folder.
- `wisply think help` lists the steps that find, fix and prove improvements.

## Safety
- Buttons whose name looks irreversible (buy, pay, delete, ...) need `--yes`.
- Blocklist: `~/.wisply/blocklist.txt` (banking and payment domains). Those sites are read-only for Wisply.
- Ctrl+Alt+End stops the running and queued commands immediately; `wisply abort` does the same.

## Waiting for CI or a command
- `wisply wait ci` (or `--pr 12`, `--branch x`, `--sha abc`) waits for the GitHub Actions runs of the commit and
  ends with one line: `green: ...`, or `red: ...` with the failed jobs and their error lines. `--timeout 30m`,
  `--ignore name,name` for steps that may fail, `--repo owner/name` outside the repo folder. Needs `gh`; if it
  cannot reach the repo it stops after 3 tries with the gh error. Exit 0 green, 1 red, 2 timeout or error.
- `wisply wait until "<command>" --every 5s --timeout 10m` repeats a command until it succeeds; never a sleep loop.

## Model split (only when the user asks)
- `wisply config models on|off`: Sonnet codes, Opus advises, Haiku searches, hard tasks go to the `opus-hard` agent. Without a word it shows the state. `/model` and `/effort` stay free. A `note:` about a blocked Agent tool means only the advisor works; the user decides about that rule.

## Wisply Auto (only when the user asks)
- Claude goes through a local Weiche (`ANTHROPIC_BASE_URL` = `127.0.0.1:47851`) that records each request on this PC only (`~/.wisply/auto/requests.jsonl`, task text included). `wisply auto` shows totals. `wisply config auto off` removes the Weiche, `wisply config auto_record numbers|off` keeps no text or nothing. The `/model` entry "Wisply Auto" is off until its benchmark passed (`wisply config auto_pick on` tries it). Never edit `ANTHROPIC_BASE_URL` in the settings by hand.
- When the hint says a Wisply update is ready: ask the user once with AskUserQuestion; only on yes run `wisply update --restart <session id from the hint>` as the last step.

## Cheaper Claude Code (only when the user asks)
- `wisply lean` reads the last 14 days of Claude Code sessions (read-only) and lists per group what could go: `skills`, `connectors`, `effort`, `compact`, `texts`. Its line `groups with a setting to change: ...` names the groups with something to apply; ask the user per group before you run `wisply lean apply <group>`. `wisply lean undo` puts all old values back (`wisply lean undo <group>` one group), `wisply lean check` lists texts that are too long, `wisply lean report` compares before and after once 20 sessions have run. Never edit those settings keys by hand.
- Wisply notes each Claude Code session after every answer (no model) and hands that over after a compact or `/clear`. A first typed message into a session whose prompt cache expired is held back once when re-sending the context costs $0.50 or more; the same message sent again goes through, `wisply config coldcache off` turns it off. The status line segment `price` shows the context cost of the next step.

## Trouble
- `err: no browser with the Wisply extension is connected`: `wisply setup` (it opens the extensions page and loads the extension by itself).
- Something hangs: `wisply stop`; the background process starts again on the next call.
- Broken or offline: `wisply doctor --fix`. `wisply selftest` checks browser, desktop, chat and sessions.

## A new Claude Code session (only when the user asks)
- `wisply claude "the task" --yes` opens a new tab in Windows Terminal, starts Claude Code with Remote Control (so the user can follow it on the phone or at claude.ai/code), waits until it is ready and pastes the task. `--bg` runs it in the background.
- `--dir E:/project` picks the folder (default: the current one), `--name "Shop fix"` the tab and Remote Control name, `--model opus|sonnet|haiku|<id>` and `--effort low|medium|high|xhigh|max` set model and effort, `--no-remote` leaves Remote Control off. Without a task it only starts the session.
- If Claude asks whether to trust the folder, Wisply stops and says so: the user answers in the terminal.
