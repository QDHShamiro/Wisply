# Agent board and phone

[Back to the front page](../README.md)

`wisply agents` lists every Claude session in one short table: name, folder name, status (`running`, `waiting`,
`done`, `limit`, `error`), time since the last change, tokens, estimated cost and the last line (keys, tokens, mail
addresses and paths are masked). The window has an Agents page and the status line a field like
`agents 2 run 1 wait` (`wisply statusline set agents off` hides it). Tokens and cost come from the numbers in the
Claude transcripts; the cost is an estimate from public per-model prices. `wisply agents tidy` groups the sessions
that have waited longer than a day by folder, with one `wisply agents stop <id>,<id>` line per group; a stopped
session keeps its talk (`claude attach <id>`). A background session nobody wrote to for seven days ends by itself,
an agent a day after its answer, one at a time and never during a game; a pinned one stays (`wisply config agents_end_days 14`, `0` keeps all).

- Agents: inside a Claude session `wisply agents start <name> --model haiku --effort medium --file task.md` starts a helper
  with its own task, model and context. `{RESULT}` in the task becomes the path of its answer file.
  `wisply agents wait` comes back when all are done, with their answers, or as soon as one asks something;
  `screen`, `ask`, `yes` and `pick` answer it, `stop` ends it and `hide --done` clears the list. Three work at once
  (`--max` for more), and an agent starts no agents.
- Limit guard: when a session stops with "usage limit reached" or "hit your limit", Wisply reads the reset time,
  waits two minutes past it and continues each of those background sessions exactly once with
  `claude --bg --resume <session> "continue"`. It never starts sessions that did not run, waits while the game mode is
  on and writes every step to `~/.wisply/agents/guard.log`. `wisply config agents_resume off` turns the resuming off,
  `wisply config agents off` the whole board.
