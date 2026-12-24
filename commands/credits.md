---
description: Use the free or prepaid API credit of Claude, OpenAI/Codex, Gemini, Groq or OpenRouter first, show what is left
disable-model-invocation: true
---
The user's argument is: $ARGUMENTS
- empty or `status`: run `wisply credits` and show its lines unchanged.
- `off [provider]`, `budget [provider] <usd>`, `spent [provider] <usd>`, `price <provider> <in> <out>`, `plan <usd>`: run `wisply credits <argument>` and show its output unchanged.
- `on [provider]`: ask the user once whether the runs that Wisply starts may bill that credit, then run `wisply credits on [provider]`.
- `key [provider]`: never ask for, read, print or store an API key yourself. Tell the user to copy the key in the provider's console and run `wisply credits key [provider] --clipboard` in a terminal.
Providers: `claude` (default), `openai` (also `codex`), `gemini`, `groq`, `openrouter`. A provider without a monthly `budget` never runs on its key.
End with one line: what changed, or that nothing changed. Sessions the user starts by hand keep their plan; only runs that Wisply starts (Claude, Codex, its own AI jobs) use a credit. `claude --bg` sessions always run on the plan: Claude Code ignores a key there.
