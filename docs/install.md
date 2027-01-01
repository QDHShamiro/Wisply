# Install and update

[Back to the front page](../README.md)

## Install

The line from the [Quick start](../README.md#quick-start) is all it takes: `setup` fetches the rest of the release, adds the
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

On Windows, hooks that fail with `ENOENT` for `wisply.exe` mean that the file is gone. The programs are not signed yet, and
Microsoft Defender sometimes takes such a file for malware by its looks alone (`!ml` at the end of the name it gives).
Look under Windows Security > Protection history. Before you allow the file there, check that it is the real one: download
it again from the release and run `gh attestation verify <file> -R QDHShamiro/Wisply`. Then run `wisply setup` from the new
folder.

For Codex, add the plugin first: `codex plugin marketplace add QDHShamiro/Wisply`, then install `wisply` from
`/plugins`.

<details>
<summary><b>What setup does, and MCP config by hand</b></summary>

`setup` copies Wisply to `~/.wisply/bin`, registers the browser link, loads the extension into your browser by
itself (Windows; on macOS and Linux it prints the three clicks) and puts `wisply` on your PATH. For Claude Code it adds the plugin `wisply@wisply` if there is none (this needs
Git), sets `WISPLY_BIN` (on Windows also `PYTHONIOENCODING`) in `~/.claude/settings.json`, allows
`Bash(wisply *)`, `Bash(rtk wisply *)` and the Wisply MCP tool there and adds a short `## Wisply` block to
`~/.claude/CLAUDE.md` and an existing `~/.codex/AGENTS.md` (only if no line there names Wisply yet). It adds the MCP server to every other AI app it finds on the PC, fetches yt-dlp
and ffmpeg (`doctor --fix`), repairs broken skill frontmatter (`doctor ai --fix`), says how well everything is set up from 0 to 100 (`doctor score`)
and ends with the self-test.

Besides that it
- leaves skills, connectors and tools nobody used for 14 days out of every request (`wisply lean` shows them, `wisply
  lean undo` brings them back),
- sets when Claude Code sums up a long chat (250k tokens, later what fits your own chats) if you did not choose that
  yourself; `wisply lean undo compact` takes it back,
- loads the model for the search by meaning in the background, never during a game, and goes on where it stopped
  (`--no-search` leaves it out, `wisply local status` shows how far it is). It needs 6 GB of memory,
- looks at the whole setup again once a day while nobody is at the computer: Wisply itself, your AI apps, their settings
  and skills, slow hooks, tokens, model and effort, the disk. What is safe and can be undone it repairs at once, for the
  rest it asks on the page Start or in `wisply doctor score` (`wisply config setup_check off` turns it off),
- prints a link that pairs a phone if this computer has Tailscale (`--no-phone` leaves it out),
- names other tools that do the same as Wisply and cost tokens in every request. It switches none of them off by
  itself: `wisply setup --off <names>` does.

`setup --questions` prints what an AI should ask you first, as JSON: up to four windows with up to four questions, made
for this computer, without what you answered before (`--questions all` prints every one). It changes nothing.
`setup --answers "name=Max" "language=German" "rights=auto"` then does the setup the way you want it:

| Answer | What it sets |
|---|---|
| `name`, `language`, `style`, `level`, `work`, `ask_first`, `check` | the part `## About me` in `CLAUDE.md` and `AGENTS.md`; your own lines stay |
| `rights=ask`, `edits`, `auto` | how freely Claude Code works when a session starts. Working without any check is not on offer |
| `models=split`, `keep` | Sonnet writes, Opus advises, Haiku searches, or the models you have |
| `saving=all`, `unused`, `off` | how much `wisply lean` takes out of every request |
| `statusline`, `phone`, `search`, `update`, `doubles` | the status line, phone link, search by meaning, updates, and other tools that do the same |

A wrong answer stops it before anything changes. The answers are kept in `~/.wisply/setup/answers.json`, so a later run
only changes what you answer anew. In Claude Code, `/wisply:setup` does both steps.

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
- The window shows your version next to System and every version under Changelog. An open window still is the old one after
  an update and offers "Reopen", the overlay starts again by itself.
- `wisply update` checks and installs now, `wisply update --check` only looks, `wisply update --plugins` updates the
  plugins, `wisply update --rollback` goes back and
  `wisply update 7.5.0` installs that version. Both stay until `wisply update`. The window has buttons for it under
  Changelog.
- `wisply config update notify` only tells you (once a day, in the start info), `config update off` turns it off.
- Builds you run from a source checkout are never touched.
