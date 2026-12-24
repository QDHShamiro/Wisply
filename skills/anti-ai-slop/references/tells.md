# Tells and what to do instead

## Contents
- Look
- Words
- Documents
- Code and systems

The check ids on the right come from `wisply slop rules`. Longer lists with examples: `design.md`, `writing.md` and
`launch.md` next to this file.

## Look

| Avoid | Do instead | Check |
|---|---|---|
| untouched shadcn/ui theme and cards | your own tokens for radius, border, shadow and color on every primitive you use | `look.shadcn-card` |
| indigo or violet accents, purple-to-blue gradients | one brand color from the direction, flat fills | `look.ai-purple`, `look.purple-gradient` |
| gradient text, neon glow, glass cards on dark | solid text color, one quiet shadow or none | `look.gradient-text`, `look.neon-glow` |
| emoji as icons, a different icon per card | one icon set at one stroke width, or no icons | `look.emoji-icon` |
| hero, subline, two buttons, three feature cards | a layout that follows the content: product shot, list, table, story, form | `look.*` |
| only Inter, Geist or the system font | a type pair with character and a clear scale | `design.md` |
| fade-up on every block | motion only where it explains something, and `prefers-reduced-motion` | `look.fade-reveal` |
| "Trusted by 10,000+ teams", stock logos, pravatar faces | real numbers, real quotes with names, or nothing | `words.trusted-by.en`, `look.fake-avatar` |
| "Vite + React + TS", `vite.svg`, `placeholder.svg`, lorem, Acme | the real title, favicon, images and copy | `launch.default-title`, `launch.lorem` |

## Words

| Avoid | Do instead | Check |
|---|---|---|
| supercharge, seamless, cutting-edge, unlock, elevate | what it does, with a number or an example | `words.hype-verbs.en` |
| an em dash every few sentences (German: Gedankenstrich) | comma, colon or period | `words.em-dash` |
| lists of three for rhythm, "not just X, but Y", same sentence starts | uneven lists, plain claims, varied openings | `words.triplets`, `words.same-start` |
| "Certainly! Here is", "I hope this helps", "Gerne!" | delete it | `words.chatbot.en` |
| du and Sie in one German text, "maßgeschneiderte Lösungen" | one form of address, concrete words | `words.du-sie-mix.de`, `words.hype.de` |
| Title Case In English Headings, a summary paragraph at the end | sentence case, stop after the last point | `words.title-case.en` |

## Documents

| Avoid | Do instead | Check |
|---|---|---|
| `**bold**` and `# Heading` left in Word or PDF | real Heading 1 and 2 styles | `docs.md-bold` |
| title "Word Document", author "python-docx" | title, author and subject set on purpose | `docs.made-by-library`, `docs.default-title` |
| empty paragraphs for spacing | space before and after in the style | `docs.empty-lines` |
| white or tiny hidden text, comments, tracked changes | remove them before sending | `docs.white-text` |
| US Letter for a German reader | A4 for DE and EU | `writing.md` |
| a wall of text per slide, typed totals in sheets | one point per slide, formulas | `docs.wall-of-text` |

## Code and systems

| Avoid | Do instead | Check |
|---|---|---|
| keys in client code or the repo | a server env variable, and rotate the exposed key | `sec.secret`, `sec.bundle-secret` |
| Supabase tables without RLS, `service_role` in the browser | RLS plus policies on `auth.uid()` for every table | `sec.supabase-open-table`, `sec.bundle-service-key` |
| Firebase rules in test mode | rules that check `request.auth.uid` | `sec.firestore-readable` |
| swallowed errors, `console.log`, `any`, fake data, `localhost` URLs | handle or surface the error, typed data, real config | `launch.md` |
| N+1 queries, `select *`, no index, no pagination | one query with a join, needed columns, an index, a limit | `launch.md` |
