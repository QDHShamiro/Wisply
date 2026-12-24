# Headroom

[Back to the front page](../README.md)

A build, a test run or a server log can print thousands of lines, and the model pays for every one of them. Headroom
is a hook that runs after each Bash, Grep, WebSearch and WebFetch call. In a long log it keeps what matters and cuts the
rest:

- the first 5 to 10 and the last 10 to 20 lines, more of both the longer the output is,
- every line with an error, exception, failure, panic, warning, timeout or similar word, plus the two lines after it ("0 errors" and `--no-fail-fast` do not count),
- test and build summaries (`test result:`, `BUILD FAILURE`, `Tests: 1 failed`),
- stack traces shortened, framework frames folded into `... 19 frames`, your own frames kept,
- progress bars, download lines, spinners and colors dropped, and so are passed tests (`test x ... ok`) and Rust's
  `RUST_BACKTRACE` hint lines,
- repeated lines folded into one with a count, lines that differ in one word (`Compiling a`, `Compiling b` ...) into `(+4 similar)`,
- long JSON cut to its first and last items plus every item with an error word or an unusual value (a number far
  off the rest, a status seen once), with keys that are the same in every item named once at the top. A big
  `.json` or JSON-lines file you open with Read is cut the same way the first time.

A cut has to pay: when it hides something the model needs, the second look costs more than the cut saved. So the
output of a command is treated by what it is:

- up to 10,000 characters it arrives whole, minus what nobody misses: colors, progress bars and repeated lines (counted),
- above that a log (lines that repeat the same words) is cut as described, if that saves 4,000 characters or more,
- a text, a table or a list of search hits stays whole up to 20,000 characters. Longer than that, a text keeps its top
  and its end, and a note names the lines left out and the errors in them; a hit list is grouped by file and keeps as
  many hits per file as fit, plus `+N more`,
- over 30,000 characters Claude Code saves the output to a file and shows 2 KB of it. Here the important lines of a log
  or the first page of a text arrive instead, with the line number to go on from,
- what `curl` prints is a download you asked for, so only JSON and whole HTML pages are cut,
- a file you print with `cat`, `head`, `tail` or `sed -n` stays as it is, also behind `ssh host "..."` or in front of
  `| cut`. Only a real log is cut.

The Grep tool, WebFetch and WebSearch are looked at from 1,200 characters on. Lines longer than 340 characters are cut to
300 (lines with an error word stay whole). Search hits (`path:line:text`) are grouped by file, the path appears once, each
file shows at most 6 hits plus `+N more`, and hits with an error word are never dropped. A page from WebFetch or a
WebSearch summary loses cookie banners, sign-in and footer lines, repeated lines and `utm_` tracking parameters; link
lists keep every link once. All of it is again one `wisply more` away.

What is still longer than 8,000 characters after that is capped: the top, every line with an error, the end and the parts
that fit the words of the call stay (about 4,000 characters), each gap says how many lines it hides. Wisply counts how
often the whole text is asked for after a cap. More than 15 % in a week doubles the cap, up to switching it off; below
5 % it goes back. `wisply board headroom --text` shows the saving and the cap in three lines.

The model gets that short version and a name for the full text. One command shows any part of it again:

```
wisply more hr-3fa91c04de --grep "panicked"
wisply more hr-3fa91c04de --lines 400-440
wisply more --search "connection refused"
```

`--search` looks through everything that was kept in this project (`--session` only this chat, `--all` everywhere), also
through long pages from `wisply read`. After a compaction the chat gets a list of its newest kept outputs.

- **Nothing is lost.** The full output is saved in `~/.wisply/headroom/out`.
- **Honest numbers.** Every tenth session gets its output and files uncut on purpose, so you can compare the same work
  with and without Headroom. A file that was cut and then looked at again (Read, Grep, `cat`, `head`, `tail`,
  `sed -n`) counts as a reload.
- **Stays out of the way.** It runs without the daemon inside a 50 ms budget. File listings (`ls`, `find`,
  `git log` ...), Wisply's own output (already short) and the saved text itself are never shortened. A file
  `~/.wisply/headroom/off` turns it off.

Reads get the same treatment. Within one session Wisply remembers each file Claude read (path, range, size, change
time, hash). Reading the same unchanged range again returns one line (`unchanged since your read 3 min ago, lines 1-120;
wisply more <ref> for the text`) instead of the file. Any Edit or Write on the file, and every compaction, forgets
it, and changed content is never stubbed. A subagent has its own memory: it never hears "unchanged" about a file only
its parent read. A log, a generated file or a file of more than 60,000 characters, read whole by the Read tool or
`cat file`, arrives as its first 30 lines, an outline with line numbers and its last 10 lines when it has 150+ lines
and ~3k+ tokens; reading the whole file a second time returns all of it. Every other file, code or text, stays whole,
and so do ranged reads and files already edited in the session.
`Write` onto a file that was read in the session adds a hint to use Edit (it never blocks). A file
`~/.wisply/headroom/reads-off` turns the read handling off.

Some files are rarely worth their tokens. A whole read of a lock file (`Cargo.lock`, `package-lock.json`, ...), a
minified file or source map, or a file under `node_modules`, `.gradle`, `__pycache__` or a project's `target`/`build`
folder arrives as one line with its line and token count; reading it again returns all of it, and ranged reads stay
whole. That also holds when the file is so long that the read tool itself cut it. A jar, class, exe or archive dumped
as text becomes one line with its size.
`~/.wisply/headroom/junk-off` turns this off.

`wisply peek` looks before reading: one call returns size, line count and one word of advice (`whole`, `parts`,
`grep`, `skip`) for every file you name, and lists a folder with its build output marked.

```
wisply peek src/main.rs src/reads.rs Cargo.lock
wisply peek src/reads.rs --outline
wisply peek crates/wisply/src --head 3
```

`wisply grep` is the same idea for searching: a built-in `grep` that groups matches per file, caps the output and
keeps the rest in a file.
