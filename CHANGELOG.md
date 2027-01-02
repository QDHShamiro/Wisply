# Changelog

Versions follow semver. Every release on GitHub carries the clients built from the tag by CI, a `.mcpb`, a source
zip and `SHA256SUMS.txt`: up to 2.x `lighting.exe`, `lighting-macos`, `lighting-linux-x64`, `lighting-linux-arm64`
and `lighting.mcpb`, from 3.0.0 `wisply.exe`, `wisply-macos`, `wisply-linux-x64`, `wisply-linux-arm64`,
`wisply.mcpb` and one archive per system with the window and the extension.

## [Unreleased]

### Added
- Wisply makes videos now. `wisply motion make x.motion --render x.mp4` turns a short script, one line per layer, into a
  finished video with text, shapes, pictures, clips, sound and 3D scenes. Your AI writes the script (skill `motion`), and
  one picture shows it the whole video to check. Templates: Minecraft trailer and fight, gaming, Valorant, Fortnite, anime,
  product, speaker and explainer.
- The same project opens in the Wisply Editor, on the new page "Videos" in the window: move, cut and change everything by
  hand. Your edits stay when the script is built again. Projects from CapCut, Resolve, Premiere, Final Cut and After
  Effects can be imported.
- Minecraft scenes in real 3D without the game running: people that walk, talk with a moving mouth, fight and fly, with soft
  light, lamps and a film camera.
- 2000 free sounds to search, captions from speech, voices and cut-outs that are made on this PC, loudness set for the web.

## [7.5.2] - 2027-01-01

https://github.com/user-attachments/assets/68ab55c8-057d-4b38-9bcb-abdb2133fcba

### Fixed
- A browser window with hundreds of saved tab groups took over 7 seconds to read (`wisply snap w3`) and then showed no
  controls, also while the bookmark bar was hidden. Wisply now leaves out the bar of saved groups and the page: one Brave
  window went from 10.6 to 0.2 seconds and shows its 24 controls. A bubble like "Restore pages?" is shown too.
- After a click or typing in an app, a control that only got a new number was listed as new each time.
- The comparison with and without Wisply in the window added up runs of old versions and the newest one. Now it only adds up
  runs of the same version and says which one it was.
- After `wisply update --rollback` the version you had left came back by itself within an hour. Now a version you chose
  stays until `wisply update`.
- On a slow computer the first page in Wisply's own browser could come back empty (`about:blank`), because the empty page
  of the new tab was taken for it. Wisply waits for the real one now.
- Git Bash turned a text like `/spawn` into `C:/Program Files/Git/spawn`, and Wisply typed that when an AI app had
  started the shell. It is put right there now too.

### Added
- Claude Code in a terminal can use more than one account. Just type `claude` as always: when the account is at its limit,
  Claude starts again in the same terminal with the signed-in account that has the most room, and the talk goes on.
  `claude --account work` picks one yourself. Wisply sets that up once you have a second Claude account or a paired phone,
  for terminals you open from then on. `wisply config agents_claude off` takes it away.
- Wisply Remote reaches into the terminal: a session you started there with `claude` can be written to and stopped from the
  phone and from the window (Windows). Before, you could only read along. `wisply remote` shows the code for the phone.
- The window opens Claude Code in Windows Terminal: "Start in a terminal" below a new session, "Open in a terminal" in
  the menu of a session that runs already.
- After "Add account" the login starts at once, in the window.
- The Changelog page of the window changes the version: update, go back to the one before, or install any version since
  5.0.0. Each closed version shows in one line what it is about. The version number in the side bar opens the page.
- `wisply update 7.5.0` installs that version, also an older one. It is downloaded from GitHub and checked like every
  update.
- The films about 7.5 and 7.5.2 stand in the changelog, on GitHub and in the window under Changelog. They load from
  GitHub only when you press play.

### Changed
- With more than one Claude account signed in, a session at its limit now goes on with another one by itself. Before,
  Wisply asked first: `wisply config agents_switch ask` brings that back, `off` waits for the reset.
- `wisply claude` in a terminal starts Claude Code right there and gives it all your flags. For a tab of its own add
  `--tab`. An AI that calls it still gets the tab.
- A request that names a file gets only what that file uses from other ones. Claude reads the file anyway, so the other
  places cost time: 32 small fixes with Haiku took 5.5 seconds and 27,200 tokens each, 6.1 and 29,700 without Wisply.
- A session that goes on after its limit is told `continue`. Before it was the German word for it.
- Clicks, typing and keys in desktop apps answer sooner: Wisply looks for the change after 40 ms instead of 100 ms, and
  no longer waits the full 0.6 seconds after a click that changes nothing.
- Small changes take less time and fewer tokens: with the places it looks up, Wisply no longer asks the AI for an extra
  check. Your tests are still asked for.
- `wisply squeeze` shows an error that comes again and again once, with how often and with which numbers. Up to three
  lines of such a block may change each time.

## [7.5.1] - 2026-12-31

### Fixed
- Wisply took up to 7 GB of memory when a file like `package.json` or a `.git` folder lay directly on a drive: it took
  all of `C:\` for one project and loaded a map of the whole drive. A drive, `C:\Users`, the home folder and the
  folders of the system are no project any more, and the old map of a drive (5 GB in one case) is deleted by itself.
- A code map has a limit in memory now: 120,000 names, and three open projects at once. In a bigger project an exact name
  is still always found. A folder without git gives at most 20,000 files.
- In a project with very many files Wisply looked for changes all the time and kept a core busy. The bigger the project,
  the longer it now rests between two looks nobody waits for.
- `wisply update` no longer offers a release whose files are still being built, and no longer calls it failed.
- One file that takes long to read no longer lets all the others pile up in memory.
- `wisply tokens` and the Tokens page claimed too much for an opened page: they counted 15,850 tokens without Wisply, from
  one old measurement. Five GitHub repositories measured again need about 4,090 (3,400 to 6,560), so that is what counts
  now. Your saved number gets smaller, also for past days. The README and its pictures show the new number.

## [7.5.0] - 2026-12-31

https://github.com/user-attachments/assets/7b66afaa-9e01-41e2-954d-a7b8d12ed562

### Added

- The page Start shows from 0 to 100 how well everything is set up, and one button repairs the rest. Wisply looks once
  a day while you are away: at itself, your AI apps, their settings and skills, slow hooks, tokens, model and effort,
  and the disk. What is safe and can be undone it repairs at once; before it deletes, loads something big or changes
  how an AI works it asks. What you leave as it is costs no points. In the shell: `wisply doctor score`, `config
  setup_check off` turns the daily look off.
- `/wisply:setup` asks first and then does everything. Up to 16 questions in windows to click: your name and language,
  how long answers should be, what you use the AI for, what it may do alone, models, saving, status line and phone. It
  only asks what fits your computer and what it does not know yet.
- Your answers become a part `## About me` in `CLAUDE.md` and `AGENTS.md`. Every line you wrote yourself stays as it is.
- `wisply setup --questions` and `wisply setup --answers "name=Max" ...` do the same for every other AI. A wrong answer
  stops the setup before it changes anything, and `wisply setup --undo` takes the answers back too.
- After a first setup without questions, the next session offers them once. After a no it never asks again.
- An AI that gets only the link to this page now has the whole way in the README: get the file and check it, ask, set up,
  and end only when `wisply doctor` says `0 problems`.
- One line in PowerShell for a PC without Claude Code (`scripts/start.ps1`): it brings Git and Claude Code, shows every
  step, makes `claude` known to new windows and lets Claude Code set up Wisply.
- Your AI no longer forgets the tests: with a file it hears which test belongs to it, and it is sent back when that
  test did not run after a change. In six small tasks with tests Haiku was right 18 of 18 times, without this 11 of 18
  times, in about the same time. `config test_hint off` turns that off.
- Your AI learns from its mistakes: the Intelligence page lists the most frequent ones of the last 7 days, and at the
  start of each session your AI is told what to do instead. `config coach off` turns that off.
- `wisply lean effort` knows which effort fits which model, measured with 8 programming tasks: Opus on low solves the
  same tasks as on xhigh in half the time for a good third of the cost, Sonnet is as good on medium as on high, and
  Haiku needs medium to be reliable. It only suggests what fits, and nothing you took back. `wisply lean spent` says
  so too when Opus and Sonnet on xhigh or max make up a tenth of your cost or more; before it called xhigh right for
  routine work. And it no longer takes the `effortLevel` for all models as the setting of Opus, Sonnet and Haiku 5.5
  or newer: Claude Code reads theirs only below `modelSettings`.
- `wisply config no_playwright on` keeps your AI from Playwright, Puppeteer and Selenium, in commands, files and
  scripts, and tells it how Wisply does the same. Off unless you switch it on. Wisply looks before each command
  anyway, so this needs no hook of your own, which would start one more program every time.
- The Tokens page shows only what counts: how many tokens your Claude chats used and how many Wisply saved, in one
  bar, in dollars at API prices, by what saved them and per day. Everything else is in "Details" at the end.
- The Intelligence page starts with the comparison: the same tasks with and without Wisply, checked by the computer.
  It adds up all comparisons, and it also says where Wisply is slower.
- What you name is looked up before your AI starts: every line with a name from the code, the lines that matter in a
  long log, what is in the columns of a table, the text of a short source file you ask about. Without a name it is the
  places in the code that fit. It takes no AI and at most 0.4 seconds. For names and places it needs a project folder
  or an earlier `wisply code` in the session. When you ask what code gives for certain values, your AI reads that code
  itself: with the code beside the question, Sonnet sometimes guessed the answer from the name of the function.
  `config code_hint off` turns that off.
- Scripts can call the tools of your other MCP servers: `await mcp.server.tool({...})` in `wisply codemode`, for the
  servers set up in Claude Code, Codex, Gemini and Cursor. A long answer stays in the script, your AI gets only the
  result, and it reads what a tool can do only when it needs it. Tools that only read run at once, others ask first;
  `config codemode_allow server.tool` allows one for good.
- A script can run a saved one: `await run.prStatus({pr: 101})` gives its result. Before, that was refused, and your
  AI had to write the same steps again.
- `page(".price")` gives a script the texts of the open page as a list, `until("Thank you")` waits for a text, without
  fixed pauses.
- `config codemode_private on`: your AI reads `[EMAIL_1]` and `[PHONE_1]` instead of the addresses and numbers a
  script returns, the script itself works with the real ones. It is off by default.
- Forge people look real: faces from age and sex, skin, hair as strands, clothes with folds, collars, buttons and seams,
  shoes, bags and jewellery. A person stays under 14,000 triangles and an animal under 12,000, except for a big mane.
- Forge puts small faults right by itself and says so: parts that hang just off their neighbour move to it, short rods
  grow to the joint, a flat label bends around a can, a door turns at its outer edge, and handles and trim go along.
- `wisply setup` brings Forge along, and `docs/forge.md` shows the first model and how any AI can use it.

### Changed

- A click by meaning ("herunterladen" for "Download") happens far more often by itself. Wisply now knows what about
  200 kinds of buttons are for, in English, German and about 110 more languages, has a small model of its own, trained
  on exactly that, and has learned when the two can be trusted. On 115 pages that nothing was trained or tuned on it
  made 684 right clicks and 1 wrong one in 2,668 tries, and 10 where the page did not have what was asked for. Version
  7.2.1 made 52 right and 3 wrong ones in 1,148 tries on 48 other pages, and 8 where it was not there.
- The same few lines again and again in an output, like one long error per request, reach your AI once, with how often
  they came and every number that changed. The whole output stays on disk.
- A chat with the Claude Code plugin starts faster and needs less memory: one check that needed Git Bash on Windows
  held up every start, by 0.2 to 1.7 s on the PC where it was noticed, it now runs when the chat ends and without Git
  Bash. And the big program of Wisply starts only when your AI uses the tool for the first time, before it ran in
  every open chat. On a Windows server with nothing else to do the first question goes out 0.05 s later than without
  Wisply, and each command takes 0.04 s longer.
- The search by meaning in your memory runs with a new, much smaller model: 137 instead of 639 MB to load, about 130
  instead of 370 MB of memory, and a question takes less than 30 instead of about 240 ms. It works on the processor,
  so the graphics card stays free. Clicks get a small model of their own, just as big, which starts with the first
  page and ends when nobody needs it. In 1,974 questions nobody tuned it on, the note that was meant is among the
  first three for 87.1 instead of 85.6 of 100. Who had the old model gets the new one by itself, the old file goes,
  and all notes are read once more in the background.
- Wisply does less in the background. A changed note costs only its own few KB, before all notes were read again
  (about 60 MB). After a pause of a session only the end of its chat file is looked at, before it was the whole file,
  which can be over 1 GB. The memory is read about four times faster, with hardly any reads of its file. While a game
  runs, Wisply asks once for the power plan and no longer starts two programs every 5 seconds for it. What is left of
  an API credit is counted every ten minutes for the status line, before every 90 seconds. While no background session
  works, Claude Code is started every 15 minutes to ask for the list, before every three.
- The page Changelog shows every version in a few short lines, a click opens the full text. News leads there too.
- The weekly score is made of three things: mistakes, repeated mistakes, and how often you had to stop your AI. Tokens
  per step and looks into the memory are out, they say nothing about how well it worked.
- The weekly score and the collected knowledge stand side by side in the same size, the other charts are in "Details".
- Numbers that are not measured exactly say "ca.", also the days from before this version that nobody can count again.
- Everything is counted in the background from files on this PC, without tokens.
- Every script that worked is saved, also one with a single step, and named after its first line (`// what it does`).
  Another script for the same request gets its own name; before, it could take the place of the first one.
- A second Wisply with its own folder (`WISPLY_HOME`, for one project or a test) ends when nobody used it for two
  hours, and the next command starts it again. Before it ran on until the PC was shut down. One that serves the phone,
  a calendar, a reminder or a fallback stays on.
- Your AI is told to search the memory in both languages at once, and the memory knows over 2,300 more groups of
  German and English words that mean the same.
- `wisply recall 12345 12399 12401` opens all these notes in one go. Before it said that it remembers nothing.
- When Wisply is not sure which button you mean, it names those that come close, about 10 instead of 3. The right one
  is among them in 97 of 100 tries, before in 74, so your AI has to read the whole page less often.

### Removed

- The old name Lighting is gone for good: setup writes no second program under that name, the command is only
  recognised as `wisply`, and `LIGHTING_HOME` and `LIGHTING_BIN` are no longer read. Setup also no longer takes over
  data from a 2.x install or hands commands to it. Coming from 2.x, install 6.x once and then update.

### Fixed

- People can be built with an installed release. The body shapes were not shipped next to the program; setup and updates
  now bring them.
- The microphone in the chat loads its speech model itself: press it, then "Download". It used to name a terminal command.
- The microphone says why no text came (the model did not start, or a game is in front) instead of "Nothing heard", and
  tries once more when the model falls over at the start.
- Dollars follow the current API prices of every Claude model, also Fable, the higher price of the one-hour cache and
  that of Haiku for more than 100,000 tokens at once. Before, Opus and Sonnet were too expensive and a read from the
  cache cost twice as much as it does. The monthly API credit is counted with the same prices, so it lasts as long as
  it should.
- PC: a full disk or processor brought a new message for every program, on a busy evening over 100, also while a game
  runs. Now each kind of trouble brings one message per 30 minutes, and `wisply pc log` still names every program.
- A long chat is summed up at the right point by itself: setup and the daily check set it to 250,000 tokens at first,
  later to what your own chats show to be cheapest. A limit you chose stays until you say yes, and
  `wisply lean undo compact` takes it back for good.
- Several commands in one line of the MCP tool are cut apart when `scout` or `forge` is one of them; before, the rest
  of the line became part of the question.
- Words agents typed and got "unknown command" for name the right one: `sessions`, `servers`, `errors`, `health`,
  `use`, `send` and nine more, and `plan-usage` and `budget` show how full the plan is.
- A script that starts as for Node or a web page (`require`, `import`, `process`, `fetch`, `document`) is told how the
  same goes in `wisply codemode`.
- `click "text=Save"` clicks Save, `viewport 390 844` and `390,844` are read, an address into which Git Bash put its
  own folder is put right, and `read` alone is the text of the open page while the session works in a tab.
- `read` on a page that does not exist suggests a search for the right one, no longer the browser, where it is missing
  too.
- A skill or connector you added only lately no longer counts as "not used for 14 days". It keeps its description
  until it has been in the list for ten sessions over five days, as tools and helpers already did.
- Intelligence: a search without a hit counted as a mistake, and so did a call that was only cancelled or that Claude
  Code held back to ask you first. Now only real mistakes count, and every week whose chats are still there is counted
  again.
- Intelligence: the weekly score compares every week with the same seven days before it, so a week that just began no
  longer looks better than it is.
- Tokens: text that only a script read counted as if your AI had read it.
- Tokens: an answer that stands in two copies of a chat counted twice, and what your chats used in the first hours
  after midnight counted for the day before.
- A saved script is no longer called unreliable, and so no longer offered, because the browser or Wisply itself was
  away.
- The script that waits for the checks of a pull request says "open" when they still run at the end of its time, and
  no longer fails.
- The advice when a long chat should be summed up now counts that your AI reads much of its code again after every
  summary. Before, it left that out and never named a higher limit. It also says when a higher limit costs the same
  and needs fewer summaries. `wisply tokens claude` names 250,000 tokens instead of 400,000.

### Performance

- `wisply tokens claude` reads your chats line by line. Before, it loaded every new or changed chat whole and many at
  once, which could fill the memory of the PC: a long chat has more than a gigabyte.

### Known

- Linux: another program on the same computer can cut Wisply's desktop control off until Wisply restarts
  (RUSTSEC-2026-0724 in `zbus` 5). It cannot read or change anything that way. The library Wisply uses has no fixed
  version yet.

## [7.2.2] - 2026-12-29

### Added

- Wisply Remote: "Remote" above a session, or `wisply remote`, shows a QR code that opens this session on your phone. There
  it is the same live chat as on the PC, for all sessions and every AI program: write while it works, stop it, answer
  questions, change the model, start new sessions. Terminal, accounts and keys stay on the PC.
- The terminal of a session has its own tab next to the chat, one click there and one back.
- Sessions on the monthly API credit of a Claude plan: choose "Claude · Credits" for a new session. Key, limit per month
  and what is left stand on the page of the AI programs. A session stops at the limit, also in the middle of a turn.
- Several accounts of one AI program (Claude Code, Codex, Gemini, Copilot, Qwen, Cursor): "Add account" on the page of
  the AI programs, then sign in there. Each account keeps a login of its own, you choose it for a new session, and the
  usage shows every account. Antigravity, Kiro and OpenCode only know one login per PC.
- A Claude session can change its account and keep its talk: "Account" below the chat lists your logins, each with what
  is used of it and until when. When the account of a session is at its limit, Wisply offers the one with the most room
  and one click goes on there. "When a Claude account is at its limit" in the settings (`wisply config agents_switch
  ask|auto|off`) does that by itself or waits for the reset. It never changes to the API credit by itself.
- Sessions can be pinned: a pin next to the name, in the overlay and in the list of the window. Pinned ones stay on top
  in both, however long ago you last wrote there.
- "My message" at the bottom of a chat brings you back to the last message you sent, and every further click to the one
  before. It shows up once your message is out of sight.
- The window has a page Changelog with every version and what changed in it. The side bar shows your version next to
  System, the one that comes next, and "New" at Changelog after an update.
- After an update the window has a button that opens the new version, and the overlay starts again by itself as soon as
  nobody uses it and nothing asks you.

### Changed

- With "Agents too" off, the overlay no longer shows an agent that asks while its session still works: that one answers it.
  If the session is over, the agent still shows.
- The sessions look calmer and move: rows glide to their new place, new words of an answer fade in, the bars of your plans
  fill up, and the mark of the tabs slides. Nothing moves for a key press, in a hidden window or if Windows shows no
  animations.

### Fixed

- With several accounts, a session at its limit goes on when its own account is free again, not when the last one is.

### Performance

- Keeping your chats in the archive no longer makes the PC busy every ten minutes: the round rests three times as long
  as it works, looks for a running game once a second instead of once per file, and stops in the middle of packing
  when a game starts.

## [7.2.1] - 2026-12-28

### Added

- The chat in the overlay has a camera button. It takes a picture of the screen without the card, you draw on it (pen,
  arrow, box, text, or keep only a part), and Enter puts it into the chat.
- Text you typed but did not send stays when the window or the overlay restarts, for each session, for an answer in your
  own words and for a new session. Both show the same text, and the overlay keeps a session with unsent text on the card.

## [7.2.0] - 2026-12-27

### Added

- `wisply watch --slow` shows one motion picture by picture, and in the last picture its whole way.
- `wisply watch --region` shows one area of a frame large and sharp, for menus and small text (`hotbar`, `bottom-left`
  or a box in percent).
- `wisply watch <link> mine.mp4 --compare` puts the same moments of two videos under each other.
- `wisply watch` says where a video is watched most and moves most, and what the music and the cuts do.
- A small card on top of all windows shows your sessions on Windows: which ones work, ask you something or are done, and
  how much of your plans is used. A click opens the chat right there, with the answer to a question. Colours, size,
  sounds, keys (Ctrl+Alt+O hides and shows it) and what it lists are in its settings, also if it starts with Windows.
  "Show it" in the settings of the window or `wisply ui overlay` opens it.

### Changed

- `wisply watch` gives its pictures to the AI that asked instead of a summary by Gemini. With a question it gives what is
  said about it, and pictures of the whole video, some of them from those spots. Gemini opens a YouTube link only when
  the video cannot be loaded, and the answer says so.
- An overview costs about a quarter fewer tokens and is there about twice as fast: black, blurred and equal pictures are
  left out, and captions are not waited for longer than they need.
- What was loaded for a video is kept for 7 days, up to 5 GB.
- When Claude asks something, the card has a line "Write your own answer". A click turns it into a text field.

### Fixed

- Ticked choices are no longer lost when own words go along with them in a session without a direct line, or when an
  answer did not get through.

## [7.1.0] - 2026-12-26

### Added

- Things made with Forge move: hinges, drawers, fans, gears that turn into each other, cams and pistons with rods. The
  clips are in the GLB and FBX, and parts that run into each other while moving give a warning.
- Forge makes films: `camera 0 at ...`, `camera 1 at ...` and `--frames <folder>` write one picture per frame.
- Forge pictures look more real: grain that follows the wood and shows on cut ends, colors that run along a body, shadows
  with soft edges, and round edges where a plate is cut.
- Forge writes a page with a turnable model (`-o model.html`) that opens in any browser without internet.
- The Forge guide for an AI is short: one page for the start, and a chapter for people, animals, motion, rooms, photos and
  exports only when the task needs it (`wisply-forge grammar motion`).
- `wisply forge prove part.forge` checks before printing: walls too thin, overhangs, whether it stands, and whether it
  holds a load (`--load "shelf 50N"`), with a heat picture of the weak places. The results are estimates.
- Animals in Forge have their own body shapes, eyes, coats and scales: horse, other mammals, birds, a dragon and dinosaurs.
  Each one comes from one line, with a skeleton and clips to stand, walk and run.
- Forge builds whole houses, furnished rooms, streets and plants from one line each. The same house twenty times over is
  stored once, so a street stays a small file.
- Forge films have studio light, depth of field, motion blur, smoke, sparks and glow, and cuts between cameras.
- The window has a new design, and the old one is gone. It opens on a Start page that lists every page with one sentence
  on what it is for and what is going on there. Each area has its own colour, every page and to-do tab says what it is
  for, and the settings are in groups with an explanation each.
- The window controls Claude sessions on Windows. The page "Agents" lists them by project with their agents indented
  below, shows the talk like a chat, takes your messages and answers Claude's questions with one click, or with your
  own words in the same input. New session,
  new agent, interrupt, stop, hide, and the real terminal of each session are there too. A switch in the settings
  brings the old page back.
- Windows tells you when a Claude session is done or asks something, also with the Wisply window closed. The message
  names the session and the question, and a click opens that session. It stays quiet while you look at the session or
  play, and for agents inside a session. The setting "Message when a session is done or asks" switches it off.
- The page "News" shows what Anthropic, OpenAI and Google brought out: new models, features and prices on top, the rest
  folded away below. Wisply reads their own news pages, once an hour and only while the window is open. With a Gemini
  key the entries are sorted by importance and put into German; without one they stay in English. The setting
  "News about AI" switches it off.
- The input of a session knows every command. `/` lists those of Claude Code, your skills, the plugins and Wisply with
  what they do and what they expect, `@` finds files of the project, `!` runs a Wisply command. A command with a screen
  of its own, like `/config`, opens the terminal by itself and closes the screen on the way back.
- Talk instead of typing in a session. Click the microphone, or hold Space while the input is empty: the words appear
  while you speak, and every finished sentence is written once more by Whisper with commas and capitals, in German or
  English. Nothing is sent by itself, Enter does that. All of it runs on this PC, without cloud and tokens, and the sound
  is never saved. With a game in the background it still works, with one in front only the quick version is used.
- Pictures and files go to Claude by dragging, pasting or the + button. Pictures show up small in the talk.
- `/clear` in a session of any AI empties the talk at once and a fresh one goes on in the same place. You can write right
  away, the start hooks run behind it. Before it took up to 20 seconds.
- Model, effort and mode of a running session change with one click, for this session only. Claude Code's own `/model`
  changes the default for all new sessions.
- Small things in the talk: copy an answer or a code block, the arrow key brings back what you wrote, Esc interrupts,
  drafts stay when you look at another session, the header shows how full the context is.
- Ultracode has a switch beside the effort. It shows whether it is on, in the talk and in the list, and counts for this
  session only. `/effort ultracode on` typed into the input does the same.
- The talk shows pictures: screenshots and images Claude makes, reads, sends or names in its answer, and the ones you
  put in. A click makes one large, the arrow keys go to the next.
- "Changes" beside "Chat" shows the files that are not committed yet, line by line, in every project the session works
  in. The tasks Claude works through stand above the input: how many are done and which one is next.
- A session can branch off: the second one knows the same talk, the first one stays as it is. Sessions can be renamed,
  finished ones you have not looked at stand bold, selected text goes into your message as a quote, and the list shows
  how much of the 5 hour and the weekly limit is used. F1 lists the shortcuts.
