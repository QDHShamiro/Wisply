# PC optimizer

[Back to the front page](../README.md)

`wisply pc` checks how fast this PC is and says what slows it down. It works the same on Windows, macOS and Linux.

```
pc 72/100 · RAM 87 % (brave 6.1 GB) · C: 18 GB free · 6 autostarts · ping 1.1.1.1 34 ms
1. RAM 87 % (brave holds 6.1 GB) - free the memory of idle programs -> wisply pc fix 1
2. C: only 18.0 GB free - clean temp files, caches and old build folders -> wisply pc fix 2
```

- `wisply pc fix <n>` runs suggestion n, `fix all` runs every safe one. `pc clean [--dry]` cleans up, `pc startup`
  lists autostarts (`off <n>` / `on <n>`, the original is kept), `pc net [host]` shows ping and which program holds
  the line, `pc disk` shows the system drive, its biggest folders with GB, ideas to move them to another drive (junction or symlink commands, never run for you) and drive health, `pc updates` shows old graphics drivers and open system updates (it never
  installs anything), `pc game` shows the game mode, `pc afk|play|auto` switches it by hand, `pc log [n]` lists what
  it did, `pc config` shows the settings.
- The daemon looks every 5 seconds in the background (about 0.3 % of one CPU core and 10 MB of RAM, measured). It warns, with a system
  notification, when RAM is above 85 %, a program grows fast, CPU stays above 80 % for 30 s or the disk stays busy for
  30 s, and it names the program. The same kind of warning comes once per 30 minutes at most and never brings a window to the
  front. The status line gets a short `pc 72 RAM 87 %` field (`wisply statusline set pc off` hides it).
- New users: it shows and warns, it does not act. `wisply pc on` lets it act by itself: lower priorities, give memory
  back, clean temp files and run the game mode. Closing programs, switching autostarts off and deleting outside temp
  and cache folders always need your yes (`pc fix <n>`). `wisply pc off` puts everything back.
- Game mode: while a game runs and you used the mouse or keyboard in the last 5 minutes, builds, tests and AI agents
  (not the one in front of you) get the lowest priority, background programs get quieter and the game a higher one,
  with the high performance power plan. Builds are paused when RAM runs out. When a disk is full busy or more than 15 Mbit/s
  come in for 10 s, the build, script or download behind it (never an AI agent itself) is paused too (settings `brake`,
  `brake_secs`, `net_busy_mbit`, `pausable`). A pause lasts a minute at most, then the program runs for at least 30 s
  before the next one, and a program you open goes on at once. After 5 minutes without input it relaxes, the first
  input brings it back. Everything is restored exactly at the end, also after a crash of
  the daemon (the state is kept in `~/.wisply/pc/mode-state.json`).
- Disk guard (`pc on`): once an hour it looks at the system drive. Below 40 GB free it cleans by itself, only safe
  things: temp files older than a day (never folders of open programs or Claude sessions), npm/pip/cargo/gradle caches
  and Maven versions unused for 60 days (while their tool is not running), `target`/`build`/`node_modules`/`.gradle`
  next to a project marker untouched for 30 days (not git-tracked, not in a worktree with unmerged commits, no
  uncommitted changes), crash dumps, logs older than 14 days and browser caches (only while that browser is closed).
  Nothing is deleted while a game runs. Below 25 GB free a system notification names the biggest folder (never takes
  focus, once per 30 minutes). Never touched: open projects, `build/libs`, Minecraft, game folders, `~/.claude`,
  `~/.wisply` (except old files in `out`), the vault, Documents, Pictures, Downloads, Desktop, anything with
  hard links and anything that looks like a secret. Also once a week when idle, or by hand with `pc clean [--dry]`.
  Deleted files skip the recycle bin; `pc log` says what, where and how big.
- Settings live in `~/.wisply/pc/config.json` (`act`, `warn`, `notify`, `statusline`, `tick_secs`, thresholds,
  `disk_clean_gb`, `disk_warn_gb`, `disk_check_secs`, `disk_scan_secs`, `maven_days`, `clean_kinds` (`temp`, `cache`,
  `dump`, `build`, `log`, `package`, `browser`), `builders`, `background`, `protect`, `protect_paths`, `project_roots`, `ping_host`, `game_exes`).
