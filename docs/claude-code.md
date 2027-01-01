# Long chats, fewer tokens

[Back to the front page](../README.md)

## Compact at the right point, keep the thread

Long sessions get expensive because every request re-reads the whole context. Compacting too often costs as well: after
every summary Claude reads much of the code again. `wisply lean` replays your own transcripts with other windows, counts
both and names the window that is cheaper, or one that costs the same and needs fewer summaries (`wisply doctor score`
and `wisply doctor ai claude` repeat it). To try one:

```
wisply config compact 250k      # same as: wisply setup --compact 250k
wisply config compact off       # back to Claude Code's own window
```

This writes `autoCompactWindow` into `~/.claude/settings.json` (100k to 1M, nothing else is touched) and says if an
environment variable or a per-model setting would override it.

If nothing sets a window, setup starts with 250k, and the daily check moves it once your own chats show a better one. A
window you chose only changes after your yes. `wisply lean undo compact` takes it back, and then it stays that way.

Whatever the window, Wisply keeps notes on each session without any model: after every answer a hook reads what is
new in the transcript. Before each compact (`PreCompact`) they become a short handoff (goal, your later requests, your
answers to questions, the last changed files, pull requests, to-dos in work) that comes back right after the summary
(`SessionStart` with `source: compact`). After `/clear` there is no summary, so the handoff there also has the
decisions and findings, where it stands, last errors and commands. `wisply memory off` turns it off. How to compare
250k with 400k over two weeks: [docs/compact-ab.md](compact-ab.md).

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
The status line shows the same number: `$0.03/step` while the cache is warm, `cold $1.26` once it expired.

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

## Claude in a terminal

Open a terminal and type `claude`, with every flag Claude Code knows (`claude -c`, `claude --model opus "fix the login"`).
Once you have a second Claude account signed in, or a phone paired with `wisply remote`, Wisply waits beside it (it sets
that up within a minute and it counts for terminals you open from then on):

- **Add an account**: `wisply ui`, Agents, AI programs, Claude Code, "Add account". Give it a name and sign in
  right there; the login is the one of Claude Code itself (`claude auth login`), Wisply never sees your password. In the
  shell: `wisply agents ai account claude --name="Work"`.
- **At the limit**: when the account of a session is used up, Claude starts again in the same terminal with the
  signed-in account that has the most room, and the talk goes on. While you play or something still runs behind the
  session, nothing is changed. `wisply config agents_switch ask` only offers it in the window, `off` waits for the reset.
- **Choose one yourself**: `claude --account work`, or "Account" below the chat in the window. An account that is
  not signed in asks for the login first.
- **From the phone or the window**: on Windows you can write into a session that runs in a terminal, and stop it. What you
  write is typed there as if you did it yourself. See [Remote](phone.md#remote).
- **From the window**: "Start in a terminal" below a new session, or "Open in a terminal" in the menu of a session
  (Windows Terminal).

Model, effort and mode stay. The other account has to read the whole talk once, without the cache, so a change costs more
than the next message would have. The API credit is never used by itself. Use only accounts that are yours, and look at the terms of Anthropic: whether
you may use several plans for one piece of work is between you and them.

How plain `claude` gets there: `~/.wisply/claude` holds a small program of that name and stands first on your PATH. It
starts the Claude Code you have installed. For everything that is no talk in a terminal, like `claude -p`, `claude mcp`,
a script or a start with an API key or a `CLAUDE_CONFIG_DIR` of its own, it hands over at once and nothing waits beside
it. `wisply config agents_claude off` takes the folder and the entry away, and so does `wisply setup --uninstall`.
`wisply claude` does the same without that entry.

`wisply claude "the task" --yes` still opens a tab of its own when an AI calls it; from a terminal add `--tab`. `--bg`
runs it in the background.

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
- **effort**: shows the effort your sessions really ran with, per model. When a setting is above what our test of 8 coding
  tasks needed, it proposes low for Opus and medium for Sonnet; a Haiku below medium goes up to medium.
- **compact**: replays your sessions with other compact windows and only proposes one that is cheaper.
- **cache**: writing into the one-hour cache costs 2 times the input price, into the five-minute cache 1.25 times; a
  longer pause then writes the context again. It replays your own pauses and proposes `promptCacheTtl: 5m` only when
  that is at least 1 % cheaper.
- **texts**: `apply texts` saves the long files first, so a rewrite can be undone.

It writes only those keys in `~/.claude/settings.json` and remembers the old value of each one; in a list it takes out
only what it added. Nothing is sent anywhere and no model is asked. Once a week it measures again in the background and
tells you in one line at the next session start. The numbers are an estimate at API list prices: honest savings here
are a few percent, not half.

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