- `wisply agents start|wait|screen|ask|yes|pick|hide|reopen|say`: a Claude session gives work to helper sessions with
  their own model and effort and gets their answers back.
- The bar at the side and the list of sessions can be dragged wider and narrower, the bar down to its icons. A double
  click puts the usual width back, the arrow keys move it too.
- Sessions of the window have a direct line to Claude, without a terminal in between. A click on interrupt, another
  model, effort or mode counts at once and leaves no command in the talk, the answer shows while Claude writes it, and
  questions, plans and permissions stand in the talk with room for your own words. A message Claude had not read when
  you interrupted goes back into the input, and one that still waits has a "Take back" button. While a command or a
  helper runs for long, a new message does not wait for its end: the command goes on in the background. The page says
  when Claude makes room in a long talk or tries again because the server does not answer. The terminal of a session is
  still one click away. `wisply config agents_direct off` brings the old way back; a session that is already open on the
  direct way changes with its next message.
- The list of sessions is there with the click: the last one shows at once and is brought up to date behind it.
- Sessions with other AIs than Claude. "New session" asks which one, and the talk, the list, stopping, questions,
  files and the switches for model, effort and mode are the same for all; what an AI cannot do is not shown. The page
  "AI programs" says which ones are installed and signed in, installs, updates and signs in with a click or names the
  site to get it from, and keeps a model, effort and mode for new sessions of each. Tried with Claude, Codex, Kiro,
  Gemini CLI and OpenCode. Cursor, Copilot, Qwen Code and Antigravity speak the same open protocol (ACP), but nobody
  has tried them here yet. Any other program that speaks ACP can be added by hand. In the shell: `wisply agents ai`,
  `wisply agents open --ai=codex --dir=<folder>`.
- "Used of your plan" below the list of sessions shows how much of each limit of Claude and Codex is gone and until when.
  It asks again by itself while the page is open, "Update" asks at once, and "Choose" says which AIs and limits you see.
- Agents Claude starts by itself stand folded below their session: how many there are and how many still work. A click
  shows what each one does.
- Below each answer stands how long Claude worked and when it was finished, also in sessions without a terminal.
- The Start page says where the things of the old window are now, and the search finds pages by what they are for.
- Two switches in the settings: thoughts and commands stand open in every chat from the start, or folded as one line.

### Changed

- The list of sessions shows what works, waits for you or finished in the last 24 hours, agents for one hour. The rest is
  behind "Show older".
- An agent ends a day after its answer, and a finished session after `agents_end_days` like a waiting one. Each kept a
  process and its memory until now. The talk stays, `claude attach <id>` brings it back.
- The main colour counts for buttons, links and switches. The icons of "Work" at the side keep their blue.

### Fixed

- The magnifier in the search box of the window no longer covers the first letter.
- A typing mistake in `config.json` no longer wipes your settings. Wisply fell back to the defaults without a word and
  the next `wisply config <key> <value>` saved them over your file. Now the file stays as it is, the message names the
  line, and `wisply doctor` checks the settings of voice, call, statusline and game mode too. A file saved by Notepad
  with a byte order mark is read.
- `wisply config` saves only what you changed. It wrote all defaults into the file, so a better default of a later
  version never reached you. An old full copy is slimmed on the next change.
- `edit()` in code mode keeps the letters a file is saved in. Umlauts in an old Windows text file turned into `�`, and
  a UTF-16 file was saved as UTF-8.
- A background session is resumed after every usage limit, not only after its first one.
- `wisply listen` says why Groq, OpenAI or Gemini did not work when the local fallback fails too.
- A program paused by the game mode is tried again when it could not be continued. It stayed frozen before.
- The voice chat asks for Gemini 3.5 models. The 2.5 ones answer 404 for new users.
- A vault with the saved logins that cannot be read is never written over. One failed read used to replace every saved
  login with the one just typed. The file is now also swapped in whole, so a crash while saving leaves the old one.
- The vault keeps several accounts for one site. The second one used to replace the first, an import kept one per site
  too. The account used last signs in, `wisply login [url] --as <user>` picks another one and
  `wisply login forget <site> [user]` removes one of them.
- `wisply login <url>` no longer reports a missing form after opening the page had already signed in.
- In the window the search icon no longer lies over the first letter, the first column of the board and of the
  intelligence chart has its full height, the text field of a new to-do entry looks like the others, the closed drawer
  no longer throws a shadow on the right edge, and one note is called "1 note".
- Several lines or a long text sent from the window reach Claude as your own words. Claude Code marked them as pasted
  from somewhere else, and the talk did not show them.
- `wisply config` showed `agents_rotate_tokens` as `[secret]`. A plain number of tokens (`max_tokens: 4096`) is not hidden
  any more, `token = ...` still is.
- The light look and the glass look are readable everywhere: menus, cards, the graph and the small texts had too little
  contrast, and menus no longer run out of the window at the side.
- The search of the window finds words that stand in many notes, like the name of a project.
- A chat you left while reading further up opens at the same place again. One you left at the end follows new answers.
- The + in the button for files sits in the middle, and arrows, ticks, stars and crosses are drawn instead of typed signs.
- Pages line up: titles, icons, side menus and tables no longer jump or get cut off in a narrow window.
- When a cloud model refuses the memory, the page "Live" shows its message once and in words, not the raw answer.
- Sliders, rows and cards show where the keyboard is.

## [7.0.1] - 2026-12-25

### Added

- `wisply usage` (also `limits` and `quota`) shows how full the plan is, per window and with the time until it starts
  again, as Claude Code last told the status line. Agents guessed these words and got "unknown command".
- `wisply lean apply skills` also shortens a long list of idle plugin skills. Claude Code sizes that list for a window of a
  million tokens, up to 29,000 characters in every chat; with the smaller `skillListingBudgetFraction` it was 9,000, and
  the skills used most kept their description. All names stay, so every skill can still be called.
- `wisply lean apply cache` lets the prompt cache of your chats live five minutes instead of an hour when your own pauses
  make that cheaper; before, `wisply lean` only named the number.
- A chat with a five-minute cache comes back from a long command after four minutes, as helpers do, so its context is not
  paid again. The command runs on in the background.
- `wisply log` names the step that took longest in a browser command of 3 seconds or more, for example `(load 2100ms)`.

### Changed

- `wisply slop <folder>` and `wisply secure <folder>` work while a game runs. They go behind the game, for the processor
  and the disk. `wisply slop <domain>` works as well; `--attack`, `--perf`, `--history`, `secure fix` and the check of a
  program still wait until the game is closed.
- Two hints come less often and in fewer words: "Edit instead of Write" once per chat and only for a file worth it, the one
  about a long `/goal` every 200 requests instead of every 100.
- The lock on file edits for a new build task is out of the way sooner. It opens with your first answer, never holds up a
  helper, and leaves alone new folders and prompts that begin with "send", "show" or "find". In six days it had refused
  ten commands, most of them downloads and scripts of its own. Its text is a third shorter.
- `wisply read` shows JSON, XML, scripts, YAML and tables from a server. It used to stop with "not a text page". `-f`
  picks lines there, also in JSON that came as one long line.
- The skill `anti-ai-slop` is less than half as long, its tables stand in `references/tells.md`. Claude Code loads every
  skill a chat has used again after each summary: about 1,400 tokens less in every request from then on.
- A list in the window that did not change is no longer sent again every few seconds, only a short stamp. "Who saved what" counts
  the chats and the shortened commands side by side.
- The status line fits the window. Claude Code cut a long one off at the right, so the plan limits, the helpers and what
  was saved were often missing. Now the line says things shorter and leaves out the least important ones, and the time
  left stays whole. `wisply statusline preview 80` shows it for 80 columns.

### Fixed

- `wisply code <name>` finds a name that was written a moment ago. For three seconds after a question it said "nothing named".
- A film in full screen no longer slows down what you ask for: the first question about a big project, `wisply slop`,
  `wisply secure` and the token page worked as if a game ran. `wisply secure fix` no longer waits for the film to end.
- `wisply frames` without a ref takes the video of the page, the playing or the largest one, and with a link or a file it
  works like `watch`. It used to stop with "needs the ref of a video".
- `wisply wait 300ms`, `2s` and `1 min` wait that long. They were looked for as text on the page until the time was up.
- Claude Code no longer drops a command with "the hook's new input was read after its timeout" when the PC is busy. The
  Wisply hooks still answer within three seconds, but a slow start of the program now has 15 seconds instead of five.
- `wisply js` gives back what a function in the code returns. As soon as the word `return` stood anywhere, also inside
  `(() => { return 5; })()` or a `map`, the answer was `undefined`, and a promise from an async function came back as
  `{}`. Now the engine itself says whether a `return` stands alone.
- `wisply wait 2` and `--timeout 30` mean seconds. A bare number below 100 was read as milliseconds, so the step after it
  came too early. `jobs`, `skills`, `logs`, `history` and `cost` run the command that is meant.
- `viewport` without a size says the current one instead of failing.
- In Firefox `js` gives back what a function returns on a page with a strict policy too.
- After a summary the handoff names what changed since the last one. It still listed the files and pull requests of the
  days before, and an old `/goal` stayed there when a new one was set. A pull request counts as soon as `gh` opened it.
- Notes of a chat outside a project go to the project its commands work in, not to a folder with pictures it looked at.
- `credits`, `lean`, `tokens` and "Who saved what" take the date and size of the chats from the folder listing instead of
  opening each of the thousands of files. `lean` no longer copies its whole cache in memory, and `tokens` writes its own only after a change.
- `wisply help` names `read <url>` and `code`. Both were missing there, `wisply read --help` only told of app windows, and
  `wisply code --help` listed the ten commands of the group with that name.
- `wisply help tokens`, `help frames`, `help do` and 16 more answer in a line or two. They had no row in the help and
  printed all of it, 16,900 characters.
- `wisply codemode steps.js` and `wisply js steps.js` run the file. Without `--file` the name was taken as code.
- What the window asks for itself no longer counts as tokens a model read.
- In a low window the side bar shows as many running sessions as fit; two of them had pushed "Settings" out of sight.
- `wisply js` that waits for a promise which never ends says so. It used to say that the browser did not answer, so agents
  ran the same script again, 25 seconds each time. When the page itself is stuck, it says that instead.
- `wisply open <url> --new` closes its tab again when the page does not load, and names the tab that the next command works
  on. The dead tab used to stay open, also after `wisply done`.
- `wisply pc status` and `wisply todo help` answer, and `wisply game` names `wisply pc game`.
- The plan figure in `wisply usage` and `wisply credits` no longer jumps back to an older one while a second chat rests in
  another window. The status line also left a small `.tmp` file in `~/.wisply` whenever Claude Code stopped it halfway;
  Wisply now removes such files.
- `wisply watch` of a short video names times for a closer look that the video has.
- `wisply watch` no longer holds everything back for minutes when only the sound or only the frames of a video are slow.
  After about 45 seconds it shows what is there. The rest loads on, and the same command has it a little later.
- The page "Tokens" in the window no longer holds up `recall`, `remember` and the other pages. Counting the chats of a week
  took almost two minutes on a PC with many of them, and everything of the memory waited behind it. It now runs beside
  them, in four threads, and of a chat that grew it reads only the new lines.
- `wisply code` in a project whose map is still being built no longer holds up questions about other projects. Six in a
  row waited up to two and a half minutes. After the last file it also does not wait half a minute for git to look for new
  ones.
- The page for blind comparisons loads the two versions it shows, not those of all open comparisons (20 MB here).
- On the page "Agents" the tiles of finished chats were a green block with text nobody could read. The titles on "Projects"
  stand below each other, and a long list there shows the first 40. "Live" names the chats with new notes and only counts
  the others.
- The bars on "Speed and errors" show what the table is sorted by. They always showed the time, also under "Most used" and
  "Most tokens". On "Settings" the short names stand below their setting again.
- The side bar of the window shows all 13 pages at once in a window of normal size. Five were below its edge, "Settings" too.
  On "To-dos" a long status stays in its column and the times stay in one line.
- Python scripts that Claude Code runs on Windows no longer stop at the first emoji or arrow they print: `wisply setup`
  sets `PYTHONIOENCODING=utf-8` for Claude Code. A value of your own stays, and `wisply uninstall` takes it out again.
- The archive saves its progress about once a minute. On a busy PC the first round takes hours, and a restart in
  between threw away everything since the last 32 MB.
- `wisply doctor` no longer says "not logged in" about `gh` when GitHub only answers slowly or the PC is offline.
- Leaving the page "Agents" while a tile was still opening no longer puts an error into the console of the window.

## [7.0.0] - 2026-12-24

Compared with 6.1.0 on 27 tasks, each solved twice: 35 % fewer tokens (between 27 and 42 %), 20 % lower cost (between 14
and 26 %), 54 of 54 answers right (6.1.0: 52, too few to prove a difference). On the 17 of them never used while building
it: 29 % and 15 %. That holds after `wisply setup` or `wisply lean` has left out the tools and skills of Claude Code
nobody used for 14 days; with all of them left in, 7.0 needs as many tokens as 6.1. Time was not compared. Details:
`docs/numbers.md`.

### Added

- `wisply lean` also finds the kinds of helpers (subagents) Claude Code describes in every request though you never
  start them, like `web-fetch` or `statusline-setup`. Setup leaves them out after 14 days without a use, which saves up
  to 800 tokens per request. Your own helpers stay, `wisply lean undo helpers` brings the others back.
- `wisply lean` switches off Claude Code's own memory while no project has a note in it and Wisply's memory is on: about
  890 tokens less per request. `wisply lean undo memory` brings it back.
- The graph has designs, switched right in it: Black hole, Galaxy, Plain, Blue hole, Ember and Aurora. "Customize" makes
  your own with colors, background, dot size, glow, motion and dust. `wisply graph new <name> ...` does the same, so any
  AI can make one for you; it shows at once. Your designs stay in `~/.wisply/graph.json` on your PC.
- The Intelligence page shows whether your AI works better with Wisply: a score per week from the errors, the repeated
  errors, the tokens per step and the looks into the memory in your own chats. 100 is your first measured week, higher is
  better, and it may fall. Weeks stay counted after their chats are deleted. Codex, Gemini and Qwen get their own score.
- "Start comparison" on the same page gives Claude Haiku eight small tasks, each once with and once without Wisply, and
  shows what was solved, the tokens and the time. It runs only when you press it and not on a nearly full plan.
- Wisply is a normal Windows app: `Wisply-Setup.exe` sets it up with a double-click, and the Start menu has an entry, also
  after an update of an older install. `wisply ui` works as before.
- Outputs that are still longer than 8,000 characters after shortening are capped to about 4,000: the top, the end, every
  line with an error and the parts that fit the words of the call. If the whole text is asked for again too often, the cap
  doubles by itself. `wisply board headroom --text` shows how it is doing. The same goes for the outputs over 30,000
  characters that Claude Code itself only saves to a file.
- `wisply more --search "words"` searches all kept outputs of the project (`--session`, `--all`), also long pages that
  `wisply read` cut. After a compaction the chat gets a list of its newest kept outputs.
- A try-out, off by default: a big file of handwritten code opened as a whole shows the parts that fit the task, word for
  word, and names what each gap leaves out. A file `~/.wisply/headroom/fit-on` turns it on.
- `wisply watch <link> <link> <file> "question"` watches several videos side by side, up to eight at a time. Each has its
  own answer or its own error.

### Changed

- `wisply proof review` and `wisply secure fix` start their helper with only the tools it may use. A small test task took
  16k to 24k tokens instead of 54k and about 5 s instead of 8 s, with the same answer.
- Every helper Wisply starts (`scout`, `job`, reviews, fixes) skips the requests Claude Code makes beside the work: its
  answer is there 0.3 to 0.6 s earlier, and one with tools loads 5 % fewer tokens.
- `wisply archive`: every chat (code and pictures included), every code mode run and every saved output is kept in one
  packed file that nothing deletes from. `archive find "<words>"` searches it, `archive get <n>` gives a file back
  whole, `archive move <folder>` puts it on another disk. A `recall` without a fitting note shows what the archive
  has. Passwords and keys are cut out. Existing chats are taken in once; `wisply config archive off` stops it. Measured
  on 854 chat files: 859 MB become 156 MB, and all come back byte for byte, apart from the secrets cut out.
- `wisply forge <args>` hands everything 1:1 to `wisply-forge` (the 3D engine: `.forge` code to GLB, FBX, OBJ, STL and
  3MF plus a preview PNG); the exe is found next to `wisply`, then in `~/.wisply/bin` (`wisply setup` copies it). The
  MCP has a `forge` tool (`code` or `path`, `out`, `png`) that returns the result line and the PNG path. Skill `forge`.
- Forge keeps what it has computed. Built again after a small change, only the changed parts are computed; the file is
  byte for byte the same as without the store. The store lies in `~/.wisply/forge/cache` and stays under 256 MB
  (`FORGE_CACHE_MB` sets another limit).
- Every model you build stays findable: `wisply forge find "chair"` lists it with size and picture, and one line
  `use NAME at x y z` places it in a new scene. Finished models are never deleted.
- Forge takes at most half the cores and runs at low priority, at the lowest while a game fills the screen.
- Forge reads finished models: `mesh "crate.glb" fit=0.5` places a GLB, OBJ, STL or 3MF file in a scene, with its own
  colors and textures. Damaged files give a message instead of a crash.
- The old intelligence score, which only counted what Wisply has stored, is now called "Collected knowledge" and stands
  below the new one.
- `wisply code "what it does"` compares meanings and reads more: a table of word meanings (64 numbers per word, part of
  the program, nothing is sent anywhere), what the commits say about the code they changed, constants, settings files,
  scripts and workflows. Questions in German work too. `--max <n>` names more files. Every map reads its files once more
  after the update.
- `wisply scout` finds places it missed before. Its helper first says the question in other words, as the comment and the
  names a programmer could have given the function, and names words that must stand in its code; Wisply searches the code
  map and the files with all of them. The helper also sees the short functions a place calls and the other functions of
  the ten closest files. On 98 questions a right place is in the answer 94 times. On the 30 hard ones about Wisply
  itself the exact function is named 29 times, 6.1.0 named it 21 times. A question takes 6.6 s (median) and $0.013; the
  one helper of 6.1.0 took 5.2 s and $0.004.
- Two helpers (Haiku) now answer a `wisply scout` question at the same time. A third one checks the first answer against
  the code of its places as soon as it is there, and when it fits, nobody waits for more. Sonnet decides only when that
  settles nothing; it reads both answers, the code of their places and only the names of the rest.
- While you work on code, Wisply keeps up to three helpers ready, so that `wisply scout` does not wait for Claude Code to
  start: from the first question about code until ten minutes after the last one, and only while the PC has 2 GB of
  memory to spare. A helper that waits costs nothing. `wisply config scout_ready off` turns it off.
- `wisply scout` and the code map read the file list, the ignored files and the last commit from the git folder
  themselves. Starting git for each took up to a second on a busy PC.
- Without a helper, as at a usage limit, `wisply scout` lists the closest names of the code map and says why there is no
  answer. Before, it only failed.
- The helpers of `wisply scout`, `wisply job` and the reviews keep what they read for five minutes instead of an hour,
  which made the same call 37 % cheaper.
- `wisply scout` waits for a code map that is slow on a busy PC. Before, an answer that was on its way got lost.
- `wisply watch <link> "question"` answers from the captions first and looks at the video only when they are not enough.
  Only the answer comes back, no longer the skim and the screen text behind it (`--full` still gives them).
- Questions about several videos no longer wait for each other: only loading the same video is done one after the other,
  and Gemini is asked up to 8 times a minute instead of once every 7 seconds. When its model is used up or busy, the
  next free one goes on.
- With `config audio local`, a question about a YouTube link may be answered by Gemini, which gets the link and nothing
  else. Own files, other links and `--local` stay as they were.
- ffmpeg and yt-dlp work below the programs in front and only a few at a time, so that a game or a page stays smooth.
  An ffmpeg that gets no computing time for 10 s while a game runs is ended, and the small preview images of the site
  stand in for its frames.
- Sheets of phone clips are small enough to read: 24 pictures took about 55,000 tokens, now about 1,300. A clip up to a
  minute shows 6 pictures instead of 12, screen text that adds no new word is left out, a skim ends with a sentence.
- When YouTube wants a login from the network, `wisply watch` remembers it for 10 minutes: Gemini, which
  opens the link by itself, answers at once, also without a question and with `config audio local` (not with `--local`).
  An overview does the same when the video cannot be loaded for another reason. Frames cannot be had then, and it says
  why. An empty page is no longer kept as the data of the video.
- The words of a video and the answers about it are kept for 7 days, videos and pictures for 24 h as before.
- `wisply heard`: names that speech input writes differently each time are recognised by their sound. "Kaskader" for a
  project "Cascada" is told to the AI once, a doubtful one as a question. `wisply heard <word> <project>` teaches one,
  `wisply heard rm <word>` forgets it.
- `wisply wiki sort`, also after each learned session: a draft that names a file, command or number is filed, one that
  repeats a page is joined with it, only the doubtful ones wait, with the reason. A rule the AI drafted is filed as
  knowledge, only you make rules. `wisply wiki drop empty` clears those that name nothing.
- A background session of Claude Code nobody answered for seven days ends by itself: one at a time, never during a game,
  never a pinned one. Its talk stays (`claude attach <id>`), `wisply config agents_end_days 0` turns it off.
- `wisply setup` does more by itself: it leaves out skills, connectors and tools nobody used for 14 days, loads the model
  for the search by meaning in the background (never during a game, `--no-search` leaves it out) and prints a link that
  pairs a phone when Tailscale is there (`--no-phone` leaves it out).
- `wisply setup --off` names other tools that do the same as Wisply, `--off <names>` switches them off in Claude Code.
- `wisply mobile pair --web` shows the QR code of the web page, for a phone without the app.
- `wisply credits`: what is left of a prepaid API credit (Claude, OpenAI, Gemini, Groq, OpenRouter) and how much of the
  weekly plan limit is used. With a key and a monthly budget of yours (`credits key openai --clipboard`, `credits budget
  openai 20`, `credits on openai`) the runs that Wisply starts use that credit first and your plan after it. Without a
  budget no key is ever used, sessions you start by hand are never touched.
- `wisply docs <library> "question"`: what the documentation of a library says, in the version your project uses. It reads
  the files npm, cargo, pip, Maven, Gradle or Go already keep on your PC, else the package from its registry, and asks
  the library's own site (`llms.txt`) when those do not answer. No key and no AI model.
- `wisply refactor rename <name> <new>`: a function, type, field or variable gets its new name in every place that means
  it. Places the syntax cannot decide, comments and texts are listed and stay. `refactor replace`, `insert` and `delete`
  change a whole function by its name, a file that would no longer be valid is not written, `refactor undo` takes the
  last change back. No language server and no AI model.
- `wisply db`: the databases a project knows, from its files and settings (`.env`, `config.yml`, Compose, JDBC addresses).
  `db 1` shows the tables with columns and row counts, `db 1 players` one table with three rows, `db 1 "select ..."`
  asks a question. SQLite, Postgres, MySQL and MariaDB, without another program. It only reads: every question runs in
  a read-only transaction and ends after 15 seconds. Passwords from the settings are never printed, columns like
  `password` or `token` stay hidden until `--show`. In a Redis `db 1` shows the kinds of keys, `db 1 "player:*"` the
  keys behind a pattern, `db 1 player:7` what is in one, and `db 1 hget player:7 name` sends a command that only reads.
- `wisply test`: click through a page of your project once, and Wisply checks it after every change. `test start login
  http://localhost:3000`, the clicks, `test stop`: it plays the steps twice and keeps the texts that were there both
  times. When Claude is done and files of the project changed, it runs them again in the background, and what broke goes
  back to Claude with the step and what the page shows instead. A new session is told which tests the project has. The
  pages always come anew from your server, never from the browser's cache (`wisply open <url> --uncached`). Only
  pages on your computer or network unless you add `--live`, passwords come from an environment variable and are never
  kept, `wisply config web_tests off` turns it off.
- Skills `research`, `memory` and `codemode`: web questions through `wisply research` and `wisply read`, one place for
  what is worth keeping, and several steps as one script with the rules that keep it from timing out.
- The status line shows what is left of a credit in use (`credit Claude $187`), `wisply statusline set credits off` hides
  it.
- The phone page does what needed the app so far, in the browser of any phone: `wisply mobile pair` prints the link.
  - Permissions and questions of Claude Code show up on the phone with the exact command or change. Allow, always allow,
    deny with a word on what to do instead, or pick an answer. The dialog on the PC stays usable and whoever answers
    first wins (`wisply config phone_permit off` turns it off).
  - The screen of the PC with tap, drag, scroll and zoom, a touchpad, a keyboard, and lock, volume and media buttons.
  - Files both ways, up to 1 GB, going on after a gap in the connection: your own folders and projects, without hidden
    and secret files.
  - Speak instead of typing: the PC writes it down, you send it. Answers can be read aloud.
  - A new task in one of your projects.
- `wisply research` is rebuilt: 1 to 5 sources that really fit, each with the sentences that answer, in about 1,500
  characters (`--quick` 900, `--deep` 5,000). A clear question gets one source instead of five, menus, cookie lines and
  copies of the same text are left out, and when nothing fits well it says so. Other sessions no longer wait while one
  researches.
- `wisply research` with an error message asks Stack Overflow (the answers, not the page) and GitHub issues for exactly
  that message. With a language in the question it asks crates.io, npm or PyPI too and names the matching `wisply docs`
  call. Paths, addresses, e-mails and secrets in a pasted error are not sent.
- `wisply research` with an error message shows the fix: the command or the code to change, not a page that repeats the
  error. On the saved pages of 27 errors the answer is in the report 20 times instead of 16, in the first source 14
  times instead of 8.
- `wisply research --since 2026` (or `2026-06`, `30d`) takes only sources from then on. Almost the same question within
  7 days gets the saved report, `--fresh` searches again. Google is asked only when the free sources have too little, in
  a background tab of your browser.
- `wisply research` knows the newest version of languages and tools and how long they are supported (endoflife.date),
  opens the official page of a Rust error code, and puts packages, repositories and answers many people use first. A
  page that never names the thing or the year you asked about no longer counts as fitting.
