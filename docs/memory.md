# Memory, notes and code map

[Back to the front page](../README.md)

Three things in one program, so the AI does not read ten files or ask you again what you decided last week.

### Notes: a Markdown folder that Obsidian opens

Your notes are plain `.md` files in one folder, the **vault** (`~/.wisply/vault`, or any folder you choose with
`wisply config vault <folder>`, for example an existing Obsidian vault). Wisply does not lock them in: open the folder
in Obsidian and everything works as before (`.obsidian` is left alone), or use Wisply's own window.

```
vault/
  Sessions/<project>/   one note per finished session: what was decided, fixed, still open
  Research/             reports from `wisply research`
  Knowledge/            Mistakes/ and Patterns/ you have learned, with an INDEX.md
  Rules/                rules the AI should follow
  Inbox/                drafts that wait for your yes or no
```

- **`recall "words"`** searches the vault, session notes, Claude's own memory files and the to-dos by words and by
  meaning, in any language. One line per note with the sentence that matches, near-identical notes folded into one,
  open to-dos that match listed first. `recall 42` opens one in full.
- **Groups.** `remember "fact" --group unstable` (or `group:unstable,lore` in the words) files a note into one or more
  groups, `recall group:unstable "who died"` searches only them, and `recall group:unstable` lists their titles, newest
  first. A misspelled name takes the closest group, and when nothing inside matches it searches every note and says so.
  The project folder a note was saved in counts as a group too. `wisply group` lists the groups, `group unstable 12 13`
  or `--match "words"` sorts older notes in, and `groups: [a, b]` in the frontmatter of a vault file sets that file's groups.
- **Notes write themselves.** After a session a local model drafts the notes, and Wisply sorts them: a draft that names
  a file, command or number goes into `Knowledge/`, one that repeats a page is joined with it, and only the doubtful
  ones wait in `Inbox/`. `wisply wiki` lists those with the reason, `wiki accept 3` files one, `wiki drop 3` throws it
  away, `wiki drop empty` all that name nothing. While 30 wait, only drafts that can be filed at once are written.
- **Wikilinks and backlinks** work in the window's editor, the same `[[Note]]` syntax as in Obsidian.
- **`open obsidian://open?vault=V&file=Note`** starts Obsidian through Wisply when you want to look at a note yourself.
- **Session coach.** Once a session has been quiet for 10 minutes, Wisply reads its transcript (Claude Code, Codex)
  and keeps up to 3 hints for that project: the same file read three times, the same error twice, code edited and never
  built or tested, huge tool outputs. The next session of any AI in that project starts with them. It is also told
  what to do instead of up to three of the most frequent mistakes of the last 7 days in all projects. `config coach off`
  turns both off.
- **`todo tidy`** lists to-dos whose date has passed or that sat untouched for 14 days, grouped by project, so one
  answer per project settles the whole group. It never closes anything on its own: `todo tidy --done 3,7` or
  `--drop 4` does that, `todo undo 4` takes it back, and `--keep 5` marks a to-do as still wanted for 14 more days.
- Keys and passwords are cut out before anything is saved. Everything stays on your computer.

### Code map: know the project before reading it

`wisply code` keeps a map of each project folder: every function, class, struct, trait and interface, and who calls
it. It reads Java, Kotlin, Rust, Python, JavaScript, TypeScript, Go, C#, C, C++, PHP, Ruby, Lua, Swift, Scala and Dart
through tree-sitter, plus the headings of Markdown docs and the tables, views and indexes of SQL files (and which tables
each one uses), refreshes itself when files change and finds code by what it does without any model: names split into
words, stems, code synonyms and BM25 over symbols, function bodies and paths, in well under a millisecond (on your
computer, no cloud). It does the job a separate code-graph tool like Graphify does, built in.

```
$ wisply code                          the project at a glance: languages, files and lines, main folders
$ wisply code ShopManager              where it is defined and every place that uses it
$ wisply code "where do we save the player's balance"
                                       search by meaning, not by name
$ wisply code outline src/Shop.java    all methods of one file with signatures
$ wisply code body ShopManager.buy     just that method, not the 900-line file
$ wisply code callers buy              who calls it
$ wisply code path onCommand saveBalance
                                       how one reaches the other: each call with file and line
$ wisply code impact --tests           what my current changes touch, and which tests cover it
```

