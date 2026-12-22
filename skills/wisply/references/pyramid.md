# Wisply: the prompt pyramid for build tasks

A new build task (build, create or add a feature, page, bot, plugin, tool) goes through four steps before the first edit:
1. Goal: what the result must achieve, not how, and a pass/fail check (a test, a command or a yes/no list).
2. Research: read the code it touches. `pyramid "<goal>"` shows fitting notes, the answers the user already gave and their examples in one call; a new topic or API: `research "<question>"`.
3. Interview: ask only what the code, the notes and the known answers leave open, up to 4 questions with the recommended answer first (AskUserQuestion in Claude Code).
4. Examples: build to the user's examples; when none fit, ask for one.

Then build, and run the check after the last edit before saying it is done. Fixes, questions, reviews and small chores skip the pyramid, and so does a prompt with "ohne Fragen", "einfach machen", "wie besprochen", "just do it", "as discussed", or "schnell"/"quick" at its start or end.

## Commands
- `pyramid "<goal>"`: notes, known answers and examples for the task in one call. `pyramid` alone shows the step of this session.
- `pyramid ok "<goal> | <check>"`: the goal and check the user agreed to, when that happened earlier in the conversation. A third part (`| decisions`) is kept as the user's answers.
- `example` lists the user's examples, `example "words"` finds fitting ones, `example add <file|url|"text"> ["why it is good"]` keeps one, `example rm <id>` drops one, `recall <id>` shows one in full.

## Learned by itself
- The user's answers to questions in a pyramid task are kept as notes (approval questions are not), so the next task predicts them instead of asking again. The prompt hook names fitting ones: `Wisply known answers of the user`.
- Short praise after a build task ("perfekt", "genau so", "sieht gut aus", "love it", with no "aber"/"but") keeps its result as an example. The prompt hook names fitting ones: `Wisply examples the user liked`.

## Claude Code holds to it
- After a new build task the user typed, `Edit`, `Write`, `MultiEdit`, `NotebookEdit` and Bash commands that write project files (`>`, `tee`, `sed -i`, `cp`, `mv`, `rm`, inline python, node or PowerShell writes) are denied until Claude looked around (Read, Grep, Glob, a reading Bash or wisply command, a subagent) and the user answered (AskUserQuestion, the next typed prompt, an approved plan or `wisply pyramid ok`). Temp files, the scratchpad, plans and `~/.wisply` stay open, also through a variable or a `cd` of the same command. After the research, `wisply pyramid ok "<goal> | <check>"` and the first edit may go in one command.
- After the last edit, the end of the reply waits once for a test, build, lint or check script (`cargo test`, `npm test`, `pytest`, `mvn verify`, `check.sh`, the agreed check, or a command the task names as its check, like "Check: grep -c preorder index.html"). A reply that ends with a question is not held.
- Follow-up prompts of the same task do not lock again; the task ends with its check or after 3 hours.
- Only in sessions someone reads along: `claude -p`, the SDK and background agents are never locked. `WISPLY_PYRAMID=gate` locks them too (tests), `WISPLY_PYRAMID=off` turns it off for one run.
- The status line shows the step: `▲ research`, `▲ interview`, `▲ build`, `▲ checked ✓` (German with `statusline set german on`).
- `config pyramid off` turns the lock and the hints off; `config memory off` also stops the learning.

Other AIs are not locked: the Wisply MCP instructions and this file carry the same four steps.
