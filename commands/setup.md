---
description: Set up Wisply and switch Claude Code over to it
disable-model-invocation: true
---
Set up Wisply for this user and switch Claude Code over to it. Keep your report short.

0. The plugin folder carries no programs. If `wisply --version` fails and `${CLAUDE_PLUGIN_ROOT}/bin/` has no client
   for this computer, download it from the latest release into `${CLAUDE_PLUGIN_ROOT}/bin/`:
   `https://github.com/QDHShamiro/Wisply/releases/latest/download/<client>` with `<client>` = `wisply.exe`
   (Windows), `wisply-macos`, `wisply-linux-x64` or `wisply-linux-arm64`, plus `SHA256SUMS.txt` from the same
   place. Compare the file's SHA-256 with its line in `SHA256SUMS.txt` and stop if it differs; on macOS/Linux
   `chmod +x` it. That one file is enough: setup fetches the rest of the release (small client, window) by itself.
1. Run setup with the client for this computer (`wisply setup` once it is on the PATH), with a 10 minute timeout
   (it ends with the self-test):
   - Windows: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply.exe" setup`
   - macOS: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply-macos" setup`
   - Linux: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply-linux-x64" setup` (ARM: `wisply-linux-arm64`)

   Setup does everything itself: it copies its programs to `~/.wisply/bin`, registers the native messaging host for
   Brave, Chrome, Edge, Vivaldi, Opera, Opera GX, Yandex, Chromium (and Arc on macOS), copies and loads the extension,
   puts `wisply` on the PATH (`~/.local/bin` on macOS/Linux), sets `WISPLY_BIN` (and `WISPLY_CLIENT` on macOS/Linux)
   in `~/.claude/settings.json`, allows `Bash(wisply *)`, `Bash(rtk wisply *)` and
   `mcp__plugin_wisply_wisply__wisply`, puts the `## Wisply` block into `~/.claude/CLAUDE.md` (and into
   `~/.codex/AGENTS.md` if that file exists; a file with its own lines about Wisply stays as it is; the rule about
   several steps is left out where this plugin's session start says it), adds the MCP server to
   every other AI app it finds, runs `doctor --fix`, `doctor ai --fix` and `doctor score --fix` and ends with the self-test. Do not
   repeat any of that by hand.
   Report the lines it prints, at most 12: what it changed, the lines under `set up besides:`, any `FAIL`/`warn` line
   and the `self-test: N/M passed` line. Tell the user to restart Claude Code once, and that `wisply setup --undo`
   takes all of it back.
   - `phone: open http://...`: give the user that link as it is. It works once, for 10 minutes.
   - `setup: N of 100 | ...`: tell the user the points. `open [key] ...`: ask the user one question for all of them,
     with what each one does, and run `wisply doctor score yes <keys>` or `no <key>`. Never run a `yes` nobody gave.
   - `does the same as Wisply: ...`: ask the user which of them to switch off, one question for all. On yes run the
     printed `wisply setup --off <names>` with only the picked names. Never switch one off without a yes.
2. macOS only: if it says Accessibility or Screen Recording is missing, tell the user to allow the terminal app (and
   Brave/Chrome for the browser link) in System Settings > Privacy & Security, then run setup again.
3. Make Claude Code cheaper. Setup has left out what nobody used for 14 days. Run `wisply lean` for the rest and show
   its output as it is. It reads the last 14 days of this user's sessions and changes nothing by itself.
   - Its line `groups with a setting to change: ...` names the groups that have something to apply. For each of
     them ask the user yes or no, one question per group, and say in one sentence what changes (for `tools` and
     `helpers`: what stops working without them, it stands in brackets behind each one). On yes run
     `wisply lean apply <group>` and show its `set ...` and `added ...` lines. A group that is not named there gets
     no question.
   - Run `wisply lean check`. For every `FAIL` line ask whether you should shorten that text, the lines with a share
     of the cost first. On yes run `wisply lean apply texts` first (it saves the originals), then rewrite only those
     files: the same rules and facts in fewer words, lines under 120 characters, a skill description under 250
     characters, long reference parts of a skill moved into files it reads on demand. Run `wisply lean check` again
     until it passes.
   - Touch no other settings key. Tell the user: `wisply lean undo` puts everything back (`wisply lean undo <group>`
     one group), and `wisply lean report` shows after a week what it brought.
4. If setup printed steps to load the extension (Developer mode, Load unpacked, path), show them to the user. After a
   `ready:` line they are optional: Wisply's own browser works already, the steps add the user's browser with its logins.
