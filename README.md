<p align="center">
  <img src="docs/icon.png" width="104" height="104" alt="Wisply icon">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  One program gives your AI your real browser, your apps, a memory, a code map, short logs, videos and research,<br>
  as a few lines of text instead of screenshots. You get one window for all your AI sessions.
</p>

<p align="center">
  <a href="https://github.com/QDHShamiro/Wisply/releases/latest"><img src="https://img.shields.io/github/v/release/QDHShamiro/Wisply?style=flat-square&label=release&color=111111" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/windows%20%7C%20macos%20%7C%20linux-111111?style=flat-square" alt="Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/works%20with-13%20AI%20apps-111111?style=flat-square" alt="Works with 13 AI apps">
  <img src="https://img.shields.io/badge/selftest-222%2F222-111111?style=flat-square" alt="222/222 selftest">
  <img src="https://img.shields.io/badge/license-Apache--2.0-111111?style=flat-square" alt="Apache 2.0">
</p>

<p align="center">
  <a href="#quick-start">Quick start</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#the-window">The window</a> ·
  <a href="#wisply-remote">Remote</a> ·
  <a href="#the-numbers">Numbers</a> ·
  <a href="#read-more">Read more</a> ·
  <a href="#safety">Safety</a>
</p>

<p align="center">
  <b>English</b> · <a href="docs/i18n/README.de.md">Deutsch</a> · <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> · <a href="docs/i18n/README.ja.md">日本語</a>
</p>

**New in 7.5.2, in 67 seconds (with sound): more than one Claude account, and your phone in the terminal**

https://github.com/user-attachments/assets/68ab55c8-057d-4b38-9bcb-abdb2133fcba

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/stack-dark.svg">
  <img src="docs/stack-light.svg" width="880" alt="Stop stacking plugins. A usual stack is six tools: a browser tool, a memory plugin, a code map, a log squeezer, a video tool and a research tool. With Wisply it is one install and one command for the same six jobs. Tokens to look at a page: 4,090 with screenshots, 470 with Wisply (−88%).">
</picture>

## In one minute

AI agents usually look at a website by taking screenshots and reading the whole page. That costs thousands of
tokens per step, and the agent drives a fresh browser that is logged out of everything.

Wisply gives your AI **your** browser (with your logins) and your desktop apps as short text: what is on the screen,
what can be clicked, and one line after every click saying what changed. It runs on your computer, in the
background, and closes what it opened when the AI is done.

```
$ wisply open github.com/QDHShamiro/Wisply -f "Issues|Pull requests"
[t1] QDHShamiro/Wisply - github.com/QDHShamiro/Wisply
e3 link "Issues" ->./issues
e4 link "Pull requests" ->./pulls
$ wisply click "Issues"
ok e3 -> github.com/QDHShamiro/Wisply/issues
```

## Quick start

Give your AI the link to this page and say *"set this up"*. It asks you a few questions to click (your name, your
language, what it may do alone) and does all the rest. In Claude Code `/wisply:setup` does the same later. You can just as
well run the line for your system yourself:

**No Claude Code yet?** On Windows this one line in PowerShell brings Git and Claude Code, shows every step and then lets
Claude Code set up Wisply (you need a Claude account with Claude Code):

```
irm https://raw.githubusercontent.com/QDHShamiro/Wisply/main/scripts/start.ps1 | iex
```

