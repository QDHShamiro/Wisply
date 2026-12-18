# Wisply: memory, to-dos and the code map

## Recall and keep
- `recall "words"` searches notes, the vault and session notes by words and meaning; notes of the current project rank first, `--all` shows other projects with `[project]`, `recall 42` prints one note in full, `--max n` limits the hits.
- `remember "fact"` keeps a finding, `forget <id>` deletes one note.
- `todo` lists the open steps, `todo add "task" --list x`, `todo done|doing|drop|open 12`, `todo note 12 "text"`, `todo tidy` lists stale ones (date passed, untouched 14 days), `todo tidy --done 3,7` or `--drop 4` closes them.
- One list for bugs, features, tasks and ideas (`wisply ui` shows it): `todo add "text" --kind bug --prio high`, `todo wait 12 restart|you`, `todo undo 12`, `bug add <server> "what is broken"`, `list [--kind bug] [--server s]`, `list accept|reject 12` for suggestions. Server log errors come in as bugs by themselves once `config servers_file <path>` is set.
- `wiki` lists drafts in the vault inbox, `wiki show 1`, `wiki accept|drop 1`.
- By itself: the session start prints a summary, a prompt can show up to 2 fitting notes of the same project (`Wisply memory may help`), and a session is learned once it has been quiet for 10 minutes or ended.
- Session coach: once a session has been quiet for 10 minutes Wisply reads its transcript (Claude, Codex) and keeps up to 3 hints for the project (same file read 3x, same error 2x, code edited but never built or tested, big tool outputs). The next start of any AI in that project shows them as `Coach (last session): ...`. `config coach off` stops it.

## Code, before reading many files
- `code` (overview of the project), `code Name` (find a function or class by name), `code "what it does"` (closest by name and body), `code callers Name`, `code path From To` (the chain of calls from one function to another, each with file:line), `code body Name`, `code outline file` (Markdown headings and SQL tables too), `code impact [--base main]` (what the changes against HEAD or a base touch). `--project <path>` for another folder; outside any project it uses the last used one and says which.
- `scout "where/how is X done"` replaces a burst of grep and read calls with one: the code map answers a plain where-question alone, otherwise a cheap helper (Haiku, or Codex with `--with codex`) searches read-only and returns ANSWER, PLACES (`path:12-30 what`) and KEY LINES. Wisply checks every place and line against the files and drops what does not match. A complete answer is kept until one of its files changes and becomes a `code` note. `--fresh` asks again, `--dir d`, `--timeout 2m`. After the third look-up in a row the hook suggests it once (at most 3 times a session, never after a scout call, `config scout_hint off`).
- `peek a.rs b.rs src/ [--outline] [--head 10]` gives size, lines and advice (`whole`, `parts`, `grep`, `skip`) for all of them in one call. Read `parts` files with offset and limit, leave `skip` files (lock files, build output, binaries).
- A tool output that Wisply shortened names a ref: `more <ref>` shows it in full, `--lines a-b` or `--grep "word|other"` a part.

## The local model
- Store: `~/.wisply/memory/memory.db` (SQLite) on this computer.
- Learning uses a local model that Wisply downloads by itself with a checksum check; it never runs or downloads while a game runs. `memory model` shows it or starts the download, `config models_dir <folder>` puts the files on another drive.
- An own model instead: `config memory_api http://127.0.0.1:9930/v1` + `config memory_api_model <name>` + `config memory_api_embed <name>` (any OpenAI-compatible server), or own files: `config memory_server <llama-server>`, `config memory_model <gguf>`, `config memory_embed <gguf>`.
- Who learns, in order: `config memory_chain gemini,groq,openrouter,local` (default `gemini,local`). A busy link (429, quota, down) pauses as long as it says, or longer each time, and the next one takes over; `memory` shows each link with its pause and asks today. Keys come from the env or `~/.config/watch/.env` (`GEMINI_API_KEY`, `GROQ_API_KEY`, `OPENROUTER_API_KEY`). An own link: `config memory_chain '[{"name":"mine","url":"https://.../v1/chat/completions","model":"m","key":"MY_KEY","cloud":true},"local"]'`.
- `config memory_private "words, more words"`: a session whose project, folder, title or text has one of these words (a word of 4+ letters also as the start of a longer one: `Konto` hits `Kontoauszug`) learns only with a model on this computer and never goes to a cloud; it waits until one is there.
- `memory learn` learns the waiting sessions now, `memory import claude-mem` moves notes, summaries and open to-dos over (safe to repeat), `memory off` stops the hooks, `config memory_learn off` keeps the notes but learns nothing new.
