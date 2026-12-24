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

- `` wisply`...` `` any command, `` $`cmd ${value}` `` the shell (`.text() .lines() .json() .nothrow() .timeout(ms) .cwd(dir)`), `read`, `write`, `edit(path, from, to)`, `glob`, `sleep`. Up to 8 at once with `Promise.all`.
- Values that change are `--arg k=v` (`args.k`), never part of the code: the script is kept and replays with other values.
- 10 minutes for the whole script. Give a slow step its own limit: `.timeout(60000)`, `wait "text" --timeout 30s`.
- Tabs of an earlier reply are closed: open the page inside the script. Refs like `e12` change with every page, take them from a fresh `snap -f`.
- Return a few lines or a small object. Much data goes to a file, return its path.
- A risky step (delete outside the project, money, keys) stops the script: ask the user, then the same code with `--yes`.
- A saved script fails: fix it and run it under the same `--name`.

More: `wisply help codemode`.
