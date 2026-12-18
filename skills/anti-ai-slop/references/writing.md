# Writing: prose, copy, documents, slides and sheets

## Contents
- Before writing
- Prose tells in English
- Prose tells in German
- Mail, README, post and store text
- Word and PDF
- Slides and spreadsheets
- Done when

The full lists: `wisply slop rules words` and `wisply slop rules docs`. A draft: `wisply slop --text "..." --as mail`.

## Before writing

- Name one reader and the one question they come with. Answer it in the first two sentences.
- Collect the facts first: numbers, names, dates, what changed. A text without facts fills itself with tells.
- Write it, then cut a third. Read it aloud once.

## Prose tells in English

| Tell | Instead |
|---|---|
| delve, tapestry, testament, landscape, realm, navigate, embark | the plain word or nothing |
| "In today's fast-paced world", "Let's dive in", "In conclusion" | start with the fact; stop after the last point |
| "It's not just X, it's Y", "not only... but also" | say Y |
| lists of exactly three for rhythm | as many items as there are |
| an em dash every few sentences | comma, colon, period or brackets |
| seamless, robust, cutting-edge, game-changer, unlock, elevate, supercharge | what it does, with a number |
| "Certainly!", "Great question", "I hope this helps" | delete |
| every paragraph the same length, every sentence starting the same way | vary length and openings |
| Title Case In Headings | sentence case |

## Prose tells in German

| Tell | Instead |
|---|---|
| English em dashes (—) in German text | the German dash with spaces ( – ), a comma or a period |
| "maßgeschneiderte Lösungen", "ganzheitlich", "nahtlos", "Mehrwert schaffen" | the concrete result |
| "Game-Changer", "neue Maßstäbe", "ein echter Meilenstein" | the improvement with a number |
| du and Sie mixed in one text | one form of address throughout |
| "Gerne!", "Ich hoffe, das hilft" | delete |
| anglicized word order, "macht Sinn" in formal text | "ist sinnvoll", natural German order |
| quotes as "..." in German text | „..." |

## Mail, README, post and store text

- **Mail:** the ask in the subject or the first line; one topic; a date when something is due; no "I hope this finds
  you well".
- **README:** what it does in one sentence, install, one working example, how to get help. No badge wall, no emoji
  headings, no "Features" list that repeats the first sentence.
- **Post:** one idea, the hook is the most surprising true fact, no hashtag pile, no "Thoughts?" ending.
- **Store text:** the first 80 characters carry the use; real screenshots; no superlatives the reviews do not back.
- **Commit and PR text:** what changed and why, in the project's language; no "This PR introduces".

## Word and PDF

- Real styles: Heading 1 and 2, Normal, List. No `**bold**` or `#` left from Markdown, no empty paragraphs for space.
- Document properties set on purpose: title, author, subject. "python-docx" or "Word Document" as title is a tell.
- A4 and German date and number formats (18.12.2026, 1.234,56 €) for German readers; Letter only for US readers.
- Remove comments, tracked changes, hidden and white text, and personal metadata before sending.
- Page numbers, a running header for long documents, tables with a header row that repeats.
- PDF: export from the source with tags (accessible), fonts embedded, links that work.

## Slides and spreadsheets

- **Slides:** one message per slide, written as the title sentence; at most 6 lines; a real chart or picture instead
  of bullet walls. The same three-icon layout on every slide is a tell. Speaker notes hold the detail.
- **Sheets:** formulas instead of typed totals; one table per sheet with a header row and frozen panes; units in the
  header; no merged cells inside data; inputs and results visibly apart; dates as dates, numbers as numbers.

## Done when

- [ ] `wisply slop --text` (or `wisply slop <file>`) shows no high or medium in `words` and `docs`.
- [ ] The first two sentences answer the reader's question.
- [ ] Every number, name and date was checked against its source.
- [ ] A person read it aloud once.
