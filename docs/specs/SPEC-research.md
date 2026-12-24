# SPEC: `wisply research` (web research without an AI model)

First decided with QDHShamiro on 2026-10-31, rebuilt on 2026-12-24 for 7.0 (short answers, better sources, faster).
Wisply itself calls no language model and no embedding model here: everything is search, fetching and arithmetic.
Runs while a game is running.

## Command

```
wisply research "question" ["same in English" ...] [--quick | --deep] [--site host] [--since 2026|2026-06|30d] [--fresh]
```

| level | sources shown | pages read per round | characters at most | time budget |
|---|---|---|---|---|
| `--quick` | 1–2 | 5 | 900 | 9 s |
| default | 1–5 | 8 | 1,500 | 15 s |
| `--deep` | up to 8 | 12 | 5,000 | 30 s |

## Output

```
5 of 9 pages fit, 2.4 s
[1] Folia scheduling guide · https://docs.papermc.io/folia/... · 2026-08-01
  Use the region scheduler to run a task at a location.
[2] ...
how to use it: wisply docs ureq "timeout"
one page: wisply read <url> -q "…" · all texts: ~/.wisply/out/....md
```

The first source gets up to 420 characters, the others 260. A source much weaker than the best one is left out, so a clear
question gets one source, not five. "only the search text" marks a page that could not be read. When nothing fits well the
first line says so and the two closest are shown.

## Pipeline (`daemon/research/`)

1. **`question.rs`** reads the question: telling words with a weight (error codes and identifiers heavy, language names
   and numbers light, filler gone), an error message as an exact phrase, the language, whether it is about a package, an
   amount or something fresh. Paths, addresses, e-mails, ids and secrets never leave the computer.
2. **`engines.rs`** asks only where the question can be answered, all at once, 4 s each: DuckDuckGo for every wording,
   Stack Overflow, GitHub issues for errors, else GitHub, Hacker News, Wikipedia, and crates.io, npm or PyPI when the
   language is named. APIs match every word, so they get 4, then 3, then 2 words until something comes. Brave is asked only
   when DuckDuckGo gives nothing. A page engine that blocks rests for 30 minutes, an API for 90 seconds
   (`research/engines.json`).
3. **`pages.rs`** joins the hits (same address once, reciprocal rank with k = 60 times how much of the question is in the
   title and text, at most 2 per domain, `research/domains.txt` for own `+host` and `--host` rules) and reads the best at
   once. It stops waiting 0.9 s after the start when enough fitting pages are there. Script pages are read elsewhere:
   GitHub through the raw README, npm through unpkg, crates.io through docs.rs, Stack Overflow through its answers.
4. **`rank.rs`** cuts a page into sentences, list items, table rows and code, and looks for the best run of neighbours
   inside the length limit: words by weight and rarity, a word only in the heading or title counts less, bonus for code
   (technical question), numbers (amount) and the year asked for, minus for menus, cookie lines and questions. A page fits
   when the run covers 60 % of the question. Copies of the same passage are shown once.
   For an error message the fix counts more than the error: a command or code after a sentence that says what to do gets a
   bonus, text and program output that only repeat the error lose, and data blocks for machines (JSON-LD) are left out.
5. **Second round** when fewer pages fit than wanted (deep always): fewer words, and words that several good pages share.
6. **Google in the user's browser**, in a background tab, only when nothing fits, or when no search engine
   answered and a single page fits, and a browser is there. What was found before is reported if Google brings nothing.

## Storage (`kept.rs`)

- Every report is a note `Research/<date> <words>.md` in the vault with the questions, words, level and place.
- Almost the same question (80 % of the words, the same numbers, the same matter: comparing, not, how much, error) gets the
  report of the last 7 days back; a question about something fresh only one of today. `--fresh` searches anew.
- The full texts go to `out/` like other big outputs (24 h).

## Tests

`WISPLY_RESEARCH_BASE` sends every engine to a local server (`/<engine>?q=`, answers under `/answers?ids=`) and keeps the
browser out; `tests/research.rs` runs the whole way through it.