- The Wisply browser needs less memory: a tab that was only read and that nobody used for three minutes gives its page
  back and loads it again on the next command, and the graphics process no longer keeps a copy of every hidden page.
  Tabs with something typed, clicked, signed in or shown on screen keep their page. Ten real pages: 1,235 MB fresh,
  316 MB after 200 seconds; a page is back in 0.5 to 1.7 seconds.
- A new chat starts with the fixed rules only. Open to-dos and earlier sessions come with the first message, those that
  fit it, or all of them for "continue", "weiter" or "what is open". After `/clear` one line names the last goal and
  `wisply memory before` shows the rest.
- `wisply setup --undo` takes back everything of the last setup, also the model and the access for phones. What you wrote
  into a changed file since then stays; if both changes cannot be told apart, your version is kept as a copy.

### Removed

- Wisply Auto, the entry in `/model` that sent every request of Claude Code through a local address and picked the model.
  Claude Code switches Remote Control off as soon as such an address is set.
  The first start after the update takes the address, the entry and `wisply-auto` as default model out of the Claude
  settings and puts back an address of your own if there was one. Chats that are open during the update keep working:
  for 14 days the old address passes their requests on unchanged. `/wisply:rc` and `wisply config auto*` are gone with it.

### Fixed

- Forge cuts and joins bodies exactly. A hole in a plate now has its real edge and size, thin walls stay, and a plate with
  many holes needs far fewer triangles. Bodies that cannot be cut exactly still go through the grid as before.
- While a game runs, the first code search in a small project no longer waits up to 30 seconds. Projects with more than
  200 files to read still make room for the game.
- When the graphics card drops the 3D graph, the flat one takes over by itself. Before, the graph was gone until you
  opened it again, and the flat one reloaded the whole window.
- Status lines that never got to run no longer pile up on Windows. Claude Code ends a status line as soon as the next one
  is due; in the middle of its start that left a sleeping `wisply.exe` behind, which also held the files of old versions.
  The daemon ends such leftovers of Wisply every ten minutes.
- Wisply starts the real git program and not the wrapper of Git for Windows, which saves about 0.1 s per call. A git that
  hangs no longer keeps `wisply scout` waiting for ever.
- Learned fixes keep only the way that worked, never the name of a button, an address, a typed text or `--yes`: "click
  Add record" came back at every failed click on that site. The ones already learned are sorted once, with a backup.
- A spoken "yes" of one second is written down. On this PC, without an online service, recordings under two seconds ended
  in an error.
- Speech-to-text on this PC no longer waits behind builds and other work: a short sentence took 7 instead of 9 seconds
  on a busy computer. While a game runs it stays in the background as before.
- A film in full screen no longer counts as a game for speech-to-text and the other models on this PC, so you can speak
  from the phone while it runs. Windows and notices still stay away from the film.
- `wisply open shop.localhost/orders` works without `http://` in front. It tried https, which hardly any page on your own
  computer speaks.
- `wisply open` and `wisply net` count only the JSON calls of the page that is open. They added those of the pages the tab
  showed before, whose answers the browser had already let go.
- The game mode sets a priority again when another program takes it back, up to three times. Before, a game that reset its
  own priority at the start stayed at normal.
- `wisply open` right after a closed load alert waits for the new page. In Firefox the late end of the old page could be
  taken for it, and the answer was `cannot script this page (about:blank)`.
- `wisply watch <YouTube link> --from ... --to ...` and `--at` get their frames in seconds. YouTube slows down a request
  without an end so far that no picture came in 25 s; Wisply waited 90 s for all of them and up to 90 s more for each
  one, so a 10 s part could take 10 minutes. ffmpeg now asks for 256 KB at a time: 8 frames of a 10 s part in 6 to 7 s.
  The sound of a part takes 6.5 s instead of 11 s. An older ffmpeg cannot do that; then a video of up to 15
  minutes is loaded as a whole first.
- `wisply watch <link> --from ... --to ...` gives the times of the whole video, not some counted from the start of the
  part, and no longer a literal `m:ss` in their place. The same for a question to `wisply listen` about a part.
- A person is only named to the AI where the sentence speaks to or about someone ("write Stella", "call with Tom").
  Before, four of five guesses were ordinary words.
- Pictures and keys as base64 text no longer end up in the hand-over after `/clear` or a compaction.
- `wisply stop` and an update end the ffmpeg and yt-dlp of a `wisply watch` that still runs. They worked on for nobody,
  up to four at a time with 350 MB each. A screen recording is still finished.
- A command whose daemon ends in the middle is no longer sent a second time. `wisply stop` during a `wisply watch` started
  the daemon and the download again, and a click or a message could have happened twice. Now it ends with an error.
- Vivaldi: `type`, `fill`, `search` and `press` reach the page while the browser's address bar has the focus, as in a
  fresh tab. The text, a password too, landed in the address bar, and Enter searched the web for it.
- `wisply config` showed `agents_rotate_tokens` as `[secret]`. A plain number of tokens (`max_tokens: 4096`) is not hidden
  any more, `token = ...` still is.
- Game mode froze builds, renders and downloads for as long as you played: whatever filled a disk or the memory was
  paused and only woken after the game, sometimes more than an hour later. A pause now lasts a minute at most, then the
  program runs for at least 30 s before the next one. A paused program whose window you open goes on at once. `git` is
  not paused by a full disk any more, because it holds the lock of the repository while it waits.
- Speaking into the search bar follows `wisply config audio local`: before, the recording went to the online service
  first.

## [6.1.0] - 2026-12-23

### Changed

- `wisply code "what it does"` and the hints for `wisply scout` find more: a name is also found by the comment above it,
  and a file whose path, first comment and names fit the question lifts what is in it. On 33 different questions from
  real chats the answer holds the right file for 83 % instead of 71 % and the right place in it for 68 % instead of
  64 %; of 12 questions in other words than the code it answers 8 instead of 4. Still 13 ms. The answer has one line
  per file, `path:12 load, 40 Store.save`. Every map reads its files once more after the update.
- Reading old Claude Code chats (`wisply lean`, `wisply doctor`, the memory and the coach) skips the rows nobody asks
  for: copies of requests and files by their first bytes, long tool output by its ends. In a sample of 249 chats
  (2.2 GB) that is 82 % of the bytes.

### Fixed

- Firefox: `viewport reset` answers once the page has its old size back. Before, the next command could still see the small one.
- `wisply lean` counted most skills and slash commands twice, because the copies of requests repeat them.
- `wisply scout` gives its helper the closest names of the code map again. Since 5.8.0 only the fallback way got them, so a
  question in other words than the code could miss the place.

## [6.0.0] - 2026-12-23

### Added

- `wisply lean spent [days]` shows where the tokens of Claude Code went: chats, scripts and helpers, cache, thinking and
  answers, model and effort, and what adds up (large contexts, summaries, waits that lost the cache, skill texts sent
  again, long outputs). Helpers were not counted anywhere before.
- A helper (subagent) that would wait more than four minutes for a command comes back before its five-minute cache is
  gone; the command runs on in the background. `wisply config helper_wait off` turns it off.
- The summary Claude Code writes of a long chat is asked to be about half as long, with requests, rules, numbers and paths
  kept word for word (43 % shorter in a test, nothing asked about was lost). `wisply config short_summary off` turns it off.
- "How long still?" while Claude works is answered at once from the turn clock: time left, step, last tool, helpers. No
  model request, and the running work is not touched. The same question sent again within 90 seconds goes to Claude.
  Works in Claude Code's terminal in German and English; `wisply config quickstatus off` turns it off.
- `wisply config browser_tabs <n>` limits how many tabs Wisply's own hidden browser keeps open (0 = no limit, the
  default). Over it the longest unused tabs of any session close; a tab in use, one with an open dialog and one you
  took over stay. A command for a closed tab names the limit and the address to open again.
- Firefox and its relatives (LibreWolf, Zen, Floorp, Waterfox): `wisply net` with the answers of the calls, `console`,
  `dialog accept`/`dismiss` for alert, confirm and prompt, `proof` films and `js` on pages with a strict content policy.
  All of that needed a Chromium browser before.
- Firefox and its relatives: `viewport`, `pdf` and `drag`. The size comes from a window of its own for that tab, the PDF
  is a picture of the page per A4 sheet with its text and links over it, so it can be searched and copied.
- Wisply's own browser on macOS and Linux: embedded frames, `pdf`, `cookies`, taking logins over, `drag`, and `js` on
  pages with a strict content policy. All of that needed another browser before.
- `wisply drag` moves cards that use the browser's own drag and drop (boards, sortable lists, upload areas), also to a
  target outside the window.
- Safari on a Mac: `wisply browser use safari` steers the Safari you already use, with its logins and without an add-on.
  Safari and macOS ask for permission once. What Apple does not allow from outside (`pdf`, frames of another site,
  hidden cookies) is listed in [docs/browsers.md](docs/browsers.md).
- `wisply setup firefox` installs the add-on signed by Mozilla when the release has one: it stays after a restart and
  updates by itself. `wisply doctor` says which of the two kinds is in use.

### Changed

- Clicks, keys and typing on a page where something always moves (a clock, a ticker, a playing video) answer after about
  0.1 s of calm instead of the full 1.5 s, and after 0.5 s instead of 3.5 s when nothing visible changed. What was moving
  long before the action no longer counts; whatever the action sets in motion is still waited for.
- `open` answers as soon as the page is calm and has nothing left to load, instead of after a fixed 0.3 s of calm, and
  about 2 s after it was asked at the latest.
- `wisply selftest` names the browser it ran in.
- What Wisply tells the AI at a session start, after /clear and after a compaction is a third to a half shorter. Every
  pinned rule is listed now; with many of them, history makes way instead of rules.
- `wisply watch` and `wisply listen` get to work sooner. Wisply's own yt-dlp is now the unpacked build, because the
  single-file program unpacks itself again at every start. The page of a video is read once or twice instead of up to
  four times, a page without captions is not asked for them again, and the text in the pictures is read while the sound
  is still being worked on. An older copy is exchanged by itself after the next link, never while a game runs.
- Wisply needs less CPU while nothing happens: it looks at the PC every 10 s instead of every 5 s unless it is making
  room for a game, and the listener for the phone app looks 3 times a second instead of 33 when nobody calls.
- When a video site stops working, Wisply looks for a newer yt-dlp by itself, at most once a day, and tries again.
- `wisply selftest` also checks `drag`, `console`, `cookies` and `pdf`, and keeps the whole answer of every failed check
  in `~/.wisply/out/selftest-fails.txt`.

### Fixed

- Wisply's own browser on a Mac: `wisply pdf` answers when the page is back from its print layout, so the next command
  does not meet a page laid out for paper.
- `wisply tokens claude` showed `[secret]` instead of the share of thinking.
- A web page could steer Wisply into another tab: a dialog or a download named "new tab t7 opened from t5" counted as
  the browser's own message. Only the browser's own words count now.
- Opera and Vivaldi: Wisply knows its own tabs there. It told them from yours only by their coloured tab group, and
  neither browser offers groups the way Chrome does, so every page Wisply opened counted as yours. It now keeps its own
  list wherever a browser has no such groups.
- Firefox: `wisply record` keeps the clicks and keys Wisply makes itself, and an open dialog of a page no longer stops
  every command that follows.
- Vivaldi is named Vivaldi, not Chrome, and `wisply setup opera` finds Opera's page of extensions.
- Vivaldi: opening a page in a new tab no longer hangs. Its debugger is silent until a tab has its first page, and Wisply
  waited for the debugger before it loaded one.
- Vivaldi: what the first page of a new tab loads shows up in `wisply net`. Its silent debugger had missed exactly that
  page, so a new tab there now gets a blank page first.
- `wisply keep` handed tabs over in every connected browser when you typed it in a plain terminal; now only the browser
  that has the tab lets go of it.
- yt-dlp and ffmpeg are installed also when GitHub refuses more questions from your network (60 an hour are free, and
  everyone behind one address shares them).
- What lies under a cookie note, a header that stays on top or a chat button is shown again, and a click scrolls it out
  from under it. `snap` had left such links and buttons out without a word, and a click on one failed.
- `wisply net` no longer lists what the browser's own extensions load inside a page (Vivaldi has one that does).
- Taking your logins over into Wisply's own browser no longer leaves an empty tab open there.
- A message typed while Claude works no longer sets the clock of the running task back to zero.
- What is said in a TikTok comes from the video itself. The sound track that TikTok lists beside it is only the song
  under the clip, and Wisply had taken that one for the voice.
- A saved script is offered only when the request says most of its name, and only one that was named on purpose or run
  again since. Before, any two words shared with the old request were enough: on 694 real requests that made 301
  offers, nearly all of them for something else. Now it is 5.

## [5.9.0] - 2026-12-22

### Added

- Setup is one line now, or nothing but the link to this page for your AI: `wisply setup` from a single downloaded
  program fetches the rest of the release and adds the Claude Code plugin by itself. The README has the line for each
  system, and every release is set up with exactly that line on a clean Windows, macOS and Linux computer.
- On a Linux computer without a screen (server, container) `open` and every other web command start a browser without a
  window by themselves, and it ends after 10 minutes without use. If none is installed, the answer comes at once and
  names the command that installs it: `wisply headless install`.
- Wisply's own browser on macOS and Linux takes pictures of a page (`shot`, one element, `--marks`) and of a video
  (`frames`), and it has the phone view (`viewport 390x844`). Before, all of these named another browser.

### Changed

- `wisply code` reads a project with several threads and in the background. The first map of this repo (965 files) takes
  1.2 s instead of 4.9 s, one of 2,600 files on a cold hard disk 13 s instead of 28 s. The question waits for it when it
  is done within 30 seconds. If not, it answers after 2 seconds from what is read so far and says how many files are
  missing and when they are in. Before, each question read on for only 2 seconds, or it waited up to 200 seconds.
- Notes no longer wait for code. `recall` and `remember` shared one thread with `wisply code`; while the map of a big
  project was read, a `recall` took 3.4 s, now 0.02 s.
- A look at a finished map is twice as fast (278 → 125 ms). Maps that nobody asked for leave the memory after 10 to 20
  minutes: with the map of a big project the daemon went from 118 back to 47 MB.
- The daemon no longer reads all notes and their vectors once a minute while nothing changes, about 25 MB each time with
  25,000 notes.
- `recall` reads the vectors again only when one of them changed. Before, every write was reason enough, and the first
  search after a break took 176 ms instead of 106.
- `wisply scout` waits at most 2 seconds for the files git does not know yet. On a cold hard disk that list alone took
  16 seconds.
- The plugin marketplace offers a version only after its release is out. For about an hour per release it named a tag
  that did not exist yet, and new installs of the plugin failed.
- `wisply update` also works where GitHub's API has had too many questions from the same address (office, VPN).
- `HOW-TO-SETUP.md` is now `DEVELOPING.md`. It is for people who change Wisply; an AI that got only the link read it as
  the setup guide and wanted to build everything from source.
- `wisply setup`, `status` and `doctor` ask you to load the extension only when nothing else works. Where Wisply's own
  browser is there, setup ends with "ready" and the steps for your own browser are marked as optional.

### Fixed

- The extension in an open browser could stay dead until the browser was restarted: when the disk is nearly full, the
  browser clears stored data, and the entry of the extension's worker went with it. Every web command then waited 6
  seconds and failed. Now the first one wakes the extension (about a second, your window stays as it is), and the new
  permission `unlimitedStorage` keeps the browser from clearing it at all.
- Reading text from pictures no longer crashes the background process on Windows. Windows unloaded its text recognition
  within a minute after the last reader finished, and the next `watch` or `read` jumped into the unloaded library.
- When an open browser does not answer, the error tells the cases apart: the extension is switched off, not loaded or
  does not answer. Before, each of them asked for `wisply setup`.
- Edge keeps processes ready while it is closed (startup boost). A web command took it for open, waited 6 seconds and
  failed; now it opens Edge.
- `wisply setup` did not end on a Linux computer without a screen: its self-test waited for a browser again in each of
  130 steps. The self-test now checks first whether a browser starts and ends after four minutes at the latest.
- `wisply stop` waited behind the command that was running, without end when that one hung. Now it stops the daemon
  after five seconds anyway.
- `wisply headless` says why the browser quit, mostly the name of a library the computer lacks. After a restart of the
  computer it no longer takes another program with the old number for its browser.
- On macOS and Linux every start of Wisply's own browser left a dead entry in the process list until the daemon ended.
- Wisply's own browser on Linux: a hidden page had no size, so nothing on it counted as in view and clicks hit nothing.
- Wisply's own browser on macOS and Linux: `upload` works, and `dialog accept` can say yes to a page that asks "Really
  delete?" (it does the click again; before, every such question was answered with cancel). Recorded routines hold the
  clicks and typing, not only the first page.
- Typing into an email or number field replaces what is there, also in Firefox. Before, it was added at the end.
- `js` with `await` and `const` gives back the value of the last line in Firefox and in Wisply's own browser on macOS and
  Linux, as in Chrome.

## [5.8.0] - 2026-12-22

Measured on 26 small tasks against Claude Code without Wisply (Haiku 5.5, 208 runs per side): 23% fewer tokens, 13%
cheaper, same time, every answer right. 5.7.0 in the same test: 13% fewer tokens, but 13% slower. More in the README
under "Whole tasks against plain Claude Code".

### Added
- A page says its words, not only its controls. `open` and `snap` of a short page and every action that lands on a new
  page print a `text:` line, and an action that only changes words names them as `new text:`. The customer number after
  a form or the error above it needs no second call.
- `click "Team"` picks the entry of a closed list. A click on the list itself names its entries instead of opening a box
  that nobody can read.
- Game mode has a brake: when a disk is full busy or more than 15 Mbit/s come in for 10 seconds, the build, script or
  download behind it is paused until you stop playing or step away for 5 minutes. A full hard drive made Minecraft hang
  for up to 0.7 s, and downloads pushed the Discord ping over 80 ms. AI agents, the game, protected programs and
  everything under the front window are never paused by it. Settings: `brake`, `brake_secs`, `net_busy_mbit`,
  `pausable`.
- `wisply lean` has the group `tools`. Claude Code sends the text of every built-in tool with every request; the ones
  for workflows, `/loop`, messages between sessions, worktrees and more take up to 2.3k tokens each, the PowerShell
  tool on Windows about 4.9k. Tools nobody called in 14 days are named with what stops working without them, and
  `wisply lean apply tools` turns them off. `wisply lean undo tools` takes out only what it added.
- Answers to you are shorter: the session start asks for the result first, then only what you must decide or check,
  without a recap of the steps. `wisply config short_answers off` drops the line.
- Helpers (subagents) start with the two rules that save requests: several steps in one call, and `wisply scout`
  before any grep or read. They make two of five requests here and never saw the text of the session start. In 32
  bench runs each they needed 8 % fewer requests and 7 % fewer tokens with every answer right. The bench helpers ran
  on Haiku, like the scout itself, so its searches made the runs 13 % dearer there; beside a bigger model they cost
  next to nothing. `wisply config codemode off` and `scout_hint off` switch a rule off for helpers too.
- Code maps clean up after themselves. A map whose project folder is gone, or that nobody asked for 30 days, is
  removed and built again when it is needed; a map in use gives back the disk space of its log. Never while you play.

### Changed
- The one-call rule names the two forms Claude Code does not run unseen: a `cd` into the folder it is in and a `for`
  loop over files. It refuses them or asks you. A big model (Opus 5.6) ran into that in 8 of 15 bench runs and had to
  call again, now in 3 of 15. The small model works as before.
- Your prompt starts sooner. Wisply looks for a fitting note at every prompt and asked its model for it each time. Now
  the words of the prompt decide whether the model is asked at all, and nobody waits for it longer than 0.8 s. With
  250 real prompts the wait went from 107 s to 12 s in sum, from 0.36 s to 0.02 s for the usual one and from 3.0 s to
  0.4 s for the slowest, with the same notes found.
- The status line says the same in two thirds of the width: `Opus high` instead of `Opus | effort:HIGH`, one fine bar,
  `5h 12% resets 3h10m` instead of `12% used (88% left) resets in 3h10m`.
- `wisply doctor` wraps its lines at the width of the terminal, with the text under the text.
- The session start of an installed plugin runs without Git Bash too, like the other hooks since 5.7.0. A small hook
  beside it puts the shell form back when the program is missing.
- `wisply scout` answers in about 5 seconds instead of 15. Wisply searches the project by itself and the helper only
  decides what answers the question; before, the helper ran every grep and read on its own. The callers under the
  answer come from the same search, so they no longer wait for a code map and appear for most answers.
  The start text asks for the question in English, like the names in the code: of the same 28 questions 25 to 27
  found their place in English and 23 to 26 in German.
- `wisply scout` also shows its helper the files that are named after a word of the question. Code often says it with
  other words ("cut" and "big" where the question says "truncate" and "large"), and then the words alone found the
  wrong place: six wordings of one such question were right in 5 of 24 runs before and in 18 of 18 with it.
- `wisply scout --dir <folder>` stays in that folder. Below a bigger project it searched the whole project before. Asked
  from outside of a project, it takes the one the question names and says which.
- `wisply recall` answers in one line when no note fits. It listed the six closest notes of other projects before. On
  the memory bench this hides none of 169 right answers and more than half of the wrong ones.
- The memory line in CLAUDE.md asks for `recall` when a task builds on earlier decisions, fixes or habits and no longer
  before every task. In the bench a third of the coding tasks spent an extra request on notes of other projects.
- The `wisply` MCP tool and code mode run several commands joined by `;` in one call and stop at the first error. Before,
  the rest of the line was typed into the field of the first command.
- An output over 30,000 characters, which Claude Code saves to a file and shows as a 2 KB preview, arrives as its
  important lines or as its first page with the line to go on from. JSON arrives folded: its shape, the first entries of
  each long list and how many there are.
- The edit lock of the prompt pyramid holds back real edits of project files and little else. On 20,644 commands of
  one real week it fired 4,301 times before and 3,099 times now: scratch folders named by a variable or reached with
  `cd` stay open, a copy counts by where it goes, and `wisply pyramid ok` may stand in the same command as the first
  edit. Edits through a small `edit()` helper in a script, which it missed before, count now.
- `wisply think` names a long file, a long or complex function or deep nesting once, and again only after it grew by
  half. Before, every edit of a long file repeated the hint with a few lines more. Scratch files get no hint.
- A learned skill is offered only when the request is about it: of the first twelve words at least two and one in
  five must fit. Two shared words anywhere used to be enough, which matched 203 of 598 real prompts, now five.
- `wisply doctor ai` takes its token numbers from `wisply lean`. It used to read the transcripts a second and a third
  time and counted differently: the longest skill list of 14 days instead of the usual one, unused servers at sixteen
  times their real size, and `MEMORY.md` files although auto memory was off. Each finding now names the command that
  fixes it and the one that takes it back.
- The handoff after a compact is about a third shorter. The summary right above it already has the decisions, errors
  and commands, so the handoff keeps the goal, your requests and answers, the last six changed files, pull requests
  and the to-dos in work. After `/clear`, where no summary exists, it stays complete.

### Fixed
- The tip "several steps go in one call" no longer shows to an AI that joined commands in the last minutes.
- `wisply note 42` shows note 42. It saved a new note that said "42".
- Code mode runs on a script engine without known memory bugs: `rquickjs` 0.15 with a newer QuickJS. The one before
  could read freed memory when a script did unusual things (RUSTSEC-2026-0709).
- When Wisply's own browser does not start, the error names another browser only when that one is connected, and
  otherwise the way that works (`wisply setup`, or `curl` for a plain page). An AI went through five commands before.
- A page read in the shell (`curl`, `cat page.html`) keeps its forms: action, method, field names, values and choices.
  Before, only the words were left, so an AI that had to send the form guessed `plan=Team` instead of `plan=team`. A
  small page stays whole, because cutting it saves less than the second look costs.
- The few lines like no other in a long log that repeats itself stay when it is cut: a build that says "chunk
  vendor-maps is 318 kB after minify, limit is 250 kB" once between 900 steps, without the word warning in it.
- An output over 30,000 characters from several steps (`cat build.js; node build.js`) also shows its end. The page
  stopped inside the first file, so the result of the last step was missing. 90 of 144 such outputs in 45 days were of
  this kind.
- A search with lines around each hit (`-A`, `-B`, `-C` of the Grep tool) keeps them. They were cut to save about a
  thousand tokens, and then the file was opened again after 48 to 88 % of these searches; uncut it is 17 to 25 %.
- A server set as `memory_api` that is switched off cost up to 1.5 s once a minute, at a prompt, a `recall` or a
  search. On this PC that is known after 0.15 s now, and no question waits for it twice. When it fails in the middle,
  Wisply's own model takes over at the next question instead of words only for half a minute.
- The first prompt after an update waited until the shipped routines were written (up to 2 s). They are written beside
  the start of the daemon now.
- The session start says "one Bash call" instead of "one shell call". On Windows Claude Code has two shell tools, and
  "shell" sent it to PowerShell first: two refused calls at the start of every build task in the bench.
- A list inside its own label is called `Tarif` and no longer `Tarif Basic Pro Team`.
- `snap -f` with nothing but filler words shows the page with a note instead of an error.
- `wisply pc` on Windows looks at each disk by itself. It took the average of all disks, so one full disk beside an
  idle one never counted as busy.
- `wisply lean` counts what helpers (subagents) call. A skill, server or tool that only they used was called idle: here
  all 23 skills of a plugin, although helpers had used four of them. Scripts (`claude -p`) no longer decide what the
  usual skill list looks like.

### Removed
- Two tips almost nobody followed: "use scout" after the third look-up in a row (shown 68 times in a week, followed
  once) and "hand this to `wisply job`" (42 times, never). The session start still names scout (`wisply config
  scout_hint off` hides that line) and the job skill still names `wisply job`. The setting `job_hint` is gone.

## [5.7.0] - 2026-12-22

### Added
- `wisply scout` answers with the code, not only with the place: the first place comes with its code when it has at
  most 40 lines, and with up to three callers outside tests. A question for a condition or a limit also gets the
  checks before those calls and the lines that set the limits. Places over the limit are named in one "+N more
  places" line, and a shortened path counts when exactly one project file ends with it.
- Browser errors name the next step, in the extension and in Wisply's own browser alike. A click on a covered control
  lists up to five controls of the layer on top with their refs, ways to close it first. An empty argument (mostly an
  unset variable) says so and lists the first controls in view. A `js` script that stops on a null names the
  selectors that match nothing right now.
