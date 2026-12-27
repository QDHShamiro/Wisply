# Wisply: video, sound and screen clips

## Watch a video
- `watch <link|file|e40>` answers in one call: title, length, chapters, 6 to 12 scenes in one image and one sentence for each. You look at the image yourself; in a shell open it with your file-read tool (`frames <path>`).
- With a question (`watch <link> "what does it cost?"`) you get what is said about it, and pictures of the whole video, some of them from those spots. A name or small print that the small pictures do not show: `--at` with their times.
- Then zoom: `--from 4:05 --to 6:00` (more pictures, all speech of that part), `--at 1:23,2:45` (those frames large enough to read), `--at 1:23 --region bottom-left` (only that area, sharp, with its text; also `hotbar`, `crosshair`, `center` or `10,80,40,20` in percent), `--at 1:23 --slow` (12 frames of 1.2 s, the last one shows the whole way of what moves), `--text` (screen text of the scenes), `--full` (all speech), `--fps 2` (a steady rate, up to 24 frames).
- `closer:` at the end names the spots that are watched or move most.
- `watch <link> mine.mp4 --compare --from 7:19,0:00 --to 7:30` puts the same moments of two videos under each other.
- Several videos in one call run side by side: `watch <link> <link> <file> "question"`. Each has its own answer or its own error.
- Without captions the pictures come first, and the same command a minute later has the words.
- `config audio local` keeps the sound here. When a YouTube video cannot be loaded (a login is wanted, yt-dlp fails), Gemini opens the link by itself and the answer says so; `--local` rules that out.
- What was loaded is kept for 7 days, up to 5 GB.
- `pupil watch <YouTube link>` has Gemini watch the whole video and write it down as text, no image to read: every step with its time, keys, menu path and code (`--mode steps`, the default), the gist (`--mode summary`) or both (`--mode full`), plus the notable sounds. `--focus "words"` narrows it, `--start 4:05 --end 6:00` watches one part. Needs a free key in `GEMINI_API_KEY`; takes seconds to a few minutes, the answer is kept. `pupil info <link>` and `pupil captions <link>` read title, chapters and captions without Gemini.

## Listen: what a video says
- `listen` (the playing video of the current tab), `listen e40`, `listen https://vm.tiktok.com/...` (no browser needed) or `listen C:/clip.mp4`. Answer: `transcript (en, groq whisper-large-v3-turbo, 5.8 s):` and lines like `0:05 the cool thing about these guys`.
- Cheapest first: captions on the page, then captions via yt-dlp, then the audio via yt-dlp, then a live recording in the tab (`--live`, or when the site cannot be downloaded). The live recording plays the video muted for as long as the part lasts (at most 5 minutes) and puts time and pause back.
- Speech-to-text uses the Groq or OpenAI key from `GROQ_API_KEY`/`OPENAI_API_KEY` or `~/.config/watch/.env` (the sound goes to that service); with `--local` or `config audio local` it runs on this computer with faster-whisper (installed once, ~150 MB).
- `--from 1:30 --to 2:00` for a part, `--lang de` if the language is known. Music with singing can be misheard (the header then says `mostly music`).
- `frames e40 --audio` puts the pictures and the words of the same part into one answer. `--small` makes the sheet 768 px wide.

## Film the screen
- `shot screen --seconds 10` (or `shot w3 --seconds 10`) films the screen or a window: an MP4 (up to 60 s) to send to the user. A window is filmed by itself, also while other windows cover it (`--screen-area` films its screen area instead).
