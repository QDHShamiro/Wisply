# Commands

[Back to the front page](../README.md)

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
| **Your numbers** | `tokens` · `bench` · `bench stack` (every job by hand, with Wisply and with rtk or graphify when they are installed) · `status` · `doctor --fix` · `doctor score` (is everything set up right, 0-100, and one command per open thing) · `doctor ai` (Claude Code, Codex, Gemini ...; for Claude Code also the findings of `lean`, unused plugins, old hooks; a weekly report with failed tool calls, repeated errors and tokens per session) · `doctor ai --fix` / `--undo` (quotes broken skill frontmatter, keeps a backup) · `config compact 250k` · `lean` (what your Claude Code sessions carry without using it; `lean apply <group>`, `lean undo`, `lean report`) |
| **Agents** | `agents` · `remote` (your sessions on the phone) · `mobile pair` · `notify event done "title"` |
| **3D** | `forge build x.forge -o x.fbx --png x.png` · `forge patch x.forge --with new.forge` · `forge prove x.forge --load "seat 90kg"` · `forge find <words>` · `forge check` · `forge info` · `forge mats` · `forge grammar` · skill `wisply:forge` · MCP tool `forge` |
| **Jobs** | `job "<task>" --check "<command>"` · `--edit dir` · `--bg` · `job wait j7` · `job list` · `job stats` |
| **Headless** | `headless start` · `headless stop` · `headless status` · `headless install` |
| **Updates** | `update` · `update --check` · `update 7.5.0` (that version) · `update --rollback` · `config update auto\|notify\|off` |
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
| Video | `watch <link\|file\|e40>` · `watch <link> <link> "question"` · `watch ... --from 4:05 --to 6:00` · `--at 1:23,2:45` · `--at 1:23 --slow` · `--region bottom-left` · `--text` · `--full` · `watch <link> mine.mp4 --compare` · `listen` · `frames e40 [--scenes] [--live]` |
| Images | `snap --media` · `shot e57` · `read <image url>` |

**Desktop** (Windows, macOS, Linux)

| | |
|---|---|
| Start | `launch spotify` · `launch "spotify:search:SOS"` · `launch calc` · `close w4` · `close "app:Rechner"` |
| Look | `windows` · `snap app:spotify` · `snap w2` · `read w2` (OCR) · `shot w2` (even when covered) · `shot screen --seconds 10` |
| Act | `click d5` · `click "Save"` · `click o3` (OCR text) · `type "Search" text` · `type focused text` · `press ctrl+s` · `clip get\|set` |
| Claude | `claude [flags of Claude Code]` (right in this terminal, goes on with another account at the limit) · `claude --account work` · `claude "task" --yes --tab` (new terminal tab with Claude and Remote Control) · `--dir E:/proj` · `--no-remote` |

**Android phone** (USB debugging on, then `wisply phone setup`)

| | |
|---|---|
| Look | `phone devices` · `phone snap [-f word]` · `phone shot` · `phone apps [-f word]` |
| Act | `phone tap p3\|"Wi-Fi"` (`--long`) · `phone type "text" --enter` · `phone key back\|home\|enter` · `phone swipe up` · `phone launch spotify` · `phone open <url>` |

**Routines**

| | |
|---|---|
| Use | `routines [-f word]` · `run <name> param=value` · `routine show <name>` |
| Teach | learned by itself on repeat · working code mode scripts (in the next script: `run.<name>({k: v})`) · `routine save <name> [param=value]` · `record start <name>` … `record stop [param=value]` |
| Tidy | `routine rm\|rename <name>` · `routine forget` · `config learn off` · `config codemode_save off` · `config codemode_allow server.tool` (a tool of an MCP server without asking) · `config codemode_private on` · `config coach off` (no session coach line) · `config no_playwright on` (browser work only with Wisply) |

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