- `wisply insight` also shows where Wisply did not cut: the commands whose long outputs stayed whole in the last
  7 days, biggest first, with the reason (a diff, a listing, a file read, a text of a normal size, no shorter form,
  out of time). The log keeps only the program and its subcommand (`git diff`, `python report.py`), never arguments
  or paths.

### Changed
- Wisply cuts only where the cut pays. A cut that hides something the AI needs costs more than it saves, because it
  asks again; counted with that second look, small cuts lost tokens. Command output now stays whole up to 10,000
  characters, minus colours, progress lines and repeats; texts, tables and search hits stay whole up to 20,000. Above
  that a text keeps its top and its end and names the lines left out and the errors in them, and a hit list keeps as
  many hits per file as fit. A part the AI picks itself (`head`, `tail`, `sed -n`, `| cut`) stays whole unless the
  file is a real log.
- Every handwritten file up to 60,000 characters comes whole from a read, not only as an outline. Logs, JSON and
  generated files are still shortened.
- Hooks start without a shell. On Windows Git Bash took about 42 of the 51 ms of every hook, and a tool call has two
  of them. Where Claude Code can start a program directly, `wisply setup` and the session start write that form into
  the installed copy; the shell line stays as the fallback for every other version.
- Less fixed text in every request: five skill descriptions are one sentence plus the trigger words, the session
  start carries three remembered notes instead of eight and one line each for code mode and scout, the Claude Code
  plugin gets short MCP instructions (every other client keeps the full text), and `wisply setup` leaves out of
  `CLAUDE.md` what the plugin already says at the session start.
- The daemon only works on what changed. The note vectors are in memory once for all open stores, as 16 bit numbers;
  the process list comes from one system call instead of opening every process; `claude agents` starts when a session
  file changed; transcripts are read on from the last place, also after a restart; the ten minute skill sync reads no
  file when nothing changed. The running daemon draws the Claude Code status line, so no new `wisply-full` starts
  every few seconds.
- A new git worktree starts with a copy of the newest sibling's code map and parses only the files that differ.
- `wisply scout` starts its helper before it asks the code map, and a map look-up waits 1.5 s instead of 4 s.
- The search model on the graphics card reads its file instead of mapping it, so it is not in memory twice.

### Fixed
- A subagent never hears "unchanged since your read" about a file only its parent read: each one has its own read
  table.
- A source file in a folder named `log` or `logs` is no log and stays whole. Files read over `ssh` count as file
  reads.
- `wisply setup` swaps a program in one step, so a hook never meets a missing file.
- `wisply recall <id>` shows the first sentence of a note once, not twice.
- The `pr-ci` routine is no longer offered for any task that mentions a build. An installed copy nobody changed gets
  the new tags.

## [5.6.1] - 2026-12-21

### Changed
- On the same 10 everyday tasks with Haiku (2 runs each) the work now takes 43 % fewer tokens and 38 % fewer calls
  than 5.5.0 (5.6.0: 32 %), all 20 runs pass. The two fixes below did it: a docs question that took 8 calls takes 4.

### Fixed
- A cut search result keeps what was searched for: grep output with context lines keeps every match line (and the
  line after it) and only drops the other context, and up to 60 matches all stay. Before, the matching line could
  fold away, and the AI searched and read the file again.
- A whole HTML page in command output (`curl` of a page) is cut to its text instead of its first and last lines:
  scripts, styles and tags go, every table row, link address, form field and hidden part stays. Before, the table
  in the middle of the page folded away and the AI fetched the page a second time.

## [5.6.0] - 2026-12-21

### Changed
- Fewer round trips: on 10 everyday tasks with Haiku (2 runs each) the same work takes 32 % fewer tokens and 29 %
  fewer calls than 5.5.0, all 20 runs pass. The session start names what lies in the working folder
  in one line (project kind, files grouped by folder, big files with their size, the test command), so the first calls
  are not spent on `ls`, `find` and `cat Cargo.toml` (`wisply config folder_hint off`). `recall` shows its best hit
  whole when it is short, so a second `recall <id>` is not needed for the answer.
- Code mode guidance fits how agents really call it: plain commands that need no answer from each other go in one
  shell call joined by `;`, a script that looks and decides is written with the agent's file tool and run with
  `wisply codemode --file x.js` (a heredoc or a `/tmp` file is blocked by Claude Code's shell check, which cost Haiku
  4 of 11 calls on a form task). Commands chained in one shell call no longer count as separate calls for the tip.

### Fixed
- `snap -f` and `text -f` without words show everything with a note instead of failing; an action with a bare `-f`
  still stops before it runs.
- A new Wisply folder of its own (`WISPLY_HOME` set to an empty folder) no longer says it "belongs to Lighting 2.x"
  on the first command: the daemon starts there as usual. The default folder before `wisply setup` now says to run
  `wisply setup`.

## [5.5.0] - 2026-12-21

### Added
- `wisply local get --only rerank` loads a second small model (Qwen3-Reranker 0.6B, 640 MB) that re-sorts the first
  six hits of every recall. On the held-out bench questions the right note is first in 57 of 74 instead of 55 (on
  the tuning questions 96 of 111 instead of 93); a search then takes about 0.6 s instead of a few ms on a 6 GB
  graphics card. It is never loaded without asking for it, never stops the search model, and a search that waits
  longer than 10 s for it keeps its own order. `wisply memory bench run --rerank` measures it.

### Fixed
- Wisply's own browser on Windows: `open file:///...html` no longer hangs for 35 s ("browser did not answer"); a
  local page answers like any other (0.4 to 1.6 s). The browser library dropped every message from a page without a
  host in its address, so local pages now get their own receiver.
- A read-tracking entry is no longer lost when another hook of the same session holds the file for more than a
  second; it waits in a `.part` file beside it and the next writer folds it in. This also made a test fail now
  and then.
- A routine is no longer offered as "can finish this in one call" when everything it has left is blank (`click
  {item}`, `click {item2}`): it saved nothing and pulled the agent off its task.
- macOS: every Mac program gets its own ad-hoc signature after its two chip halves are joined, and the release
  build checks that it starts after a browser download once the README line `xattr -dr com.apple.quarantine .`
  has run (issue #245).

## [5.4.0] - 2026-12-21

### Added
- Spark learns from picks. When a missed click, hover or type names the three closest controls and you then pick one
  by its ref, or Spark's own pick works, Wisply keeps the words and the control for that site
  (`spark-learned.tsv`, at most 2,000). The next miss with the same words on that site acts at once, without the
  search model. Nothing that sends, deletes, pays or posts is learned or acted on.

### Fixed
- `wisply local get` stops a search model already running on the CPU once the graphics card build is in, so
  the next search runs on the card. Before, the CPU model kept going until its next idle stop, and catching up on
  notes without vectors ran at about a third of the speed (26 instead of 69 notes a minute).

## [5.3.0] - 2026-12-21

### Fixed
- Recall finds version numbers, named days and standing rules. A version such as `2.0.0` is one word in the index and
  the question (its parts were too short to count). A question that names a day (`03.11.`, `2026-11-03`) lifts notes
  from that day and the two after it, since sessions are often saved a day later. A rule that is the closest note by
  meaning keeps its full share instead of losing to old logs that name the same server. On the bench questions never
  used for tuning (74) the right note is first for 55 instead of 53 and in the top 3 for 67 instead of 65.
- Recall by meaning ranks the right note higher. The thresholds were set for unrelated texts (0.35 to 0.55), but inside one
  person's notes almost every hit sits above 0.55, so meaning lifted them all alike; they are now 0.7 to 0.9. A word
  hit that covers the whole question also keeps most of its lead over notes found by meaning alone, because rare exact
  words (names, flags, ids) are what the question is about. On the frozen bench (185 questions) the right note is first
  for 145 instead of 136 and in the top 3 for 170 instead of 157.
- Live streams: `watch` takes one frame of the stream and the last 45 seconds of sound and reads both; it no longer asks Gemini to watch a stream.
- Audio without captions goes to Gemini in 2-minute parts first (about 3 minutes for 15 minutes of audio) and to the local service when Gemini fails or the quota is used up.
- Long videos: `listen` and `watch` on a link no longer fail when YouTube answers 429 for machine-translated caption tracks (`--ignore-errors`), and they pick the caption track of the video's own language instead of the first one alphabetically. A `watch` with a question is answered from the transcript and the text on screen when Gemini does not watch the video, and videos over 45 minutes skip Gemini's own video mode (it burned 600k tokens and returned nothing).
- Long audio without captions goes to the local speech-to-text in 60-second parts (a request longer than 3 minutes counted as idle and the service was stopped mid-request); a failed part restarts the service once, a partial transcript is marked incomplete and never cached. The wait for a file or link scales with its length (up to 4 h) instead of ending after 15 minutes.
- `watch e1` on a tab that shows a single video (YouTube, TikTok, ...) reads the page's link (captions, frames, question) instead of recording the sound live from a paused player.
- YouTube storyboards now come as WebP behind a `.jpg` name; they are decoded by content, so the preview frames work again.
- `wisply watch` no longer drops the end of the text on screen without a word: when the list is cut it says how many lines are missing, and `--full`, `--from/--to` or `--at` lift the cap from 1,200 to 8,000 characters (a 26 s video with 20 numbered effects lost items 12 to 20).
- `wisply listen` and `watch` start the local speech-to-text service by themselves when no key and no `whisper_api` is set (before: "no speech-to-text service" although `wisply local get --only asr` had run), and hand it a 16 kHz WAV, which it needs.
- The default Gemini model is `gemini-3.5-flash-lite`: `gemini-2.5-flash` answers 404 for new users. Gemini 3 models get `thinkingLevel: minimal` instead of the `thinkingBudget: 0` they refuse (400).
- The yt-dlp hint names `python -m pip install -U yt-dlp` for pip installs; an old yt-dlp is what makes TikTok fail with "Unexpected response from webpage request".

### Added
- The search model runs on the graphics card on Windows: `wisply local get` adds the official llama.cpp Vulkan build
  (checked by its SHA-256) when the Vulkan loader is present. When it fails to start, Wisply notes why in
  `gpu-off.txt` and keeps the CPU build, which still pauses while a game runs. `wisply local get` tries again.
- The status line shows what Wisply kept out of the session (`saved 42.2k tokens + 3 steps`): the tokens of tool
  output it cut, stubbed or dropped, and the steps Spark saved by placing a missed click by meaning, counted from the
  squeeze log. Only new rows are read, about 0.3 ms per look. Off with `wisply statusline set saved off`.
- A click, type or fill whose text matches nothing names the three closest controls with their refs
  (`nothing matches "Send selected", closest: e41 button "Senden" | ...`), in Chrome and in Wisply's own browser, so
  the next call takes a ref instead of guessing the text again.
- `wisply doctor` says whether recall finds notes by meaning or only by shared words, why (no model loaded, the set
  server not reachable, paused for a game) and the command that fixes it.
- Hints for words that are no Wisply command: `pin`, `links`, `browsers`, `usage`, `vault`, `tresor`.
- Spark: a click, hover or type whose words match no control asks Wisply's own search model which control means the
  same. When one control clearly means it and it does not send, delete, pay or post, Spark acts and says so
  (`spark: "herunterladen" = e7 link "Download" (no such words on the page, picked by meaning)`); otherwise the miss
  names the three closest by meaning with their refs, so the next call takes a ref instead of a `snap`. A miss waits
  at most 2 s for the model; the page's controls are kept, so the next miss on the same page takes about 0.4 s. Spark
  uses only Wisply's own model (`wisply local get --only embed`) and rests while a game runs.
- `read <url> -q "question"`: a long page comes as its top and the parts with the question's words, about an eighth
  of the text, and the whole page goes to a file named on the first line. Words count by their first six letters, a
  question word not on the page matches near spellings (`Maskottchen` finds `mascot`) and the best part lends its
  rare words to a second round (`file extension` finds `with_suffix`). On 42 questions over 14 pages no fact was
  lost. No model, a fraction of a second, works offline and during a game.
  uses only Wisply's own model (`wisply local get --only embed`) and rests while a game runs. `open` starts the model
  in the background, so the first miss on a page does not wait out its load.

### Changed
- `-f` with a term that is nowhere on a short page (up to 30 lines, about 400 tokens) shows the whole page with the
  notes, so a label that differs from the task (`Videotitel` for the field `Titel`) needs no second look.
- A repeated `snap` on a short page shows the whole page instead of `changed since your last snap: +1, -1 gone`,
  which an AI followed with `snap --full` and one more turn.
- An action waits up to 5 s while the page shows it is still at work (`Wird gespeichert ...`, `Loading…`, a spinner) and
  says what the page shows then: `ok (waited 2.0 s until "Wird gespeichert ..." went away, now "Entwurf gespeichert")`.
  A save or send needs no `wait`, `sleep` or second look to see whether it worked, in Chrome and in Wisply's own browser.
- An action lists up to 10 new lines of what changed on the page (was 5), enough for a dialog or menu that opened.
- `-f` after an action waits up to 5 s for a match when nothing matched yet, so a slow page needs no
  `sleep` and a second `snap`.
- The `local` help names `--only embed` and the real download size (about 1.4 GB).
- Wisply's own search model serves eight requests at once on one shared cache: a recall or a missed click no longer
  waits behind the background index of notes (a long note takes about 2.5 s on a CPU), and 32 control names take
  0.9 s instead of 1.4 s. The background index sends no new notes while a missed click waits on the model.

### Fixed
- The self-test's blocklist step could click before the browser had the list, or in another connected browser.
  Every connected browser now gets the list and confirms it before the click.
- Logins came over from Wisply's own headless Chrome (empty profile) instead of Brave when both were open, and an
  empty copy still counted for 12 hours. Now only your own browser is the source, an empty copy is tried again on the
  next open, and `login copy` / `login sync` name the browser they copied from.
- `wisply login import` without a file takes your newest browser password export from Downloads
  (`Brave Passwords.csv`, `Chrome-Passwörter.csv`, ...), and a relative file path now works from any folder.
- `wisply local get` broke off a model on a line below about 7 MB/s (`timeout: receive body` at 60 % of the 609 MB
  search model) and started from zero on the next try: the 90 s limit covered the whole download. A broken-off
  download now goes on where it stopped, in the same run and in the next one, and gives up only after three tries
  in a row that bring no new byte.
- A terminal or editor in full screen (Windows Terminal, VS Code, ...) counted as a game, so notes got no vectors
  for recall by meaning, learning waited and notices stayed quiet while someone worked in it. Giving notes vectors
  also ignored `local_game allow`. `wisply memory` names the real reason under `vectors wait:`, and the daemon log
  says it once when it changes.
- Parallel hooks of one session and sessions noting progress at once could drop a record under load: they waited
  only 50 ms (reads) or 200 ms (progress) for the file lock, polling it, so a writer that came straight back could
  starve the others. They now wait in line for the lock up to 1 s and still take a free lock at once.
- `wait "Saved|Error"` and `expect "a|b"` match either text, the same as `-f`, in the browser and in apps. They looked
  for the whole string with the `|` in it and ran into the timeout although the text was on the page.
- An action after a `-f` or `-s` look listed the whole unchanged page as new (`ok (+9 new)` with every control), and so
  did closing a dialog. A look at part of the page, or a dialog over it, now keeps the rest as known, so the next action
  lists only what changed.
- The hint `... +4 more (wisply snap --diff)` after an action led to `(nothing new)`. `snap --diff` right after an
  action now lists the lines the action added, in both browsers.
- The snap hint `(all 13 lines, ~84 tokens: wisply snap --full)` reached the AI as `~84 tokens: [secret] snap --full`,
  because the secret filter on every output read `tokens: wisply` as a token. It now says `~84 tokens -> wisply snap
  --full`, in the browser and in apps.
- `snap` right after `fill` or `type` said `unchanged since last snap`, because a typed value changes no element of
  the page. A typed value now counts as a change, so the snap shows the field with its new value.

## [5.2.0] - 2026-12-18

### Added
- `wisply scout "<question>"` (MCP: `scout`) finds where or how something is done in code in one call instead of a
  burst of grep and read: from memory while the files are unchanged, from the code map for a plain where-question,
  otherwise a cheap read-only helper (Haiku, or Codex with `--with codex`). The answer is short (ANSWER, PLACES, KEY
  LINES) and every place and line is checked against the files; wrong ones are dropped, near line numbers fixed. A
  complete answer becomes a `code` note. The hook suggests scout at the third look-up in a row until the session uses
  it (`scout_hint`), and `wisply tokens` shows the answers and the estimated round trips saved.

## [5.1.0] - 2026-12-18

### Added
- `wisply slop` finds what makes work look made by AI and left unchecked, plus the security and speed holes that come
  with it: 518 checks on look, words (English and German), documents (DOCX, PPTX, XLSX, PDF), launch leftovers, code,
  security, speed, images and videos, with a score from 0 to 100. `wisply slop` checks the project you are in,
  `wisply slop <file>` one file, `wisply slop --text "draft" --as mail` a draft and `wisply slop <domain>` a live site
  (`--perf` adds server time, `--attack` reads Supabase and Firebase rules and CORS of sites in `wisply secure allow`).
  `--skip`, a `.slopignore`, `--fail-on high` for CI and `--json`; `wisply slop rules [word]` lists the checks.
- The `anti-ai-slop` skill (`wisply:anti-ai-slop`): picks one of three design directions first, builds without the
  known AI tells, proves the result with `wisply slop` and holds a vibe-coded app to a security and speed gate before
  it goes live.
- Two skills for planning a build: `wisply:grill-me` asks about a plan one question at a time with a recommended answer
  and crosses off what the code, the notes and earlier answers already settle; `wisply:feature-god` takes a feature
  from the first look through 2 to 3 compared ways, an approved numbered plan and a pass/fail check to a merged pull
  request. Both keep the answers with `wisply pyramid ok`, so the next plan predicts them. Claude Code, Codex and the
  `.mcpb` get them with the plugin.
- Wisply keeps your important skills the same in every AI. Every 10 minutes the daemon takes the skills it keeps and
  the ones used at least twice in the last 30 days in Claude Code, finds the newest copy and puts it into Claude Code,
  Codex, Cursor, Gemini, Antigravity, LM Studio and `~/.agents`. A copy it replaces goes to `~/.wisply/skills/.old`
  first (the last 5 per skill). Change a skill in one AI and the others have it within 10 minutes. `wisply skill sync`
  runs it now, `--dry` only says what it would do, and `wisply skill` marks the synced ones. Skills over 200 files or
  5 MB stay where they are; linked skill folders are read, never written. `wisply config skill_sync off` stops it.

### Changed
- Faster CI: a Rust cache restores the dependencies a main build saved, the PR self-test build uses a `ci` profile
  without fat LTO (the published release keeps it), and a newer push to a PR cancels the older run. The macOS release
  builds both chips in one cargo run.
- `scripts/release.sh X.Y.Z` bumps every version spot (Cargo.toml, Cargo.lock, plugin files, marketplace ref) and dates
  the changelog in one step; `--check` (also run in CI) says whether they agree.

### Fixed
- `wisply skill check` no longer calls a pattern such as `references/{a,b}.yml` or `references/<plugin>/` a reference
  that goes nowhere.
- `--json` output no longer ends with a `!` tip or note line, so programs can parse it.
- The most common failed commands of the last week: `fill e5 "value"` types into that field instead of asking for
  `Label=value` pairs, `upload #file-input photo.png` takes a CSS selector for the file field, `type e5` without
  text says how to empty a field, and `reload` and `js` open the last page again after Wisply closed an idle tab.
- `remember` no longer warns about a similar note when two notes share a template but name another subject in
  quotes (such as "prediction wrong at 'video/format'" and "... at 'paper/kit'").

## [5.0.0] - 2026-12-15

### Added
- `wisply setup` does it all on a new PC: allows `Bash(wisply *)`, `Bash(rtk wisply *)` and the MCP tool, puts the
  `## Wisply` block into `~/.claude/CLAUDE.md` (and an existing `~/.codex/AGENTS.md`), adds the MCP server to every AI
  app it finds, runs `doctor --fix` and ends with the self-test. Every changed file is backed up first; `setup --undo`
  puts them back and `uninstall` removes the rules and the block. Old `lighting` MCP entries are dropped.
- Memory pins and tidying: `remember --pin`, `--replace #id` and `--also`; the same text is kept once per project.
  `pins [add|drop <id>] [--suggest]` (at most 10 per project) are shown first at session start and after a compact.
  `recall` hides replaced notes and old unused imports (`recall --all` shows them), and `memory tidy [--apply]` gives
  projectless notes a project from the files they touched.
- `wisply job "<task>" --check "<command>"` hands a routine job to a cheap helper in the background: a learned kit
  tool first, then Haiku with one Sonnet retry, Sonnet for a job without a check command (`job_model auto`), or Codex
  with `--with codex`. Only the result, the proof and the end of
  the check come back, so the tool output stays out of the main chat. A guard hook lets the helper read, build and
  test, but stops push, merge, delete, deploy, installs and payments with a NEEDS-GO line; files change only in the
  `--edit` folders. Builds and tests wait for an idle PC and run at the lowest priority. A job that passed with a
  repeat command becomes a kit tool. `wisply job list|show|wait|stop|stats`, a notice when a job ends, a `jobs`
  status line segment with today's savings, jobs on the agents board, a `job` skill and a one-time hint when a session
  polls or builds by hand (`wisply config job_hint off`).
- A `watch` skill (`wisply:watch`): Claude Code, Codex and the `.mcpb` get a skill of their own for looking at a video
  link, clip or recording with `wisply watch`, zooming with `--from/--to/--at`, and listening with `wisply listen`.
- More browsers built in: Thorium, Supermium, Comet, Whale, Iron, Epic, Slimjet, Maxthon and the Beta, Dev,
  Canary and Nightly builds of Chrome, Edge and Brave.
- Any other Chromium browser in one step: `wisply browser add <name> <program> [extensions-page]` writes
  `~/.wisply/browsers.toml`, and Wisply then finds, starts and sets it up like a built-in one.
  `wisply browser list` shows every known browser and where it was found. See docs/browsers.md.
- The Wisply browser blocks ads and trackers on macOS and Linux too, with a WebKit content rule list made from the
  same ad list it uses on Windows.
- `wisply pdf [--out file.pdf] [--landscape]` saves the page as a PDF, `wisply cookies [url] [--values]` lists the
  cookies of the page (values only on request) and `wisply storage [--values]` its localStorage and sessionStorage.
- Firefox, Firefox Developer Edition and Nightly, LibreWolf, Zen, Floorp and Waterfox. `wisply setup` writes a
  Firefox copy of the extension to `~/.wisply/extension-firefox` and registers the native host for Firefox; load it at
  `about:debugging` with "Load Temporary Add-on". Without a debugger API, Wisply clicks and types with page events
  there; pdf, net, console, viewport, dialog, drag and proof video still need a Chromium browser and say so.
- The prompt pyramid for new build tasks in Claude Code. When you type a new build task ("bau mir einen
  Discord-Bot", "create a landing page"), Claude first sets the goal with a pass/fail check, reads the code, asks
  you what it cannot predict and builds to your examples. File edits and Bash commands that write files stay
  locked until it looked around and you answered, and the end of the reply waits once for a test or check after
  the last edit. Fixes, questions and small chores run as before, "ohne Fragen", "einfach machen" or "schnell"
  skip it, follow-up prompts of the same task don't lock again, and `claude -p`, the SDK and background agents are
  never locked. The status line shows the step (`▲ research`, `▲ interview`, `▲ build`, `▲ checked ✓`).
  `wisply config pyramid off` turns it off.
- `wisply pyramid "<goal>"` shows the notes, your known answers and your examples for a task in one call, and
  `wisply pyramid ok "<goal> | <check>"` records a goal you agreed on. `wisply example add <file|url|"text">
  ["why"]` keeps an example of a good result, `wisply example` lists and finds them, `wisply example rm <id>`
  drops one. Praise like "perfekt" or "genau so" after a build task keeps its result as an example by itself, and
  your answers to Claude's questions are remembered, so the next task predicts them instead of asking again.
  Codex, Gemini, Cursor and the other AIs get the same four steps as instructions through the skill and the MCP
  server.

### Fixed
- `wisply login` in a tab of another browser said "unknown browser command login"; it now says that only the Wisply
  browser fills saved sign-ins and what to use instead.

### Fixed
- The prompt pyramid now arms on short build tasks for you: "bau mir einen Pomodoro-Timer", "mach mir eine Rechnung
  als HTML" or "build me a habit tracker" named no known thing and stayed under ten words, so the gate stayed off on
  half of the blind-test tasks. More objects count (timer, tracker, planer, converter, quiz, kalender, manager, ...),
  and lists, summaries, messages and plans stay small chores.
- The graph no longer turns into a white area when the window loses WebGL: it reloads once without the glow, a failed
  start is remembered for the next launch, and a window that cannot draw says so.

### Changed
- Specs moved to docs/specs and the translated READMEs to docs/i18n.

## [4.7.0] - 2026-12-10

### Added
- `wisply who <name>` says who a name, nickname or misheard word means and what is known about them. A near miss
  ("Oscar" for Oskar) comes back as "probably", two people with one nickname as a question, an unknown name with the
  command that saves it.
- Contacts carry a short note: `wisply contact add Anna about="who that is"`. A contact needs no chat handle, so a
  word dictation keeps getting wrong can be one too (`contact add Wisply alias=whisper`).
- The prompt hook names the people in a request by itself in one line (`Wisply names: Albi = Albion (discord
  xALBIONx): ...`), each person once per session, at most two per request and nothing when a plain name has no note.
- "nein, Oscar ist der aus der Schule" (or "no, Oscar is ...") corrects the note of that person on the spot and
  says how to change it back.
- The status line shows how long the running task has taken and about how long it still takes, with a longest time:
  `3m · ~4m left (max 12m)`. It warns when a task runs longer than that, says `done after 6m40s` when the answer is
  there and counts running helpers. Wisply works this out itself from your own earlier tasks and the pace of the
  task list, checks every guess against the real time and corrects the next one. Nothing leaves the PC and only
  times, a size class and the first word of each task are kept. `wisply progress show` prints the same for other
  AIs, `wisply progress stats` how often the guesses were right, `wisply statusline set time off` hides it and
  `wisply statusline set german on` writes it in German. Run `wisply statusline on` once so the clock ticks every
  5 seconds.
- `wisply code path <From> <To>` shows the chain of calls from one function to another, each call with file and line, and says so when only the other direction exists. A call goes to the function in the same file first; names defined in five or more files (`new`, `run`) are not followed, because that would be a guess. The code map also reads Markdown headings (as sections, for `outline` and search by meaning) and the tables, views, indexes, functions and triggers of `.sql` files, with the tables each statement reads or points to. Release notes (`CHANGELOG.md` and the like) stay out.
- `wisply todo tidy` groups stale to-dos by project with one keep line and one drop line per group, so one answer per project settles it, and `--keep` marks to-dos as still wanted for 14 more days. `wisply agents tidy` does the same for sessions that have waited longer than a day, and `wisply agents stop` takes several ids.
- `wisply proof start [name]` ... `wisply proof stop`: the proof of a browser test in one folder
  (`~/.wisply/proof/<time>-<name>/`). Every web step between start and stop is noted with its result and a
  screenshot taken right after it, the tab is filmed through CDP `Page.startScreencast` (at most 5 frames a second,
  only when the page changes), and console errors, exceptions, failed requests and 4xx/5xx answers are collected.
  Stop writes `steps.md`, `errors.md`, `report.html` and `video.mp4` (frames and step screenshots on one timeline,
  ffmpeg, gaps over 4 s shortened) and answers in a few lines with the first errors. Wisply's own browser has no
  screencast yet, there the video is built from the step screenshots. Passwords, `--secret`/`--env` values and fields
  named like a key, token, PIN or card are written as `***`. Folders older than 14 days are removed at the next start.
- `wisply proof review [folder] [--model opus]`: a second AI judges the newest proof. Wisply starts `claude -p`
  hidden, with read-only tools in the proof folder, and keeps its answer (first line PASS or FAIL, then the reasons
  with step numbers) in `review.md`.
- Selftest: proof start, a proved click, stop and cancel.
- `wisply fallback on|off|status|keys|test`: when the Claude limit hits, work goes on through free cloud models and
  the local model. A relay on 127.0.0.1 speaks the Claude API and translates tools, streaming and tool results both
  ways. Small requests go to free clouds, big sessions stay local, private words (`memory_private`) only reach the
  local model, and while a game runs the local model is only used after a yes. Off by default.
- Wisply's own browser signs in by itself: copied logins survive its idle exit (session cookies are kept for about
  14 days, host-only cookies stay host-only), and a login page of a site with a saved password is filled and sent
  without a prompt.
- Wisply's own browser now covers `net`, `console`, `webmcp`, dialogs that stay open until `wisply dialog` answers,
  iframes of other sites (`snap --frame`), `record start|stop`, frames and media audio. A page asking for a new
  window gets a real tab, slow pages are marked as still loading. CI runs the selftest against it on Windows.
- `wisply pupil watch` cuts a video that does not fit one request into equal parts, watches them one after another
  and joins them into one timeline. When the free limit is used up, the affected parts come from the subtitles and
  are marked in the output.
- Phone API: own dates with repeats, iCal feeds (`calendar_feeds`), free time slots and to-dos placed into a day
  (`GET/POST /v1/cal`, `GET /v1/plan`, `POST /v1/plan/todo`).
- `wisply agents tidy` lists sessions that have waited for over a day, by folder.

### Changed
- Wisply's own browser keeps a spare tab ready, so the first `open` is faster, and waits longer for its first start
  after an update. `pw`/`pwd` URL parameters are masked in the log.

### Fixed
- Learned fixes keep the way that worked, not the words of one task: `snap --all -f partner|advert|…` is now stored as `snap --all -f <words>`, a fix that only changed the words is no lesson, a script alone is no lesson, and fixes tied to a window number that never comes back are dropped. A one-time pass cleans the stored fixes the same way and keeps a backup table.
- cargo-deny: p521 0.14.1 and ecdsa 0.17.1 close RUSTSEC-2026-0662.

## [4.6.0] - 2026-12-08

### Added
- `wisply codemode --name <what-it-does>` (MCP: `name`) keeps the script as a routine under that name, also after one
  step. The same name again saves a new version of it, not a copy. A named script stays until you remove it.
- `/wisply:setup` puts a short Wisply block into `~/.claude/CLAUDE.md` (and `~/.codex/AGENTS.md` when it is there):
  recall first, one codemode script for several steps, look up saved scripts with `wisply routines -f` before writing
  one, run them with `wisply run`. It replaces an older Wisply block, keeps your other lines and adds nothing twice.

### Changed
- A script without a name that does the same as a saved one becomes a new version of it instead of a `-2` copy. When
  Wisply has to guess a name from the code, it says how to rename the script after what it does.
- The session start tells the AI to look up saved scripts first (`wisply routines -f <word>`, then `wisply run`) and to
  name a new one with `--name`.

## [4.5.0] - 2026-12-08

### Added
- `wisply rc` opens this PC's Remote Control session once: in the home folder, named after `rc_name` (else after the
  PC), in Windows Terminal or with `--bg` in the background (`--bg` only while Wisply Auto is off). When it is open
  already it says so instead of starting a second one. `wisply config rc_start on` opens it at every sign-in (Windows).
