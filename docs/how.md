# How it works

[Back to the front page](../README.md)

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="how-dark.svg">
  <img src="how-light.svg" width="880" alt="Your AI sends a short command to wisply, one Rust program on your computer. Wisply drives your browser, every app, games through OCR and an Android phone, and answers with a few lines of text.">
</picture>

Refs instead of pixels. Everything clickable gets a short name (`e12` on a page, `d5` in an app, `t4` a tab,
`w2` a window). Only visible, usable elements are listed; page headers and 60-link footers collapse to one line.

One call instead of many. `open <url> -f "words"` returns only matching lines,
`do "fill Email=a@b.c; click Continue; expect Welcome"` runs a whole sequence, a known task is `run <name>`.

Errors name the next step. `err: nothing matches "Log in", closest: e4 button "Sign in" -> try: the ref of the
right one, or wisply snap -f "Log"`.

Never in your way. No window jumps to the front, not even over a full-screen game. Each AI session gets its
own browser window, so parallel sessions never mix.

### The second time is one call

Wisply keeps a trace of each task. When a task repeats, it lines the runs up and turns the parts that differ into
parameters:

```
run 1   launch spotify:search:SOS    → snap → click "SOS wiedergeben"
run 2   launch spotify:search:Numb   → snap → click "Numb wiedergeben"
        ! learned routine spotify-wiedergeben from 2 runs
run 3   wisply run spotify-wiedergeben search=SOS
        ok spotify-wiedergeben: 2 steps in 1.4 s, verified
```

Routines check their result, repair themselves when a step breaks, and keep score (runs, success rate, tokens
saved). You can also show it once: `wisply record start`, do it yourself, `wisply record stop`.

### It remembers

```
you      merk dir, dass Brave der einzige Browser ist
         Wisply memory saved #14905: "Brave der einzige Browser ist"
claude   wisply recall "game pause"
         #13529 10-18 feature: Pause Mode Detection …
```

When a session ends, a local model (downloaded by Wisply, never run while you play a game) keeps its decisions,
fixes and open points. Wisply first boils the log down to your messages, edits, errors and git steps, so the model
reads a fraction of it and does not repeat notes it already has. Search works by words and meaning, in any language. Everything stays in one SQLite file in
`~/.wisply/memory`; keys and passwords are cut out before anything is stored.

### Nothing you did is lost

Every chat with its code and pictures, every code mode script with what it printed (failed ones too) and every saved
output goes into one packed file that only grows. Claude Code removes its transcripts after 30 days; the copy stays.
Measured on 854 real chat files with their pictures (859 MB): 156 MB packed, 82 % less, and every file came back byte
for byte, apart from the passwords and keys that are cut out.
`wisply archive find "<words>"` searches it, `wisply archive get <n>` gives a file back whole, and when a `recall`
finds no note, matches from the archive are shown with it. Passwords and keys are cut out first. It stays on this PC
(`wisply archive move <folder>` picks another disk, `wisply archive pack` packs at once what otherwise shrinks in the
background, `wisply config archive off` stops keeping).

### Images and video

<p align="center">
  <img src="frames-example.jpg" alt="frames: a flower opening, 6 moments with timestamps in one image" width="700">
  <br><sub><code>wisply frames e1</code> on a 5-second CC0 clip: 6 moments in one image, ~518 tokens, 0.9 s.</sub>
</p>

`watch <link|file>` shows a video to the AI that asked: 6 to 12 scenes in one image, each with its time and the sentence
spoken there. With a question what is said about it comes back, with pictures of the whole video. It goes from coarse to fine: `--at 1:23` is one
frame large, `--region` a small part of it sharp, `--slow` one motion in 12 steps, `--compare` a rebuild under its
original. No other model describes the pictures; Gemini opens a YouTube link only when it cannot be loaded here, and the
answer says so.

`frames e40` turns a video on the page into one contact sheet, `listen` returns only the speech, `shot e57` looks at one
image.

Pictures are sized to the model's 28 px token grid, so no token is spent on a sliver of a tile. Scenes that look the
same are left out: a screen recording that shows four different things gives four tiles, not twelve.
