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
   `chmod +x` it. The full archive of the release (`wisply-<version>-<system>`) also has the window (`wisply-ui`).
1. Run setup with the client for this computer (`wisply setup` once it is on the PATH):
   - Windows: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply.exe" setup`
   - macOS: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply-macos" setup`
   - Linux: `"${CLAUDE_PLUGIN_ROOT}/bin/wisply-linux-x64" setup` (ARM: `wisply-linux-arm64`)

   It copies its programs to `~/.wisply/bin`, registers the native messaging host for Brave, Chrome,
   Edge, Vivaldi, Opera, Opera GX, Yandex, Chromium (and Arc on macOS), copies the extension to `~/.wisply/extension`, puts `wisply` on the PATH
   (`~/.local/bin` on macOS/Linux) and loads the extension into the browser by itself through the accessibility API.
   Report the lines it prints. It also sets `WISPLY_BIN` (and `WISPLY_CLIENT` on macOS/Linux) in
   `~/.claude/settings.json`, so the MCP server and hooks start from `~/.wisply/bin`: tell the user to restart
   Claude Code once.
2. macOS only: if it says Accessibility or Screen Recording is missing, tell the user to allow the terminal app (and
   Brave/Chrome for the browser link) in System Settings > Privacy & Security, then run setup again.
3. If a browser is connected, run `wisply selftest` and report only the last line (`N/M passed`) plus any FAIL lines.
4. Switch Claude Code over. Running this command is the user's request for it, so apply these and list what you changed:
   - Merge these allow rules into `~/.claude/settings.json` under `permissions.allow` (keep every existing rule, add only missing ones): `Bash(wisply *)`, `Bash(rtk wisply *)`, `mcp__plugin_wisply_wisply__wisply`.
   - Put this block into `~/.claude/CLAUDE.md` (and into `~/.codex/AGENTS.md` if that file exists). It replaces an
     older Wisply line or `## Wisply` block there; keep every other line of the user, and leave out a line of the
     block when the file already says the same:
     ```
     ## Wisply
     - Browser/PC: the wisply skill (`wisply` command); Claude in Chrome only as a fallback.
     - Before a task: `wisply recall "<words>"`; save what you learn with `wisply remember`.
     - Several steps: one `wisply codemode` script, not many single calls. First `wisply routines -f <word>`;
       a fitting one runs with `wisply run <name> k=v`. A new one gets `--name <what-it-does>`, values `--arg k=v`.
     - Read a file before editing it. No polling in short loops; wait for the notification.
     ```
5. Make Claude Code cheaper. Run `wisply lean` and show its output as it is. It reads the last 14 days of this
   user's sessions and changes nothing by itself.
   - Its line `groups with a setting to change: ...` names the groups that have something to apply. For each of
     them ask the user yes or no, one question per group, and say in one sentence what changes. On yes run
     `wisply lean apply <group>` and show its `set ...` lines. A group that is not named there gets no question.
   - Run `wisply lean check`. For every `FAIL` line ask whether you should shorten that text, the lines with a share
     of the cost first. On yes run `wisply lean apply texts` first (it saves the originals), then rewrite only those
     files: the same rules and facts in fewer words, lines under 120 characters, a skill description under 250
     characters, long reference parts of a skill moved into files it reads on demand. Run `wisply lean check` again
     until it passes.
   - Touch no other settings key. Tell the user: `wisply lean undo` puts everything back (`wisply lean undo <group>`
     one group), and `wisply lean report` shows after a week what it brought.
6. If no browser connected, show the manual fallback that `wisply setup` printed (Developer mode, Load unpacked, path) and stop.