- `/wisply:rc` turns Remote Control on for the chat you are in, with Wisply Auto on. Claude Code refuses
  `/remote-control` in every session behind a local base URL like the Weiche, with no switch to allow it, so
  `/wisply:rc` restarts the same chat in the same terminal (as the update restart does) straight to Anthropic with
  Remote Control on, on the model and effort Wisply Auto chose last for it (a chat on a model of its own keeps it).
  The status line shows that model as `RC→Opus 5.5`. `/wisply:rc off` restarts it behind the Weiche again. Other
  sessions stay on Wisply Auto. From a shell: `wisply rc --here [off]` (Windows; elsewhere it prints the line to run).
- Remote Control works with Wisply Auto on. Claude Code allows it only while it talks to api.anthropic.com itself, so
  `wisply rc` and `wisply claude` now start the session with settings that go straight to Anthropic, on Sonnet when
  Wisply Auto is the default model. Before, Wisply Auto had to be switched off for `/rc`. This works in a terminal
  tab: Claude Code stops a background session that leaves the gateway it started behind, so `wisply claude --bg`
  stays on Wisply Auto without Remote Control and says so.

## [4.4.0] - 2026-12-06

### Changed
- Wisply Auto picks on six steps instead of four: Haiku, Sonnet with low, medium or high effort, Opus with high or
  xhigh. Max effort is never chosen. A plain "yes, go on" keeps the level of the task instead of dropping to Haiku,
  and more words mark hard work (performance, parallel, parser, flaky bugs and others).
- Haiku gets short commands and status questions ("wie lange noch", "git status"), never a context above about 120k
  tokens. When Anthropic is busy on Haiku (429/529) the request goes straight to Sonnet low instead of making Claude
  wait, and Haiku rests for ten minutes (an hour after a refusal, before: for good until the daemon restarted). Opus
  that is busy hands the request to Sonnet high. When Anthropic refuses an effort on Sonnet, the request is sent once
  more on Sonnet with medium effort.

### Added
- The status line shows what Wisply Auto chose for the newest request of the session, for example
  `Auto→Opus | effort:XHIGH`. The Weiche keeps that choice in `~/.wisply/auto/last/` (no task text; files go after
  two days).

## [4.3.2] - 2026-12-06

### Fixed
- `wisply update --restart` could fail with "wisply-full.exe is missing next to ...": the update the daemon runs on its
  own and the one `--restart` starts worked on the same staged folder and one deleted the programs under the other.
  An update (and the download of a release) now takes a lock, the daemon's own check and `--restart` wait for one that
  is running, and `--restart` takes over an update that finished in the meantime. A release that unpacks without
  `wisply-full` is refused before anything is installed.

## [4.3.1] - 2026-12-06

### Fixed
- The Weiche never started when `wisply setup` or an update started the daemon (it carries `WISPLY_HOME` then, and the
  guard took the normal home for a foreign copy). The normal home counts as yours now.

### Changed
- The `/model` entry "Wisply Auto" is on by default (`auto_pick`); `wisply config auto_pick off` hides it. Its
  benchmark on real tasks has not run yet.

## [4.3.0] - 2026-12-06

### Removed
- The Sonnet lock is gone. `/model` and `/effort` are free; `wisply config models on` only sets the split (Sonnet
  codes, Opus advises, Haiku searches, hard tasks to an Opus agent) and no longer locks `/model`. The `/one-time-model`
  command and the model hooks are removed on the next `wisply setup` (an update runs it), also on installs that had
  them. The lock never shipped in a release.

### Added
- Wisply Auto, a small local Weiche between Claude Code and Anthropic. `wisply setup` points `ANTHROPIC_BASE_URL` at
  `127.0.0.1:47851` and the Wisply daemon answers there: every request goes on to Anthropic as Claude sent it, your
  login and your own base URL (kept as `auto_upstream`) included. Nothing is routed yet: the `/model` entry "Wisply
  Auto", which picks model and effort for each task, ships switched off (`wisply config auto_pick on` tries it) until
  it beats Opus on cost and passes at least as often on real tasks. If the Weiche cannot start, setup takes the base
  URL out of the Claude settings again. `wisply config auto off` removes everything.
- The Weiche writes down each request on this PC only, in `~/.wisply/auto/requests.jsonl`: model, effort, tokens, what
  it cost, what the same tokens would cost on Opus and Sonnet and, for each new task, its text, so real tasks can be
  played again as a benchmark later. Nothing is uploaded. `wisply config auto_record numbers` keeps no text, `off`
  writes nothing, and a hint at session start says so for the first three days. `wisply auto` shows the totals.
- Update inside a running Claude session: when a newer Wisply is ready, Claude asks "Update Wisply now?" once. On yes
  `wisply update --restart <session>` installs it, ends that Claude and types `claude --resume <session>` into the
  same terminal (a new window when that does not work). The resumed session first checks what the restart interrupted
  and then goes on with the task. Windows first; elsewhere it prints the line to run.
- `wisply lean` reads your last 14 days of Claude Code sessions and shows what makes every request bigger than it has
  to be: own skills and claude.ai connectors you did not use, the effort per model, the compact window replayed
  against your sessions, and CLAUDE.md, MEMORY.md and skill texts that are too long. It changes nothing until
  `wisply lean apply <group>`. Each key it sets is remembered with its old value, `wisply lean undo [group]` puts it
  back, and `wisply lean report` shows after a week what it brought, per request and per model. Once a week it measures
  again in the background and says so in one line at the next session start. `/wisply:setup` and `/wisply:lean` ask
  about each group.
- The handoff after a compact or `/clear` now also carries your later requests, your answers to questions, findings,
  where it stands, commands and pull request links. Wisply keeps it up to date after every answer without a model, so
  nothing is lost when the transcript has grown past what fits in one read.
- Cold cache warning in Claude Code: after more than an hour without an answer, a typed message that would write a
  large context to the cache again ($0.50 or more extra at API list prices) is held back once, with the price and the
  cheaper way (`/clear`). Sending it again goes through. `wisply config coldcache off` turns it off.
- New status line segment `price`: what the context of the next step costs, in red once the cache expired.

### Fixed
- A session started in the home folder counted every own skill and agent twice, because `~/.claude` is the user
  folder and the project folder at once there. `wisply doctor ai` showed the skill listing at twice its size and
  repeated each warning.

## [4.2.0] - 2026-12-03

### Added
- The Tokens page and `wisply tokens [today|<days>|all] [day|week|month]` group the used and saved tokens per day, week
  or month. Without a choice, spans up to 14 days stay per day and longer ones per week.
- The Tokens page shows who saved what: the Wisply browser against Claude in Chrome, Headroom, rtk, memory and the
  code graph, the time saved, whether the advisor is on and how often it was asked, and requests, tokens and API price
  per model. Estimates are marked "ca." with the way they were worked out under each row.
- The graph in the dark theme is 3D and looks like a star map: a black hole with its glowing disk, white stars joined
  by a fine net, comets, and a name with its star count on the six biggest groups. Every note is a star, unlinked ones too;
  click one to see its real links in its group's colour. The net joins near neighbours, real links lie faintly under
  it. Drag to turn, scroll to zoom. The light theme and a PC without a graphics card keep the flat graph.
- `wisply config models on` sets Claude Code to code on Sonnet with Opus as advisor, search on Haiku and hand hard
  tasks to an Opus agent; `off` brings the earlier settings back. Off until you turn it on.
- The phone app controls the PC. It shows the screen as a picture or live, a tap on it clicks there, and a touchpad,
  a text field and keys like Enter, Esc, Ctrl+C and Alt+Tab type on the PC. Buttons lock the PC, turn the screen off,
  change the volume, control media, and open the programs you list in `phone_apps` (`Name=path,Name2=path`). Restart
  and shut down ask first, then need your fingerprint or PIN, which counts for 10 minutes. The app also shows CPU,
  RAM, GPU load and temperature, and free space per disk.
- `wisply contacts check` lists contacts that look like one person (the same handle, or one name inside the other like
  Luis and ItsLuis) and handles Discord or WhatsApp could not find, each with its `contact merge` or `contact apart` line;
  nothing changes until one of them runs. `send-message` notes a handle the app did not find, a later send clears it.
- Read on a big `.json` or JSON-lines file now gets the same JSON cut as shell output: the first and last items, every item with an error word or an unusual value, and the keys that are the same everywhere named once. Before, only code files were cut and a big JSON file reached the model whole.

### Fixed
- The code map tries a parser download a second time before it gives the language up for ten minutes, and `bench stack`
  says so when it could not load the Rust parser instead of counting 0 of 5 facts.

## [4.1.0] - 2026-12-01

### Added
- The phone app reaches the PC from anywhere through a small relay (`wisply-relay`) on your own server. The PC dials
  out and long-polls it, so no port is opened at home. `wisply mobile relay https://host` turns it on and prints the
  key for the relay's keys file, `wisply mobile relay off` turns it off. Every request still needs the phone's token.
- From the phone you can start a new Claude task in one of your projects and answer open approvals. The PC only
  starts tasks in folders it knows (recent sessions, git folders under `phone_roots` and your home folder).

### Added
- More browsers: Vivaldi, Opera, Opera GX, Yandex, Chromium on Windows and Arc on macOS are found, started and set up
  like Brave, Chrome and Edge. `wisply setup opera-gx` loads the extension into that browser, and
  `wisply config browser vivaldi` picks it. An Opera in its own folder is found through the path its installer saved.
- Any other Chromium browser works once the extension is loaded by hand: it shows up in `wisply status` under the name
  of its program (`thorium`).
- `wisply setup <browser>` says so when that browser is not on the computer, and that Firefox does not work.
- Phone app in `app/` (Flutter, Android, iPhone, tablet layout): pair by QR, a board of your agents with status colours,
  agent detail with the last lines, reply and stop, settings with unpair. It talks to the daemon's Phone API v1 over
  Tailscale; Android keeps an event connection open in a foreground service and shows local notifications, iPhone shows
  them while the app is open. The token sits in the Keystore or Keychain. CI builds the APK and an unsigned IPA
  (`.github/workflows/app.yml`); `app/README.md` covers install, Sideloadly re-signing every 7 days and Tailscale.

### Changed
- The time slider on the Graph page moves in hours, not in thousandths of the whole range, and shows the day and
  the time it stops at (`Up to Nov 30, 2026, 19:00`).
- Every browser lives in one table (`browsers.rs`): name, programs, extensions page and native messaging places. A new
  browser is one entry there.
- The native host tells the daemon which program started it. That is how Vivaldi and Arc get their own name: they
  call themselves Chrome.
- Two browsers with the same program name (Opera and Opera GX, Chrome and Chromium) are told apart by their folder, so
  an open Opera no longer counts as a running Opera GX.
- `wisply help` is a short list: one line per topic with the command names (about a quarter of the old text).
  `wisply help web` shows a topic in full, `wisply help click` one command, `wisply help all` everything as before.
- `wisply memory` cuts a long reason of a paused model to one line, and `wisply contacts` shows the people you wrote
  to first and counts the rest (`wisply contacts <word>` searches, `--all` lists everyone).
- `wisply setup <browser>` names that browser and its own extensions page in the manual step (for example
  `opera://extensions` in opera-gx), and says where to find the extension id when it is not fixed. `wisply status`
  lists browsers that are installed but not connected.
- `wisply version` answers by itself instead of starting `wisply-full` (about 20 ms faster).
- `wisply think scan` no longer reports web checks on test pages (`fixture.*`, `fixtures/`, `bench/`) and no
  longer counts the same `extern` system-call declarations in two modules as duplicate code.

### Fixed
- `wisply doctor` finds git that is installed but not on the PATH (Git for Windows, GitHub Desktop), and Wisply uses
  it. It reads the size of the real memory file (it showed 0.0 MB), and a yt-dlp or ffmpeg that does not start is a
  warning that `wisply doctor --fix` repairs with a copy of its own, which then wins over the broken one.
- The code-mode tip no longer follows a command that failed (a typo such as `wisply versioon`, a missing word). It
  comes only after quick single calls that worked.
- `wisply todo list <project>` shows the to-dos of that project when no list has that name. It said "no open
  to-dos" before.
- `wisply think scan` no longer reports `unwrap()` and `println!` in test functions marked `#[test]` outside a
  `mod tests`, or in `examples/` and `benches/`.
- A clean build no longer downloads tree-sitter's parser-source bundle from GitHub. Wisply loads its grammars at
  runtime, so the build compiled nothing from it, and a broken checksum download made CI fail at random.
- `recall` puts a note found by meaning above notes that only share a stray word with the question, and no longer
  falls back to words only while the background index is embedding notes (the own embed model now has a free slot for questions).

## [4.0.1] - 2026-11-29

### Fixed
- `remember` takes `group:<name>` only at the start of the fact, so a fact that mentions `recall group:unstable` keeps
  those words and lands in no group. Anywhere else, `group:` counts only when a group name follows it, not
  `group:<name>`, `group: (who)` or the like.
- `curve25519-dalek` 5.1.0 for the SSH client (RUSTSEC-2026-0620, wrong results of the AVX-512 backend).

## [4.0.0] - 2026-11-29

### Added
- Memory groups. `remember "fact" --group unstable` (or `group:unstable,lore` in the words) files a note into one or
  more groups, and `recall group:unstable "who died"` (or `--group unstable`) searches only them. The filter runs inside
  the search, so a small group is not pushed out by thousands of other notes. `recall group:unstable` with no words
  lists the titles, newest first. A misspelled or unknown name takes the closest group (`group unstabel -> unstable`).
  When nothing inside the group matches, it searches every note and says so, and each line names its groups
  (`fact {unstable}: ...`). The project folder a note was saved in counts as a group of the same name.
- `wisply group` lists the groups (sorted-in ones first, then the biggest project folders, 20 lines at most).
  `group <name>` lists one, `group <name> 12 13` or `group <name> --match "words"` sorts older notes in, and `--drop`
  takes them out. Vault files set their own groups with `groups: [a, b]` (or `group:`, or a `- name` list) in the
  frontmatter. Groups set by hand survive a vault resync. `recall 42` shows a note's groups.
- The window shows groups as tags on every note, has a group picker in the memory list, and lets you add or remove a
  note's groups on its page. A `group:<name>` search works there too.
- Measured on a copy of a real memory (20,618 notes, 10 of them in `unstable`), six questions about one topic without
  naming it: answers shrink from about 1,090 to 740 characters (about 270 to 185 tokens, -32 %). Notes on the topic go
  from 11 of 36 lines to 22 of 22, so each useful line costs about 50 instead of 150 tokens (-66 %). Speed stays the
  same (about 140 ms per call, most of it process start).

### Fixed
- The graph in the window no longer turns white on the galaxy halo (ANGLE/D3D11 lost the WebGL2 context), and dense
  graphs keep readable clusters.
- The pupil loads its model early and caches speech, so the first answer comes sooner.

## [3.10.0] - 2026-11-29

### Added
- Goal brake: in a Claude Code `/goal` session Wisply tells the AI once at 300 requests and then every 100 how many
  requests it made and how big the context is (each request re-reads it), and asks it to finish in few large steps and
  to report what is left on an open-ended goal. Seven `/goal` sessions with 2,000 to 3,800 requests each made 45 % of
  one week's usage. The hook reads only the new part of the transcript (about 150 ms, also for a 6.5 MB one).

### Fixed
- `note "fact"` runs `remember`, and `search-code`, `code_search` and `symbols` run `code`, instead of failing with a
  hint; their meaning is clear. `notes`, `hear`, `exec` and `find` can mean more than one command and still answer
  with a hint.
- Tabs and apps of an AI session without a Stop hook (MCP-only clients, `claude -p` without the plugin) were never
  closed; they now close once that session sent no command for 30 minutes. A session that sends `wisply done` keeps
  the 20 second close after each reply, and tabs the user looks at stay open as before.
- `wisply memory search <words>` (also `memory find`, `memory recall`) runs `recall` instead of failing as an unknown
  memory command; AIs reached for it in the command log.

## [3.9.0] - 2026-11-28

### Added
- A click, type or fill that missed (`nothing matches "Mum"`) three times in a row in one session within 10 minutes
  answers at once with a hint instead of waiting again; `--again` runs it anyway, a success resets it. One session
  looped `click "Mum"` 351 times at ~24 s each.
- Names from other browser tools run the Wisply command (`screenshot`, `navigate`, `goto`, `evaluate_script`,
  `press_key`, Playwright and Chrome DevTools MCP names like `browser_take_screenshot`, `wisply_<cmd>`) with a
  `! screenshot is called shot in wisply, ran that` note; unclear words (`exec`, `shell`, `hear`, `new_tab`, `fix`,
  `init`, `restart`) get a hint naming the right command.
- `wisply help <cmd>` knows every command, also the client ones (`setup`, `doctor`, `pupil`, `lint`, `review`,
  `statusline`, `insight`, `squeeze`). Code mode: `wisply.open(url)`, `wisply.click("Merge", {f: "merged"})`.
  MCP runs `pupil`, `lint`, `safe`, `review` and `analyze` too.
- `wisply insight` reads the command log and prints suspicious commands (high error rate, slow, token eaters, extra
  snaps), repeated errors, lessons and open proposals, for any AI. `insight sessions` adds the costliest Claude
  sessions, `insight add "title | why | proof"` files a proposal (a proof is required) and `insight list` shows the
  open ones. Wisply UI: new Improvements page (accept or dismiss proposals) and Speed and errors page (sortable
  command table, repeated errors, token eaters). The sidebar has groups, badges for open to-dos and new proposals, a
  box with what runs now, a speed light, and quick actions (copy the find-improvements prompt, remember, pause or
  resume memory). Headroom left the sidebar; it is linked from the Tokens page.
- `wisply go` remembers orders it does not understand (`go/unknown.json`, max 50, counted); from the second time the
  hint names the count and suggests `wisply go --teach`. `wisply go --unknown` lists them, most asked first,
  `--unknown clear` empties the list, and a successful `--teach` removes the sentence. `--dry` never records.

### Fixed
- `wisply insight` keeps a script that polls in a fixed cycle (e.g. `tabs`, `tab`, `js` every 13 s for hours) out of the
  rates and token eaters and names it once as a poll, so a watcher no longer looks like heavy AI work.
- `js` and `open` answer at once when the page shows `alert`, `confirm`, `prompt` or a leave-page dialog (the
  dialog and `wisply dialog accept|dismiss`), instead of waiting 15 to 35 s for a timeout. `click` already did.
- `listen` without a speech-to-text service names `--local` first (on this PC, no key, `wisply local get --only asr`
  once), then the Groq key or a LocalAI URL.
- `js` with `ReferenceError: x is not defined` and no backtick left in the code says the shell ate the backticks or
  `$names` and names '...' quoting or `js --file`; `tabs -f <number>` explains that tabs go by ref (`t3`) or title.
- `<cmd> --help` on a command the client runs (`uninstall`, `setup`, `doctor`, `update`) prints its help and never
  runs it; `exec` no longer hints `expect`.
- `uninstall help`, `uninstall -h --purge` and `doctor --fix -h` print the help too; a lone `help` word or `-h`
  anywhere before `--` counts as asking for help on a client command.
- `wisply help doctor` (and every other client command) answers in the client, so it works with an older daemon
  too; it said `unknown command 'doctor'`.
- A local model counts as busy only while a request really runs (`local-url <asr|llm> begin|done`, capped at 180 s),
  not for 10 s after any use, so speech-to-text followed by the language model no longer answers "busy".
- The local RAM limit follows the installed RAM (RAM/16, between 1 and 3 GB) unless `local_ram_mb` is set; the size
  guess of each model includes its runtime buffers, and `wisply local status` shows the limit and where it comes from.

## [3.8.1] - 2026-11-25

### Fixed
- The local speech-to-text server now detects the spoken language (`-l auto`) instead of falling back to English, so
  German and other non-English audio without a language hint is no longer translated into English. A `language`
  in the request still wins.
- While a game runs with `local_game allow`, only the local language model drops to idle priority. Speech-to-text
  stays at below-normal, so a spoken command no longer waits behind every busy process on the PC.
- `wisply go "play <song>"` plays songs with several words or punctuation on Spotify: the search link keeps every
  word, the play button matches without `!`, `?` or apostrophes, and a cold Spotify start gets up to 25 s with the
  search sent again every 8 s when Spotify dropped it.
- `wisply launch` and `app:<name>` targets no longer pick a browser tab whose title only mentions the app: a
  "… | Spotify - Brave" page is not Spotify.

## [3.8.0] - 2026-11-24

### Added
- `wisply go "<order>"` runs plain orders in one call without any model: `schreib Anna bin gleich da`, `erinner mich
  um halb 8 ans Essen`, `screenshot`, `öffne youtube`. German and English, typos, slang, polite forms, the verb at
  the end and its own time grammar (`halb 8`, `viertel nach`, `nächsten Freitag um 9`, `in ner halben Stunde`). It
  sends only when every name is clear and lists the matches otherwise; links need `--yes`. `--dry` shows the plan,
  `--list`/`--cancel` handle planned orders, `--teach` saves a sentence as a routine. Contacts live in
  `contacts.json`, match without case and umlauts, allow one typo from 4 letters on (only when exactly one contact
  fits) and learn the app on send. A 627-sentence corpus is checked in CI (100 %); a blind list of 30 new sentences
  went from 13 to 24.
