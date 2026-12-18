---
name: anti-ai-slop
description: Makes websites, apps, documents (DOCX, PDF, PPTX, XLSX), texts, images and videos that do not look or read AI-made, and ships them secure and fast. Picks a design direction first, builds without the known AI tells, then proves it with `wisply slop` (500+ checks on look, words, documents, launch leftovers, code, security and speed, score 0-100). Use when building or redesigning a landing page, site or app UI, writing a report, deck, sheet, README, mail or post, making images or videos, before a vibe-coded app goes live, or when something looks generic, AI-made or "like every other site".
when_to_use: Also for "anti slop", "deslop", "make it not look like AI", "KI-Look weg", "klingt nach ChatGPT", launch checks of Lovable, Bolt, v0, Cursor or Replit apps, Supabase RLS and Firebase rules checks, keys in a JS bundle, slow sites, and German texts that read like a chatbot.
---

# Anti AI slop

People spot AI work by its defaults: the same purple gradient, the same three cards, the same em dashes, the same
"Certainly! Here is your report". Nobody minds that a tool helped. They mind that nobody decided anything. This skill
makes the decisions explicit, builds without the defaults, and proves the result with a checker.

## Contents
- The loop
- 1. Sort the job
- 2. Pick a direction
- 3. Build without tells
- 4. Prove it with wisply slop
- 5. Secure and fast before launch
- Hard rules
- References

## The loop

Direction, build, `wisply slop`, fix every high and medium, run it again, report the score. Never call work clean
without the last run. When `wisply` is missing, use the `## Done when` lists in the references by hand.

## 1. Sort the job

| Job | First step | Read |
|---|---|---|
| New site, landing page or app UI | three directions, one gets picked | `references/design.md` |
| Existing site or app | keep the brand, remove only the tells | `references/design.md` (existing work) |
| Report, letter, DOCX, PDF | outline from the reader's question, then styles | `references/writing.md` |
| Slides or spreadsheet | one message per slide, formulas instead of typed totals | `references/writing.md` |
| Copy, mail, README, post, store text | write for one named reader, then scan the draft | `references/writing.md` |
| Image, graphic, icon, video | real material first, AI only as one part | `references/design.md` |
| Backend, database, auth, payments, API | access rules and secrets first | `references/launch.md` |
| Going live | leftovers, legal pages, states, live check | `references/launch.md` |

## 2. Pick a direction

The "tasteful default" is the tell: centered hero, Inter, an indigo button, three cards with emoji icons, a soft
gradient. Polish does not fix it. A decision does.

1. Pull 5 to 8 facts out of the brief that a design can grow from: the audience, what the product physically is,
   where it is used, a material, an era, the tone of the people behind it.
2. Make three directions that differ in kind, not three shades of one. Each card: name, the idea in one line, a type
   pair (real font names), a palette (3 to 5 hex values), a layout pattern, one signature detail, a motion rule, and
   what it avoids. Template and a worked example: `references/design.md`.
3. Show the three cards and ask which one. If nobody can answer (a batch or CI run), pick the card that fits the brief
   best and say in one line why.
4. Write the chosen card as tokens (colors, type scale, spacing, radius, shadow) at the top of the main stylesheet or
   in `DESIGN.md`, and use only those tokens.

Existing site: read its colors, fonts, logo and voice from the code and keep them. Ask before changing the brand.

## 3. Build without tells

Check ids in the right column come from `wisply slop rules`. Full lists with examples live in the references.

### Look

| Avoid | Do instead | Check |
|---|---|---|
| untouched shadcn/ui theme and cards | your own tokens for radius, border, shadow and color on every primitive you use | `look.shadcn-card` |
| indigo or violet accents, purple-to-blue gradients | one brand color from the direction, flat fills | `look.ai-purple`, `look.purple-gradient` |
| gradient text, neon glow, glass cards on dark | solid text color, one quiet shadow or none | `look.gradient-text`, `look.neon-glow` |
| emoji as icons, a different icon per card | one icon set at one stroke width, or no icons | `look.emoji-icon` |
| hero, subline, two buttons, three feature cards | a layout that follows the content: product shot, list, table, story, form | `look.*` |
| only Inter, Geist or the system font | a type pair with character and a clear scale | `references/design.md` |
| fade-up on every block | motion only where it explains something, and `prefers-reduced-motion` | `look.fade-reveal` |
| "Trusted by 10,000+ teams", stock logos, pravatar faces | real numbers, real quotes with names, or nothing | `words.trusted-by.en`, `look.fake-avatar` |
| "Vite + React + TS", `vite.svg`, `placeholder.svg`, lorem, Acme | the real title, favicon, images and copy | `launch.default-title`, `launch.lorem` |

