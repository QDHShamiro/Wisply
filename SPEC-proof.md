# wisply proof: the proof of a browser test

An AI says "tested, works" and nobody can check it. `wisply proof` keeps what happened during a browser test in one
folder that a person or a second AI can look at in seconds.

## Decisions (2026-12-01, Luis)
- Two commands that frame the test: `proof start [name]` and `proof stop`. No auto-start: a proof is something you
  ask for, and the steps in between are the ones that count.
- Steps are the web commands that go through the daemon (open, click, fill, type, press, select, check, hover, drag,
  scroll, back, forward, reload, expect, wait, upload, dialog, dismiss, search), from the CLI, code mode or MCP alike.
  Failed steps are kept with their error. App commands (`--on app`, windows) are not part of a proof.
- Screenshot per step right after it ran: CDP `Page.captureScreenshot` on the filmed tab (4 s limit), else the normal
  `shot`.
- Video: CDP `Page.startScreencast` in the extension (JPEG 55, at most 1280 px, at most one frame per 200 ms, at most
  400 frames in the extension between two steps, older ones thinned). Frames go to the daemon with every step and at
  stop, never all at once. The video puts frames and step screenshots on one timeline; gaps longer than 4 s are cut
  to 4 s. ffmpeg (`libx264`, 10 fps, 1280x800 box). Wisply's own browser answers "unknown browser command": then
  the video is built from the step screenshots only.
- Errors: console `error`/`assert`, exceptions, `loadingFailed` (not cancelled, not blocked by the client) and HTTP
  answers >= 400 while proving.
- Privacy: nothing leaves the PC except for `review`. `--secret`, `--env` and fill labels that sound like a password,
  key, token, PIN, card, IBAN, OTP or code are written as `***`. The screenshots show what the page shows; password
  fields are dots there.
- Folder: `~/.wisply/proof/<MMDD-HHMMSS>-<name>/` with `steps.md`, `errors.md`, `report.html`, `video.mp4`,
  `steps/NN-<cmd>.jpg`. The frames are removed once the video exists. Folders older than 14 days go at the next start.
- Answer to the AI: one line with folder, length, steps, failed steps, errors, then at most three errors and the
  next command. The rest stays in the files.
- Review: `proof review [folder]` (default: the newest) starts `claude -p` hidden in the folder with
  `--allowedTools Read,Glob,Grep`, `--model opus` unless `--model` says otherwise, 6 min at most. First line PASS or
  FAIL, then reasons with step numbers or errors. The answer is kept in `review.md`.

## Not in this version
- Auto-start for routines or code mode (`--proof` on `run`).
- Proof of desktop apps.
- A check at "done": a Stop hook that wants a proof before "tested" may be said.
