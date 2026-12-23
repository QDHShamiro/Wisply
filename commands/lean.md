---
description: Make Claude Code cheaper from your own last 14 days (idle skills, connectors and tools, effort, compact window, long texts)
disable-model-invocation: true
argument-hint: "[spent [days] | apply <group> | undo [group] | report | check]"
---
Run `wisply lean $ARGUMENTS` and show its output unchanged in a code block.
`spent` shows where the tokens went; it only reads, so stop after it. Without arguments it only reads too. Its line `groups with a setting to change: ...` names the groups that have something
to apply. For each of them ask the user yes or no, one question per group, and say in one sentence what changes (for
`tools`: what stops working without them, it stands in brackets behind each one). On yes run
`wisply lean apply <group>` and show its `set ...` and `added ...` lines. A group that is not named there gets no
question.
If the `texts` group points to `wisply lean check`, run it. For every `FAIL` line ask whether you should shorten that
text, the lines with a share of the cost first. On yes run `wisply lean apply texts` first (it saves the originals),
then rewrite only those files: the same rules and facts in fewer words, lines under 120 characters, a skill
description under 250 characters, long reference parts of a skill moved into files it reads on demand. Run
`wisply lean check` again until it passes.
Touch no other settings key. End with one line: what was applied, and that `wisply lean undo` puts everything back
(`wisply lean undo <group>` one group).
