---
name: anti-ai-slop
description: Makes sites, apps, documents, texts and images that do not look AI-made, checked with `wisply slop`. Use to build or rework a page, UI, report, deck, README, mail or post, for "deslop", "looks generic", "klingt nach ChatGPT", and for launch checks (security, leaked keys, slow sites).
---

# Anti AI slop

People spot AI work by its defaults. Nobody minds that a tool helped. They mind that nobody decided anything. So decide,
build without the defaults, and prove it with the checker.

The loop: direction, build, `wisply slop`, fix every high and medium, run it again, report the score. Never call work
clean without the last run. When `wisply` is missing, use the `## Done when` lists in the references by hand.

## 1. Sort the job

Read `references/tells.md` (what to avoid, what to do instead) and the file for the job, both in one call.

| Job | First step | Read |
|---|---|---|
| New site, landing page or app UI | three directions, one gets picked | `references/design.md` |
| Existing site or app | keep the brand, remove only the tells | `references/design.md` |
| Report, letter, DOCX, PDF | outline from the reader's question, then styles | `references/writing.md` |
| Slides or spreadsheet | one message per slide, formulas instead of typed totals | `references/writing.md` |
| Copy, mail, README, post, store text | write for one named reader, then scan the draft | `references/writing.md` |
| Image, graphic, icon, video | real material first, AI only as one part | `references/design.md` |
| Backend, database, auth, payments, API | access rules and secrets first | `references/launch.md` |
| Going live | its `## Done when` list, every line a yes | `references/launch.md` |

## 2. Pick a direction

The "tasteful default" is the tell: centered hero, Inter, an indigo button, three cards with emoji icons, a soft
gradient. Polish does not fix it. A decision does.

1. Pull 5 to 8 facts out of the brief that a design can grow from.
2. Make three directions that differ in kind, not three shades of one (card template: `references/design.md`).
3. Show the three cards and ask which one. If nobody can answer (a batch or CI run), pick the card that fits the brief
   best and say in one line why.
4. Write the chosen card as tokens (colors, type scale, spacing, radius, shadow) at the top of the main stylesheet or
   in `DESIGN.md`, and use only those tokens.

Existing site: read its colors, fonts, logo and voice from the code and keep them. Ask before changing the brand.

## 3. Prove it with wisply slop

| Command | Checks |
|---|---|
| `wisply slop` | the project you are in: pages, styles, code, docs, images, videos, package names |
| `wisply slop <file>` | one file: html, css, tsx, md, docx, pptx, xlsx, pdf, png, jpg, webp, mp4, mov and more |
| `wisply slop --text "draft" --as mail` | a draft; `--as` web, social, mail, readme, doc, slide or prose |
| `wisply slop <domain>` | a live site: page, bundles, keys, look, leftovers, weight, caching |
| `wisply slop <domain> --perf` | adds server time to the first byte |
| `wisply slop <domain> --attack` | adds Supabase and Firebase read tests and CORS, only on domains in `wisply secure allow` |
| `wisply slop rules [word]` | lists the checks |

The first line gives the score, a grade and the counts. Each finding is one line, worst first:
`severity file:line rule why -> fix`. Fix high, then medium, then low, and run again. Done means no high, no medium,
score 90 or more. Info lines are notes (an AI label that stays, a backend that was not tested), not faults.

A finding that is right for this project: `--skip <id>` for one run, or a line in `.slopignore` (`rule: <id>`, a path
glob or `package:<name>`) with a comment that says why. Output format, scoring and CI use: `references/checks.md`.

## Hard rules

- Keep AI disclosures: C2PA content credentials, "made with AI" labels, AI author fields. The goal is good work, not
  hiding the tool.
- Attack tests run only on domains the owner added with `wisply secure allow`. They only read and show names and
  counts, never data.
- Never invent proof: no fake reviews, logos, user counts, team photos or awards.
- Never print a secret value in chat, logs or reports.
- Keep what is chosen on purpose: a brand gradient, a real purple, a dash inside a quote. Note it in `.slopignore`.
- End with: the direction used, the `wisply slop` score before and after, and what is left and why.