**Windows, as a normal app:** download
[Wisply-Setup.exe](https://github.com/QDHShamiro/Wisply/releases/latest/download/Wisply-Setup.exe) and open it. When it
is done, the window opens; later press the Windows key and type *Wisply*. It keeps itself up to date. The file has no
paid signature, so Windows may ask once: *More info*, then *Run anyway*.

**Windows** (PowerShell or Git Bash, does the same)

```
curl.exe -fsSLO https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply.exe; ./wisply.exe setup
```

**macOS**

```
curl -fsSLo wisply https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-macos && chmod +x wisply && ./wisply setup
```

**Linux**

```
curl -fsSLo wisply "https://github.com/QDHShamiro/Wisply/releases/latest/download/wisply-linux-$(uname -m | sed 's/x86_64/x64/;s/aarch64/arm64/')" && chmod +x wisply && ./wisply setup
```

### Setup with an AI

What an AI agent does when its user asks for Wisply. The user only answers questions and may know nothing about
computers, so everyday words in their language are best. There is nothing to build and nothing to write by hand.

1. **Download.** In a new temporary folder, get the one file with the line for this system, without its last part (the
   one that ends in `setup`). Compare its SHA-256 with its line in `SHA256SUMS.txt` from the same release and stop if it
   differs. The plugin for Claude Code needs Git; if it is missing on Windows:
   `winget install -e --id Git.Git --source winget`.
2. **Ask.** `./wisply setup --questions` changes nothing and prints JSON: up to 16 questions in `windows`, made for this
   computer, and in `how` what to do with them. Ask them all before the next step. A release before 7.5.0 does not know
   the questions and sets up right away: go on with step 4.
3. **Set up.** `./wisply setup --answers "name=Max" "language=German" ...` does all of it in 2 to 5 minutes; give it a
   timeout of 10. Its self-test moves the mouse for about a minute, so tell the user before. When nobody can answer or
   the user wants no questions, plain `./wisply setup` does the same with good defaults.
4. **Check.** The last line of `~/.wisply/bin/wisply doctor` starts with `0 problems`; if not, its `FAIL` lines say what
   to do. In the output of setup, a line `next, for the AI:` is work the user said yes to, and the link behind `phone:`
   is for the user and works once. Other tools that do the same as Wisply stay on unless the user agrees to
   `wisply setup --off <names>`.
5. **Tell the user** in a few lines what is set up, that Claude Code needs one restart, that `/wisply:setup` changes the
   answers later, and that `wisply setup --undo` takes all of it back.

Setup adds Wisply to Claude Code (plugin, permissions, rules) and to the other AI apps here, and leaves skills,
connectors and tools nobody used for 14 days out of every request. Every file it changes is saved first. Web pages work
right after it in Wisply's own browser. The user's browser with its logins gets the extension by itself on Windows;
elsewhere setup prints three clicks for the user, which are optional. On a server without a screen it names one more
command, for web pages.

Then just ask: *"open my GitHub notifications and summarize them"*.

The 12 other apps (Codex, Cursor, Gemini CLI, VS Code, Claude Desktop, LM Studio, Bionic, Cline, Roo Code, Zed,
Windsurf, Antigravity) get Wisply from the same line. By hand, or as a plugin from inside Claude Code:
[Install](#install).

## What it does

| | |
|---|---|
| **Web pages and apps** | Reads, clicks and types in your own browser and in normal apps, in the background. Your mouse stays where it is. |
| **Memory** | Decisions, to-dos and earlier sessions, on your computer, as Markdown notes that Obsidian opens too. |
| **Code** | Finds code by what it does, renames it safely in the whole project, and reads the manual of a library in the version you use. |
| **Checks** | Clicks through your pages again after every change and says what broke. Looks into your databases, and can only read there. |
| **Long output** | Logs, searches and JSON reach the model as the lines that matter. The full text stays on disk. |
| **Video and research** | Watches a video with its speech and scenes, and answers a question from several web pages with links. |
| **Your AI sessions** | On Windows [one window](#the-window) for your sessions with Claude, Codex and other AI programs, as a chat. |
| **From the couch** | [Wisply Remote](#wisply-remote): your AI sessions live on the phone, with Claude's questions, spoken tasks, files and the screen of the PC. |
| **3D models** | A few lines of text become a finished model for a game engine or a 3D printer, from a mug to a furnished house, with moving parts and short films. More: [docs/forge.md](docs/forge.md). |
| **While you play** | Slows other programs down while a game runs, and lets them go again after it. |

Every feature with its command: [docs/features.md](docs/features.md). How it does that: [docs/how.md](docs/how.md).

## The window

`wisply ui` opens it. It has your projects, notes, to-dos and token use, a graph of your notes and code, and news about
new AI models. On Windows it also runs your AI sessions:

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/window-dark.png">
  <img src="docs/window-light.png" width="880" alt="The Agents page of the Wisply window, with example data. On the left the sessions by project, below them how much of the Claude and Codex plan is used. On the right the talk with Claude, which asks where a search should run and offers two answers to click.">
</picture>

- Sessions of all your AI programs stand in one list. Claude, Codex, Kiro, Gemini CLI and OpenCode were tried; other
  programs that speak the same open protocol (ACP) can be added.
- Each one is a chat. You read along while the AI writes, interrupt it, and answer its questions with a click or in your
  own words. *Changes* shows the files that are not committed yet, line by line.
- In the input `/` lists commands and skills, `@` finds files, and pictures go in by dragging. Hold Space and talk: the
  words are recognised on your PC, and nothing is sent before you press Enter.
- Model, effort and mode change with one click, for this session only.
- The list shows how much of your Claude and Codex limits is used. Windows tells you when a session is done or has a
  question.

More: [sessions in the window](docs/phone.md#sessions-in-the-window), [notes and graph](docs/memory.md).

## Wisply Remote

Your AI sessions on the phone. They go on running on your PC, and both show the same.

```
wisply remote
```

Scan the code it shows with the camera of the phone. The first time that pairs the phone, then your session opens in the
browser. There is no app to install and no account.

- **Read along and write**, also while the AI works. Stop it, send a picture, or say the task instead of typing it.
- **Answer** questions and permissions, with the exact command or change in front of you.
- **Start** a new session in one of your projects, with the model, effort and mode you want.
- **Plain `claude` in a terminal** is in the list too. On Windows you can write into it from the phone.
- **The PC itself**: screen, files, volume, lock.

The phone needs a way to the PC: Tailscale on both, or your own relay. Only a phone you paired gets in, the code works
once for 10 minutes, and `wisply mobile revoke <name>` takes a phone out again. More:
[Remote](docs/phone.md#remote), [Claude in a terminal](docs/claude-code.md#claude-in-a-terminal).

## What it replaces

AI setups tend to grow one plugin per job. Wisply does these jobs in one program, and `wisply bench stack` measures
each one by hand, with Wisply and with the single-purpose tool, and checks that the answer keeps the facts that matter.

| Job | Usually | With Wisply | Measured (`wisply bench stack`) |
|---|---|---|---|
| Use web pages | a browser tool with screenshots | `open`, `snap`, `click` | 326–341 tokens instead of ~2,564 (screenshot + text) |
| Remember across sessions | a memory plugin (like claude-mem) | `remember`, `recall` | 156 tokens instead of 7,289 (the whole notes file) |
| Find code | a code map (like graphify) | `code` | 54 tokens, 6/6 facts; graphify 57 tokens, 1/6 |
| Read long logs | a log squeezer (like rtk) | by itself, see [Headroom](docs/headroom.md) | 602 tokens; `rtk err` 738, both 9/9 facts |
| Watch videos | a video tool | `frames` | 648 tokens instead of ~14,100 (6 screenshots) |
| Research | a research tool | `research` | 156–213 tokens instead of 9,255–10,217 (the pages it read) |

Where another tool is still shorter, and what was not measured: [Honest numbers](docs/honest-numbers.md).

## The numbers

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/compare-dark.svg">
  <img src="docs/compare-light.svg" width="880" alt="Tokens per step. Look at a page: 4,090 with screenshots, 470 with Wisply (−88%). See what a click did: 2,350 vs 13–53 (−98%). A 14-minute video: 14,100 vs 518 (−96%). A task done before: 916 vs 40 (−96%).">
</picture>

The picture counts single steps. This one counts whole jobs: 26 small tasks (find code, fix a bug, read a build
log, rename, review a change, fill a web form), each done 8 times by Claude Code alone and 8 times with Wisply 5.8.0,
in turn, on Haiku 5.5 with a fresh home folder. A script checks every answer. 17 of the tasks were kept apart and
never used while tuning Wisply.

| Mean per task | Claude Code alone | With Wisply | Difference (95% range) |
|---|---:|---:|---:|
| Tokens, all requests together | 135,400 | **103,800** | **−23%** (−28 to −18) |
| Requests | 5.1 | **4.0** | **−22%** (−26 to −19) |
| Tokens written | 2,086 | **1,717** | **−18%** (−21 to −14) |
| Cost at list prices | $0.0040 | **$0.0035** | **−13%** (−18 to −8) |
| Time | 12.8 s | 12.4 s | −3% (−7 to +1), no real difference |
| Right answers | 208 of 208 | 208 of 208 | the same |

Version 7.0 needs 35% fewer tokens than 6.1 on tasks like these (29% on the ones kept apart) when setup may leave out
the tools and skills of Claude Code that nobody used for 14 days, and as many as before when it may not.

Version 7.5 in the same kind of test (19 tasks, Haiku 5.5): 58% fewer tokens on the 14 tasks that were used while
tuning it, no difference on 5 new ones. It helps most when a request names a file, a function or a log. How all of
this was measured, single steps, other tools: [docs/numbers.md](docs/numbers.md).

## What you need

| | |
|---|---|
| 💻 **A computer** | Windows 10/11, macOS or Linux |
| 🌐 **A browser** | Brave, Chrome, Edge, Vivaldi, Opera, Opera GX, Arc, Yandex, Thorium, Comet, Whale and more; Firefox, LibreWolf, Zen, Floorp, Waterfox; any other browser with `wisply browser add` ([docs/browsers.md](docs/browsers.md)) |
| 🤖 **An AI app** | Claude Code, Codex, Cursor, VS Code, Claude Desktop or any other MCP client |

Nothing else. No Python, no Node, no account. Wisply is one program.

## Install

The line from the [Quick start](#quick-start) is all it takes. As a plugin, from the archive, for one app or by hand:
[docs/install.md](docs/install.md). `wisply setup --undo` takes everything back.

## 3D models and films

Forge comes with the line in [Quick start](#quick-start). A first model, saved as `mug.forge`:

```
model mug
part body mat=ceramic(#2a6ab0) round 0.003
  tube 0.045 0.005 0.1 at 0 0.05 0
  cyl 0.045 0.006 at 0 0.003 0
part handle mat=ceramic(#2a6ab0)
  torus 0.03 0.007 at 0.05 0.05 0
```

```
wisply forge build mug.forge -o mug.glb --png mug.png
```

- **Any AI:** Claude Code has the skill `wisply:forge`, the other apps above have the MCP tool `forge`, and any AI that
  can run commands starts with `wisply forge help`.
- **Files:** GLB, FBX, OBJ, STL, 3MF, STEP, an HTML viewer, and films as pictures or MP4 (MP4 needs ffmpeg).
- **Licence:** Apache 2.0, like the rest of Wisply.

More: [3D models and films](docs/forge.md).

## Read more

| | |
|---|---|
| [Install and update](docs/install.md) | other ways to install, one app by hand, what setup changes and how to take it back |
| [Everything it does](docs/features.md) | every feature in one table |
| [How it works](docs/how.md) | refs instead of pixels, routines, memory, pictures |
| [Commands](docs/commands.md) | every command with an example |
| [Memory, notes and code map](docs/memory.md) | Obsidian, the window, `scout`, search by meaning |
| [Long chats, fewer tokens](docs/claude-code.md) | compact, cold cache, `lean`, waiting without polling |
| [Headroom](docs/headroom.md) | how long logs get short, and how to see the full text |
| [Many steps, routine jobs, own tools](docs/automation.md) | `codemode`, `job`, `proof`, headless |
| [Agent board and phone](docs/phone.md) | your sessions in the window, and answering and controlling from the couch |
| [3D models and films](docs/forge.md) | what Forge builds, which files it writes, checks before printing |
| [PC optimizer](docs/pc.md) | what it slows down while you play, and what never |
| [Browsers](docs/browsers.md) | which work, and how to add one |
| [The numbers](docs/numbers.md), [honest numbers](docs/honest-numbers.md) | every measurement, and where another tool is better |
| [What is new](CHANGELOG.md) | every version |

## Safety

- Banking and payment sites are read-only (`~/.wisply/blocklist.txt`).
- Buttons that look irreversible (buy, pay, delete, merge a pull request …) need `--yes`.
- Hidden text never reaches the model, which blocks a common prompt-injection trick. A URL with a long query to a
  site not opened yet needs `--yes`, so injected instructions cannot quietly send data out.
- Secrets come from environment variables (`--env VAR`) and are never logged.
- **Ctrl+Alt+End** stops everything at once.
- Every release is built by CI from the tag, with a GitHub build attestation
  (`gh attestation verify <file> -R QDHShamiro/Wisply`) and `SHA256SUMS.txt`. Or build it yourself:
  `cargo build --release -p wisply`.

<details>
<summary><b>Files it creates, and how to remove it</b></summary>

Everything lives in `~/.wisply/` (`%USERPROFILE%\.wisply\` on Windows): the programs in `bin\`, the extension, the
memory database, the archive (`kept\`), your notes (`vault\`, plain Markdown), the code maps (`code\`, one that nobody asked for 30 days goes), the full text behind every Headroom
cut (`headroom\out\`), routines, the last 300 tasks they are learned from (`wisply routine forget` clears them), a 24 h
output cache and an action log without typed text or secrets. Windows also gets the browser link in the registry and
`.wisply\bin` in your user `Path`; macOS and Linux get host files in each browser's `NativeMessagingHosts` folder and
`wisply` in `~/.local/bin`.

```
wisply uninstall          # browser link and WISPLY_BIN off, daemon stopped
wisply uninstall --purge  # also removes the files in ~/.wisply (memory and notes stay)
```

</details>

<details>
<summary><b>Troubleshooting and limits</b></summary>

| Problem | Fix |
|---|---|
| `no browser ... connected` | `wisply setup` |
| `wisply: command not found` | open a new terminal after `setup` |
| `cannot script this page` (brave://, Web Store) | `wisply snap w1 --web` controls the browser window instead |
| Something hangs | `wisply stop`; the next call starts fresh |

- Firefox has no `debugger` extension API: Wisply clicks and types there with page events, not real input. A few pages
  tell the two apart. Its add-on is loaded as a temporary one for now
  ([docs/browsers.md](docs/browsers.md)). Safari is
  steered on a Mac without any add-on, with a few limits (same page). No iPhone.
- macOS: the terminal needs Accessibility and Screen Recording in System Settings > Privacy & Security; `setup` says
  when one is missing. Keys go to the app in front.
- Linux: everything works on X11 and is tested there on every push. Under Wayland the basics work (AT-SPI, ydotool,
  grim); filming a window needs X11. OCR needs tesseract.
- macOS and Linux have had less real-world use than Windows.
- Apps running as administrator only take input when the terminal runs as administrator too.

</details>

## Development

```
cargo build --release -p wisply -p wisply-ui
target/release/wisply setup --manual    # copies to ~/.wisply/bin, restarts an old daemon
wisply ext-reload && wisply selftest && wisply bench
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

`DEVELOPING.md` is the runbook: layout, traps and how to verify a change.

## Code signing, license

Windows releases are meant to be signed through the SignPath Foundation (application pending), see
[CODE_SIGNING.md](CODE_SIGNING.md).

Apache License 2.0 (see `LICENSE` and `NOTICE`). The name and the logo are not covered by the license, see
`TRADEMARKS.md`. Security reports: `SECURITY.md`. Bundles [Defuddle](https://github.com/kepano/defuddle) (MIT).
