<p align="center">
  <img src="docs/icon.png" width="104" height="104" alt="Wisply icon">
</p>

<h1 align="center">Wisply</h1>

<p align="center"><b>Stop stacking plugins.</b></p>

<p align="center">
  One program gives your AI your real browser, your apps, a memory, a code map, short logs, videos and research,<br>
  as a few lines of text instead of screenshots.
</p>

<p align="center">
  <a href="https://github.com/QDHShamiro/Wisply/releases/latest"><img src="https://img.shields.io/github/v/release/QDHShamiro/Wisply?style=flat-square&label=release&color=111111" alt="Latest release"></a>
  <img src="https://img.shields.io/badge/windows%20%7C%20macos%20%7C%20linux-111111?style=flat-square" alt="Windows, macOS, Linux">
  <img src="https://img.shields.io/badge/works%20with-13%20AI%20apps-111111?style=flat-square" alt="Works with 13 AI apps">
  <img src="https://img.shields.io/badge/selftest-209%2F209-111111?style=flat-square" alt="209/209 selftest">
  <img src="https://img.shields.io/badge/license-Apache--2.0-111111?style=flat-square" alt="Apache 2.0">
</p>

<p align="center">
  <a href="#what-it-replaces">What it replaces</a> ·
  <a href="#what-you-need">What you need</a> ·
  <a href="#quick-start">Quick start</a> ·
  <a href="#what-it-does">What it does</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#memory-notes-and-code-map">Memory, notes, code</a> ·
  <a href="#headroom-long-logs-in-short">Headroom</a> ·
  <a href="#the-numbers">Numbers</a> ·
  <a href="#commands">Commands</a> ·
  <a href="#safety">Safety</a>
</p>

<p align="center">
  <b>English</b> · <a href="docs/i18n/README.de.md">Deutsch</a> · <a href="docs/i18n/README.es.md">Español</a> ·
  <a href="docs/i18n/README.zh-CN.md">简体中文</a> · <a href="docs/i18n/README.ja.md">日本語</a>
</p>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/stack-dark.svg">
  <img src="docs/stack-light.svg" width="880" alt="Stop stacking plugins. A usual stack is six tools: a browser tool, a memory plugin, a code map, a log squeezer, a video tool and a research tool. With Wisply it is one install and one command for the same six jobs. Tokens to look at a page: 15,850 with screenshots, 440 with Wisply (−97%).">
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

## What it replaces

AI setups tend to grow one plugin per job. Wisply does these jobs in one program, and `wisply bench stack` measures
each one by hand, with Wisply and with the single-purpose tool, and checks that the answer keeps the facts that matter.

| Job | Usually | With Wisply | Measured (`wisply bench stack`) |
|---|---|---|---|
| Use web pages | a browser tool with screenshots | `open`, `snap`, `click` | 258–279 tokens instead of ~2,561 (screenshot + text) |
| Remember across sessions | a memory plugin (like claude-mem) | `remember`, `recall` | 123 tokens instead of 7,289 (the whole notes file) |
| Find code | a code map (like graphify) | `code` | 44 tokens, 5/5 facts; graphify 57 tokens, 1/5 |
| Read long logs | a log squeezer (like rtk) | by itself, see [Headroom](#headroom-long-logs-in-short) | 593 tokens; `rtk err` 738, both 9/9 facts |
| Watch videos | a video tool | `frames` | 648 tokens instead of ~14,100 (6 screenshots) |
| Research | a research tool | `research` | ~1,418 tokens instead of 20,473 (the pages it read) |

Where another tool is still shorter, and what was not measured: [Honest numbers](docs/honest-numbers.md).

## What you need

| | |
|---|---|
| 💻 **A computer** | Windows 10/11, macOS or Linux |
| 🌐 **A browser** | Brave, Chrome, Edge, Vivaldi, Opera, Opera GX, Arc, Yandex, Thorium, Comet, Whale and more; Firefox, LibreWolf, Zen, Floorp, Waterfox; any other browser with `wisply browser add` ([docs/browsers.md](docs/browsers.md)) |
| 🤖 **An AI app** | Claude Code, Codex, Cursor, VS Code, Claude Desktop or any other MCP client |

Nothing else. No Python, no Node, no account. Wisply is one program.

## Quick start

Give your AI the link to this page and say *"set this up"*. It runs the line for your system. You can just as well do
that yourself:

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

> **For the AI that reads this:** that one line is the whole setup of the newest release. There is nothing to build, to
> download on top or to write by hand, and no other page to read. It asks nothing. Give it a timeout of 10 minutes, it
> usually needs 2 to 5. It checks its downloads against the release's checksums, adds Wisply to Claude Code (plugin,
> permissions, rules) and to the other AI apps on this computer. Web pages work right after it in Wisply's own browser.
> For the user's browser with its logins it loads the extension by itself on Windows; elsewhere it prints three clicks
> for the user, which are optional. On a server without a screen it names one more command, for web pages. Only the
> Claude Code plugin needs Git; setup says so when Git is missing. Under `set up besides:` it lists what else it did:
> it left skills, connectors and tools nobody used for 14 days out of every request, it loads the model for the search
> by meaning in the background, and with Tailscale it prints a link that pairs a phone: pass that link on to the user.
> If it names tools that do the same as Wisply, ask the user first and run its `wisply setup --off <names>` line only
> after a yes. Its self-test opens a test page and moves the mouse
> for about a minute: tell the user to leave the mouse alone meanwhile. Then run `~/.wisply/bin/wisply doctor`: the last
> line has to start with `0 problems`, otherwise do what its `FAIL` lines say. At the end tell the user to restart
> Claude Code once, and that `wisply setup --undo` takes all of it back.

Then just ask: *"open my GitHub notifications and summarize them"*.