### Words

| Avoid | Do instead | Check |
|---|---|---|
| supercharge, seamless, cutting-edge, unlock, elevate | what it does, with a number or an example | `words.hype-verbs.en` |
| an em dash every few sentences (German: Gedankenstrich) | comma, colon or period | `words.em-dash` |
| lists of three for rhythm, "not just X, but Y", same sentence starts | uneven lists, plain claims, varied openings | `words.triplets`, `words.same-start` |
| "Certainly! Here is", "I hope this helps", "Gerne!" | delete it | `words.chatbot.en` |
| du and Sie in one German text, "maßgeschneiderte Lösungen" | one form of address, concrete words | `words.du-sie-mix.de`, `words.hype.de` |
| Title Case In English Headings, a summary paragraph at the end | sentence case, stop after the last point | `words.title-case.en` |

### Documents

| Avoid | Do instead | Check |
|---|---|---|
| `**bold**` and `# Heading` left in Word or PDF | real Heading 1 and 2 styles | `docs.md-bold` |
| title "Word Document", author "python-docx" | title, author and subject set on purpose | `docs.made-by-library`, `docs.default-title` |
| empty paragraphs for spacing | space before and after in the style | `docs.empty-lines` |
| white or tiny hidden text, comments, tracked changes | remove them before sending | `docs.white-text` |
| US Letter for a German reader | A4 for DE and EU | `references/writing.md` |
| a wall of text per slide, typed totals in sheets | one point per slide, formulas | `docs.wall-of-text` |

### Code and systems

| Avoid | Do instead | Check |
|---|---|---|
| keys in client code or the repo | a server env variable, and rotate the exposed key | `sec.secret`, `sec.bundle-secret` |
| Supabase tables without RLS, `service_role` in the browser | RLS plus policies on `auth.uid()` for every table | `sec.supabase-open-table`, `sec.bundle-service-key` |
| Firebase rules in test mode | rules that check `request.auth.uid` | `sec.firestore-readable` |
| swallowed errors, `console.log`, `any`, fake data, `localhost` URLs | handle or surface the error, typed data, real config | `references/launch.md` |
| N+1 queries, `select *`, no index, no pagination | one query with a join, needed columns, an index, a limit | `references/launch.md` |

## 4. Prove it with wisply slop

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

## 5. Secure and fast before launch

All must be yes before a vibe-coded app goes live:

- No secret in client code or in the repo (`wisply slop`, `wisply secure`). Exposed keys are rotated.
- Every Supabase table has RLS and policies; `service_role` lives only on the server.
- Firebase rules need auth; test mode is off.
- The server checks every write and every id a user sends (no IDOR), and webhooks verify their signature.
- Login, AI calls and mail have rate limits; paid APIs have a spend cap.
- Security headers are set, and `.env`, `.git` and source maps are not public (`wisply secure <domain>`).
- `wisply slop <domain> --attack --perf` shows no high.
- The start page loads under 300 KB of JavaScript, images have a size and load lazily, hashed files are cached for a
  year, text is compressed.
- No N+1 queries, an index on every filtered column, pagination on every list.

## Hard rules

- Keep AI disclosures: C2PA content credentials, "made with AI" labels, AI author fields. The goal is good work, not
  hiding the tool.
- Attack tests run only on domains the owner added with `wisply secure allow`. They only read and show names and
  counts, never data.
- Never invent proof: no fake reviews, logos, user counts, team photos or awards.
- Never print a secret value in chat, logs or reports.
- Keep what is chosen on purpose: a brand gradient, a real purple, a dash inside a quote. Note it in `.slopignore`.
- End with: the direction used, the `wisply slop` score before and after, and what is left and why.

## References

- `references/design.md`: three directions for new work, keeping an existing brand, visual tells, images and video.
- `references/writing.md`: prose and copy tells in English and German; mails, READMEs, posts, Word, PDF, slides and
  sheets.
- `references/launch.md`: leftovers, head tags, states, legal pages, security holes of vibe-coded apps, speed, code.
- `references/checks.md`: `wisply slop` modes, output, scoring, `.slopignore` and CI.
