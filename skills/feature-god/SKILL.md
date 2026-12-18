---
name: feature-god
description: Builds a feature right the first time in any project. Reads the code and the user's notes, compares 2 to 3 ways with speed first, asks only what is open with a predicted answer, gets a numbered plan approved, builds, proves it with an agreed pass/fail check and ships through a pull request. Use for "add", "build", "new feature", "make it so that" requests; not for bug fixes, questions or explanations.
---

# Feature god

Start with one line naming the size; the user can override it with "quick" or "full".

| Size | Example | Steps |
|---|---|---|
| small | a config value, an alias, a text | 1, 4 (open points only), 5, 7, 8, 9, 10 |
| medium | a command, a screen, an endpoint | all, a short interview, one research round |
| large | a new system, a rebuild, a new tool | all, the full interview, a written plan outside the repo |

## Steps
1. **Understand, cheapest first.** `wisply pyramid "<goal>"` (notes, known answers, examples), `wisply recall "<words>"`, from the project folder `wisply code "<what it does>"`, then only the files it names. Language and build from Cargo.toml, package.json, pom.xml or pyproject.
2. **Research only what is missing.** A video link: `wisply watch <url> "question"`. A new or unknown API: `wisply research "question"`. Name the sources in one line.
3. **Ways.** 2 to 3 real ones, judged in this order: speed and load (CPU, memory, I/O) → what comes out → look → effort and upkeep → fits the project. A clear winner is taken with one sentence why; a close call becomes a question with a short code sketch per way. Pick the fast way now: never "rewrite it in a faster language later".
4. **Ask.** Follow the `grill-me` skill of this plugin, with these rules first:
   - Decide what the code, the notes or a known answer already says; ask only the rest.
   - Up to 4 independent questions per round, the prediction first, marked "(Recommended)".
   - One multi-select question with extras the user likely wants (completion, permissions, a config switch, a sound).
5. **Approval, always, even when small.** A numbered list, then "Approve?" (all approved / change points):
   A. decided (from the answers) · B. predicted (from notes or rules, with the source) · C. the way and why · D. files, types and threads.
6. **Remember.** `wisply pyramid ok "<goal> | <check> | <decisions>"`. A choice against the prediction: `wisply remember "<topic>: predicted X, chose Y because Z" --kind preference`. Large: each big decision as `wisply remember "<project>: <decision>" --kind decision`.
7. **Build.** A branch off main. The interface first, compile, then fill it in. Copy the project's own boilerplate and keep its code rules. A long build-and-test loop with a clear check can run in the background: `wisply job "<task>" --check "<command>"`.
8. **Prove.**
   - Run the check from step 5: build, tests, lint. Red → fix → run again.
   - Tests are code that stays. Logic, money, data and maths are always tested.
   - Text people will read: `wisply slop --text "<draft>"`. A site or app: `wisply slop <folder|domain>`.
   - A repo without CI gets a small workflow that runs what CI can run; say what it cannot.
   - What only a person can try: a short checklist, at most 6 points.
9. **Ship.** Commit, push, pull request, wait for CI, merge only on green. Never force-push, never skip hooks, never merge red.
10. **Report.** Size · what was built · check and test result · commit message · PR link · what to try by hand.

## Rules
- Right the first time: one more question before beats a fix PR after.
- Proof, not claims: done means the check passed, or an honest "skipped because …".
- A prediction is labelled as one; never present an answer the user did not give as theirs.
- Several steps in a row (shell, files, browser) go into one `wisply codemode` script, not many single calls.