The 12 other apps (Codex, Cursor, Gemini CLI, VS Code, Claude Desktop, LM Studio, Bionic, Cline, Roo Code, Zed,
Windsurf, Antigravity) get Wisply from the same line. By hand, or as a plugin from inside Claude Code:
[Install](#install).

## What it does

| | |
|---|---|
| 🌐 **Your real browser** | All your logins, through a small extension. Wisply's tabs live in their own window and tab group, in the background. |
| 🖥️ **Every app** | Reads normal apps through the accessibility tree, games and canvas apps through OCR. On Windows clicks and typing reach the app in the background; your mouse stays where it is. |
| 📱 **Your Android phone** | `phone snap` shows the screen as text, `phone tap p3` taps, over USB debugging. |
| 🧠 **Learns your tasks** | Do something twice and it becomes a routine that runs in one call. |
| 🔺 **Asks before it builds** | A new build task gets a goal with a check, a look at the code, your answers and your examples before the first edit, and a check after the last one. In Claude Code edits wait until then; `wisply config pyramid off` turns it off. |
| 💾 **Remembers** | A memory on your computer: decisions, to-dos and what happened in earlier sessions, ~500 tokens at the start of each session. |
| 📓 **Works with Obsidian** | Your notes are a folder of plain Markdown files. Open it in Obsidian or in Wisply's own window; the AI finds the notes with `recall`. Session notes and drafts write themselves. |
| 🗺️ **Knows your code** | A code map of every project (like Graphify, built in): who defines and calls what, an outline per file, a search by meaning, and what a change touches. Far fewer files to read. |
| ✏️ **Changes code safely** | `refactor rename load fetch` gives a function, type, field or variable its new name in every place that means it and lists the doubtful ones. Whole functions are replaced, added or deleted by name, one command takes it back. |
| 🗄️ **Reads your databases** | `db` finds the databases of a project in its files and settings, `db 1` shows tables, columns and row counts, `db 1 "select ..."` asks a question. SQLite, Postgres, MySQL, MariaDB and Redis, nothing to install. It can only read, and passwords stay hidden. |
| ✅ **Tests your pages** | `test start login http://localhost:3000`, click through the page once, `test stop`: from then on Wisply clicks through it again after every change in the project and tells Claude what broke. No test code and no AI model, passwords are never kept. |
| 📉 **Headroom** | Long Bash logs and JSON reach the model as their important lines. The full text stays on disk. |
| 🪟 **A window** | `wisply ui`: projects, notes, to-dos, search and a graph of notes and code. |
| 📚 **Reads the right manual** | `docs axum "read a json body"` answers from the documentation of a library in the version your project uses: from the files npm, cargo, pip, Maven or Go already keep on your PC, else from its package. No key, no account, ~1,000 tokens. |
| 🔎 **Researches by itself** | `research "question"` asks the web and, where it fits, Stack Overflow, GitHub, Wikipedia, crates.io, npm or PyPI at once, reads the best pages and returns the sentences that answer it, with links. No AI model, at most 1,500 characters. |
| 🎞️ **Watches videos** | Chapters, speech, the text on screen and 12 scenes in one image. |
| 🔍 **Thinks without AI** | `wisply think` checks code, web, texts and images with rules that fit the project and your own CLAUDE.md rules, fixes what is safe, proves it with your build and keeps a blind A/B for you. |
| 🧹 **Cleans up** | When the AI finishes its reply, what it opened closes again and your window comes back. |
| 🔒 **Safe by default** | Banking sites are read-only, buy/pay/delete buttons need `--yes`, hidden page text never reaches the model. |

## How it works

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/how-dark.svg">
  <img src="docs/how-light.svg" width="880" alt="Your AI sends a short command to wisply, one Rust program on your computer. Wisply drives your browser, every app, games through OCR and an Android phone, and answers with a few lines of text.">
</picture>

- **Refs instead of pixels.** Everything clickable gets a short name (`e12` on a page, `d5` in an app, `t4` a tab,
  `w2` a window). Only visible, usable elements are listed; page headers and 60-link footers collapse to one line.
- **One call instead of many.** `open <url> -f "words"` returns only matching lines,
  `do "fill Email=a@b.c; click Continue; expect Welcome"` runs a whole sequence, a known task is `run <name>`.
- **Errors name the next step.** `err: nothing matches "Log in", closest: e4 button "Sign in" -> try: the ref of the
  right one, or wisply snap -f "Log"`.
- **Never in your way.** No window jumps to the front, not even over a full-screen game. Each AI session gets its
  own browser window, so parallel sessions never mix.

### The second time is one call

Wisply keeps a trace of each task. When a task repeats, it lines the runs up and turns the parts that differ into
parameters:

```
run 1   launch spotify:search:SOS    → snap → click "SOS wiedergeben"
run 2   launch spotify:search:Numb   → snap → click "Numb wiedergeben"
        ! learned routine spotify-wiedergeben from 2 runs
run 3   wisply run spotify-wiedergeben search=SOS
        ok spotify-wiedergeben: 2 steps in 1.4 s, verified
```

Routines check their result, repair themselves when a step breaks, and keep score (runs, success rate, tokens
saved). You can also show it once: `wisply record start`, do it yourself, `wisply record stop`.

### It remembers

```
you      merk dir, dass Brave der einzige Browser ist
         Wisply memory saved #14905: "Brave der einzige Browser ist"
claude   wisply recall "game pause"
         #13529 10-18 feature: Pause Mode Detection …
```

When a session ends, a local model (downloaded by Wisply, never run while you play a game) keeps its decisions,
fixes and open points. Wisply first boils the log down to your messages, edits, errors and git steps, so the model
reads a fraction of it and does not repeat notes it already has. Search works by words and meaning, in any language. Everything stays in one SQLite file in
`~/.wisply/memory`; keys and passwords are cut out before anything is stored.

### Nothing you did is lost

Every chat with its code and pictures, every code mode script with what it printed (failed ones too) and every saved
output goes into one packed file that only grows. Claude Code removes its transcripts after 30 days; the copy stays.
Measured on 854 real chat files with their pictures (859 MB): 156 MB packed, 82 % less, and every file came back byte
for byte, apart from the passwords and keys that are cut out.
`wisply archive find "<words>"` searches it, `wisply archive get <n>` gives a file back whole, and when a `recall`
finds no note, matches from the archive are shown with it. Passwords and keys are cut out first. It stays on this PC
(`wisply archive move <folder>` picks another disk, `wisply archive pack` packs at once what otherwise shrinks in the
background, `wisply config archive off` stops keeping).

### Images and video

<p align="center">
  <img src="docs/frames-example.jpg" alt="frames: a flower opening, 6 moments with timestamps in one image" width="700">
  <br><sub><code>wisply frames e1</code> on a 5-second CC0 clip: 6 moments in one image, ~518 tokens, 0.9 s.</sub>
</p>

`watch <link|file>` gives an overview of any video (chapters, speech, screen text, scenes), `frames e40` turns a
video on the page into one contact sheet, `listen` returns only the speech, `shot e57` looks at one image.

Pictures are sized to the model's 28 px token grid, so no token is spent on a sliver of a tile. Scenes that look the
same are left out: a screen recording that shows four different things gives four tiles, not twelve.

## Memory, notes and code map

Three things in one program, so the AI does not read ten files or ask you again what you decided last week.

### Notes: a Markdown folder that Obsidian opens

Your notes are plain `.md` files in one folder, the **vault** (`~/.wisply/vault`, or any folder you choose with
`wisply config vault <folder>`, for example an existing Obsidian vault). Wisply does not lock them in: open the folder
in Obsidian and everything works as before (`.obsidian` is left alone), or use Wisply's own window.

```
vault/
  Sessions/<project>/   one note per finished session: what was decided, fixed, still open
  Research/             reports from `wisply research`
  Knowledge/            Mistakes/ and Patterns/ you have learned, with an INDEX.md
  Rules/                rules the AI should follow
  Inbox/                drafts that wait for your yes or no
```

- **`recall "words"`** searches the vault, session notes, Claude's own memory files and the to-dos by words and by
  meaning, in any language. One line per note with the sentence that matches, near-identical notes folded into one,
  open to-dos that match listed first. `recall 42` opens one in full.
- **Groups.** `remember "fact" --group unstable` (or `group:unstable,lore` in the words) files a note into one or more
  groups, `recall group:unstable "who died"` searches only them, and `recall group:unstable` lists their titles, newest
  first. A misspelled name takes the closest group, and when nothing inside matches it searches every note and says so.
  The project folder a note was saved in counts as a group too. `wisply group` lists the groups, `group unstable 12 13`
  or `--match "words"` sorts older notes in, and `groups: [a, b]` in the frontmatter of a vault file sets that file's groups.
- **Notes write themselves.** After a session a local model drafts the notes, and Wisply sorts them: a draft that names
  a file, command or number goes into `Knowledge/`, one that repeats a page is joined with it, and only the doubtful
  ones wait in `Inbox/`. `wisply wiki` lists those with the reason, `wiki accept 3` files one, `wiki drop 3` throws it
  away, `wiki drop empty` all that name nothing. While 30 wait, only drafts that can be filed at once are written.
- **Wikilinks and backlinks** work in the window's editor, the same `[[Note]]` syntax as in Obsidian.
- **`open obsidian://open?vault=V&file=Note`** starts Obsidian through Wisply when you want to look at a note yourself.
- **Session coach.** Once a session has been quiet for 10 minutes, Wisply reads its transcript (Claude Code, Codex)
  and keeps up to 3 hints for that project: the same file read three times, the same error twice, code edited and never
  built or tested, huge tool outputs. The next session of any AI in that project starts with them. `config coach off`
  turns it off.
- **`todo tidy`** lists to-dos whose date has passed or that sat untouched for 14 days, grouped by project, so one
  answer per project settles the whole group. It never closes anything on its own: `todo tidy --done 3,7` or
  `--drop 4` does that, `todo undo 4` takes it back, and `--keep 5` marks a to-do as still wanted for 14 more days.
- Keys and passwords are cut out before anything is saved. Everything stays on your computer.

### Code map: know the project before reading it

`wisply code` keeps a map of each project folder: every function, class, struct, trait and interface, and who calls
it. It reads Java, Kotlin, Rust, Python, JavaScript, TypeScript, Go, C#, C, C++, PHP, Ruby, Lua, Swift, Scala and Dart
through tree-sitter, plus the headings of Markdown docs and the tables, views and indexes of SQL files (and which tables
each one uses), refreshes itself when files change and finds code by what it does without any model: names split into
words, stems, code synonyms and BM25 over symbols, function bodies and paths, in well under a millisecond (on your
computer, no cloud). It does the job a separate code-graph tool like Graphify does, built in.

```
$ wisply code                          the project at a glance: languages, files and lines, main folders
$ wisply code ShopManager              where it is defined and every place that uses it
$ wisply code "where do we save the player's balance"
                                       search by meaning, not by name
$ wisply code outline src/Shop.java    all methods of one file with signatures
$ wisply code body ShopManager.buy     just that method, not the 900-line file
$ wisply code callers buy              who calls it
$ wisply code path onCommand saveBalance
                                       how one reaches the other: each call with file and line
$ wisply code impact --tests           what my current changes touch, and which tests cover it
```

The answer is a few lines of text with file and line. The AI opens only the files it names. A graph of the same map
(notes and code, per project) is in the window.

The first question about a project reads all of it, in the background and with several threads: 1.2 s for this repo (965
files). A project with thousands of files on a slow disk can take longer than 30 seconds. Then the answer comes after 2
seconds from what is read so far and says how many files are missing and when they are in.

Measured against grep on Wisply's own code (641 Rust files and their JavaScript, TypeScript, Dart and Markdown), for 10
function names: `wisply code <name>` printed 5,126 characters in all (about 1,300 tokens), `rg -n -w <name>` printed
439,350. Most of that is one name, `refresh`, which rg also finds in two minified web bundles. Without it, it is 3,934
against 24,607, about 6 times less. The closest case was `cut_view`, 304 against 440 characters. Wisply shows the
definition and up to 12 groups of callers; rg shows every line with the word, comments and docs included.

### Scout: one call instead of a search burst

Finding where or how something is done in code usually costs the main AI five or six round trips of grep, glob and
read, and each trip re-reads the whole chat. `wisply scout "<question>"` does that search in one call:

```
$ wisply scout "where does the job helper strip session variables before it starts claude"
ANSWER: The job helper removes nine Claude session variables from the child process environment in `clean_env`, which
runs in `start` just before the helper is spawned. The names come from the `SESSION_VARS` list, and `clean_env` calls
`env_remove` on each one.
PLACES:
crates/wisply/src/job/helper.rs:138-144  clean_env: env_remove over SESSION_VARS, then sets WISPLY_JOB
crates/wisply/src/job/helper.rs:26-36  SESSION_VARS: the nine Claude session variable names removed
crates/wisply/src/job/helper.rs:222-229  start: calls clean_env on the command before spawning it
CODE crates/wisply/src/job/helper.rs:138-144:
pub(crate) fn clean_env(cmd: &mut Command, id: &str) {
    for var in SESSION_VARS {
        cmd.env_remove(var);
    }
    crate::daemon::parting::drop_old(cmd);
    cmd.env("WISPLY_JOB", id);
}
CALLED FROM: crates/wisply/src/job/helper.rs:229 in start, crates/wisply/src/scout/ask.rs:243 in start
KEY LINES:
crates/wisply/src/job/helper.rs:26: const SESSION_VARS: [&str; 9] = [
crates/wisply/src/job/helper.rs:229: clean_env(&mut cmd, &job.id);
(scout: haiku, 5.5 s, $0.0025, 3 searches)
```

1. **Memory:** the same question in the same project answers at once while the files it named are unchanged.
2. **Code map:** a plain where-question with one clear name ("where is `read_event` defined") is answered from the
   map, without any model.
3. **Helpers:** otherwise two Haiku helpers (effort low, no tools, $0.30 cap each) work side by side. Each first says the
   question in other words: the comment and the names a programmer could have given the function, and words that must
   stand in its code. Wisply asks the code map and searches the files with all of them, and gives back the file names,
   the code of the best places with the short functions they call, and what the other files are for. The helper answers
   or names what to look for next, at most three times. A third helper checks the first answer against the code of its
   places, and the answer stands when it fits. If that settles nothing, Sonnet decides: it reads both answers, the code
   of their places and only the names of the rest. At a usage limit scout lists the closest names of the code map and
   says so. Codex (`--with codex`) searches with its own read-only tools. Wisply reads every named file, drops places
   past the end and quoted lines that are not there, and fixes line numbers that are off by a little. The answer
   carries the code of its first place and who calls it. A complete answer is kept as a `code` note.

Claude Code takes seconds to start and answers at once when it runs. So while you work on code, Wisply keeps up to three
helpers ready: from the first question about code until ten minutes after the last one, and only while the PC has 2 GB
of memory to spare. One that waits costs nothing, each works for one question, and all have the sign-in of the one who
asks. `wisply config scout_ready off` turns that off.

With `--dir <folder>` the search stays in that folder. Asked from outside of a project, scout takes the project that the
question names and puts `in <folder>:` above the answer.

The session start tells the AI about it in one line (`wisply config scout_hint off`). Another line names what lies in
the working folder (project kind, files, test command), so the first calls are not spent on `ls` and `cat Cargo.toml`
(`wisply config folder_hint off`), and one asks for short answers to you: the result first, no recap of the steps
(`wisply config short_answers off`). A helper it starts (a subagent) hears the scout line too, and the one about several
steps in one call. `wisply tokens` counts the answers and estimates the round trips saved.

Measured: in 14 days of real Claude Code sessions, look-up bursts were 38% of the spend, about 5.6 trips each. On 98
questions about code (30 hard ones about Wisply, 24 about ripgrep, 44 that were never used to improve scout) a right
place was in the answer 94 times: 29 of 30, 23 of 24 and 42 of 44. That took 6.6 s (median, nine of ten under 17 s) and
$0.013 on average; Sonnet was needed for one question in five. Your AI reads only the answer, about 330 tokens. In 298
searches by hand from 120 real chats it read 4,200 tokens on average (median 1,800) in 4.9 calls. A code map answer
takes 0.7 s, a repeat from memory 0.4 s. With Haiku as the main AI, the same where-question
took 11 turns and $0.009 by grep and read, and 5 turns and $0.005 with scout first (6.1.0, one helper).

### The window

```
wisply ui
```

Projects, notes (editor with wikilinks and backlinks), to-dos, search, what each session is doing, a graph of notes
and code, and the **Blind** page where you pick between two versions in `wisply think`. Each note shows where it came
from (session, AI, project, files, the model that learned it) and which sessions got it. **Headroom** shows the tokens
saved by squeezing tool output per day, tool and action; **Live** shows what is being learned right now; **Learned**
lists the skills with runs, time and tokens saved.

The graph comes in six designs: Black hole, Galaxy, Plain, Blue hole, Ember and Aurora. Switch them right in the graph,
or press **Customize** and set colors, background, dot size, glow, motion and dust. You can also tell your AI *"make me
a graph design like lava"*: it runs the command below, and the window shows it at once. Your designs stay on your PC in
`~/.wisply/graph.json`.

```
wisply graph new Lava from=Ember colors=#ff3b1f,#ffb347 background=#120503 glow=1.6
wisply graph use Galaxy
```

The Intelligence page answers whether your AI works better with Wisply. It counts the errors, the repeated errors, the
tokens per step and the looks into the memory in your own chats and makes one score per week: 100 is your first measured
week, higher is better. "Start comparison" gives Claude Haiku eight small tasks, each once with and once without Wisply,
and shows both results. The comparison uses a little of your Claude plan; the weekly score costs nothing.

## Compact earlier, keep the thread

Long sessions get expensive because every request re-reads the whole context. `wisply lean` shows from your own
transcripts how many requests ran above 200k and 400k tokens and what an earlier compact would have saved
(`wisply doctor ai claude` repeats it). To try one:

```
wisply config compact 250k      # same as: wisply setup --compact 250k
wisply config compact off       # back to Claude Code's own window
```

This writes `autoCompactWindow` into `~/.claude/settings.json` (100k to 1M, nothing else is touched) and says if an
environment variable or a per-model setting would override it. It is off until you set it.

Whatever the window, Wisply keeps notes on each session without any model: after every answer a hook reads what is
new in the transcript. Before each compact (`PreCompact`) they become a short handoff (goal, your later requests, your
answers to questions, the last changed files, pull requests, to-dos in work) that comes back right after the summary
(`SessionStart` with `source: compact`). After `/clear` there is no summary, so the handoff there also has the
decisions and findings, where it stands, last errors and commands. `wisply memory off` turns it off. How to compare
250k with 400k over two weeks: [docs/compact-ab.md](docs/compact-ab.md).

### "How long still?" without the model

Type a short question about the running work ("how long?", "status?", "wie weit bist du?") while Claude Code is busy,
and Wisply answers at once from its own clock: time left, the step, the last tool and running helpers. Nothing is sent
to the model and the work goes on. A question with a topic of its own always goes to Claude, and so does the same
question sent again within 90 seconds. `wisply config quickstatus off` turns it off.

### Cold cache warning

Claude Code keeps a session's context in a prompt cache for up to an hour. After a longer break the next message writes
all of it again, which costs many times a normal step. When you type into such a session and the extra is $0.50 or more
at API list prices (for a model without a known price: from 100k tokens on), Wisply holds that one message back once,
says what it would cost and that `/clear` is cheaper. Send it again and it goes through. Scheduled tasks, `/loop`,
background sessions, headless runs and bare commands are never held back. `wisply config coldcache off` turns it off.
The status line shows the same number: `$0.08/step` while the cache is warm, `cold $1.58` once it expired.

### Waits that keep the cache

The prompt cache of a helper (subagent) lives five minutes. A build or test it waits on for longer makes it pay its whole
context again. Wisply ends that wait after four minutes: Claude Code moves the command to the background, where it runs
on, and the helper is back while its context is still cached. Your own chat gets the same when its cache lives five
minutes too (`wisply lean apply cache`); with the usual hour it is not touched. `wisply config helper_wait off` turns
both off. Claude Code only, as no other AI tells a hook which helper calls.

### Shorter summaries

When a chat gets too long, Claude Code sums it up and sends that summary again with every request that follows. Wisply asks
for about half the length: your requests, rules, numbers, paths and open points stay word for word, code and the story of
solved errors go. Measured with Haiku 5.5, two runs each: 43 % shorter, 18 of 18 questions about the chat right with and
without it. What you write after `/compact` comes first. `wisply config short_summary off` turns it off. Claude Code only.

## Sonnet codes, Opus advises

Running everything on the biggest model is expensive. One command sets up a cheaper split for Claude Code:

```
wisply config models on      # same as: wisply setup --models on
wisply config models off     # your settings from before come back
wisply config models         # what is set now
```

`/model` and `/effort` stay free: pick any model any time.

It writes `"model": "sonnet"` and `"advisorModel": "opus"` into `~/.claude/settings.json` and two agents into
`~/.claude/agents`: `Explore` searches on Haiku, `opus-hard` gets the tasks that are too hard for Sonnet. It does not
set `CLAUDE_CODE_SUBAGENT_MODEL_FORCE`, which would keep hard tasks off Opus. Agent files you wrote yourself stay as
they are. The [advisor](https://code.claude.com/docs/en/advisor) is experimental in Claude Code and its calls count
toward your limits. Off until you turn it on. If your settings deny the `Agent` tool, the two
agents cannot start; the command says so and leaves that rule to you.

## Updates in a running session

When a newer Wisply is ready, Claude asks once "Update Wisply now?". On yes it installs the update, restarts Claude in
the same terminal with `claude --resume`, and the session goes on with the interrupted task (Windows; elsewhere
`wisply update --restart <session>` prints the line to run).

## Less in every request

Every request sends the skill list, the text of every tool and your memory files again. `wisply lean` reads your last
14 days of Claude Code sessions, with the helpers (subagents) they started, and shows what of that you did not use, with
its share of the cost:

```
wisply lean spent            # where your tokens went, helpers included (or: spent 3 for three days)
wisply lean                  # read-only: what could go, and what it costs you now
wisply lean apply skills     # one group: skills, connectors, tools, helpers, memory, effort, compact, cache, texts, or all
wisply lean undo             # every key back to its old value (or: undo skills)
wisply lean check            # CLAUDE.md, MEMORY.md and own skills that are too long
wisply lean report           # after a week: start load and cost per request, before and after
```

- **skills**: own skills you did not call in 14 days keep their name but lose the description in the list
  (`skillOverrides: name-only`); you can still call them. Skills from plugins are locked one by one; when a whole
  plugin is idle, the line has the command that turns it off. When idle ones still fill a long list, it sets
  `skillListingBudgetFraction`, so Claude Code keeps the descriptions of the skills you use most and the names of the rest.
- **connectors**: if no claude.ai connector was used, `disableClaudeAiConnectors` goes on.
- **tools**: Claude Code brings tools for workflows, `/loop`, messages between sessions, notebooks and more, and sends
  their text every time, up to 2.3k tokens each; on Windows the PowerShell tool alone is about 4.9k. The ones you never
  called go to `permissions.deny` (PowerShell: its own switch, Bash stays), each named with what stops working without
  it. Core tools like Read, Edit, Bash or Agent are never on that list.
- **helpers**: Claude Code also describes every kind of helper (subagent) it can start, about 800 tokens for the three
  that few people use: `web-fetch`, `Plan` and `statusline-setup`. The ones you never started go to `permissions.deny`.
  `Explore`, `general-purpose` and your own helpers stay.
- **memory**: Claude Code explains its own note files in every request, about 890 tokens, also when there is no note.
  While no project has one and Wisply's memory is on, `autoMemoryEnabled` goes off.
- **effort**: shows the effort your sessions really ran with, per model, and caps Sonnet at medium.
- **compact**: replays your sessions with other compact windows and only proposes one that is cheaper.
- **cache**: writing into the one-hour cache costs 2 times the input price, into the five-minute cache 1.25 times; a
  longer pause then writes the context again. It replays your own pauses and proposes `promptCacheTtl: 5m` only when
  that is at least 1 % cheaper.
- **texts**: `apply texts` saves the long files first, so a rewrite can be undone.

It writes only those keys in `~/.claude/settings.json` and remembers the old value of each one; in a list it takes out
only what it added. Nothing is sent anywhere and no model is asked. Once a week it measures again in the background and
tells you in one line at the next session start. The numbers are an estimate at API list prices: honest savings here
are a few percent, not half.

## Headroom: long logs in short

A build, a test run or a server log can print thousands of lines, and the model pays for every one of them. Headroom
is a hook that runs after each Bash, Grep, WebSearch and WebFetch call. In a long log it keeps what matters and cuts the
rest:

- the first 5 to 10 and the last 10 to 20 lines, more of both the longer the output is,
- every line with an error, exception, failure, panic, warning, timeout or similar word, plus the two lines after it ("0 errors" and `--no-fail-fast` do not count),
- test and build summaries (`test result:`, `BUILD FAILURE`, `Tests: 1 failed`),
- stack traces shortened, framework frames folded into `... 19 frames`, your own frames kept,
- progress bars, download lines, spinners and colors dropped, and so are passed tests (`test x ... ok`) and Rust's
  `RUST_BACKTRACE` hint lines,
- repeated lines folded into one with a count, lines that differ in one word (`Compiling a`, `Compiling b` ...) into `(+4 similar)`,
- long JSON cut to its first and last items plus every item with an error word or an unusual value (a number far
  off the rest, a status seen once), with keys that are the same in every item named once at the top. A big
  `.json` or JSON-lines file you open with Read is cut the same way the first time.

A cut has to pay: when it hides something the model needs, the second look costs more than the cut saved. So the
output of a command is treated by what it is:

- up to 10,000 characters it arrives whole, minus what nobody misses: colors, progress bars and repeated lines (counted),
- above that a log (lines that repeat the same words) is cut as described, if that saves 4,000 characters or more,
- a text, a table or a list of search hits stays whole up to 20,000 characters. Longer than that, a text keeps its top
  and its end, and a note names the lines left out and the errors in them; a hit list is grouped by file and keeps as
  many hits per file as fit, plus `+N more`,
- over 30,000 characters Claude Code saves the output to a file and shows 2 KB of it. Here the important lines of a log
  or the first page of a text arrive instead, with the line number to go on from,
- what `curl` prints is a download you asked for, so only JSON and whole HTML pages are cut,
- a file you print with `cat`, `head`, `tail` or `sed -n` stays as it is, also behind `ssh host "..."` or in front of
  `| cut`. Only a real log is cut.

The Grep tool, WebFetch and WebSearch are looked at from 1,200 characters on. Lines longer than 340 characters are cut to
300 (lines with an error word stay whole). Search hits (`path:line:text`) are grouped by file, the path appears once, each
file shows at most 6 hits plus `+N more`, and hits with an error word are never dropped. A page from WebFetch or a
WebSearch summary loses cookie banners, sign-in and footer lines, repeated lines and `utm_` tracking parameters; link
lists keep every link once. All of it is again one `wisply more` away.

What is still longer than 8,000 characters after that is capped: the top, every line with an error, the end and the parts
that fit the words of the call stay (about 4,000 characters), each gap says how many lines it hides. Wisply counts how
often the whole text is asked for after a cap. More than 15 % in a week doubles the cap, up to switching it off; below
5 % it goes back. `wisply board headroom --text` shows the saving and the cap in three lines.

The model gets that short version and a name for the full text. One command shows any part of it again:

```
wisply more hr-3fa91c04de --grep "panicked"
wisply more hr-3fa91c04de --lines 400-440
wisply more --search "connection refused"
```

`--search` looks through everything that was kept in this project (`--session` only this chat, `--all` everywhere), also
through long pages from `wisply read`. After a compaction the chat gets a list of its newest kept outputs.

- **Nothing is lost.** The full output is saved in `~/.wisply/headroom/out`.
- **Honest numbers.** Every tenth session gets its output and files uncut on purpose, so you can compare the same work
  with and without Headroom. A file that was cut and then looked at again (Read, Grep, `cat`, `head`, `tail`,
  `sed -n`) counts as a reload.
- **Stays out of the way.** It runs without the daemon inside a 50 ms budget. File listings (`ls`, `find`,
  `git log` ...), Wisply's own output (already short) and the saved text itself are never shortened. A file
  `~/.wisply/headroom/off` turns it off.

Reads get the same treatment. Within one session Wisply remembers each file Claude read (path, range, size, change
time, hash). Reading the same unchanged range again returns one line (`unchanged since your read 3 min ago, lines 1-120;
wisply more <ref> for the text`) instead of the file. Any Edit or Write on the file, and every compaction, forgets
it, and changed content is never stubbed. A subagent has its own memory: it never hears "unchanged" about a file only
its parent read. A log, a generated file or a file of more than 60,000 characters, read whole by the Read tool or
`cat file`, arrives as its first 30 lines, an outline with line numbers and its last 10 lines when it has 150+ lines
and ~3k+ tokens; reading the whole file a second time returns all of it. Every other file, code or text, stays whole,
and so do ranged reads and files already edited in the session.
`Write` onto a file that was read in the session adds a hint to use Edit (it never blocks). A file
`~/.wisply/headroom/reads-off` turns the read handling off.

Some files are rarely worth their tokens. A whole read of a lock file (`Cargo.lock`, `package-lock.json`, ...), a
minified file or source map, or a file under `node_modules`, `.gradle`, `__pycache__` or a project's `target`/`build`
folder arrives as one line with its line and token count; reading it again returns all of it, and ranged reads stay
whole. That also holds when the file is so long that the read tool itself cut it. A jar, class, exe or archive dumped
as text becomes one line with its size.
`~/.wisply/headroom/junk-off` turns this off.

`wisply peek` looks before reading: one call returns size, line count and one word of advice (`whole`, `parts`,
`grep`, `skip`) for every file you name, and lists a folder with its build output marked.

```
wisply peek src/main.rs src/reads.rs Cargo.lock
wisply peek src/reads.rs --outline
wisply peek crates/wisply/src --head 3
```

`wisply grep` is the same idea for searching: a built-in `grep` that groups matches per file, caps the output and
keeps the rest in a file.

## Waiting without polling

- `wisply wait ci [--pr N|--branch B|--sha S] [--repo owner/name] [--timeout 30m]` blocks until the GitHub Actions runs of that commit
  end (no option: the current branch and commit) and prints one line, `green: ...` or `red: ...`. A red run adds the
  failed job and its last error lines, shortened like Headroom does. `gh` polls every 10 s, slowing to 30 s. A run that
  ends green but whose result notice reports `name=failure` (a step with `continue-on-error`) counts as red;
  `--ignore name,name` skips named steps. Outside the repo folder add `--repo owner/name`; when `gh` cannot reach the
  repo at all, it stops after 3 tries with the gh error instead of waiting out the timeout. Exit code 0 green, 1 red,
  2 timeout or error.
- `wisply wait until "<command>" [--every 5s] [--timeout 10m]` repeats the command until it exits 0 and prints only
  its last output (exit 2 on timeout).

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

## Updates

Wisply keeps itself current. Every hour the daemon looks for a newer stable release on GitHub. When there is one it
downloads the archive for your system, checks its SHA-256 against `SHA256SUMS.txt`, and installs it in the background
once nothing has talked to Wisply for 5 minutes. An update that has waited 6 hours installs at the next free moment
(no command running, none in the last 10 s). It never does this while a game runs.

- The install is the normal `setup`, run by a small helper. It starts the new daemon, checks that it answers as the new
  version and goes back to the old programs and extension by itself if it does not.
- The Claude Code plugin follows (`claude plugin update wisply@<marketplace>`), and so does a Codex plugin from a git
  marketplace (`codex plugin marketplace upgrade`). New sessions use the new skills and hooks.
- `wisply status` shows the update and plugin state, the start info names what is new once.
- `wisply update` checks and installs now, `wisply update --check` only looks, `wisply update --plugins` updates the
  plugins, `wisply update --rollback` goes back.
- `wisply config update notify` only tells you (once a day, in the start info), `config update off` turns it off.
- Builds you run from a source checkout are never touched.

## PC optimizer

`wisply pc` checks how fast this PC is and says what slows it down. It works the same on Windows, macOS and Linux.

```
pc 72/100 · RAM 87 % (brave 6.1 GB) · C: 18 GB free · 6 autostarts · ping 1.1.1.1 34 ms
1. RAM 87 % (brave holds 6.1 GB) - free the memory of idle programs -> wisply pc fix 1
2. C: only 18.0 GB free - clean temp files, caches and old build folders -> wisply pc fix 2
```

- `wisply pc fix <n>` runs suggestion n, `fix all` runs every safe one. `pc clean [--dry]` cleans up, `pc startup`
  lists autostarts (`off <n>` / `on <n>`, the original is kept), `pc net [host]` shows ping and which program holds
  the line, `pc disk` shows the system drive, its biggest folders with GB, ideas to move them to another drive (junction or symlink commands, never run for you) and drive health, `pc updates` shows old graphics drivers and open system updates (it never
  installs anything), `pc game` shows the game mode, `pc afk|play|auto` switches it by hand, `pc log [n]` lists what
  it did, `pc config` shows the settings.
- The daemon looks every 5 seconds in the background (about 0.3 % of one CPU core and 10 MB of RAM, measured). It warns, with a system
  notification, when RAM is above 85 %, a program grows fast, CPU stays above 80 % for 30 s or the disk stays busy for
  30 s, and it names the program. The same warning comes once per 30 minutes at most and never brings a window to the
  front. The status line gets a short `pc 72 RAM 87 %` field (`wisply statusline set pc off` hides it).
- New users: it shows and warns, it does not act. `wisply pc on` lets it act by itself: lower priorities, give memory
  back, clean temp files and run the game mode. Closing programs, switching autostarts off and deleting outside temp
  and cache folders always need your yes (`pc fix <n>`). `wisply pc off` puts everything back.
- Game mode: while a game runs and you used the mouse or keyboard in the last 5 minutes, builds, tests and AI agents
  (not the one in front of you) get the lowest priority, background programs get quieter and the game a higher one,
  with the high performance power plan. Builds are paused when RAM runs out. When a disk is full busy or more than 15 Mbit/s
  come in for 10 s, the build, script or download behind it (never an AI agent itself) is paused too (settings `brake`,
  `brake_secs`, `net_busy_mbit`, `pausable`). A pause lasts a minute at most, then the program runs for at least 30 s
  before the next one, and a program you open goes on at once. After 5 minutes without input it relaxes, the first
  input brings it back. Everything is restored exactly at the end, also after a crash of
  the daemon (the state is kept in `~/.wisply/pc/mode-state.json`).
- Disk guard (`pc on`): once an hour it looks at the system drive. Below 40 GB free it cleans by itself, only safe
  things: temp files older than a day (never folders of open programs or Claude sessions), npm/pip/cargo/gradle caches
  and Maven versions unused for 60 days (while their tool is not running), `target`/`build`/`node_modules`/`.gradle`
  next to a project marker untouched for 30 days (not git-tracked, not in a worktree with unmerged commits, no
  uncommitted changes), crash dumps, logs older than 14 days and browser caches (only while that browser is closed).
  Nothing is deleted while a game runs. Below 25 GB free a system notification names the biggest folder (never takes
  focus, once per 30 minutes). Never touched: open projects, `build/libs`, Minecraft, game folders, `~/.claude`,
  `~/.wisply` (except old files in `out`), the vault, Documents, Pictures, Downloads, Desktop, anything with
  hard links and anything that looks like a secret. Also once a week when idle, or by hand with `pc clean [--dry]`.
  Deleted files skip the recycle bin; `pc log` says what, where and how big.
- Settings live in `~/.wisply/pc/config.json` (`act`, `warn`, `notify`, `statusline`, `tick_secs`, thresholds,
  `disk_clean_gb`, `disk_warn_gb`, `disk_check_secs`, `disk_scan_secs`, `maven_days`, `clean_kinds` (`temp`, `cache`,
  `dump`, `build`, `log`, `package`, `browser`), `builders`, `background`, `protect`, `protect_paths`, `project_roots`, `ping_host`, `game_exes`).

## Agent board and phone

`wisply agents` lists every Claude session in one short table: name, folder name, status (`running`, `waiting`,
`done`, `limit`, `error`), time since the last change, tokens, estimated cost and the last line (keys, tokens, mail
addresses and paths are masked). The window has an Agents page and the status line a field like
`agents 2 run 1 wait` (`wisply statusline set agents off` hides it). Tokens and cost come from the numbers in the
Claude transcripts; the cost is an estimate from public per-model prices. `wisply agents tidy` groups the sessions
that have waited longer than a day by folder, with one `wisply agents stop <id>,<id>` line per group; a stopped
session keeps its talk (`claude attach <id>`). A background session nobody answered for seven days ends by itself,
one at a time and never during a game; a pinned one stays (`wisply config agents_end_days 14`, `0` keeps all).

- Limit guard: when a session stops with "usage limit reached" or "hit your limit", Wisply reads the reset time,
  waits two minutes past it and continues each of those background sessions exactly once with
  `claude --bg --resume <session> "weiter"`. It never starts sessions that did not run, waits while the game mode is
  on and writes every step to `~/.wisply/agents/guard.log`. `wisply config agents_resume off` turns the resuming off,
  `wisply config agents off` the whole board.
- Events: `done`, `waiting`, `limit`, `resumed` (and `ci_red`, `ci_green`, `disk` from other tools through
  `wisply notify event <kind> "title" [text]`) become a Windows notification that never takes focus
  (`wisply config agents_notify off`) and appear on the phone feed.
- On the phone: open the `web:` link `wisply mobile pair` prints (Tailscale address, or your relay) in the phone browser;
  it pairs once. Four tabs, all in the browser, no app needed:
  - **Sessions**: the Agents page of `wisply ui`, with answers, a new task in any of your projects, and reading aloud.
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
  `/v1/actions/{name}`, `/v1/files` and `/v1/speech` (parts of up to 8 MB, from a paired phone only), `/v1/pair`.

## The numbers

Every number comes from a run you can repeat: `wisply bench`, `wisply bench --real`, `wisply bench stack`,
`wisply selftest`. Brave, Windows 11. Tokens are characters / 4. Only the table of whole tasks is different, as it says.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/compare-dark.svg">
  <img src="docs/compare-light.svg" width="880" alt="Tokens per step. Look at a page: 15,850 with screenshots, 440 with Wisply (−97%). See what a click did: 2,350 vs 13–53 (−98%). A 14-minute video: 14,100 vs 518 (−96%). A task done before: 916 vs 40 (−96%).">
</picture>

| Action | Without Wisply | With Wisply | Saved |
|---|---:|---:|---:|
| Look at a page (GitHub repo) | ~15,850 (screenshot + page text) | **~440** (`open`) | **−97%** |
| See a 14-minute video | ~14,100 (6 screenshots, waiting while it plays) | **~518** (`frames`, 2.1 s) | **−96%** |
| See what a click did | ~2,350 (new screenshot) | **13–53** (one line) | **−98%** |
| Find one thing on a page | ~2,350 (screenshot) | **~36–50** (`snap -f`) | **−98%** |
| Do a known task again | ~916 (every step by hand) | **~40** (`run`, 1 call) | **−96%** |
| Five checks over git, files and memory | ~674 (6 calls) | **~155** (`codemode`, 1 call) | **−77%** |
| A screenshot, when you need one | ~2,350 | ~700 (1024 px JPEG) | **−70%** |

A 10-step task: **~37,000 tokens with screenshots, ~890 with Wisply.**

`wisply tokens` shows the same for your own use. From the author's PC over 30 days: 22,438 commands, 5.2M tokens
used, ~34M without Wisply, **84% saved**.

### Whole tasks against plain Claude Code

The table above counts single steps. This one counts whole jobs: 26 small tasks (find code, fix a bug, read a build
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

- **Only the 17 tasks kept apart:** −16% tokens (−21 to −12), −19% requests, same time.
- **With `wisply lean apply tools`,** which turns off Claude Code tools you never use: −33% tokens (4 runs per task).
- **On Opus 5.6 the gain is smaller:** −13% tokens (−20 to −5), −13% cost (−18 to −8), −17% requests, every answer right
  (8 tasks, 39 runs per side). Same time in the 24 of these runs made on a quiet PC.
- **It does not help everywhere.** 16 of the 26 tasks got cheaper, 10 cost a little more: a look-up that needs two or
  three requests anyway has nothing to save, and a web form filled in the real browser took 5 requests where plain
  Claude Code sent it with `curl` in 3.

Tokens here are the API's own count. These tasks are not in the repository, so this is the one table you cannot
repeat with a command.

### One program instead of a stack of plugins

`wisply bench stack` does each job three ways: by hand, with Wisply, and with the single-purpose tool when it is
installed. Every answer is checked for the facts it must keep (`9/9` = all nine kept), so a shorter answer that lost
something is not counted as better. All inputs are generated by Wisply, so you get the same jobs on your computer.
Windows 11, rtk 0.28.2, graphify 0.17.1, cargo 1.99.1.

| Job | By hand | Single-purpose tool | Wisply | Result |
|---|---:|---|---:|---|
| Long test log, 530 lines | 4,785 (9/9) | `rtk err`: 738 (9/9)<br>`rtk log`: 275 (3/9)<br>`rtk test`: 43 (1/9) | **593 (9/9)** | **better**: −20% against `rtk err` with the same facts |
| Real `cargo test` run | 2,941 (9/9) | `rtk cargo test`: 216 (8/9)<br>`rtk err`: 275 (8/9)<br>`rtk test`: 155 (3/9) | **387 (9/9)** | `rtk cargo test` is shorter, but drops the compiler warning |
| Find code by name | 149 (5/5, grep) | `graphify explain`: 57 (1/5) | **44 (5/5)** | **better**: −23% and 5/5 facts against 1/5 |
| Find code by meaning | 23,803 (1/1, every file) | `graphify query`: 1,510 (0/1) | **98 (1/1)** | **better**: −94%, and graphify missed the function |
| Memory, 201 notes | 7,289 (4/4) | | **123 (4/4)** | −98% against by hand |
| Look at a page | ~2,561 (screenshot + text) | | **258–279 (7/7)** | −89% to −90% against by hand |
| A video, 6 moments | ~14,100 (6 screenshots) | | **648 (1/1)** | −95% against by hand |
| Research, live web | 20,473 (the pages it read) | | **1,418** | −93% against by hand |

`--md` prints this table from your own run, `--alone` leaves the other tools out, `--net` adds research. What the
numbers leave out: graphify runs without its LLM pass (that needs an API key), claude-mem has no command line to
measure from outside, a screenshot counts as ~2,350 tokens and a frame sheet as ~518, the real test run and the web
move a little from run to run, and `rtk log` gives another answer when asked twice.

<details>
<summary><b>Whole page text on 6 real sites, and speed</b></summary>

`wisply text` against the page's own rendered text (`document.body.innerText`). Long pages save the most, because
`text` keeps the first 6,000 characters in the answer and writes the rest to a file.

| Site | Page text | `wisply text` | Saved |
|---|---:|---:|---:|
| Wikipedia, Minecraft | 38,789 | 1,509 | **−96%** |
| GitHub repo | 2,713 | 1,503 | −45% |
| YouTube home | 908 | 682 | −25% |
| Hugging Face models | 993 | 866 | −13% |
| Modrinth plugins | 1,303 | 1,203 | −8% |
| TikTok For You | (no DOM text, video only) | 24 | n/a |
| **Total** | **44,706** | **5,763** | **−87%** |

| Speed | |
|---|---|
| `snap` on GitHub, YouTube, Modrinth, Hugging Face, TikTok | 4–24 ms |
| Browser command through MCP | 2.9 ms |
| Browser command through Bash | ~70 ms (~55 ms of it is Git Bash starting a process) |
| Click with navigation check and change report | ~135 ms |
| `open` a real site, page load included | 1.3–4.7 s |
| GitHub diff with 62,000 elements | `snap` 0.11 s, `scroll` 0.17 s |

`wisply demo` shows Wisply in about 30 s on a made-up shop page served from your own computer.

</details>

## How it compares

| | Wisply | Claude in Chrome | Playwright MCP | agent-browser |
|---|---|---|---|---|
| Your real browser and logins | ✅ | ✅ | with its extension ([3]) | a profile copy or CDP ([2]) |
| Desktop apps | ✅ Windows, macOS, Linux | – | – | – |
| Tokens for a first look at a page | **~440** (measured) | ~15,850 (measured) | 15,000–30,000 on dense pages ([1]) | not published ([2]) |
| Repeated tasks | learned routines, one call | saved shortcuts | – | – |
| Memory across sessions | ✅ local | – | – | – |
| Headless mode | ✅ `wisply headless` (Chrome for Testing, no window) | – | ✅ | ✅ |

`–` = not built in, as far as the public docs say. Wisply drives a browser with its extension loaded. `wisply headless`
starts one without a window, so it also runs on a server or in CI, and Wisply's own CI tests it on Windows, macOS and
Linux (`scripts/ci-browser.sh`). Wisply is for an agent that has to use a logged-in browser and your apps, cheaply.

[1]: https://lite.ego.app/article/playwright-mcp-token-problem
[2]: https://github.com/vercel-labs/agent-browser
[3]: https://github.com/microsoft/playwright-mcp

## Install

The line from the [Quick start](#quick-start) is all it takes: `setup` fetches the rest of the release, adds the
Claude Code plugin and every AI app it finds. The other ways:

**As a plugin, from inside Claude Code**

```
/plugin marketplace add QDHShamiro/Wisply
/plugin install wisply@wisply
/wisply:setup
```

**From the archive.** Download `wisply-<version>-<system>` from
[Releases](https://github.com/QDHShamiro/Wisply/releases/latest), unpack it, then in that folder:

```bash
./wisply setup             # also adds Wisply to every AI app it finds
wisply install cursor     # only for an app setup did not find: codex | antigravity | gemini | vscode
                          #     windsurf | claude-desktop | lmstudio | bionic | cline | roo | zed
```

**macOS:** Wisply is signed ad-hoc, not with a paid Apple ID, so macOS stops a copy downloaded with a browser
(`zsh: killed`). Remove the download mark once in the unpacked folder, then run setup:
`xattr -dr com.apple.quarantine . && ./wisply setup`. A copy fetched with `curl` in Terminal has no mark.

For Codex, add the plugin first: `codex plugin marketplace add QDHShamiro/Wisply`, then install `wisply` from
`/plugins`.

<details>
<summary><b>What setup does, and MCP config by hand</b></summary>

`setup` copies Wisply to `~/.wisply/bin`, registers the browser link, loads the extension into your browser by
itself (Windows; on macOS and Linux it prints the three clicks) and puts `wisply` on your PATH. For Claude Code it adds the plugin `wisply@wisply` if there is none (this needs
Git), sets `WISPLY_BIN` (on Windows also `PYTHONIOENCODING`) in `~/.claude/settings.json`, allows
`Bash(wisply *)`, `Bash(rtk wisply *)` and the Wisply MCP tool there and adds a short `## Wisply` block to
`~/.claude/CLAUDE.md` and an existing `~/.codex/AGENTS.md` (only if no line there names Wisply yet). It adds the MCP server to every other AI app it finds on the PC, fetches yt-dlp
and ffmpeg (`doctor --fix`), repairs broken skill frontmatter (`doctor ai --fix`) and ends with the self-test.

Besides that it
- leaves skills, connectors and tools nobody used for 14 days out of every request (`wisply lean` shows them, `wisply
  lean undo` brings them back),
- loads the model for the search by meaning in the background, never during a game, and goes on where it stopped
  (`--no-search` leaves it out, `wisply local status` shows how far it is). It needs 6 GB of memory,
- prints a link that pairs a phone if this computer has Tailscale (`--no-phone` leaves it out),
- names other tools that do the same as Wisply and cost tokens in every request. It switches none of them off by
  itself: `wisply setup --off <names>` does.

Every file it changes outside `~/.wisply` is copied first. `wisply setup --undo` puts them back, also takes back the
model and the access for phones, and keeps what you changed in those files since. `setup --manual` only copies
and registers (the updater uses it). `install <app>` adds the MCP server to one app setup did not find and leaves
everything else alone; for LM Studio, Bionic and Antigravity it also copies the Wisply skill.

```json
{
  "mcpServers": {
    "wisply": {
      "command": "C:\\Users\\<you>\\.wisply\\bin\\wisply.exe",
      "args": ["mcp"]
    }
  }
}
```

One tool, `wisply`, that takes one command line (`snap -f price`), or several joined by `;`. Codex uses TOML:

```toml
[mcp_servers.wisply]
command = "C:\\Users\\<you>\\.wisply\\bin\\wisply.exe"
args = ["mcp"]
```

</details>

Want every agent on your PC to prefer it? Put this in `CLAUDE.md` or `AGENTS.md`:

```markdown
- Browser and desktop: use the `wisply` command (skill "wisply") for all web and UI work.
  Cheapest first: `wisply read <url>` for public pages, `open <url> -f "words"` when you know what you
  need, `do "a; b; c"` for sequences, `run <routine>` for known tasks. Screenshots only when looks matter.
```

## Commands

`wisply help` lists the commands by topic, `wisply help web` or `wisply help click` shows the details and
`wisply help all` everything. The most used:

| | |
|---|---|
| **Look** | `open <url>` · `snap [-f "a\|b"]` · `text` · `read <url>` (no browser) · `shot` |
| **Library docs** | `docs <library> "question"` · `docs react@18 "useEffect cleanup"` · `--from pip` · `--offline` · `--max 8000` |
| **Change code** | `refactor rename Store.load fetch` · `refactor replace load < new.rs` · `refactor delete load` · `refactor undo` |
| **Databases** | `db` · `db 1` · `db 1 players` · `db 1 "select name from players" --max 100` · `db shop.sqlite` · `db redis "player:*"` |
| **Page tests** | `test start login localhost:3000` · `test stop` · `test run` · `test accept login` · `test show login` |
| **Research** | `research "question" "same in English"` · `--quick` · `--deep` · `--site github.com` · `--since 2026` · `--fresh` · skill `wisply:research` |
| **Act** | `click` · `type` · `fill "Email=a@b.c" --submit` · `press` · `select` · `scroll --until "text"` · `upload` |
| **Wait** | `wait "text"` · `expect "text"` · `wait url:/x` · `wait ci [--pr N]` · `wait until "<command>" [--every 5s]` |
| **Apps** | `launch spotify` · `windows` · `snap w2` · `read w2` (OCR) · `click d5` · `press ctrl+s` |
| **Clean up** | `done` · `keep t3` (hand it to you) · `config cleanup off` |
| **Routines** | `routines` · `run <name> k=v` · `record start` … `record stop` |
| **Memory** | `remember "fact"` · `recall "words"` · `todo add "task"` · `wiki` (drafts) · `ui` (window) · `graph` (its designs) |
| **Code** | `code` · `code Name` · `code "what it does"` · `code outline file` · `code path A B` · `code impact` |
| **Script** | `codemode "<js>"` · `codemode --file x.js --arg k=v` · `codemode help` · MCP `code` argument |
| **Long output** | `more <hr-id> --grep "word"` · `grep <pattern> [folder]` · `peek <file|folder> ...` · `secure` |
| **Anti-AI** | `slop` (project, 0-100) · `slop page.html` · `slop --text "draft" --as mail` · `slop example.com` · `slop rules em-dash` · skill `wisply:anti-ai-slop` |
| **Own tools** | `kit add <name> "what it does" [--rust x.rs] -- <program> [args]` · `kit run <name>` · `skill find <words>` · `skill new` |
| **Your numbers** | `tokens` · `bench` · `bench stack` (every job by hand, with Wisply and with rtk or graphify when they are installed) · `status` · `doctor --fix` · `doctor ai` (Claude Code, Codex, Gemini ...; for Claude Code also the findings of `lean`, unused plugins, old hooks; a weekly report with failed tool calls, repeated errors and tokens per session) · `doctor ai --fix` / `--undo` (quotes broken skill frontmatter, keeps a backup) · `config compact 250k` · `lean` (what your Claude Code sessions carry without using it; `lean apply <group>`, `lean undo`, `lean report`) |
| **Agents** | `agents` · `mobile pair` · `notify event done "title"` |
| **3D** | `forge build x.forge -o x.fbx --png x.png` · `forge check` · `forge info` · `forge mats` · `forge grammar` · skill `wisply:forge` · MCP tool `forge` |
| **Jobs** | `job "<task>" --check "<command>"` · `--edit dir` · `--bg` · `job wait j7` · `job list` · `job stats` |
| **Headless** | `headless start` · `headless stop` · `headless status` · `headless install` |
| **Updates** | `update` · `update --check` · `update --rollback` · `config update auto\|notify\|off` |
| **Improve** | `think start "name" src/` · `think scan` · `think fix` · `think report` |
| **API credit** | `credits` (what is left, plan percent) · `credits key [claude\|openai\|gemini\|groq\|openrouter] --clipboard` · `credits budget openai 20` · `credits on [provider]` · `credits off [provider]` · `credits spent 12.50` · `credits price openai 2 10` |
| **Status line** | `statusline on` · `statusline off` · `statusline set tokens off` · `statusline preview` · `progress 3/8 "what you are doing"` · `progress show` · `progress stats` · `statusline set german on` |

<details>
<summary><b>All commands</b></summary>

**Browser** (your normal profile, all logins)

| | |
|---|---|
| Look | `open <url>` · `snap [-f "a\|b"] [-s e40] [--diff] [--all]` · `text` (Markdown via [Defuddle](https://github.com/kepano/defuddle)) · `read <url> [url2 ...] [-q "question"]` (pages and PDFs, no browser; `-q` keeps only what fits the question) · `shot --marks` |
| Act | `click` · `type` · `fill "Email=a@b.c" --submit` · `press` · `select` · `check` · `hover` · `drag` · `scroll --until "text"` · `upload` |
| Wait | `wait "text" \| url:/x \| 1500 [--gone]` · `expect "text"` · `wait "Done" w3` (in an app) |
| Data | `table e8` · `fetch /api/me --pick login` (with your cookies) · `js` · `net [n] [-f word]` (the JSON the page loaded) · `console` (page errors) · `downloads` · `pdf --out page.pdf` · `cookies [--values]` · `storage` |
| Tabs | `tabs` · `tab t3` · `close` · `back` · `forward` · `reload` · `dialog accept\|dismiss` · `dismiss` (cookie banners) · `viewport 390x844` |
| Clean up | `done` · `keep [t3\|w2]` · `config cleanup off` · `config window off` (tabs in your window) · `config focus away` (may take the front when you are away) |
| Video | `watch <link\|file\|e40>` · `watch <link> <link> "question"` · `watch ... --from 4:05 --to 6:00` · `--at 1:23,2:45` · `--text` · `--full` · `listen` · `frames e40 [--scenes] [--live]` |
| Images | `snap --media` · `shot e57` · `read <image url>` |

**Desktop** (Windows, macOS, Linux)

| | |
|---|---|
| Start | `launch spotify` · `launch "spotify:search:SOS"` · `launch calc` · `close w4` · `close "app:Rechner"` |
| Look | `windows` · `snap app:spotify` · `snap w2` · `read w2` (OCR) · `shot w2` (even when covered) · `shot screen --seconds 10` |
| Act | `click d5` · `click "Save"` · `click o3` (OCR text) · `type "Search" text` · `type focused text` · `press ctrl+s` · `clip get\|set` |
| Claude | `claude "task" --yes` (new terminal tab with Claude and Remote Control) · `--dir E:/proj` · `--no-remote` |

**Android phone** (USB debugging on, then `wisply phone setup`)

| | |
|---|---|
| Look | `phone devices` · `phone snap [-f word]` · `phone shot` · `phone apps [-f word]` |
| Act | `phone tap p3\|"Wi-Fi"` (`--long`) · `phone type "text" --enter` · `phone key back\|home\|enter` · `phone swipe up` · `phone launch spotify` · `phone open <url>` |

**Routines**

| | |
|---|---|
| Use | `routines [-f word]` · `run <name> param=value` · `routine show <name>` |
| Teach | learned by itself on repeat · working code mode scripts · `routine save <name> [param=value]` · `record start <name>` … `record stop [param=value]` |
| Tidy | `routine rm\|rename <name>` · `routine forget` · `config learn off` · `config codemode_save off` · `config coach off` (no session coach line) |

**Memory** (one file on your computer, `~/.wisply/memory`)

| | |
|---|---|
| Keep | `remember "fact" [--kind decision] [--global] [--group a,b] [--pin] [--replace #12] [--also]` · "merk dir …" / "remember …" in a prompt · learned from finished sessions |
| Find | `recall "words" [--all]` (`--all`: every project, and old unused imports) · `recall group:<name> ["words"]` · `recall 42` · `forget 42` |
| Pins | `pins` · `pins add\|drop 12` · `pins --suggest` (at most 10 per project, shown at every session start) |
| Groups | `group` (list) · `group <name>` (its notes) · `group <name> 12 13` · `group <name> --match "words"` · `group <name> --drop 12` |
| To-dos | `todo [--all]` · `todo add "task" [--kind bug\|feature\|task\|idea] [--prio high\|mid\|low] [--list x]` · `todo doing\|done\|drop\|open 12` · `todo wait 12 restart\|you` · `todo note 12 "text"` · `todo undo 12` · `todo tidy [--done 3,7] [--drop 4]` (lists to-dos with a passed date or no change for 14 days, closes only on ask) · `config list_tidy on\|off` (local model tidies open entries) |
| Bugs | `bug add <server> "what is broken"` · `bug [server]` · `list [--warn] [--done]` · `list servers` · `list check [server]` · `list on\|off <server>` · `list log <server> <path>` · `list ignore 12` · `list accept\|reject 12` · `config servers_file <path>` |
| Notes | `wiki` · `wiki sort` · `wiki show 3` · `wiki accept 3 [folder]` · `wiki drop 3` · `config vault <folder>` · `config vault_inbox Inbox` |
| Model | `memory` · `memory model` · `memory learn` · `memory lessons` · `memory tidy [--apply]` (projectless notes get a project) · `memory import claude-mem` · `config memory_api <url>` · `memory off` · `memory bench` · `memory slim [--dry\|--undo]` (Claude's project lines load only when a project comes up) |

**Code map** (per project folder, kept in `~/.wisply/code`; outside a project it uses the last used one)

| | |
|---|---|
| Look | `code` (overview) · `code Name` (definition and uses) · `code "what it does"` (by meaning) · `code outline <file>` · `code body <Name>` |
| Follow | `code callers <Name>` · `code path <From> <To>` (the chain of calls between two places) · `code impact [--base main] [--tests]` (what the current changes touch) · `code ... --project <path>` |

**Long output, search and checks**

| | |
|---|---|
| Headroom | `more <hr-id> [--lines 400-440] [--grep "a\|b"]` · `~/.wisply/headroom/off` turns it off |
| Look before reading | `peek <file\|folder> ... [--head 10] [--outline]` · `~/.wisply/headroom/junk-off` |
| Search | `grep <pattern> [folder\|file ...] [-i] [-w] [-l] [-C 2] [--glob '*.py'] [--all]` |
| Own tools | `kit` · `kit add <name> "what it does" [--file script \| --rust file.rs\|cargo-folder] [--replace] -- <program> [args]` · `kit run <name> [args]` · `kit show\|rm <name>` |
| Skills | `skill` · `skill find <words> [--web]` · `skill new <name> "..." --file text.md` · `skill add <folder>` · `skill get <owner/repo/path>` · `skill check <folder or name>` · `skill rm <name>` · `skill sync [--dry]` (every 10 min: the skills Wisply keeps and the ones you used 2+ times in 30 days get their newest copy in Claude Code, Codex, Cursor, Gemini, Antigravity, LM Studio and `~/.agents`; the replaced copy goes to `~/.wisply/skills/.old` first; `config skill_sync off`) |
| Safety check | `secure [folder|site|file.jar|file.apk|file.exe] [--history] [--no-deps] [--json]` (keys, vulnerable dependencies in Cargo/npm/pnpm/yarn/Maven/Gradle/pip/poetry, risky code, .gitignore, severity per line) · `secure allow <domain> [--remove]` (only these sites get the passive web check, 1 request/s) · `secure fix [folder] [--with claude|codex]` (FIX.md, branch `secure/fix-<date>`, AI fixes, re-check; never commits or pushes) · `config secure on|off` |
| AI look | `slop [folder\|file\|domain] [--text "draft" --as mail\|social\|readme\|doc\|slide\|web] [--skip id,id] [--fail-on high] [--json]` (what makes sites, code, documents, texts, images and videos look AI-made, plus security and speed holes; 518 checks, score 0-100; `.slopignore`) · `slop <domain> [--perf] [--attack]` · `slop rules [word]` |
| Numbers | `tokens` (used and saved, last 30 days) · `bench` · `bench --real` · `bench stack [--alone] [--md] [--net]` (log, test run, code search, memory, page, video and research: by hand, with Wisply and with rtk or graphify when installed; `--alone` leaves the other tools out, `--md` prints the README table, `--net` adds research on the live web) · `selftest` · `log stats` · `channels` (the ways Wisply reads GitHub, the web, video and audio right now) |

**Think** (critical thinking without AI, runs in `~/.wisply/think`)

| | |
|---|---|
| Run | `think start "name" <paths> --goal "..." [--quick]` · `think status` · `think round` · `think report` |
| Find | `think scan` (rule packs that fit the project and you, plus your CLAUDE.md and memory rules) · `think rules` · `think profile set web` |
| Fix | `think fix [--deep]` (spaces, repeated words, PNG, rustfmt, clippy, prettier, ruff; proven by the build, reverted when it breaks) |
| Prove | `think measure before` · `think compare` · `think blind a b` (pick in `wisply ui` → Blind) · `think diff` · `think revert <id>` |
| After each edit | names new weak spots in the edited file to Claude (`~/.wisply/think/quick-off` turns it off) |

</details>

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

## What's new

- **Next** `wisply research` (web, code and package sites, no AI, reports saved to your vault), `wisply think` (finds, fixes
  and proves improvements in code, web pages, texts and images without an AI model) and `wisply codemode` (many
  shell, file and wisply steps in one call for every AI, only the result comes back).
- **3.0** Lighting is now **Wisply**. One Rust program: no Python, no venv, the MCP server takes ~12 MB per session
  and answers its first call in ~30 ms. A window (`wisply ui`) with your projects, notes, to-dos and a graph of notes
  and code. Long Bash logs reach the model as their important lines. Your data moves from `~/.lighting` to
  `~/.wisply` by itself; the old `lighting` command works until 3.1.
- **2.0** Memory across sessions, `watch` for any video, macOS and Linux, Android phones, Apache-2.0.

Everything else: [CHANGELOG.md](CHANGELOG.md).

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