- `wisply call ask "..." [--choices ja,nein] [--wait s]` rings your phone and waits for the answer: ntfy.sh by
  default (no account, rings through do-not-disturb, yes/no buttons), optional Telegram call, Discord webhook or the
  Wisply app. The answer can come from a button, a text, the voice call mode or `wisply call answer`, and works for
  every AI. An optional Claude Code hook rings only while you are away (`call away on`), with a minimum gap and quiet
  hours; `call schedule on HH:MM` adds a morning briefing.
- `wisply local get|status|stop|rm` installs a small local speech and language model (whisper.cpp + Qwen3.5-0.8B,
  pinned and sha256-checked). Both start on demand, stay under 1 GB RAM together and stop when idle or while a game
  runs. `call set understand=auto` uses it for answers the word rules can't place (`mach mal, aber erst morgen`,
  `die neuere`); if rules and model disagree the answer stays unclear instead of guessing. Doubt (`vielleicht`,
  `not sure`, `egal`) is never a yes, a firm no (`auf keinen Fall`, `bloß nicht`) wins unless a yes comes after it,
  and a model pick has to survive the choices in reverse order. `nicht discord` no longer counts as discord.
- The `wisply go` box (Ctrl+Alt+Space) helps while typing: a grey line under the text shows what Enter would do (the
  same logic as `wisply go --dry`, worked out on a background thread at most every 80 ms), arrow up/down walks the
  last 50 orders and Tab completes a contact name when exactly one contact matches.
- `wisply contacts scan` reads the Discord DM list and the WhatsApp Web chat list in the logged-in browser, read only
  (no clicks, no typing, no chat opened), and lists the chats that are not contacts yet; `--add` saves them with name,
  app and the Discord DM link. Groups are left out, so `schreib X` never hits a group, and existing contacts are never
  changed. `contact add` takes `dm=<link>`.

### Changed
- `wisply go --dry` takes 1.2 ms instead of 159 ms on the daemon side (200 contacts, 100 routines): contacts,
  routines, compiled `--teach` patterns and site hosts are cached and follow their files, so a hand edit counts on the
  next call.
- Shorter `go` help, usage, errors and dry lines; a message preview names the person once:
  `dry: message to Anna (discord): "hi"`.

### Fixed
- `wisply --help` shows the real version instead of `3.6`, and the `local` and `call` help name
  `call set understand=auto|off`.
- `wisply contacts scan` right after an update no longer fails with `no saved script routine "list-chats"`: looking
  up a shipped script writes the shipped routines first.

## [3.7.0] - 2026-11-24

### Added
- Session coach: the next AI in a project hears what went wrong in the last session there. Once a session has been
  quiet for 10 minutes Wisply counts, without a model, files read 3 times without an edit, the same error twice, code
  edited and never built or tested afterwards, and tool outputs over 20k characters, and keeps up to 3 hints per
  project. They show at session start (`Coach (last session): ...`) and in the MCP instructions, so Codex, Gemini and
  the rest get them too. Claude Code and Codex sessions are read; Gemini and Qwen session files store no folder, so
  their own sessions are not coached. `config coach off` turns it off.
- A wisply command that already failed gets a warning before it runs again. A PreToolUse hook (Bash) checks whether the
  same command failed in this session in the last 15 minutes and hands the AI the error and the fix that worked
  before. It only hints, it never blocks.
- `wisply todo tidy` finds to-dos that look forgotten and closes only the ones you name. Stale means a date in the text
  has passed (`bis 22.11.`, `deadline 2026-01-05`, `am 3.12.25`), untouched for 14 days, or `doing` for 7 days without
  a note; `waiting` ones are left alone. `todo tidy --done 3,7` / `--drop 4` close them, `todo undo` takes it back,
  and the session start adds `N look stale: wisply todo tidy` when there are any.
- `wisply doctor ai` adds a weekly report per AI (Claude, Codex, Gemini, Qwen): sessions, tool calls, failed share and
  tokens per session, this week against last week, and the most repeated errors. Codex rollouts are read as
  `.jsonl.zst` too.
- `wisply doctor ai --fix` repairs what is safe to repair: it quotes frontmatter values with `: ` in skills and agents
  that the AI would otherwise fail to load. A backup goes to `~/.wisply/doctor/backup`, `--undo` restores it byte for
  byte.
- `wisply memory slim [--dry|--undo] [--dir d]`: Claude loads its whole `MEMORY.md` at every session start, and most
  of it is one line per project that only matters when that project comes up. `slim` moves the project lines to
  `PROJECTS.md` next to it, leaves one pointer line and keeps a backup in `~/.wisply/archive`. When a prompt names a
  project, Wisply adds its line (up to 3, each once per session, word match only, no model). New project lines move
  over at session end, but only once `PROJECTS.md` exists. `--undo` puts everything back.
- `wait` timeouts name the page they are on and the closest matching lines; the first line stays the same.
- `press t29 Enter`, `type t29 ...` and `scroll t29` take the tab ref first and switch to that tab.
- A stale tab ref (`no tab t54`) is rescued: Wisply remembers which page each tab showed and uses another tab with the
  same page, or names the URL to open again.
- `no window chosen` lists the open windows with their refs, terminals last and marked; `press e12 Enter` explains to
  click the element first.

### Changed
- Lessons stay clean: one session counts once, a lesson expires after 30 days without a hit and two misses drop it.
  Only fixes with the same verb or a helper (snap, text, windows, tabs, scroll) and without element refs are learned.
  The existing lessons are tidied once by the same rules; the old table stays as `lessons_old`.

### Fixed
- `wisply doctor ai` no longer blames slow hooks on Wisply: it shows Wisply's own time from `log.jsonl` next to the
  whole hook time, so a slow shell, PC start or virus scan is named as such.
- `wisply doctor ai` counted connector cost as the sum of every tool list change; it now takes what a session really
  had loaded and reports the peak.
- Claude notes in the newer format (`metadata:` with an indented `type:`) get their real kind in recall instead of
  the wrong one; `MEMORY.md` and `PROJECTS.md` are no longer indexed as notes.

## [3.6.2] - 2026-11-23

### Fixed
- An update no longer fails with "the process cannot access the file" (os error 32) on Windows when wisply processes
  from two versions back still run, for example an MCP server of a Claude session that was open over two updates. The
  kept older program moves aside to `bin/*.old1` and later; every later setup removes those once nothing runs them.
  `wisply update --rollback` works the same way.

## [3.6.1] - 2026-11-23

### Fixed
- Updates install by themselves again. A downloaded update waited for 5 minutes without any wisply command, and
  with an AI or a watcher at work that gap never came (one real night had 4479 calls and not one 5 minute gap), so an
  update could sit downloaded for days. Now an update that has waited 6 hours installs at the next free moment: no
  command running, none in the last 10 s and no game. A command counts until it ends, not only when it starts.
  Wisply looks for a new version every hour instead of once a day and checks every minute whether it may install.

### Added
- The Claude Code plugin updates with the program. After a new version is installed Wisply runs
  `claude plugin marketplace update` and `claude plugin update wisply@<marketplace>`, hidden and with a 2 minute
  limit; new Claude sessions get the new skills, hooks and commands. The marketplace now pins the plugin to the
  release tag, so plugin and program always have the same version. A marketplace that is a local folder with another
  version is left alone and `wisply status` says why. Each version gets at most 3 automatic tries.
- The Codex plugin follows too: for an enabled wisply plugin from a git marketplace Wisply runs
  `codex plugin marketplace upgrade` once per version.
- `wisply status` has an `update` line (mode, the version that is ready and when it installs, last check, last
  result) and a `plugins` line with the version of each installed plugin.
- `wisply update --plugins` updates the plugins by hand and prints what it did.
- The notice after an update names up to three new things from this changelog.

## [3.6.0] - 2026-11-23

### Added
- `wisply learn`: Wisply learns a task that repeats with other values as a skill. The AI writes the script and a check
  once (`wisply learn "<task>"` prints the short how-to), `learn save` practices it right away with 3 dry runs that
  stop before the last real step, each one checked, all without tokens. When all pass the AI asks the user and
  `learn ok` makes it learned; from then on `wisply run <name> k=v` does the task in one call and checks the result
  after every run. A failure is kept as a one-line hint for the next AI. `wisply learn` lists runs, time against by
  hand and tokens saved, marks weak skills and names script routines that keep coming back.
- Four default skills on every PC, local and editable: `send-message` (WhatsApp Web, Telegram Web or a chat app; sends
  at once but only to an exact chat name, then checks the message is visible), `read-form`, `find-file` and `pr-ci`.
  A WhatsApp message took about 2 minutes of single steps before; now it is one call. A dropped default stays away,
  one you changed is never overwritten.
- `reply --exact` (only that chat, then waits up to 12 s until the message is visible) and `reply --dry` (types the
  text and clears it again).
- `wait ci` and `wait until` run inside code mode scripts.
- Session learning runs through a chain of models (`config memory_chain`, default `gemini,local`, presets `groq` and
  `openrouter` with their free models). When Gemini's free quota was used up, all learning stopped; one real queue
  held 213 sessions. Now a link that answers 429, a daily quota or an error pauses for the time it names (or 15 min,
  then longer each time, up to 6 h) and the next link takes over. Daily limits are counted per link, a prompt that is
  too large for a link is split smaller instead of failing, and `wisply memory` lists every link with its pause and
  asks today.
- `config memory_private "words"`: sessions whose project, folder, title or text has one of these words learn only
  with a model on this computer and are never sent to a cloud; a word of 4 or more letters also hits longer words
  that start with it, so `Konto` keeps `Kontoauszug` and `Kontonummer` private too. Without such a model they wait. The words stay in the
  local config; `wisply memory` shows only how many there are.
- `wisply ui` shows where each note came from and where it was used: the session that wrote it (title, project, AI),
  the model that learned it, its files and when, and which sessions got it at start, as a hint, opened it or found it
  in a search (the last 90 days, counted per kind).
- A Headroom page in `wisply ui`: tokens saved by squeezing tool output today, over 7 or 30 days or all time, per day,
  per tool and per action, how often the AI read a cut output again in full, hook time, errors and the biggest cuts.
- The Live page shows what is being learned right now (session, part, model), what waits, the last learned sessions
  with how many notes they added, the last error and the model chain.
- The Learned page lists the skills: state, runs and how many passed, time against by hand, tokens saved, defaults,
  weak skills and the last failure hint.

### Changed
- Headroom keeps command output that is data (script results, tables, lists where most lines differ) whole when it
  fits in about 1,500 tokens, instead of hiding its middle behind "... N lines". Over a week of real Bash output the
  AI had to load the full file again after 23 of 100 cuts, mostly for exactly these outputs, and every reload costs an
  extra turn that rereads the whole context (median about 2,400 tokens' worth). Replayed on that week, reloads fall
  from 18.6 to 8.9 per 100 squeezed outputs; Headroom saves about 21 % fewer raw tokens but clearly more once the
  extra turns count. Logs, build output and Grep results are squeezed as before.
- `wisply code` run outside any project (the home folder, a skill folder) used to stop with "no project here", which
  ended 5 of 9 such calls in the logs. It now answers from the project used last in the past 7 days, says which one
  in the first line and lists up to 3 others for `--project <path>`. An explicit `--project` that is no project still
  fails.
- After a compact, a session that runs outside any project (an AI started in the home folder) got "no project", the
  to-dos of every project and the newest notes of all, often the same title twice. The handoff now names the project
  from the files the session touched, the notes after the summary are first the ones that match the goal and the
  decisions of the handoff, then the newest of that project, each title only once, and the to-dos are only that
  project's.
- A learned routine is offered at most twice without being run (was 5). In one real set of 66 routines only 9 had
  ever run, while 10 had been offered twice or more. Reply words ("ja", "nein", "los", "weiter", "egal", "ok",
  "thanks" ...) and fillers ("machst", "muss") no longer end up in routine names and match words, so names like
  `discord-los` are gone, and a prompt that starts with a machine tag such as `<cross-session-message ...>` (a message
  from another session) no longer counts as typed by the user, so it neither gets an offer nor fills a routine's
  words; 17 of the 66 routines had words from such messages. A learned skill keeps its offer: it is offered with the
  values of the request filled in (`month=2026-11`) and the hint to run it instead of doing the steps by hand; in a
  live test the AI did the task by hand when the offer only showed `month=<…>`.
- On Windows, code mode files (`--file`, `read()`, `write()`, `glob()`) and `learn save --file/--check` understand Git
  Bash paths: `/tmp/x.js` is the temp folder and `/c/Users/x` is `C:/Users/x` (was read as `C:/tmp/x.js`).
- In code mode the output of `$` has plain `\n` line ends (Windows programs print `\r\n`, and a check that split on
  `\n` found no lines) and works like a string: `(await $\`cmd\`).trim()`, `.split()`, `.includes()` and the other
  string methods work on its stdout (they failed with "not a function").
- `learn save --file count.py` is refused with a `run.js` line to copy that calls the script
  (`return await $\`python count.py ${args.<name>}\``); a skill is code mode JavaScript, and the Python file was saved
  and then failed every practice run. `wisply learn <skill name>` shows that skill instead of a brief for a new one.
- An older `wisply` command that reaches a newer daemon with `codemode` is told it is older than the daemon and to run
  `wisply update` (it said "code mode runs in the wisply command itself", and a live-test AI tried four other ways).
- `learn save` removes the script routines that the test runs of the same code and of its check saved a moment
  before, so the next request runs the skill and `wisply learn` no longer lists them as "could become a skill". Running the
  code of a skill again in code mode says it is that skill.
- A saved script that fits a request worse than a learned skill is not offered next to it (a "where is this file"
  request got the counting script of the same folder, and the AI ran it instead of `find-file`).
- `learn save` keeps an about text that contains `=` (like "call: month=YYYY-MM"); only `name=value` pairs with a
  plain name are values now. The skill offer says to use the skill also for a small task (a live-test AI counted
  two small files by hand "because they are so small").
- A skill value the code gives a default (`args.root || "data"`, `args.app ?? "whatsapp"`) is optional: `learn save`
  practices without it, the offer leaves it out so the command is ready to run, `wisply run` does not ask for it, and
  the usage shows it as `[root=<…>]`.
- A relative `WISPLY_HOME` is made a full path at start, so the daemon, which runs in the home folder, uses the same
  folder as the command (it made `home/home` and kept running there).

### Fixed
- A newer `wisply` talking to an older daemon that was still running got "unknown command" for every new command and
  tried again and again (77 times in one session for `codemode` and `routine script`). It now says which version the
  daemon runs and names `wisply stop`; the next command starts the new daemon. Typos keep their usual hint.

## [3.5.1] - 2026-11-22

### Fixed
- `tabs -f <words>` with no matching tab printed "no tab matches" and still ended with exit 0, so a script took the
  first word "no" as a tab id and failed on `tab no` again and again (1,126 times in one log). It is an error with
  exit 1 now and names `wisply tabs --all`.
- `upload C:/path/file.png` without a ref uses the file field when the page has exactly one (10 calls in 4 sessions
  failed without a ref). With more than one field it says how many there are and how to pick one.
- `type` falls back to setting the value directly when the native value setter throws ("Illegal invocation", seen 9
  times) and takes that setter from the field's own window, so fields inside frames work too.
- A routine run under one second showed "0.0 s"; it shows milliseconds now (`12 ms`), from one second on as before.
- A first look at the data (a script that only reads the files) was saved as its own routine next to the script that
  then did the task. When a later script of the same session grows out of an unused one from the last 30 minutes, it
  replaces it, and the save line says which one it replaced.
- `routine show` and `routine run` take the name the way `routine list` prints it (`version word=`), not only the bare
  name.
- When a script stopped on a failed `$` or `wisply` call, "N calls finished and stay done" counted the failed call
  too. It counts only the calls that worked now.
- `wisply help` lists `wisply mcp`.

## [3.5.0] - 2026-11-22

### Added
- `wisply wait ci [--pr N|--branch B|--sha S] [--repo owner/name] [--timeout 30m]` waits for the CI of a commit and prints one
  `green`/`red` line: on red the failed job and its last error lines, shortened; a result notice with `=failure`
  counts as red. Exit 0, 1 or 2. `wisply wait until "<command>" [--every 5s] [--timeout 10m]` repeats a command until
  it passes and prints only the last output. An AI no longer polls `gh run view` or sleeps in loops while it waits.
- To-dos become one list for bugs, features, tasks and ideas (`SPEC-list.md`). `wisply ui` opens on it: table and
  board with drag and drop, a side panel per entry (markdown text, log excerpt, notes, history with undo), filters,
  "+ Entry", a strip with the AI sessions of the last 24 hours and a Warnings, Done and Suggestions tab. Status is
  open, in progress (with who), waiting (for a restart or for you) or done; priority high, mid or low. Every change is
  in the history and can be undone. `todo add --kind --prio`, `todo wait|undo`, `bug add <server> "text"` and `list`
  work for every AI through the command and MCP; the "next" lines of session notes come in as suggestions. With a
  local model (`memory_api`) Wisply tidies open entries every 30 minutes when no game runs: clearer titles, kind,
  priority and project, and duplicates are set to dropped with a note. Each change is marked "tidy" in the history
  and undoes with the entry; `config list_tidy off` turns it off.
- Server logs: with `config servers_file <path>` Wisply reads the errors of every server in that profile file every
  5 minutes (paused while a game runs, only new bytes). Errors and crash reports become bugs, warnings land in their
  own tab, the same error is one entry with a counter, Ignore mutes it for good, a restart finishes what waited for
  it and a done bug that comes back reopens. Each server can be switched off or get its own log path. Logins are read
  from the file at connect time and never copied, printed or shown; the window only sees server names.
- `wisply ui` has a Memory page (every shelf with counts, search, project filter, forget) and an Intelligence page:
  score, knowledge, lessons, routines and finished work over 7, 30, 90 days or all time as line and bar charts, with
  the week before and the best day.
- `wisply pupil watch <YouTube link>`: Wisply has Gemini watch a YouTube video and writes down what happens in it.
  `--mode steps` (the default) lists every action with its time, keys, menu path, typed values and code,
  `--mode summary` gives the gist with the main points, `--mode full` the gist and the steps; every mode names the
  notable sounds. `--focus "words"` narrows it, `--start` and `--end` watch one part, `--page N` reads on in a long
  answer. Only the link goes to Google, nothing is downloaded. The limit guard checks the free limits before
  anything is sent, an answer is kept and read again without a new request, and a model that is busy or used up
  hands over to the next one of the ladder, and the answer says so. Parts where nobody speaks are pointed out to the model, steps it could
  not read clearly are marked `unsure`. A video that does not fit in one request is refused with the longest part
  that does. Needs a free key in `GEMINI_API_KEY` or in `~/.config/watch/.env`.
- `wisply codemode`: code mode for every AI. The AI writes one short JavaScript and Wisply runs it in a sandbox
  (QuickJS, no network, no `require`): `` $`…` `` shell commands with safe quoting, `` wisply`…` `` for every wisply
  command, `read`, `write`, `edit`, `glob`, `sleep`, loops and `Promise.all` (up to 8 calls at once, 10 minutes at
  most). Only the result and `console.log` lines come back. Code comes as an argument, from `--file`, from stdin or
  through the new `code`, `yes` and `timeout` arguments of the MCP tool. Errors name the line, its source and how
  many calls already finished. Every step passes the deny and ask rules of Claude Code, Codex, Gemini and Cursor and
  the four risk classes; a risky step stops the script before it runs and the same code runs again with `--yes`,
  deleting inside the project passes. Code mode is the default for every task with more than one step: the skill,
  the start and the compact info say so, and three single calls within two minutes bring a tip, every time. On by
  default, `wisply config codemode off` turns it off. Measured: five checks over git, files and memory took 6 calls and ~674
  tokens one by one, and 1 call and ~155 tokens in code mode.
- Script routines: a code mode script that worked and made at least two calls is saved whole as a routine on this
  computer, once per script, named from the request. Values come as data: `--arg pr=100` (MCP `args`) is `args.pr`
  in the script, and `wisply run <name> pr=101` replays it in one call from every client and AI. Values from the
  request that stayed in the code (a month, a PR number) are saved as args, and the name and tags come from the
  request words the script really uses. The prompt hook offers it in the same project with the values of the new
  request filled in. A script routine that fails, or a corrected script for the same task in the same session,
  replaces the routine as a new version instead of a second copy. `--yes` is never saved, scripts with secrets are never saved, and unused ones go after 30 days
  (90 days from 5 runs on). `wisply routines` shows the tokens each routine saved, `wisply routine show <name>` the
  code, `wisply config codemode_save off` stops the saving.
- `wisply kit add <name> "what it does" --rust file.rs|cargo-folder`: kit tools in Rust. A `.rs` file is built with
  `rustc -O`, a Cargo folder with `cargo build --release`, once when added and again only when the code changes;
  `{exe}` stands for the built program. Without Rust installed the error says how to go on.
- Early session notes: a session that is still running gets a short note in the memory once it has two requests and
  enough text, so `wisply recall` finds it from another folder or AI right away instead of only after the session is
  learned. The note names the goal and the latest request and is marked as not summarized yet; it reads the
  transcript only and needs no model, and the learned note takes its place once the session is learned.
- `wisply pupil info <YouTube link>` and `wisply pupil captions <YouTube link>`: Wisply reads a YouTube video without
  watching it. `info` names title, channel, length, picture size, sound, spoken language, chapters and which text the
  video has. `captions` prints its subtitles (or, without any, the automatic captions of the spoken language) as
  short timed lines; `--start` and `--end` read one part, `--find "words"` shows only the lines that match. A long
  text stops at a limit and names the call that reads on. Details are kept for a day and the text for good, so a
  second call does not ask YouTube again. Needs `yt-dlp`; private, age-restricted, members-only, blocked and not yet
  started videos are named in plain words, with the next step where there is one. A `yt-dlp` on the PATH that ends
  without a word (a launcher whose Python is gone) is skipped for the next one that is found.
- `wisply pupil limits`: the first part of watching videos inside Wisply. It shows how much of the free limits is
  used today: requests per model of the ladder, YouTube video time, the speech service and the number of cached
  answers, with the time the day resets and any block after a rejected request. Settings live in
  `~/.wisply/pupil/video.toml`, counters and cache in `video.db` next to it. Nothing is sent anywhere yet: links,
  times, the cache and the limit guard are in place for the `watch` commands that follow.
- `wisply memory bench`: measures how well the memory search answers, so a change to it can be proven instead of
  felt. `bench freeze` copies the memory once, `bench run` asks every labelled question of
  `~/.wisply/bench/memory/questions.jsonl` against that copy and prints hit@1, hit@3, MRR, hits on outdated notes,
  wrong hints, answer size, time and the size of the start info, per class of question as well; `--vectors` adds the
  cached query vectors, `--hold` asks the hold-out part and shows sums only. `bench compare <old> <new>` takes two
  tags or result files, judges both with the labels of today on the questions both runs asked, counts won and lost
  questions and calls it a gain only with ten won and twice as many won as lost; `bench open` lists the hits nobody judged yet and the questions still without a good note, `bench judge`
  labels them. Runs without a model and without the daemon, the questions never
  leave the PC, and every result carries the commit it was measured on.
- `wisply peek <file|folder> ... [--head 10] [--outline]`: size, line count and one word of advice per file (`whole`,
  `parts`, `grep`, `skip`) for many files in one call, before any of them is read. Folders list their files and mark
  build output and dependency folders; `--outline` adds the functions and types with line numbers. Runs in the
  program itself, so it answers while the daemon is busy, and works through MCP for every AI.
- Reads skip files that are rarely worth their tokens: a whole read (Read tool or `cat file`) of a lock file, a
  minified file or source map, or a file under `node_modules`, `.gradle`, `__pycache__` or the `target`/`build` folder
  of a project comes back as one line with the line and token count. Reading it again returns all of it, ranged reads
  and files edited in the session stay whole, and `wisply more <ref>` has the text. A file so long that the AI's own
  read tool already cut it counts as a whole read too, and the line names both counts. A jar, class, exe, archive or
  other binary file dumped as text becomes one line with its size. `~/.wisply/headroom/junk-off` turns this off.
- `more` works through MCP as well (it used to answer "unknown command" there).
- `wisply kit`: tools the AI builds for itself. `kit add <name> "what it does" [--file script] -- <program> [args]`
  keeps a command, with an optional script, in `~/.wisply/kit/<name>` for this user; `kit run <name> [args]` runs it
  from every session and every AI (CLI and MCP), `kit`, `kit show` and `kit rm` list, show and remove. `{1}`..`{9}`,
  `{all}` and `{file}` stand for the arguments and the saved script. Two sessions saving at once cannot break a tool.
- `wisply skill`: finds, builds, checks and installs skills for every AI on the computer. `skill find <words>` looks
  through the skill folders of Claude, Codex, Cursor, Gemini, Antigravity, LM Studio and `~/.agents` first and on
  GitHub with `--web` or when nothing is there (repositories in `~/.wisply/skills/sources.txt` are searched too);
  `skill new` explains what a good skill needs and builds one from a name, a description and a text file;
  `skill add <folder>` and `skill get <owner/repo/path>` take an existing one; `skill check <folder or name>` says what is
  wrong or could be better; `skill rm <name>` removes only what Wisply installed.
- The status line shows how far the task is: a coloured bar with the percent, the steps done, the step in work and
  the last tool, like `task [====------] 40% 2/5 Running the tests › Bash cargo test`. The plan comes by itself from the
  plan tools of the AI (TodoWrite, TaskCreate and TaskUpdate, `update_plan`) through the post hook. Every AI can
  also say it: `wisply progress 3/8 "what it is doing"` or `wisply progress 40`. `wisply progress show [--color]`
  prints the field for a status line of your own, `progress clear` empties it and `statusline set progress off`
  hides it. The note about the last tool keeps the tool name and a file name, a host or the first words of a
  command: no arguments, no `NAME=value`, no folders; the AI's own `wisply progress` call is not noted. It lives
  per session in `~/.wisply/progress` and is removed after three days.
- The AI works alone and asks the user only where it matters: a tool or skill script that deletes or overwrites
  files, loosens what an AI may do, touches money, accounts, keys or uploads, or sets up autostart or runs code from
  the internet is refused with "ask them first" until the call is repeated with `--yes`. The same holds for a skill
  from the internet that brings scripts or hidden text, and for one that would overwrite a skill another tool
  installed.
- Earlier auto-compact, off by default: `wisply config compact 250k` (or `wisply setup --compact 250k`) writes
  `autoCompactWindow` into Claude Code's `settings.json` and names any `CLAUDE_CODE_AUTO_COMPACT_WINDOW` or per-model
  window that would override it; `compact off` removes it. `wisply doctor ai claude` gets a `context length` row: the
  share of requests above 200k and 400k context and what 250k would have saved, from your transcripts. The
  `PreCompact` hook now writes a handoff (goal, latest request, decisions, open to-dos, last errors, changed files)
  from the transcript tail without a model, and `SessionStart` after a compact hands it back. The two-week 250k
  against 400k comparison is in docs/compact-ab.md.
- `recall` ranks by how many of your words a note really contains (title counts more than body), folds near-identical
  notes into the best one, favours recent notes (half-life 45 days), and shows the sentence that matches instead of the
  start of the note. It also lists matching open to-dos first, so "Lighting loeschen" finds the to-do. Default 6 lines
  instead of 8 and a shorter footer: about 30% fewer characters on 15 real questions, all 15 right notes in the top 3.
- `code callers` groups calls per function and shows tests last; the name search behind meaning questions strips plural
  endings, weighs rare words higher and also reads file paths; the file list is cached for 3 seconds, so a repeated
  `wisply code` answers in about 160 ms instead of 225 ms.
- `wisply pc`: an optimizer for Windows, macOS and Linux. `pc` gives a score from 0 to 100 with the 3 biggest slowdowns
  and a numbered fix for each; `pc fix <n|all>`, `pc clean [--dry]`, `pc startup [off|on <n>]`, `pc game`, `pc
  afk|play|auto`, `pc net [host]`, `pc disk`, `pc updates`, `pc on|off`, `pc log [n]`. The daemon watches every 5 seconds
  (new crate `wisply-pc`) and warns by system notification about RAM above 85 %, fast growing programs, CPU above 80 %
  and a busy disk, naming the program. With `pc on` it lowers priorities of builds and agents and runs a game mode
  (restored exactly, also after a daemon crash), gives memory back and cleans temp files, caches, old build folders
  and logs with a protection list (Minecraft, open projects, `build/libs`, secrets, documents). Closing programs and
  switching autostarts off always need a yes. The status line gets a `pc` field.
- `wisply doctor ai [tool]`: the measuring half of Claude Code's `/doctor` for every AI CLI it finds (Claude
  Code, Codex, Gemini, Qwen, OpenCode, Cursor, Continue), read-only and without a model. It checks the install,
  that settings and config files parse (JSON and TOML, with line and column), instruction files and their size,
  skill frontmatter, agent name collisions and the configured MCP servers. For Claude Code it also names unused
  skills, plugins and MCP servers, slow hooks and hook timeouts, ranks denied tool calls and checks the default
  permission mode. `wisply doctor` shows whether the Wisply status line is set up. `/wisply:doctor` runs both.
