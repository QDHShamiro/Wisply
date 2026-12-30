---
description: Check every part of Wisply and your AI CLIs and repair what is broken (like /doctor, for Wisply)
disable-model-invocation: true
---
Run `wisply doctor` and show its lines unchanged.
If its last line says `wisply doctor --fix repairs N`, run `wisply doctor --fix` and show that output unchanged too.
Then run `wisply doctor score` and show its lines unchanged: how well everything is set up, from 0 to 100.
- `open [key] ...`: ask the user one question for all of them, with what each one does. On yes run `wisply doctor score yes <key> <key>`, for a no `wisply doctor score no <key>` (it costs no points then and is not asked again). Never run a `yes` nobody gave.
- `by hand [key] ...`: tell the user the step behind `->` in one line.
Then run `wisply doctor ai` and show its lines unchanged (it checks Claude Code, Codex, Gemini, Qwen and the other AI CLIs it finds, read-only; its `report` lines compare this week with last week).
For every line that still says `warn` or `FAIL`:
- `-> fix: wisply doctor ai --fix ...`: ask the user once, then run `wisply doctor ai --fix` and show its lines (it keeps a backup, `wisply doctor ai --undo` puts the old files back).
- `-> fix: wisply setup ...`: run it and report its last line.
- a fix in another tool's settings (Claude Code, Codex, Gemini ...): tell the user the exact edit in one line and apply it only after the user says yes. Never edit `env`, `headers` or hook commands, never add allow rules for commands.
- any other `-> fix:` (installing ffmpeg or uv, updating the plugin, Windows settings, `/wisply:setup`): tell the user that exact step in one line, do not do it yourself.
End with one line: healthy, or what is still open.
