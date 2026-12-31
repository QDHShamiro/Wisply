# The numbers

[Back to the front page](../README.md)

Every number comes from a run you can repeat: `wisply bench`, `wisply bench --real`, `wisply bench stack`,
`wisply selftest`. Brave, Windows 11. Tokens are characters / 4. Only the table of whole tasks is different, as it says.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="compare-dark.svg">
  <img src="compare-light.svg" width="880" alt="Tokens per step. Look at a page: 4,090 with screenshots, 470 with Wisply (−88%). See what a click did: 2,350 vs 13–53 (−98%). A 14-minute video: 14,100 vs 518 (−96%). A task done before: 916 vs 40 (−96%).">
</picture>

| Action | Without Wisply | With Wisply | Saved |
|---|---:|---:|---:|
| Look at a page (GitHub repo) | ~4,090 (screenshot + page text) | **~470** (`open`) | **−88%** |
| See a 14-minute video | ~14,100 (6 screenshots, waiting while it plays) | **~518** (`frames`, 2.1 s) | **−96%** |
| See what a click did | ~2,350 (new screenshot) | **13–53** (one line) | **−98%** |
| Find one thing on a page | ~2,350 (screenshot) | **~36–50** (`snap -f`) | **−98%** |
| Do a known task again | ~916 (every step by hand) | **~40** (`run`, 1 call) | **−96%** |
| Five checks over git, files and memory | ~674 (6 calls) | **~155** (`codemode`, 1 call) | **−77%** |
| A screenshot, when you need one | ~2,350 | ~700 (1024 px JPEG) | **−70%** |

A 10-step task: **~25,200 tokens with screenshots, ~920 with Wisply** (one look at a page, then 9 clicks).

The page row is the middle of five repositories, measured again on 31 December 2026: vscode, react, rust, claude-code and
this one, from 3,400 to 6,560 tokens against 459 to 482. Before, this page said 15,850, from an earlier
measurement of a single page. The longer the page, the more it saves: the Wikipedia article on Minecraft is 41,700
against 369.

`wisply tokens` shows the same for your own use.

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

### Version 7.5 against plain Claude Code and rtk

19 tasks, each done in turn by plain Claude Code, with rtk 1.4.0 and with Wisply, with a fresh home folder. A script
checks every answer. The build was made a day before the release; what went in after it (microphone, setup questions,
Forge) is not part of these numbers.

**Read the two rows apart.** 14 of the tasks were used while tuning Wisply, 5 were not. All of the gain is in the first
14: there the request names a file, a function, a log or a table, and Wisply looks that up before the AI starts.

| Tokens per task | Claude Code alone | rtk | With Wisply | Wisply against alone (95% range) |
|---|---:|---:|---:|---:|
| Haiku 5.5, the 14 tasks known from tuning (66 runs each) | 71,500 | 72,800 | **30,200** | **−58%** (−77 to −24) |
| Haiku 5.5, 5 new tasks (20 runs each) | 44,000 | 46,500 | 44,200 | 0% (−16 to +20), no difference |
| Sonnet 5.6, the 14 tasks known from tuning (28 runs each) | 31,500 | 33,800 | 27,000 | −14% (−33 to +4), may be chance |
| Sonnet 5.6, 5 new tasks (10 runs each) | 36,000 | 36,300 | 36,200 | 0% (−14 to +17), no difference |

- **Cost on Haiku:** −47% on the 14 tasks (−64 to −14), +2% on the 5 new ones (−8 to +16).
- **Time:** no real difference on either model.
- **Right answers:** Haiku 86 of 86 in every column. Sonnet 38 of 38 with rtk, 37 alone, 36 with Wisply. Both mistakes
  with Wisply were the same question, what a function returns for certain numbers: with the code beside the question
  Sonnet guessed from the name. 7.5.0 lets it read the file itself, and then it was right in 24 of 24 such questions.
- **The 5 new tasks:** repair failing tests, find a change in the git history, review a diff, read the warning of a
  build, find the biggest file.

### Version 7.0 against 6.1

27 tasks of the same kind, each done twice per version by Haiku 5.5, 54 runs each. 17 of them were never used while
tuning. The 7.0 build was made shortly before the release; what went in after it is not part of these numbers.