- `wisply headless start|stop|status|install`: a browser without a window for servers and CI. `install` downloads
  Chrome for Testing, `start` launches it with the extension and its own profile and waits until it is connected.
  `scripts/ci-browser.sh` now tests it on Windows, macOS and Linux.
- `wisply statusline`: a status line for Claude Code that comes with Wisply. `setup` turns it on, `wisply statusline
  on|off` (or `/wisply:statusline`) switches it, `set <segment> on|off` picks what it shows. It shows git branch with
  `*` for changes and `↑2 ↓1` for ahead/behind, the GitHub pull request of the branch with its checks, model, effort,
  context bar, tokens and the 5-hour and weekly limits. Git and GitHub state is fetched in the background and cached,
  so drawing the line never starts a program. A status line of your own is never overwritten without `--force`, and
  `off` brings it back.
- Automatic updates: the daemon checks the newest stable release once a day, downloads the archive for the system,
  checks its SHA-256 against `SHA256SUMS.txt`, and installs it through `setup` run by a helper once no command came for
  5 minutes and no game runs. The helper restarts the daemon, requires it to answer as the new version and otherwise
  puts the kept programs (`*.old`) and the extension back. `wisply update [--check|--rollback]`, `config update
  auto|notify|off` (default `auto`), result and new versions in the start info. See `SPEC-update.md`.
- `wisply think`: critical thinking without AI. A run keeps goal, criteria, ideas, checkpoints, measurements and
  lessons; `scan` checks code (Rust, Java/Paper plugins, Python, JS/TS), web (alt text, contrast, viewport), texts
  (broken links, repeated words, long sentences), images (size, PNG recompress) and skills, with the packs that fit the
  project and the person, plus the user's own rules read from CLAUDE.md and Claude memory. `fix` repairs what is
  safe, proves it with the build and reverts when it breaks; `round` locks until criteria, baseline, idea goal and
  review are done; `blind` puts two versions side by side in the window (Blind page).
- After every Edit or Write the hook names new weak spots in that file (`~/.wisply/think/quick-off` turns it off).
- `Store::recent_cwds` gives the folders recent sessions worked in, used for the person profile.
- `wisply research "words" ["other words"]`: asks 10 search engines and sites at once, reads the best pages, ranks
  their passages without any AI model and returns a short report with links and what several sources agree on.
  Two rounds by default (the second searches with terms found in the first), `--quick`, `--deep`, `--site`.
  Reports are saved to the vault (`Research/`) and found again by `recall`.
- `wisply pupil ...`: the local video and picture model (Pupil) and its ear now run inside Wisply. `pupil watch`, `ask`,
  `chat`, `bench`, `status`, `game` and the rest behave as before, `pupil hear <video>` turns speech and sounds into
  text. Settings live in `~/.wisply/pupil/pupil.toml` and `hear.toml` (or `PUPIL_CONFIG` / `PUPIL_HEAR_CONFIG`); sound
  tagging loads the ONNX Runtime named by `runtime` in `hear.toml` instead of building it in.

### Fixed
- `fill Name=Ada Test` without quotes, and so every `fill` step inside `do "fill Name=Ada Test; click Send"`, stopped
  with `fill wants Label=value pairs` because the value was cut at the space. A word without `=` now continues the
  value before it. In four of four test sessions the AI wrote exactly that call and had to repeat the steps one by one.
- Setup and `install` left reference files of an older skill in the skill folders of the AI apps. Markdown files in
  `wisply/references` that the new skill no longer has are removed there; other files stay.
- The test of the channel ledger failed when the clock moved to the next second between its two steps (`1 s ago`
  instead of `0 s ago`, seen once on the Windows runner). It now passes the time in, and also checks the minutes.
- A `brain.json` with a wrong shape (a page without its element list, a list where a table belongs, a short entry)
  made every command that learns from a page fail. The file is now mended when it is loaded: broken parts are
  dropped, the rest is kept.
- `wisply think` no longer stops with a panic when the `state.json` of a run is not a table; it names the run.
- A learned routine with a very long step no longer builds the same pattern again on every compare, and a step too
  long for a pattern counts as different instead of stopping the command.
- Setup in Edge: when the browser ignores `edge://extensions/` on its command line (Edge on the Windows runner does),
  Wisply types the page into the address bar. On a narrow window it opens the side menu to reach the developer switch
  and closes it again, and it takes the folder dialog from any process, waiting up to 25 s for it.
- State files are replaced in one step (write next to the file, then rename), so a crash or a second session can no
  longer leave half a `config.json`, `sessions.json`, routine, to-do list or MCP entry of another AI app behind.
- Two hooks of one session finishing at the same moment no longer lose a remembered read, and a read is written to the
  session table once instead of twice.
- `wisply hook` and `wisply suggest` give up after their own short deadline when the daemon is busy instead of
  holding the AI's tool call for up to 12 s; `hook post` stops reading its input after 64 MB or 2.5 s.
- The MCP server starts the 3.x daemon itself and only hands a command to an old 2.x install when there is one; on a
  computer without Wisply set up it says so instead of failing without a reason.
- `wisply think diff` no longer shows a changed file as unchanged when its start backup is gone: it names the file,
  compares it with the last git commit and warns; `think revert` and `think restore` refuse before touching anything
  when a saved copy is missing, and `think start` says which files it could not save.
- Agents page as a web page: tile grid grouped by project, filter chips, search, sort, header with running / waiting /
  done / failed counts, limit, free RAM, build queue owner (`agents_lock`) and game mode; detail view with live output,
  the agent's `RESULT.md` (`agents_work`, masked), reply and a two-click stop. The phone server serves the same page
  at `http://<host>:47999/` (shell files only, data still needs the pairing token; `mobile pair` prints a `web:` link).
  Animations use transform and opacity and respect `prefers-reduced-motion`. New: `agents status`.
- Fix: `claude` output larger than the pipe buffer (long `claude logs`) no longer stalls for 30 s.
- `wisply secure` grew into a defensive check of your own things: severity (high/medium/low) and a one-sentence fix on
  every line, `--json`, more dangerous patterns (unsafe deserialization, path traversal, weak crypto, CORS `*`, debug
  on, shell commands from input, Electron isolation), Discord webhooks and database passwords, key files and missing
  `.gitignore` entries, pnpm/yarn/Gradle/poetry lock files for the OSV.dev check, and jars (plugin.yml, configs, class
  strings), APKs (manifest: debuggable, cleartext, exported; keys in code), exe and Electron `app.asar` files.
- `secure allow <domain>` plus `secure <domain>`: passive web check of allowed sites only (HTTPS, redirect,
  certificate acceptance, security headers, cookie flags, exposed `/.env`, `/.git/HEAD`, backups, source maps,
  directory listings, mixed content), one request per second, never follows a redirect to a site that is not allowed.
- `secure fix [--with claude|codex]` writes FIX.md, creates `secure/fix-<date>`, lets the AI fix the list, checks again
  and reports before/after; it never commits or pushes. `config secure off` switches the whole command off.
- `wisply pc` disk guard: every hour the daemon checks the system drive. Below 40 GB free (`disk_clean_gb`, with `pc on`)
  it cleans only safe things: temp files older than a day, package caches (npm, pip, cargo, gradle, Maven versions unused
  for 60 days), build folders untouched for 30 days (skipped when git-tracked or in a worktree with unmerged commits)
  and browser caches while the browser is closed. Below 25 GB free (`disk_warn_gb`) a system notification names the
  biggest folder. Files with hard links, `~/.wisply` (except `out`), `~/.claude`, `.minecraft`, Documents and Desktop are
  never touched, and nothing is deleted while a game runs. `pc disk` now lists the biggest folders with GB and ideas to
  move them to another drive (junction on Windows, symlink on macOS/Linux; printed, never run). Categories switch off
  with `clean_kinds` in `~/.wisply/pc/config.json`; the log shows every deletion and each guard run.
- Big-file view, checked live with Haiku: constants (`NAME = ...`) are in the outline, look-alike lines fold into one (`L36-L868 105x, every 8 lines: ...`), the hint names Read with offset/limit and Grep first. A 249-line test file comes back as 2.6k instead of 7.4k characters (full 14.7k), and Haiku found a mid-file value in one read.
- Builds can live outside the repo: `WISPLY_SOURCE` points setup at the source folder (used by the setup test).
- Read dedupe in the `hook post` hook: an unchanged, already-read file range comes back as a one-line stub with a
  `wisply more` ref; whole-file `Read` and `cat file` views of 150+ lines / ~3k+ tokens come back as head, outline
  and tail. Edit/Write and PreCompact clear the per-session table; `Write` on a known file adds an "use Edit" hint
  (new `PreToolUse` and `PreCompact` entries in `hooks/hooks.json`). `~/.wisply/headroom/reads-off` turns it off.
- `wisply agents`: one table of every Claude session (`claude agents --json --all`) with name, folder name, status
  (`running`, `waiting`, `done`, `limit`, `error`), time, tokens, estimated cost and the last line with keys, tokens,
  mail addresses and paths masked. Also an Agents page in `wisply ui`, an `agents 2 run 1 wait` field in the status
  line and a line in `wisply status`.
- Limit guard: the daemon reads "usage limit reached" / "hit your limit" with the reset time and, two minutes after it
  and never while the game mode runs, continues every background session the limit stopped exactly once
  (`claude --bg --resume <session> "weiter"`). Sessions that did not run are never started. Events go to
  `~/.wisply/agents/guard.log`; `config agents_resume off` and `config agents off` switch it off.
- Events `done`, `waiting`, `limit`, `resumed` and, from other tools through `wisply notify event <kind> <title>`,
  `ci_red`, `ci_green`, `disk`: a Windows notification that never takes focus (`config agents_notify`) and the
  `/v1/events` stream.
- `wisply mobile`: the phone API of the Wisply app (`pair` with QR code and PNG, `list`, `revoke`, `status`, `on`,
  `off`). It binds only to localhost and Tailscale addresses (never `0.0.0.0`), needs a per-device token (only its
  hash is stored), allows 20 requests per second per token, answers `401` without a valid token and takes pairing
  codes once within 10 minutes. Config: `phone_api` (off until the first `mobile pair`), `phone_port`, `phone_bind`,
  `phone_tailscale`.
- `SECURITY.md` named a `doctor --offline` switch that 3.0 does not have, and said nothing leaves the computer
  unless asked. It now lists what does: the daily update check on GitHub (off with `wisply config update off`),
  the package names and versions `wisply secure` sends to osv.dev (not with `--no-deps`), the search words of
  `research`, and the downloads of `doctor --fix`.
- `wisply memory learn` answered "learning N sessions in the background" while a game ran and the model was on this
  computer, although nothing is learned until the game ends. It now says that the sessions wait and why, and `wisply
  memory` shows `learning waits: <game> runs`.
- `wisply secure <url>` counted its one-second gap from the start of the last request, so after a slow answer two
  requests could reach the site less than a second apart. The gap now starts when the answer is in.
- The hand-run media measurement (`cargo test measure -- --ignored`) looked for the Wisply folder through
  `USERPROFILE` only, which macOS and Linux do not set. It now uses the same lookup as everything else.
- `wisply config <switch> maybe` (any word that is not on, off, yes, no, true, false, 1 or 0) switched the setting
  off and said so with exit 0. It now changes nothing and answers `err: <switch> is on or off -> try: wisply config
  <switch> on`.
- `wisply log abc` printed the whole log; it now says that `log` takes a number of lines.
- `wisply keys rm` without an app showed the example for `keys add`, and the to-do help named a `todo` word that
  does not exist (it is `open`).
- The window showed an empty page for a link with a broken percent sign (a note link like `#/t/50%`). Such a part
  is now taken as it is written.

### Changed
- The skill every AI reads is smaller and sorted by topic. The description that sits in every session went from 431
  to 250 characters, and the two large reference files (15.1 KB and 11.2 KB) became seven small ones of 1.8 to 5.2 KB
  (apps, chats, video, routines, memory, web, system), so an AI that needs one detail reads a third of the text at
  most. Measured with twenty headless sessions of a small model on five tasks: 10 of 10 solved with the new text, 8
  of 10 with the old one, about the same cost (0.065 against 0.068 USD), and no session opened a whole reference file
  where one with the old text read all 15 KB. A test keeps the sizes in check.
- The graph in `wisply ui` no longer stutters on big graphs: focusing, hovering, dragging, zooming, the filters and
  the time slider touch only the nodes that change instead of every node, and the highlight is drawn by a small second
  layer. Edges and names now stay visible while a big graph moves.
- The graph in `wisply ui` is laid out at once instead of settling: every group gets its own place, groups that share
  many notes sit side by side, a note without a group joins the group it links to most, links inside a group take its
  colour and links between groups are fainter. Names of the most connected nodes and around a focused node no longer
  overlap, the graph no longer sits under the time slider, the counter says how many nodes are shown out of how many,
  the legend can list every group, and small windows hide the hint box.
- Every error for a wrong command or value says what to try: `headless`, `statusline`, `statusline set`, `update`,
  `progress`, `dialog`, `install` and the MCP answers for a blocked command, a missing setup and a busy daemon now
  end in `-> try: ...` like the rest, without the word `usage:`, and an unknown word is shown in quotes everywhere.
  Through MCP an unknown tool name is answered with the name of the only tool.
- The extension describes itself as a tool for any AI agent, not for one product.
- `wisply doctor ai claude` now lists what costs tokens in every request, with tokens per request and per day (read only, nothing is changed): MCP servers and claude.ai connectors and skills without a call in 14 days, skill descriptions over 250 characters, skill bodies over 3k tokens, CLAUDE.md and MEMORY.md files over 2k tokens or with lines over 120 characters, leftover claude-mem, context-engine and graphify hooks, and Wisply slash commands without `disable-model-invocation`. Transcripts are summed once per file and cached in the Wisply home, a repeat run over 200 transcripts takes well under a second. The six Wisply slash commands now carry `disable-model-invocation: true`, so the model no longer lists them in every request.
- Headroom now also shortens outputs under 60 lines and 4,000 characters, and results of the Grep, WebSearch and
  WebFetch tools (`hooks/hooks.json` matcher). The limit is a character budget (1,200; 2,000 for logs) instead of a line
  count: lines over 340 characters are cut to 300 with the full text one `wisply more` away, grep/rg output is grouped
  by file (path once, at most 6 hits per file, `+N more`), and web text loses cookie, sign-in and footer lines,
  repeated lines and `utm_` parameters. Error lines are never dropped; short dense output (`git status`, listings) is
  untouched. On 57 made-up outputs the text shrinks by 58% (125,051 to 52,859 characters, a median of 0.02 ms per call).
- `wisply.exe` is now a small client (3 MB instead of 19 MB) for `status`, `recall`, `code`, `more` and the hooks
  (`hook post` included): a call takes about 10 ms instead of about 108 ms, because Windows spends ~100 ms starting a
  large exe before `main` runs. Output and exit codes are byte for byte the same. The big program is `wisply-full`
  next to it: the daemon and every other command (`setup`, `update`, `mcp`, `think`, `statusline`, ...) run there, as
  does any call while the daemon is down. Setup and the self-update place both programs (a 3.0 install with one exe
  updates as before); if `wisply-full` is missing `wisply` says so and points to `wisply setup`. The single
  `wisply.exe` on the Releases page is still the full client.
- `wisply code "what it does"` works without any model: names are split (camelCase, snake_case), words are stemmed, a
  built-in list of code synonyms (save, write, store, persist / strip, remove, scrub / secret, key, password, token /
  changed, modified, dirty) widens the question, and the words of the function body, strings, signature and path count
  with a lower weight (BM25 over the symbols, kept in memory). Questions that used to fall back to plain name matching
  now land on the right function in the first three hits. The map no longer embeds symbols in the background.
- `wisply code` does no file work per question: the file check runs every 3 seconds at most and `roots.json` is
  written once a minute.
- `wisply recall` copes with typos (fuzzy match against the note words), mixed German/English questions (small
  built-in word list) and weights covered words per group instead of per word.
- `headroom` is several times faster. Lines are no longer copied one by one, the template of a line is only built when
  a kept or repeated line needs it, the error-word check skips lines that cannot match, numbers and JSON strings take
  an ASCII path, and the hook reads its input once, squeezes without a thread for normal sizes, hashes the full
  output eight bytes at a time, writes the log after the answer is out and no longer checks the folders on every
  call. What is cut and what is kept stays the same. `cargo test -p wisply-squeeze --test bench -- --ignored
  --nocapture` and `cargo test -p wisply --test hook_speed -- --ignored --nocapture` measure it.
- Session notes cost about 4 to 10 times fewer model tokens: the transcript is condensed harder before the local model
  sees it (no tool calls except edits and git/PR commands, no code blocks, no "let me ..." narration, repeats gone),
  the prompt is shorter with a fixed format, the model gets the titles of notes it already has so it does not write
  them twice, and sessions without edits and with a single message are skipped.
- "merk dir ..." / "remember ..." understands more phrasings (denk dran, vergiss nicht, don't forget, keep in mind,
  note that, ...), drops leftovers like "dass" or "that" and stores a clean sentence.
- More secrets are cut out before anything is stored: Anthropic, Stripe, Google, npm, GitLab, GitHub fine-grained and
  Discord bot tokens, Bearer and Authorization headers, Discord/Slack/Teams webhook URLs, passwords in URLs, private
  key blocks, "Passwort ist ...".
- `frames`, `watch` and `shot`: fewer image tokens, faster. Contact sheets now fit the model's 28 px token grid
  (no second resize, no empty cells, bigger tiles when there are few), near-identical scenes are dropped instead of
  padding the sheet to the full count, and `shot` sizes snap to whole tokens (1024 px wide became 1008). Video frames
  come from one ffmpeg call per batch instead of one per frame, and screen text is read on four frames at once.
- Headroom v2: about 38% fewer characters than before on 24 real and generated outputs (cargo, Gradle, Maven, npm, tests,
  server logs, JSON), every error and warning line kept, 7 ms at most per output. Head and tail grow with the output,
  progress bars and download lines are dropped, framework stack frames and similar lines are folded, summaries always
  stay, and "0 errors" no longer counts as an error. The full output is still saved and `wisply more` works as before.
- The repository is now `QDHShamiro/Wisply` (old links redirect). The crates are `wisply`, `wisply-ui` and
  `wisply-core`, `wisply-memory`, `wisply-proto`, `wisply-code`, `wisply-squeeze`.
- CI: a `v3` run now ends red when one of its steps failed, instead of green with the failure only in the result
  note. On Windows, Edge is closed after the setup step so its tabs no longer mix into the selftest.
- Window web packages: TypeScript 7.0.2, marked 18.2.0, sigma 4.0.6.
- Rust packages on their newest versions: base64 0.23, sha2 0.11 and 42 updates in `Cargo.lock` (among them
  html5ever 0.40, selectors 0.41, tree-sitter-language-pack 1.25, ureq 3.5.1, wry 0.57.2). Workflow actions:
  checkout v7 in the registry workflow, download-artifact v8 and setup-node v7 in the release workflow.
- No code file is longer than 500 lines any more. The extension's `background.js`, `actions.js`, `page.js` and
  `page-act.js` are split into eleven files (new: `pagecall.js`, `media.js`, `tools.js`, `read.js`,
  `page-media.js`, `page-snap.js`, `page-read.js`), the window's `app.css` into `app.css`, `glass.css` and
  `agents.css`, and three routine tests moved from `tests/daemon.rs` to `tests/routines.rs`. Same code, only
  moved.
- The user's home folder is looked up in one place (`wisply_proto::user_dir`) instead of six copies.
- The timing test for reading a long transcript takes the best of three reads, so a busy computer no longer fails
  it (limit unchanged).

## [3.0.1] - 2026-10-31

### Fixed
- Moving from `~/.lighting` to `~/.wisply`: the browser host could restart the old daemon between setup stopping it
  and forwarding `~/.lighting/bin`, so the extension kept talking to the old folder. Setup now puts Wisply into the
  old bin first, stops the old daemon through the kept old program, then copies.
- A browser that loaded the extension from `~/.lighting/extension` now gets the new one: that folder becomes a link to
  `~/.wisply/extension` (the old files stay as `extension.old`).
- Setup and uninstall name `WISPLY_BIN`.

## [3.0.0] - 2026-10-31

Lighting is now **Wisply**, rewritten in Rust as one program. Same commands, same extension protocol, no Python.

### Added
- One binary for client, daemon, MCP server, native host, setup and self-test; a window (`wisply ui`, wry) with
  projects, notes (editor with wikilinks and backlinks), to-dos, search and a graph of notes and code per project.
- Headroom: a PostToolUse hook shortens long Bash logs and JSON to their important lines before the model reads
  them, keeps the full text in `~/.wisply/headroom/out` and leaves every tenth session untouched as a holdout. A
  file `~/.wisply/headroom/off` turns it off.
- `type focused "text"` and `click focused` on web pages use the field that has the focus.
- `click @957,695` clicks a point that `read` printed (a bare `957,695` only when no element has that text).
- `tabs` lists Wisply's tabs and the tab in front of each window; `--all` or `-f` lists every tab.
- `press ctrl+w` closes Wisply's tab, `ctrl+tab`/`ctrl+pagedown` move Wisply's target tab, `ctrl+t` and other
  browser-only shortcuts say how to do it instead.
- A click through UI Automation that makes an app jump to the front puts the previous window back and says so.

### Changed
- New name: Wisply. The program is `wisply` (`wisply-ui`, `wisply-task`), the data folder `~/.wisply`, the plugin,
  skill and MCP server `wisply`, the browser host `dev.qdhshamiro.wisply`. The extension keeps its ID. Until 3.1
  `lighting` still works as a second name of the program, the MCP tool answers to both names, `LIGHTING_HOME` still
  works, and setup copies `~/.lighting` to `~/.wisply` once (programs and caches excluded, the old folder stays) and
  puts the new program into `~/.lighting/bin`, so older hooks and sessions keep working.
- Hooks and the MCP server start `~/.wisply/bin/wisply(.exe)`: setup sets `WISPLY_BIN` in `~/.claude/settings.json`,
  `.mcp.json` falls back to the plugin folder. The plugin folder carries no programs any more; `/wisply:setup`
  downloads the client from the release and checks its SHA-256.
- `wisply claude "task"` hands the task to Claude at start instead of typing it into the new tab: no focus needed,
  and `; & | ^ % " < >` arrive unchanged.
- Setup stops a daemon that still runs the old build.
- A git worktree counts as its main repository's project in the memory.
- No new wiki drafts while 30 wait for a yes or no; the start info says so once a day.
- The start info lists project notes before global ones and, without a project, only says how to list to-dos.
- A session without a tab is told which tab is in front (`wisply tab t42 uses the tab in front (...)`).
- The local learner waits longer after each rate limit (60 s up to 10 min) instead of retrying every minute.
- URLs in `tabs` and links hide secret query values (`token`, `code`, `sig`, `key`, `password`, ...) as `***`.

### Removed
- The Python package, the 2.x client (`client/`), `requirements.txt`, the Python tests and the 2.x workflows.

## [2.0.0] - unreleased

Built from 1,831 failed commands in the log since 1.1.0: most came from a few loops that kept hitting the same wall.

