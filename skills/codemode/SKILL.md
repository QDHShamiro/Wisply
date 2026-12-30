---
name: codemode
description: Runs several Wisply, shell and file steps as one `wisply codemode` script that returns only the result. Use when a task needs more than one step.
---

# Code mode

First `wisply routines -f <word>`: a saved one that fits runs with `wisply run <name> k=v`, no code needed.

Otherwise `wisply codemode --file x.js --name <what-it-does> --arg url=https://...` (MCP: `code`, `name`, `args`). Look, decide, act and check inside, return only the result:

```js
const page = await wisply`open ${args.url} -f "Price|In stock"`;
const price = page.match(/\d+[.,]\d+ ?€/)?.[0];
({ price: price ?? "not found", inStock: /in stock/i.test(page) })
```

- `` wisply`...` `` any command, `` $`cmd ${value}` `` the shell (`.text() .lines() .json() .nothrow() .timeout(ms) .cwd(dir)`), `read`, `write`, `glob`. Up to 8 at once with `Promise.all`.
- `page(".price")` gives the texts from the open page as a list, `page("a", "href")` a property, `page("tr", (r) => ...)` what you make of each, `page((x) => ..., x)` runs any code there. `until("text")` or `until(() => ...)` waits. No `sleep` after `open`, `click`, `fill`, `press`: they wait by themselves.
- `run.prStatus({pr: 5})` runs a saved script inside this one.
- Change files with `await edit("a.rs", "old();", "new();")`, one per place: a part of a line is enough when it is there only once. `` write`a.md `` and the text below it needs no escapes.
- Tools of the user's MCP servers: `` await mcp.server.tool({...}) `` gives an object. `mcp("words")` finds a tool, `mcp.server()` lists one server. Several tool calls, or one with a long answer: always here, so only the result reaches you.
- Start with a line `// what it does`: it names the saved script.
- Values that change are `--arg k=v` (`args.k`), never part of the code: the script is kept and replays with other values.
- 10 minutes for the whole script. Give a slow step its own limit: `.timeout(60000)`, `wait "text" --timeout 30s`.
- Tabs of an earlier reply are closed: open the page inside the script. Refs like `e12` change with every page, take them from a fresh `snap -f`.
- Return a few lines or a small object. Much data goes to a file, return its path.
- A risky step (delete outside the project, money, keys) stops the script: ask the user, then the same code with `--yes`.
- A saved script fails: fix it and run it under the same `--name`.

More: `wisply help codemode`.
