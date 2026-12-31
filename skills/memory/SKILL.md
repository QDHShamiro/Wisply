---
name: memory
description: Finds and keeps knowledge across sessions with `wisply recall`, `remember`, `todo`. Use for past work, people, decisions, "remember this".
---

# Memory

## Find, cheapest first
1. `wisply recall "3-6 words + the same in English"`: one line per note with its id. Both languages in one search find clearly more. `--max 3` fewer, `--all` other projects too, `group:<name>` one group.
2. `wisply recall <id>`: one whole note, only for the hit you need.
3. Nothing found: say so, never guess.

## Keep
- `wisply remember "<one fact>"` after a finding, a decision or correction of the user, a fix that took effort.
- One fact per note, with its date and the why. Names, paths and commands exactly as they are.
- Not: secrets, code, what git or the project files already say, what matters only today.
- One place: never write the same fact into another memory file too.
- Outdated: `wisply remember "<the new fact>" --replace <id>`. Wrong: `wisply forget <id>`.

## Open work
`wisply todo` lists it, `todo add "task"`, `todo done 12`, `todo tidy` names stale ones.
