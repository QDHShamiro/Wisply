# Everything it does

[Back to the front page](../README.md)

| | |
|---|---|
| 🌐 **Your real browser** | All your logins, through a small extension. Wisply's tabs live in their own window and tab group, in the background. |
| 🖥️ **Every app** | Reads normal apps through the accessibility tree, games and canvas apps through OCR. On Windows clicks and typing reach the app in the background; your mouse stays where it is. |
| 📱 **Your Android phone** | `phone snap` shows the screen as text, `phone tap p3` taps, over USB debugging. |
| 🧠 **Learns your tasks** | Do something twice and it becomes a routine that runs in one call. |
| 🔺 **Asks before it builds** | A new build task gets a goal with a check, a look at the code, your answers and your examples before the first edit, and a check after the last one. In Claude Code edits wait until then; `wisply config pyramid off` turns it off. |
| 💾 **Remembers** | A memory on your computer: decisions, to-dos and what happened in earlier sessions, ~500 tokens at the start of each session. |
| 📓 **Works with Obsidian** | Your notes are a folder of plain Markdown files. Open it in Obsidian or in Wisply's own window; the AI finds the notes with `recall`. Session notes and drafts write themselves. |
| 🗺️ **Knows your code** | A code map of every project (like Graphify, built in): who defines and calls what, an outline per file, a search by meaning, and what a change touches. Far fewer files to read. |
| ✏️ **Changes code safely** | `refactor rename load fetch` gives a function, type, field or variable its new name in every place that means it and lists the doubtful ones. Whole functions are replaced, added or deleted by name, one command takes it back. |
| 🗄️ **Reads your databases** | `db` finds the databases of a project in its files and settings, `db 1` shows tables, columns and row counts, `db 1 "select ..."` asks a question. SQLite, Postgres, MySQL, MariaDB and Redis, nothing to install. It can only read, and passwords stay hidden. |
| ✅ **Tests your pages** | `test start login http://localhost:3000`, click through the page once, `test stop`: from then on Wisply clicks through it again after every change in the project and tells Claude what broke. No test code and no AI model, passwords are never kept. |
| 📉 **Headroom** | Long Bash logs and JSON reach the model as their important lines. The full text stays on disk. |
| 🪟 **A window** | `wisply ui`: projects, notes, to-dos, search, a graph of notes and code, news about new AI models, and a second look to try in the settings. |
| 💬 **Runs your AI sessions** | On Windows the window lists your sessions with Claude, Codex, Kiro, Gemini CLI, OpenCode and other programs that speak ACP, and shows each as a chat: write or talk, answer questions with a click, interrupt, change model and effort, see changed files and your limits. `wisply ui overlay` keeps them in sight on a small card on top of all windows. More: [docs/phone.md](phone.md#sessions-in-the-window). |
| 📚 **Reads the right manual** | `docs axum "read a json body"` answers from the documentation of a library in the version your project uses: from the files npm, cargo, pip, Maven or Go already keep on your PC, else from its package. No key, no account, ~1,000 tokens. |
| 🔎 **Researches by itself** | `research "question"` asks the web and, where it fits, Stack Overflow, GitHub, Wikipedia, crates.io, npm or PyPI at once, reads the best pages and returns the sentences that answer it, with links. No AI model, about 1,400 characters. |
| 🎞️ **Watches videos** | Chapters, speech, the text on screen and 12 scenes in one image. |
| 🔍 **Thinks without AI** | `wisply think` checks code, web, texts and images with rules that fit the project and your own CLAUDE.md rules, fixes what is safe, proves it with your build and keeps a blind A/B for you. |
| 🧹 **Cleans up** | When the AI finishes its reply, what it opened closes again and your window comes back. |
| 🔒 **Safe by default** | Banking sites are read-only, buy/pay/delete buttons need `--yes`, hidden page text never reaches the model. |
| 🛋️ **Goes on from the couch** | `remote` shows a QR code: your sessions open on the phone, live. Write, stop, answer, start new ones, speak instead of typing, see and control the PC, send files both ways. More: [docs/phone.md](phone.md). |
| 🧊 **Builds 3D models** | `forge build mug.forge -o mug.glb` turns a few lines of text into a closed, textured model, a small prop in about a tenth of a second: GLB, FBX, OBJ, STL, 3MF and STEP, with a preview picture. Also people, animals, plants, furnished houses, parts that move, films, a page with a turnable model, and `forge prove` with an estimate if a print holds. More: [docs/forge.md](forge.md). |
| 🎮 **Makes room for the game** | While a game runs, other programs get less of the processor and the disk. More: [docs/pc.md](pc.md). |