| Mean per task | 6.1 | 7.0 | Difference (95% range) |
|---|---:|---:|---:|
| Tokens, all requests together | 109,700 | **71,100** | **−35%** (−42 to −27) |
| The same, only the 17 tasks kept apart | 106,300 | **76,000** | **−29%** (−35 to −22) |
| Requests | 4.1 | 3.9 | −5% (−12 to +3), no proven difference |
| Tokens written | 1,838 | **1,664** | **−9%** (−16 to −2) |
| Cost at list prices | $0.0043 | **$0.0034** | **−20%** (−26 to −14) |
| Right answers | 52 of 54 | 54 of 54 | too few to prove a difference |

Almost all of it comes from the new setup. It takes built-in tools of Claude Code out of every request when nobody used
them for 14 days (Jupyter notebooks, worktrees, claude.ai pages and others, up to 16; in these runs it was 9 of 29),
and of the skills that come with Claude Code and were not used either it leaves only the names. The runs had both off,
like on a computer with two weeks of chats that never needed them. An earlier series on the same tasks shows the steps
one by one: with everything left in, 7.0 needs as many tokens as 6.1 (−1%, −10 to +8). With only the tools out it needs
27% fewer (−34 to −19), but costs the same (+3%, −5 to +12), because the tokens saved are the cheap ones that Claude
reads from its cache.

Time is not in the table: the versions did not run in turn. 7.0 ran while the computer was busy with large builds and
took longer there, 6.1 ran after them, so the two times cannot be compared.

### One program instead of a stack of plugins

`wisply bench stack` does each job three ways: by hand, with Wisply, and with the single-purpose tool when it is
installed. Every answer is checked for the facts it must keep (`9/9` = all nine kept), so a shorter answer that lost
something is not counted as better. All inputs are generated by Wisply, so you get the same jobs on your computer.
Windows 11, rtk 0.28.2, graphify 0.17.1, cargo 1.99.1.

| Job | By hand | Single-purpose tool | Wisply | Result |
|---|---:|---|---:|---|
| Long test log, 530 lines | 4,785 (9/9) | `rtk err`: 738 (9/9)<br>`rtk log`: 271–285 (3/9 to 5/9)<br>`rtk test`: 43 (1/9) | **602 (9/9)** | **better**: −18% against `rtk err` with the same facts |
| Real `cargo test` run | 2,941 (9/9) | `rtk cargo test`: 216 (8/9)<br>`rtk err`: 275 (8/9)<br>`rtk test`: 155 (3/9) | **387 (9/9)** | `rtk cargo test` is shorter, but drops the compiler warning |
| Find code by name | 163 (6/6, grep) | `graphify explain`: 57 (1/6) | **54 (6/6)** | **better**: −5% and 6/6 facts against 1/6 |
| Find code by meaning | 29,337 (1/1, every file) | `graphify query`: 1,510 (0/1) | **138 (1/1)** | **better**: −91%, and graphify missed the function |
| Memory, 201 notes | 7,289 (4/4) | | **156 (4/4)** | −98% against by hand |
| Look at a page | ~2,564 (screenshot + text) | | **326–341 (7/7)** | −87% against by hand |
| A video, 6 moments | ~14,100 (6 screenshots) | | **648 (1/1)** | −95% against by hand |
| Research, live web | 9,255–10,217 (the pages it read) | | **156–213** | −98% against by hand |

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
| Tokens for a first look at a page | **~470** (measured) | ~4,090 (screenshot + page text, measured) | 15,000–30,000 on dense pages ([1]) | not published ([2]) |
| Repeated tasks | learned routines, one call | saved shortcuts | – | – |
| Memory across sessions | ✅ local | – | – | – |
| Headless mode | ✅ `wisply headless` (Chrome for Testing, no window) | – | ✅ | ✅ |

`–` = not built in, as far as the public docs say. Wisply drives a browser with its extension loaded. `wisply headless`
starts one without a window, so it also runs on a server or in CI, and Wisply's own CI tests it on Windows, macOS and
Linux (`scripts/ci-browser.sh`). Wisply is for an agent that has to use a logged-in browser and your apps, cheaply.

[1]: https://lite.ego.app/article/playwright-mcp-token-problem
[2]: https://github.com/vercel-labs/agent-browser
[3]: https://github.com/microsoft/playwright-mcp
