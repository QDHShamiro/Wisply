---
description: Ask how you like to work, then set up Wisply and Claude Code completely
disable-model-invocation: true
---
Set up Wisply and Claude Code for this user, who may know nothing about computers: ask everything first in windows to
click, then do all of it yourself. Speak their language, in everyday words, and keep your report short.

0. The plugin folder carries no programs. If `wisply --version` fails and `${CLAUDE_PLUGIN_ROOT}/bin/` has no client
   for this computer, download it from the latest release into `${CLAUDE_PLUGIN_ROOT}/bin/`:
   `https://github.com/QDHShamiro/Wisply/releases/latest/download/<client>` with `<client>` = `wisply.exe`
   (Windows), `wisply-macos`, `wisply-linux-x64` or `wisply-linux-arm64`, plus `SHA256SUMS.txt` from the same
   place. Compare the file's SHA-256 with its line in `SHA256SUMS.txt` and stop if it differs; on macOS/Linux
   `chmod +x` it. That one file is enough: setup fetches the rest of the release (small client, window) by itself.
   `<wisply>` below is `wisply` once it is on the PATH, else that file with its full path.
1. Ask. Run `<wisply> setup --questions`. It changes nothing and prints JSON: `windows` with up to four questions each,
   made for this computer, and `how` to go on.
   - Leave out what the user's own CLAUDE.md or this chat answers already, and take that as the answer.
   - One AskUserQuestion call per window, in the user's language, the options in the given order. `id` and `value` stay
     out of the call, you need them in step 2. Say before the first window how many there are.
   - No `windows` left: everything is answered. Say so and go on with `<wisply> setup`. If the user wants to change
     answers, run `<wisply> setup --questions all`.
   - An older Wisply that does not know `--questions` runs the setup right away: go on with step 3.
2. Do it. Run one command with all answers and a 10 minute timeout (it ends with a self-test that moves the mouse for
   about a minute, tell the user):
   `<wisply> setup --answers "name=Max" "language=German" "work=code,office" ...`
   It installs Wisply, connects the browser and every AI app it finds, sets rights, models, status line and saving, and
   writes `## About me` and `## Wisply` into `~/.claude/CLAUDE.md` (and `~/.codex/AGENTS.md`). Every line the user
   wrote there stays. Do not repeat any of that by hand, and change no setting the user did not answer.
3. Report at most 12 lines: what it changed, the lines under `as you answered:` and `set up besides:`, any `FAIL`/`warn`
   line and the `self-test: N/M passed` line.
   - `phone: open http://...`: give the user that link as it is. It works once, for 10 minutes.
   - `next, for the AI: ...`: do that now, the user said yes to it.
   - `setup: N of 100 | ...`: tell the user the points. `open [key] ...`: ask one question for all of them, with what
     each one does, and run `wisply doctor score yes <keys>` or `no <key>`. Never run a `yes` nobody gave.
   - `does the same as Wisply: ...`: ask which of them to switch off, one question for all. On yes run the printed
     `wisply setup --off <names>` with only the picked names. Never switch one off without a yes.
   - Steps to load the extension (Developer mode, Load unpacked, path): show them to the user. After a `ready:` line
     they are optional: Wisply's own browser works already, the steps add the user's browser with its logins.
   - macOS, Accessibility or Screen Recording is missing: tell the user to allow the terminal app (and Brave/Chrome for
     the browser link) in System Settings > Privacy & Security, then run setup again.
4. Check. Run `<wisply> doctor`. Its last line has to start with `0 problems`; otherwise do what the `FAIL` lines say and
   run it again. Say it plainly if one stays.
5. End with three things the user should know: restart Claude Code once, `wisply setup --undo` takes all of it back, and
   `/wisply:setup` changes the answers later.