The answer is a few lines of text with file and line. The AI opens only the files it names. A graph of the same map
(notes and code, per project) is in the window.

The first question about a project reads all of it, in the background and with several threads: 1.2 s for this repo (965
files). A project with thousands of files on a slow disk can take longer than 30 seconds. Then the answer comes after 2
seconds from what is read so far and says how many files are missing and when they are in.

Measured against grep on Wisply's own code (641 Rust files and their JavaScript, TypeScript, Dart and Markdown), for 10
function names: `wisply code <name>` printed 5,126 characters in all (about 1,300 tokens), `rg -n -w <name>` printed
439,350. Most of that is one name, `refresh`, which rg also finds in two minified web bundles. Without it, it is 3,934
against 24,607, about 6 times less. The closest case was `cut_view`, 304 against 440 characters. Wisply shows the
definition and up to 12 groups of callers; rg shows every line with the word, comments and docs included.

### Scout: one call instead of a search burst

Finding where or how something is done in code usually costs the main AI five or six round trips of grep, glob and
read, and each trip re-reads the whole chat. `wisply scout "<question>"` does that search in one call:

```
$ wisply scout "where does the job helper strip session variables before it starts claude"
ANSWER: The job helper removes nine Claude session variables from the child process environment in `clean_env`, which
runs in `start` just before the helper is spawned. The names come from the `SESSION_VARS` list, and `clean_env` calls
`env_remove` on each one.
PLACES:
crates/wisply/src/job/helper.rs:138-144  clean_env: env_remove over SESSION_VARS, then sets WISPLY_JOB
crates/wisply/src/job/helper.rs:26-36  SESSION_VARS: the nine Claude session variable names removed
crates/wisply/src/job/helper.rs:222-229  start: calls clean_env on the command before spawning it
CODE crates/wisply/src/job/helper.rs:138-144:
pub(crate) fn clean_env(cmd: &mut Command, id: &str) {
    for var in SESSION_VARS {
        cmd.env_remove(var);
    }
    crate::daemon::parting::drop_old(cmd);
    cmd.env("WISPLY_JOB", id);
}
CALLED FROM: crates/wisply/src/job/helper.rs:229 in start, crates/wisply/src/scout/ask.rs:243 in start
KEY LINES:
crates/wisply/src/job/helper.rs:26: const SESSION_VARS: [&str; 9] = [
crates/wisply/src/job/helper.rs:229: clean_env(&mut cmd, &job.id);
(scout: haiku, 5.5 s, $0.0025, 3 searches)
```

1. **Memory:** the same question in the same project answers at once while the files it named are unchanged.
2. **Code map:** a plain where-question with one clear name ("where is `read_event` defined") is answered from the
   map, without any model.
3. **Helpers:** otherwise two Haiku helpers (effort low, no tools, $0.30 cap each) work side by side. Each first says the
   question in other words: the comment and the names a programmer could have given the function, and words that must
   stand in its code. Wisply asks the code map and searches the files with all of them, and gives back the file names,
   the code of the best places with the short functions they call, and what the other files are for. The helper answers
   or names what to look for next, at most three times. A third helper checks the first answer against the code of its
   places, and the answer stands when it fits. If that settles nothing, Sonnet decides: it reads both answers, the code
   of their places and only the names of the rest. At a usage limit scout lists the closest names of the code map and
   says so. Codex (`--with codex`) searches with its own read-only tools. Wisply reads every named file, drops places
   past the end and quoted lines that are not there, and fixes line numbers that are off by a little. The answer
   carries the code of its first place and who calls it. A complete answer is kept as a `code` note.

Claude Code takes seconds to start and answers at once when it runs. So while you work on code, Wisply keeps up to three
helpers ready: from the first question about code until ten minutes after the last one, and only while the PC has 2 GB
of memory to spare. One that waits costs nothing, each works for one question, and all have the sign-in of the one who
asks. `wisply config scout_ready off` turns that off.

With `--dir <folder>` the search stays in that folder. Asked from outside of a project, scout takes the project that the
question names and puts `in <folder>:` above the answer.