### Added
- Memory: Lighting remembers across sessions, on this PC only. `remember "fact"`, `recall "words"` (words and meaning
  mixed, one line per note, `recall 42` in full), `forget 42`, to-do lists (`todo add "task" --list x`,
  `todo doing|done|drop 12`, `todo note 12 "..."`). A session starts with a summary of about 500 tokens (open
  to-dos, the last sessions, what the user asked to keep). "merk dir ..." or "remember ..." in a prompt is saved by
  the hook at once, and up to 2 notes of the same project that clearly fit a prompt are named. Finished sessions are learned in the background by
  a local model: Lighting downloads llama.cpp, Qwen3.5 (4B, or 2B under 12 GB RAM) and Qwen3-Embedding with
  checksums, runs them at low priority and never while a game runs (full screen, Minecraft, Steam and Epic games).
  Any OpenAI-compatible server works instead (`config memory_api`). `memory import claude-mem` moves notes, session
  summaries and open to-dos over. `lighting.exe` and the extension carry the Lighting icon.
- Lighting never takes the screen from the user (Windows): no window comes to the front, the cursor does not move,
  not even out of a full-screen game. Clicks, typing, keys and the wheel go to the app window in the background as
  window messages; Ctrl+A/C/V/X/Z work there too, other shortcuts say they need the window in front. Launched apps
  and the self-test windows open without taking focus, and if an app grabs it anyway Lighting gives it back.
  `config focus away` allows the old way while the user has been away for a minute, `config focus idle` always.
- `lighting voice` (Windows): an AI joins a Discord call when the user asks (`voice join "Friends"`), hears with Groq,
  answers with Gemini and speaks with edge-tts through VB-Cable. It always says that it is an AI and listens, leaves
  when someone says "KI raus", keeps no transcript of the others and uses a persona only in the call it was written for.
- `lighting watch <link|file|e40>`: Claude watches a video in one call. The first answer is an overview: title,
  length, chapters, the speech (captions first, else speech-to-text) as a skim with times, the text on screen and
  12 scenes in one image (~50 image tokens per scene instead of one image per frame). On YouTube the scenes come from
  the preview images, so nothing is downloaded or played. `--from 4:05 --to 6:00` looks closer (denser frames, all
  speech there), `--at 1:23,2:45` gives those exact frames large enough to read code, `--text` reads the screen text
  from the real frames, `--full` prints all speech. Works for links (yt-dlp), video files (ffmpeg, which Lighting
  installs when missing) and videos on any page; results are kept for 24 h, so the next question about the same video
  answers at once.
- macOS and Linux (X11) work like Windows: desktop apps through the accessibility APIs (AX, AT-SPI) with OCR as a
  fallback, windows, keys, video of one window, a Unix socket instead of the named pipe, native host manifests per
  OS, the process list without `tasklist`, and `uv` installs itself. A Rust client is built for macOS (universal),
  Linux x64 and Linux arm64. Every push is tested on GitHub's macOS and Linux runners.
- `lighting phone ...` controls an Android phone over adb: `devices`, `snap [-f x]` (the screen as `p1`, `p2` refs;
  a settings row with a switch shows as one `checkbox` and a tap hits the switch), `tap`, `type`, `key`, `swipe`,
  `shot`, `launch`, `open`, `apps`. `phone setup` downloads Google's platform-tools.
- `lighting.mcpb`, a one-click bundle for Claude Desktop, and an entry in the official MCP registry (`server.json`),
  both published by the release workflow.
- Lighting is licensed under Apache-2.0 (was MIT), with `NOTICE`, `TRADEMARKS.md` (name and logo stay reserved) and
  `SECURITY.md`.
- `routine schedule <name> daily 08:00` (or `weekly mon 09:30`, `hourly`, `every 30m`) runs a routine on a
  schedule through the Windows Task Scheduler, launchd on macOS or a systemd user timer on Linux, without a window;
  `routine schedules` lists them, `routine unschedule <name>` (and `routine rm`) removes them.
- `lighting install antigravity`: Lighting's MCP server and skill for Google Antigravity (IDE, app and CLI share
  `~/.gemini/config/mcp_config.json`; older config and skill folders are updated when they exist).
- The brain: Lighting learns on this PC which controls are used on each page and app (it starts from the recorded
  episodes). On known pages `open`, `snap`, `back`, `forward`, `reload` and app snapshots show only those (up to 15,
  `config snap_top`) plus notes and alerts, with one line saying how many are hidden; `snap --full` shows all.
  github.com/QDHShamiro/Wisply went from ~450 to ~117 tokens.
- Self-correction when it is sure: a ref that is gone after the page changed is retried once by its role and name
  (only if that element is still there once), and a name that missed is replaced by the one that worked right after
  the same miss twice before (once: the error names it).
- `lighting brain` (what it learned), `brain forget <site|app:x.exe>`, `brain reset --yes`, `config brain off`.
- `lighting improve [days]`: a self-check of the last days (top errors with what to do, loops, what the brain saved);
  once a week a 3-line summary comes with the first prompt.
- `lighting demo [--fast]`: a ~30 s run for new users and screen recordings on a made-up shop page served from this
  computer (open, find, fill, select, check, click, table), with the time and token size of every answer and the
  page's own text size for comparison. Nothing is learned from it.
- `upload` works on file inputs inside cross-origin frames (`f134.e2`, files up to 8 MB).
- `claude --model m --effort e` starts the new Claude session with that model and effort.
- `windows -f x` with exactly one match chooses that window, so `press`/`type`/`click` without a ref go there.
- `press` says which window got the keys, and `press` and desktop `click` name new windows that opened (dialogs),
  so no extra `windows` call is needed.
- `desktop` is an alias: `lighting desktop` lists windows, `lighting desktop <cmd>` runs `<cmd>` on the desktop.
- The third identical failure of the same command in a row says that repeating it will not help.
- `lighting doctor` and `/lighting:doctor`: one line per part of Lighting (packages, client, browser link, daemon,
  stuck processes, browser, MCP, Claude Code plugin with hooks and permissions, other AIs, OCR, sound, data files,
  disk, memory, errors, focus, updates), each problem with its fix. `--fix` repairs what is safe to repair: packages,
  browser link files and registry, the client copy, PATH, unreadable data files, stuck Lighting processes, the
  daemon, the extension and other AIs' entries. `--offline` skips the update check. Works through MCP too.
- `tabs -f x` lists only the matching tabs.
- `shot --if-changed --threshold 5` counts a screenshot as unchanged when less than 5% of it moved (default 2%).
- `bench --real --runs 3` reports the median of several runs; plain `bench` also measures a call through MCP.

### Changed
- `shot w3 --seconds 10` films the window itself, also while other windows cover it (frames from the window, not
  the screen); `--screen-area` films the screen area as before. Works the same on Windows, macOS and Linux (X11).
- `done` from the Stop hook paints the group green at once and closes the session's tabs and apps 20 s later;
  any command of that session in between keeps them. A background loop no longer loses its tab when a reply ends.
- When the user is typing or moving the mouse, desktop actions wait up to 10 s for a pause (without blocking other
  sessions) instead of failing after 3 s.
- `press`, `type`, `scroll` and `drag` of a session that has no tab go to the desktop instead of failing with
  "this session has no tab yet".
- Without a chosen window, an app command uses the window in front only if the session's last `windows` showed it
  in front (never a terminal, editor, browser, chat app or admin window).
- Routine hints and the prompt `suggest` hook are stricter: a hint needs fixed text in the steps it matched (a
  routine that starts with `open https://{page}` was offered after every page), and a suggestion needs the
  routine's app or site in the prompt plus one more word.
- Desktop `type` waits 0.3 s for the UI to react (0.6 s with `--enter`/`--tab`).
- `open`, `back`, `forward` and `reload` wait at most 1.5 s for the page to calm down (was 3 s) and say so when it
  was still changing; a second `snap` then shows only what is new.
- `open` of a YouTube embed link opens the watch page (embeds opened directly show "Error 153").
- The skill text is 9% shorter (3,296 -> 3,002 bytes); it is loaded in every session that uses Lighting.
- `improve` and the weekly self-check read only the last 14 days of the log.
- A command that fails the same way 5 times in a row is answered after a growing pause (1 s, 2 s, 4 s ... up to
  30 s) with a STOP line. One agent loop on 15.10. had asked 583 times in an hour for a tab that was gone.
- `snap`, `text`, `shot`, `frames` and `expect` reopen the page when Lighting itself closed the session's tab after
  an earlier reply, and say so. Clicks and typing still stop with the hint, since the page state would be lost.
- Link targets that only repeat the link's name (`link "Issues" ->./issues`, `->/wiki/Mojang_Studios`), the home
  page, the page itself and cut-off queries are left out; external and other targets stay. `snap --links` shows all.
  Link targets were 30-46% of a snapshot: on GitHub, Wikipedia, Hugging Face and Modrinth `snap` got 29% shorter
  (11,711 -> 8,310 characters) and the first look of `open` 19% (6,866 -> 5,589).
- The skill and the "no window chosen" hint teach `snap app:spotify`, which picks the app's window without a
  `windows` call first (`windows` was the most used command: 3,011 calls in two weeks).
- Desktop `press` with keys that move or type (tab, arrows, home/end, page up/down, backspace, letters) stops waiting
  for a change after 0.25 s when nothing changed (was 0.6 s): ~880 -> ~525 ms on the test app. Shortcuts like
  `ctrl+a` still wait up to 0.6 s, and changes are still reported.

### Fixed
- `upload` on a label, menu item or button now finds its file input (the label's control, a nearby hidden
  input, or the only one on the page) instead of failing with "Node is not a file input element"; this also
  works inside same-origin frames. Without one nearby it says so.
- The daemon crashed in `open`/`tabs` when `tasklist` printed non-ASCII text (umlauts in the OEM code page).
- `snap --frame host` right after `open` failed because the frame was not there yet; it now waits up to 3 s,
  accepts the start of the host and lists the frames that exist when none matches.
- A `w` ref whose window closed and reopened (an app restart) now moves to the new window of the same app.
- `scroll w5` scrolled the last chosen window instead of w5; without a d-ref it now scrolls in the background
  when the app supports it.
- Links to files (`/file=` paths) are no longer shortened, so they can be opened as shown.
- "this session has no tab" after a cleanup names the page that was closed.
- `lighting done --quiet` and `lighting suggest` hung forever when their input stayed open without hook data (an
  agent running them in its shell); they wait at most 1 s for it now.
- `downloads` printed the whole address of a failed download, a `data:` image of 30,000+ characters; it is cut to
  80 now.
- `js` with `await` in more than one statement (`const r = await fetch(u); r.status`) failed with "await is only
  valid in async functions".
- A routine could be learned from page opens alone (two runs that opened the same test pages); a learned routine
  now needs at least one step that does something on the page.
- `listen` on a paused video recorded nothing ("the recording is empty", 13 times in a week): it now starts the
  video with a user gesture, so the browser allows it, and pauses it again afterwards.
- `listen clip.mp3` looked for the file in the daemon's folder instead of the caller's.
- Routine hints read the app of a routine that starts with `focus app:brave` as "app", so every prompt with the word
  "app" got two unrelated routines.
- `search` learned no search URL when the result page loaded slowly; it waits up to 1.5 s for the new address.
- A click in a cross-origin frame that something on the page covered (a cookie banner) went to the cover; it is made
  inside the frame now and says so.
- Linux: key combinations with Ctrl, Shift, Alt or Super failed ("unknown key 'Control_L'"), AltGr and media keys
  were unknown; the input recorder could miss the first click.
- Linux: `done` kept the session's tabs open because the window manager focuses new windows, which looked like the
  user was looking at them. Only a focus that comes later counts now.
- macOS: when the system will not bring an app to the front, keys go to the app directly instead of failing.

## [1.1.0] - 2026-09-27

### Added
- Sessions survive restarts: the daemon keeps each session's window group, tabs, window refs and launched apps in
  `~/.lighting/sessions.json`, and the extension keeps tab ids across its own reloads (they start over only when
  the browser restarts). An update or `lighting stop` no longer makes a session say "no tab yet".
- `wait "text" w3` (or after an app command) waits in any app: names and values of its controls, else OCR
  (terminals, games); `--gone`, `--timeout 60s`. It does not block other commands.
- A repeated `snap` of the same page shows only what changed since your last `snap` (`changed since your last snap:
  +2, -1 gone`); `snap --full` shows everything.
- `frames --small`: a 768 px contact sheet (about 45% fewer image tokens).

### Changed
- Routines learn cleaner: a typed value that differs between two runs becomes one whole parameter named after its
  field (`title`, `comment`, not `add_a`), and a task with a long fixed text (80+ characters) is not learned.

### Fixed
- The extension id check (1.0.0) only ran on later hellos, not when the browser connected.

## [1.0.0] - 2026-09-27

Built from the stumbles in real sessions since 0.9.0, and every session gets its own browser window.

### Added
- Each Claude session works in its own browser window (same logged-in profile) with its own tab group
  `Lighting #1`, `Lighting #2`, ...; the status colour belongs to that session and `tabs` shows `L2` for its tabs.
  `config window off` keeps the tabs in your window as before.
- `claude ["prompt"] --yes [--dir path] [--name x] [--no-remote]`: a new Windows Terminal tab with Claude Code and
  Remote Control; once Claude is ready the prompt is pasted and sent (any characters work). It stops when Claude
  asks whether to trust the folder. A prompt needs `--yes`: only when the user asked for it.
- `shot screen|w2 --seconds 10`: a short H.264 video (15 fps, 1280 px wide, up to 60 s) to send to a phone.

### Fixed
- After `done` a session lost track of the tabs it opened next: every command said "this session has no tab yet"
  and those tabs stayed open. From 0.9.0 on this would have hit after every reply.
- Clicks, typing and every other action on refs in cross-origin frames (`f134.e1` from `snap --frame`) never reached
  the frame ("is gone (page changed)"), so the PayPal button of a Shopify checkout could not be clicked. The action
  now runs in its frame, at the frame's position on the page.
- `keep` dropped the tab as the target ("no tab yet" on the next command), handed over the tabs of every session,
  and the session could no longer close its own kept tab without `--force`.
- After an extension reload or a browser restart tab ids start again at `t1`, so a session could act on another tab
  with an old id; sessions now forget their tab ids when that happens.
- `snap -f "word"` said "no match on the whole page" when the word was only in text or headings; it shows those lines.
- `wait "text"` did not see names of controls (GitHub's "3 / 3 checks OK" is a button label).
- `done` without a session id (by hand, older clients) closed the tabs and apps of every session; now only its own.

## [0.9.0] - 2026-09-27

From a research round (Katalog v3): sound in videos, sessions that stay apart, fewer tokens for chat apps,
search URLs that are learned, data behind pages, routines that use routines, WebMCP.

### Added
- `listen [ref|url|file]`: what a video says, TikTok and YouTube included. Captions first (page, then yt-dlp), then
  the audio via yt-dlp, then a live recording in the tab (`captureStream` + `MediaRecorder`, tab muted, time and
  pause restored). Speech-to-text with the Groq or OpenAI key (`GROQ_API_KEY`/`OPENAI_API_KEY` or
  `~/.config/watch/.env`), or on this PC with faster-whisper (`--local`, `config audio local`, installed once).
  Segments Whisper marks as non-speech are dropped; music-heavy clips say so. `frames e40 --audio` adds the words.
- Sessions stay apart: the client sends `CLAUDE_CODE_SESSION_ID` (protocol L2; the Stop hook's `session_id` from
  stdin as a fallback). Each session has its own tabs, window refs and routine recording; a session without a tab
  gets an error instead of using another session's tab; `done` closes only that session's tabs and apps, and
  returns at once when the session opened nothing.
- `unread`: unread DMs, mentions and channels of Discord (and other chat apps) in one call.
- `search youtube "lofi"` and learned search URLs: known sites (seeds + learned in `~/.lighting/sites.json`) jump
  straight to the result page; an unknown site is searched once through its field and remembered.
- `net [n] [-f x]`: the JSON answers (GET) a Lighting tab loaded, with a compact shape (`items[] (40) {id, name}`),
  then `fetch --pick`. `open` says `data: 3 JSON calls (lighting net)`.
- WebMCP: `tools` lists the tools a page offers, `call <tool> '{json}'` runs one (`--yes` unless read-only);
  `open` says `webmcp: N tools`.
- Routines use routines: `run X k=v` as a step (3 deep, no loops), a `run` inside a task is one step, and a newly
  learned routine that contains an existing one calls it.

### Changed
- Desktop snapshots fold controls that repeat in every item into one line (`(x13, same in each item)`): the
  Discord window went from 10,235 to 6,582 characters. `--all` shows everything.
- A unit test keeps SKILL.md at 3,300 bytes or less and the MCP description at 700 characters or less.

### Fixed
- Tab aliases (`t14`) were never resolved when passed as the target, so `wait --reload` could reload the wrong tab.
- `type` into a terminal sent Ctrl+A first, which arrived as `^A`.
- Review round: `listen` through MCP gave up after 180 s (now waits as long as the listen may take); `wait 3000`
  needed a tab; a task with the same steps as a saved routine was learned again as `-2`; one-letter key hints like
  YouTube's `Pause (k)` stayed in names and were not remembered as shortcuts; smaller network buffers per tab.

## [0.8.0] - 2026-09-27

Built from what went wrong in real sessions: fewer rounds per task, fewer wrong turns, chats, shortcuts and
routines that find themselves.

### Added
- Chats: `inbox "@Name"` waits until someone else writes and prints the full message without OCR (Discord,
  other chat apps); `reply "@Name" "text" [--wait]` sends it and waits for the answer in the same call. Message
  ids come from the app (Discord `chat-messages-...`), so an answer that arrives while sending is never missed;
  own messages are skipped. Links need `--yes`, at most 5 messages without an answer.
- Long waits no longer block Lighting: `inbox`, `reply --wait` and `wait --reload` wait inside the daemon while
  other commands (and other sessions) keep running. `--timeout` takes `90s`, `10m` or milliseconds.
- `wait "text" --reload 15s --timeout 10m` reloads until the text is there (CI checks), no sleep loops.
- `-f "word"` after any action (`click`, `type`, `press`, `do`, `run`, ...) shows the matching lines of the result
  in the same call.
- `search "words"` finds the page's search field, types and submits. `open <url> --text` opens and reads.
- `open` with an app link (`obsidian://`, `spotify:`, `mailto:`) starts the app. Risky links (`file:`,
  `ms-msdt:`, `search-ms:`, Office links) need `--yes`, also for `launch`.
- `launch` answers with the app's first look (`-f` narrows it).
- Desktop `click`/`type`/`press` answer `ok (+N new, -M gone)` with the new lines, after the app went quiet;
  a repeated `snap` of an unchanged window answers `unchanged since last snap`.
- Keyboard shortcuts: Lighting keeps them per app and site (shown by the app, learned from a `press` that opened
  something, a few well-known ones), prints one `keys:` line on the first look (every 2 h at most) and lists them
  with `lighting keys [app]`, `keys add|rm`. More key names: media keys without a window (`playpause`,
  `volumeup`, ...), `numpad0-9`, `pgup`/`pgdn`, `arrowdown`, `plus`/`minus`, `altgr`, `strg`/`umschalt`,
  `f13`-`f24`; `ctrl++` works.
- Routines find themselves: a `UserPromptSubmit` hook names a fitting routine in the prompt (nothing when none
  fits, 0 tokens). Routines keep the words of the request as tags; `run discord markieren user=Tom` picks one by
  words.
- `lighting log stats`: runs, errors, time, output tokens and "snap right after the action" per command.

### Changed
- The Stop hook (`done --quiet`) runs async: replies no longer wait for the clean-up.
- `routines` prints one short line per routine; tasks that only navigate are not learned, the same steps on the
  same site update a routine instead of adding `-2`, unused learned routines are deleted after 14 days.
- A page without controls shows its visible text; a page that draws nothing yet says so and names `shot`.
- SKILL.md covers all of it in fewer bytes (3,310 -> 3,168).

### Fixed
- `launch obsidian` picked a terminal whose title mentioned Obsidian; the app's exe now wins over titles.
- `open obsidian://...` ended as an empty browser tab.
- Typing into Electron apps (Discord, Obsidian) used a background value the app never saw, so the quick switcher
  opened the wrong note; it pastes now, and `--tab`/`--enter` wait until the autocomplete has appeared.
- `type --append` into a field without a value pattern pasted the old text twice.
- `localhost:3000` was treated as a URL scheme.

## [0.7.2] - 2026-09-26

### Fixed
- Tasks with a confirmed step (`--yes`: merge, buy, delete) are no longer learned as routines by themselves:
  `run` stops before such steps anyway, so the offer "can finish this in one call" was wrong. Saving one on
  purpose with `routine save` still works.

## [0.7.1] - 2026-09-26

Made for how Claude actually uses it (each fix comes from a real stumble in a session).

### Fixed
- `js "const v = ...; v"` failed on the second call ("Identifier 'v' has already been declared"): code with
  its own `const`/`let`/`class` now runs in a block, the value of the last expression still comes back.
- `type focused` right after `launch` failed while Windows had not handed the new window the focus yet: it now
  brings the window forward once (only after you stopped typing) and asks again.

### Changed
- Merge buttons (`Merge pull request`, `Confirm merge`, squash/rebase) need `--yes` like buy/pay/delete:
  a routine learned from merging had been offered on every pull request page.
- The skill tells agents the three things they tripped over: refs belong to the page as it was, after an app
  command `snap/click` go to the app, big results sit in a file. It is 9% shorter anyway (~910 -> ~827 tokens).
- README: demo GIF of a real run, quick start at the top, "Built for Claude" with a snippet for `CLAUDE.md`,
  an honest comparison, what's new.

## [0.7.0] - 2026-09-26

Speed pass, every number measured before and after (details: HOW-TO-SETUP.md).

### Changed
- Every command appended to `log.jsonl` by opening and closing the file, and the virus scanner checked
  it on each close: 14.3 ms per command. The file now stays open. A browser command through MCP went
  from 17.5 ms to 2.9 ms.
- Screenshots wait for two painted frames after bringing the tab forward instead of a fixed 120 ms:
  `shot` 272 -> 172 ms, `shot e5` 219 -> 100 ms.
- `open`, `back`, `reload` wait for 150 ms of DOM quiet instead of 300 ms once the page is fully
  loaded: a light page opens in 330 ms instead of 442 ms.
- `lighting version` no longer starts Python: 157 -> 58 ms.
- The MCP tool description is shorter: 296 -> 219 tokens on every request of an MCP client.
- The Start menu list for `launch` is refreshed in the background when the daemon starts.

### Added
- `open <url> -f "a|b"` (also `-s`, `--media`) returns the filtered view right away: one call
  instead of `open` + `snap -f`.
- `~/.lighting/trace` (then `lighting stop`) writes per-command and per-browser-call timings to
  `daemon.log`.

## [0.6.0] - 2026-09-26

### Added
- Video analysis: `frames <video>` jumps to moments spread over the whole video instead of watching in
  real time (a 14-minute talk: 6 frames in 2.1 s), prints the captions at each moment, mutes the tab
  while it captures and puts the video back where it was (time, paused or playing, controls).
  `--scenes` keeps the most different frames of 4x as many samples, `--from`/`--to` pick a part,
  `--live` keeps the real-time mode for streams.
- A video that never played (YouTube shows a cover image over it) is started muted for a moment
  first; a video in a background tab waits for its metadata.

### Changed
- Page headers with 8 or more controls collapse to one line that still lists their names
  (GitHub, YouTube), so they stay clickable by text.
- The first look at a page (`open`, navigating clicks) stops at 1,600 characters as well as 40 lines:
  GitHub -7%, Wikipedia -11% tokens.
- Snapshots drop footnote links (`[1]`), keyboard hints in names (`(g then d)`) and cut long hashes
  in links to 7 characters: `snap` on GitHub -9%, Wikipedia -4%.
- Element screenshots (`shot e5`, `frames`) capture only the element through CDP instead of the whole
  viewport.

## [0.5.0] - 2026-09-26

### Added
- `lighting done` closes the tabs and apps Lighting opened and gives the foreground back. Claude Code
  runs it after every reply through a plugin Stop hook. A tab the user is looking at, an app that was
  open before and an app with unsaved work stay open.
- `lighting keep [t3|w2]` hands tabs or apps over to the user; `lighting config cleanup off` keeps
  everything open. `status` shows the setting.
- `lighting install bionic|lmstudio|cline|roo|zed`. Bionic and LM Studio also get the skill in
  `~/.lmstudio/skills/lighting`, refreshed on updates.
- Unit tests (`tests/test_units.py`, `cargo test`), CI on every push and pull request, releases with
  SHA-256 checksums from a tag.
- `bench --real` compares `text` with the page's own text and prints the saving.
- The "Lighting" tab group is a status light: orange while Lighting works, red when a step failed or
  was stopped, green after `done`.
- Images and video: `snap --media` lists images (caption as name), `frames <video>` turns a playing
  video into one contact sheet with timestamps, `read <image url|file>` saves an image to look at.

### Fixed
- The first `rtk lighting ...` of a session hung until the daemon stopped: the daemon inherited a pipe
  handle the client had inherited from rtk. The daemon is now started with an explicit handle list.
- A console window opened when the daemon started.
- `launch calc` opened OpenOffice Calc: Win+R names now come before the fuzzy Start menu match.
- `type focused` refused Store apps such as the Calculator.
- `close "app:Name"` was sent to the browser.
- `lighting stop` started a daemon when none was running.
- The copy of `lighting.exe` on PATH stayed old after a rebuild; the daemon refreshes it on start.
- `selftest` failed `mouse untouched` when the user moved the mouse; it now says SKIP.

## [0.4.0] - 2026-09-26
Routines: tasks that repeat are learned, replayed in one call, verified and repaired. Recording in
the browser and in any app. `launch` for Start menu and Store apps. Stale-page guard, media lines,
hints for nameless controls, `bench --real`.

## [0.3.2] - 2026-09-26
Whole-page filter, repeated headers collapse to one line.

## [0.3.1] - 2026-09-26
Codex plugin, `lighting install <ai>` for any MCP client, leaner output.

## [0.3.0] - 2026-09-26
Output and timing tuned on real sites.

## [0.2.0] - 2026-09-25
Speed, PDF reading, viewport, `shot --marks`.

## [0.1.0] - 2026-09-25
Browser and Windows desktop control from Claude Code.
