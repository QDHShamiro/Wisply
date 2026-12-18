---
name: grill-me
description: Interviews the user about a plan or design until every open decision is settled, one question at a time with a recommended answer, after reading the code and the answers the user gave before (`wisply pyramid`). Use when the user says "grill me", wants a plan questioned, or before building something whose details are unclear.
---

# Grill me

Idea from Matt Pocock's grill-me (MIT). This one predicts what Wisply already knows about the user, so they only answer what is really open, and it keeps every answer for the next plan.

## Before the first question
1. `wisply pyramid "<goal>"`: fitting notes, the answers the user gave before and their examples, in one call.
2. `wisply recall "<words>"` for earlier decisions; from the project folder `wisply code "<what it does>"`, then read only the files it names.
3. Sketch the decision tree: every open choice, and which choice depends on which.
4. Cross off each branch the code, a note or a known answer settles. Say it in one line ("Found X in Y, so I use X") instead of asking.

## Asking
- One question per turn, depth first: finish a branch before opening the next; a choice that depends on another comes after it.
- Every question carries the recommended answer first, marked "(Recommended)", with a one-sentence reason. "What do you think?" alone is not a question.
- Plain everyday words in the user's language, a concrete example instead of jargon.
  Bad: "Synchronous or asynchronous persistence with retry semantics?"
  Good: "Should saving wait a moment (safer) or carry on at once (faster)?"
- Claude Code: AskUserQuestion with 2 to 4 options. Other AIs: the question with numbered options in plain text.
- Read free-text answers closely: they can change the plan or open a new branch.
- Topics worth asking when still open: speed and load (how many users, how much data), what comes out (format, where it lands), the look, the scope.

## Quick mode
"quick", "fast" or many questions that do not depend on each other: up to 4 independent questions in one AskUserQuestion call, dependent ones after.

## End
- Every branch settled: say "Shared understanding reached" and list the locked decisions, numbered.
- Keep them: `wisply pyramid ok "<goal> | <pass/fail check> | <decisions>"`. The check is a test, a command or a yes/no list, never a feeling.
- An answer against your recommendation: `wisply remember "<topic>: recommended X, user chose Y because Z" --kind preference`, so the next prediction is right.
