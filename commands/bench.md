---
description: Measure Wisply speed and tokens, run the self-test
disable-model-invocation: true
---
Run `wisply bench` and show its table unchanged.
Then run `wisply selftest` and report the last line plus any FAIL lines.
Explain in one sentence what the numbers mean: `~tokens` is characters divided by four, `ms` includes the page work.
When the user asks how Wisply compares with single-purpose tools (rtk, graphify, a memory plugin), run
`wisply bench stack` and show its output unchanged, the `result:` lines included, also where another tool is shorter.