The session start tells the AI about it in one line (`wisply config scout_hint off`). Another line names what lies in
the working folder (project kind, files, test command), so the first calls are not spent on `ls` and `cat Cargo.toml`
(`wisply config folder_hint off`), and one asks for short answers to you: the result first, no recap of the steps
(`wisply config short_answers off`). A helper it starts (a subagent) hears the scout line too, and the one about several
steps in one call. `wisply tokens` counts the answers and estimates the round trips saved.

What a request names is looked up before the AI starts, so that it often answers at once. A name from the code brings
every line that holds it, a long log its telling lines, a table (CSV, TSV, a JSON list) its fields with their values,
and a question about a short source file its text. A request that names nothing of that gets up to nine places from the
code map that fit it (file, line, name), three when it names a source file. A question for one function ("Which
function ...?") gets the names of all functions in the files that fit best, each with its line, because its words are
seldom those of the code. Everything comes once per session, and again only when it changed. The search has 0.4 seconds
and uses no AI. Names and places need a project: the folder the session runs in, or the one its last `wisply code` or
`wisply scout` looked at. Values of fields named like a password or a mail address are left out. Requests about
anything else get nothing (`wisply config code_hint off`).

When your AI reads or changes a file, it hears once which test belongs to it: the one with its name, next to it or in a
folder for tests. When it wants to finish and that test did not run since the last edit, it is sent back once, at most three times
in a session. Wisply does not run the test itself, your permissions decide (`wisply config test_hint off`).

Measured: in 14 days of real Claude Code sessions, look-up bursts were 38% of the spend, about 5.6 trips each. On 98
questions about code (30 hard ones about Wisply, 24 about ripgrep, 44 that were never used to improve scout) a right
place was in the answer 94 times: 29 of 30, 23 of 24 and 42 of 44. That took 6.6 s (median, nine of ten under 17 s) and
$0.013 on average; Sonnet was needed for one question in five. Your AI reads only the answer, about 330 tokens. In 298
searches by hand from 120 real chats it read 4,200 tokens on average (median 1,800) in 4.9 calls. A code map answer
takes 0.7 s, a repeat from memory 0.4 s. With Haiku as the main AI, the same where-question
took 11 turns and $0.009 by grep and read, and 5 turns and $0.005 with scout first (6.1.0, one helper).

### The window

```
wisply ui
```

Projects, notes (editor with wikilinks and backlinks), to-dos, search, what each session is doing, a graph of notes
and code, and the **Blind** page where you pick between two versions in `wisply think`. Each note shows where it came
from (session, AI, project, files, the model that learned it) and which sessions got it. **Headroom** shows the tokens
saved by squeezing tool output per day, tool and action; **Live** shows what is being learned right now; **Learned**
lists the skills with runs, time and tokens saved; **News** shows what Anthropic, OpenAI and Google brought out,
and in the tab "Wisply" what each version of Wisply brought.
On Windows **Agents** also runs your sessions: [Agent board and phone](phone.md#sessions-in-the-window).

The graph comes in six designs: Black hole, Galaxy, Plain, Blue hole, Ember and Aurora. Switch them right in the graph,
or press **Customize** and set colors, background, dot size, glow, motion and dust. You can also tell your AI *"make me
a graph design like lava"*: it runs the command below, and the window shows it at once. Your designs stay on your PC in
`~/.wisply/graph.json`.

```
wisply graph new Lava from=Ember colors=#ff3b1f,#ffb347 background=#120503 glow=1.6
wisply graph use Galaxy
```

The Intelligence page answers whether your AI works better with Wisply. "Start comparison" gives Claude Haiku eight small
tasks, each once with and once without Wisply. The computer checks the answers, and the page adds up all comparisons: tasks
solved, tokens and time, also where Wisply is slower. It uses a little of your Claude plan.

The weekly score costs nothing. It counts three things in your own chats: mistakes, repeated mistakes and how often you
had to stop your AI. 100 is your first measured week, higher is better. A mistake counts as repeated when the same one
came in the seven days before. A red result without an error in it, such as a search without a hit, is no mistake, and
neither is a step that the app held back to ask you first. A new model or harder work moves the score too, so only the
comparison shows what Wisply itself does. Below the score stand the most frequent mistakes of the last 7 days, and next
to it how much Wisply knows.
