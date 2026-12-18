# wisply slop: the checker

## Contents
- Modes
- Reading the output
- Score and grades
- JSON and CI
- Turning a check off
- Live mode and attack tests
- What it cannot see
- Done when

## Modes

| Command | Reads | Network |
|---|---|---|
| `wisply slop` | the project root you are in (the git root), every page, style, script, doc, image and video | package names only, to npm and PyPI, to find invented packages; `--no-deps` skips it |
| `wisply slop <folder>` | that folder | same as above |
| `wisply slop <file>` | one file, by its type | none |
| `wisply slop --text "draft" --as <kind>` | the text you pass; kinds: web, social, mail, readme, doc, slide, prose (default) | none |
| `wisply slop <domain>` | the start page, up to 12 scripts and styles of the same host, robots.txt, sitemap.xml, favicon | 1 request per second |
| `wisply slop rules [word]` | nothing, it lists checks; a word filters by id, why or fix | none |

File types: web pages and templates (html, php, vue, svelte, astro, jsx, tsx ...), styles (css, scss, less), code
(js, ts, py, go, java, rs, sql, prisma and more), config (json, yaml, toml, env files, Dockerfile, Firebase rules),
text (md, mdx, txt), office files (docx, pptx, xlsx and their template forms), pdf, images (png, jpg, webp, gif, avif,
heic) and videos (mp4, mov, m4v, webm, mkv). `node_modules`, `dist`, `build`, `.next`, `.git`, `vendor`, `target` and
lock files are skipped. Test files only get the test and security checks.

## Reading the output

```
[slop] my-site: 61/100 looks AI-made | 2 high, 5 medium, 4 low, 1 info (checked: 23 files)
areas: look 70, words 85, sec 76 (others clean)
high   src/lib/pay.ts:1 sec.secret a key, token or password is written in the code -> move it to an environment variable ...
medium index.html:7 launch.default-title the page title is still the starter text -> write the real title ...
       ... 3 more look.emoji-icon (all of them: --json)
! only public files were read; for headers, .env/.git and attack tests on your own site run: wisply secure allow my-site.com
next: fix high and medium first, then run the same wisply slop again
```

- Line 1: target, score, grade, counts per severity, what was read.
- `areas:` the score of each area that has findings. Areas: look, words, docs, launch, code, sec, speed, media.
- One line per finding, worst first: severity, place, check id, why, `->` fix.
- Places: `file:12` is a line, `report.docx:para4` a paragraph, `deck.pptx:slide3` a slide, `/assets/index.js:part7`
  a part of a long bundle, a bare name means the whole file or page.
- At most 4 lines per check are shown; `--json` has all of them.
- `!` lines are notes: what was skipped and how to get more.

## Score and grades

Score = 100 minus 12 per high, 5 per medium, 2 per low. Info costs nothing. Each check counts at most 3 times, so one
repeated habit cannot sink the score alone.

| Score | Grade |
|---|---|
| 90 to 100 | clean |
| 75 to 89 | small tells |
| 50 to 74 | looks AI-made |
| below 50 | AI slop |

Aim for no high, no medium and 90 or more. A score is a guide; one high security finding matters more than ten low
style ones.

## JSON and CI

`--json` prints:

```json
{"target": "my-site", "score": 61, "grade": "looks AI-made", "areas": {"look": 70},
 "checked": ["23 files"], "counts": {"high": 2, "medium": 5, "low": 4, "info": 1},
 "findings": [{"severity": "high", "rule": "sec.secret", "area": "sec", "file": "src/lib/pay.ts",
               "line": 1, "unit": "", "why": "...", "fix": "..."}],
 "notes": []}
```

`--fail-on high` (or medium, low) exits with an error when the worst finding is at that level or worse. In CI:
`wisply slop --no-deps --fail-on high`. Before sending a text: `wisply slop --text "..." --as mail --fail-on medium`.

## Turning a check off

Some findings are right for one project: a brand that really is purple, a quote with an em dash, a private package.

- One run: `--skip look.ai-purple,words.em-dash`.
- For good: a `.slopignore` in the project root.

```
# our brand color is violet since 2019
rule: look.ai-purple
# whole area
rule: words
# paths (globs)
docs/archive/
*.generated.ts
# a private package the registry does not know
package:@acme/ui-kit
```

- `slop-ignore` anywhere in a line skips that line.
- Always write the reason as a comment. A `.slopignore` without reasons is how slop comes back.

## Live mode and attack tests

- `wisply slop <domain>` reads like a browser at 1 request per second, with the agent name `wisply-slop/1`. It checks
  the page and its own scripts and styles for tells, leftovers, keys in bundles, weight, compression and caching.
- After `wisply secure allow <domain>` (only for sites that are yours) it also checks headers, cookies, https and
  exposed files like `.env`, `.git` and source maps.
- `--perf` asks the start page 5 more times and takes the median time to the first byte. Above 800 ms is medium,
  above 1800 ms is high.
- `--attack` needs the domain in `wisply secure allow`. It sends harmless read requests only:
  - CORS: the page and up to 3 safe `/api/` paths from the bundle, with a foreign `Origin` header.
  - Supabase: only when `<ref>.supabase.co` is allowed too. It reads the table list and asks each table for one row
    with the public key. The report shows column names, never values.
  - Firebase: only when the project's hosting domain is allowed or is the page itself. It tries Realtime Database,
    Firestore collections and Storage listing, and shows key counts or field names only.
  - A backend that is not allowed shows up as an info line with the `wisply secure allow` command to add it.
- Nothing is written, deleted or sent in bulk. Never point `--attack` at a site that is not yours.

## What it cannot see

- How the page looks when rendered. Open it in a browser at 375 px and 1440 px wide and look.
- Whether the copy is true, whether the design fits the brand, whether a flow makes sense.
- Logic bugs, missing server checks inside your API code, and the legal quality of an Impressum.
- Images: it reads metadata, size and file facts, not what the picture shows. Look at every image yourself.

## Done when

- [ ] `wisply slop` shows no high and no medium, score 90 or more.
- [ ] Every `.slopignore` line has a reason in a comment.
- [ ] For a live site: `wisply slop <domain> --perf` has no high; with the domain allowed, `--attack` has no high.
- [ ] You looked at the rendered page, the document and every image yourself.