- With more than one Claude account, a session at its limit can go on with another one and keeps its talk:
  `wisply agents set <session> --account <id>`, or "Account" below the chat. By itself it takes the signed-in account
  with the most room (`wisply config agents_switch auto`, the default); `ask` only offers it, `off` waits for the reset.
  The API credit is only used when you choose it. Claude Code in a terminal does the same, see [Claude in a terminal](claude-code.md#claude-in-a-terminal).
- Events: `done`, `waiting`, `limit`, `resumed` (and `ci_red`, `ci_green`, `disk` from other tools through
  `wisply notify event <kind> "title" [text]`) become a Windows notification that never takes focus
  (`wisply config agents_notify off`) and appear on the phone feed.
- On the phone: scan the code of `wisply remote`, or open the `web:` link `wisply mobile pair` prints (Tailscale address, or your relay) in the phone browser;
  it pairs once. Four tabs, all in the browser, no app needed:
  - **Sessions**: the same live chat as in `wisply ui`, see [Remote](#remote).
  - **Questions**: when Claude Code asks for a permission or has a question, it shows up here too, with the exact command
    or change. Allow, always allow, deny and say what to do instead, or pick an answer. The dialog on the PC stays
    usable, whoever answers first wins, and only an exact yes allows something. Keys are masked. Without a paired phone
    nothing leaves the session; `wisply config phone_permit off` turns it off. Plans (`ExitPlanMode`) are answered on
    the PC only: a hook there would switch off Claude Code's own plan view.
  - **Screen**: see the PC, tap, drag, scroll, zoom, or use the phone as a touchpad and keyboard; lock, volume, media,
    restart (asks twice) and the programs in `phone_apps`.
  - **Files**: your Downloads, Desktop, Documents, Pictures and projects. Look at a file, save it on the phone, or send
    files to the PC (`Downloads/Wisply`, or the open folder), up to 1 GB, never over a file that is there. Hidden files,
    keys and Wisply's own folder are left out.
  - Every text field has a microphone: the PC writes down what you say (the same speech-to-text as `wisply watch`), you
    read it and send it. Browsers give a page the microphone only over HTTPS (a relay, or `tailscale serve`); without
    it the phone's own recorder hands over the recording.
- Config: `agents_lock` (build lock folder) and `agents_work` (folder with `<agent>/RESULT.md`).
- Phone API: `wisply mobile pair [--name handy]` shows a QR code (and a PNG) for the Wisply app; `mobile list`,
  `mobile revoke <name>`, `mobile status`, `mobile off`. The server answers only on `127.0.0.1` and Tailscale
  addresses (`100.64.0.0/10`, `fd7a:115c:a1e0::/48`; `phone_bind` can add more of those, never `0.0.0.0`), port
  `phone_port` (47841). Every call needs the device token (`Authorization: Bearer`), 20 requests per second per token;
  without a valid token the answer is always `401`. The pairing code works once for 10 minutes; only a hash of
  each token is stored. Endpoints: `GET /v1/agents`, `/v1/agents/{id}`, `/v1/status`, `/v1/events` (server-sent
  events), `/v1/asks`, `/v1/projects`, `/v1/screen`, `/v1/pc`, `/v1/actions`, `/v1/files`, `/v1/file`,
  `POST /v1/agents`, `/v1/agents/{id}/reply`, `/v1/agents/{id}/stop`, `/v1/asks/{id}/answer`, `/v1/input`,
  `/v1/actions/{name}`, `/v1/files`, `/v1/speech` and `/v1/live` (parts of up to 8 MB, from a paired phone only),
  `/v1/pair`.

## Remote

**Remote** above a session in `wisply ui`, or `wisply remote` in a terminal, shows a QR code and a link. Scan it with the
camera of the phone: the first time it pairs the phone, then that session opens. It runs on the PC the whole time, both
show the same.

- `wisply remote` takes the session it is called from, `wisply remote <id or name>` another one, `--json` prints the link
  and the picture for a script. The link pairs one phone and works for 10 minutes, so do not share it.
- The phone shows all sessions of every AI program and account. Write while the AI works, stop it, answer questions and
  permissions, change model, effort and mode, see the changed files, add pictures, talk, start a new session in one of
  your projects.
- Sessions you started in a terminal with `claude` are in the list too. On Windows you can write into them and stop them:
  Wisply types there what you send, as if you did it at the PC. It waits beside Claude for that, see
  [Claude in a terminal](claude-code.md#claude-in-a-terminal). What Claude asks there stands under **Questions**. A
  command that opens a screen of Claude Code, like `/config`, has to be typed in the terminal. On macOS and Linux you can
  read along.
- The terminal view, `!` lines, AI programs, accounts and keys stay on the PC. Keys in the text are masked, and the phone only
  opens folders of your projects. `wisply mobile revoke <name>` takes a phone out again.
- The phone needs a way to the PC, at home too: Tailscale on both, or a relay (`wisply mobile relay <https://host>`).

## Sessions in the window

On Windows the page **Agents** of `wisply ui` works like a chat: sessions by project on the left, the agents a session
started indented below it, the talk in the middle.

- Start a session with Claude, Codex, Kiro, Gemini CLI, OpenCode or another AI program that speaks ACP, with its folder,
  model and effort. **AI programs** there shows which ones are installed and signed in.
- Write, interrupt, answer questions and permissions with a click or in your own words, stop a session or hide it.
- `/` in the input lists every command (Claude Code, your skills, plugins, Wisply), `@` finds files, `!` runs a Wisply
  command. Drag in or paste pictures and files, or talk instead of typing: hold Space while the input is empty.
- Model, effort and mode change with the buttons below the input, for this session only.
- **Terminal** under **More** shows the real Claude Code screen, for the rare thing the chat cannot do.
- A session that runs in a terminal window of its own can only be read. The list shows what works, waits for you or
  finished in the last 24 hours, agents for one hour. The rest is behind "Show older".
- `wisply ui overlay`, or "Show it" in the settings, puts a small card on top of all windows: what works, asks you or is
  done, how much of your plans is used, and the chat of a session with one click. Ctrl+Alt+O hides and shows it.
  The camera beside the input takes a picture of the screen, you draw on it, and Enter puts it into the chat.
- Settings, "Control Claude sessions here" brings the plain page back.
