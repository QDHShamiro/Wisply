# Wisply Motion for AI agents

This guide is for Claude, Codex and other agents that edit videos with Wisply Motion, and for agents working on the Wisply Motion code itself.

## Editing videos

Start the MCP server with `wisply motion mcp`. You can also call the same tools as `wisply motion <tool> ...` on the command line. Both have the same names and the same arguments.

Work loop:

1. **Start.** `new <project.motion.json> --media a.mp4 b.mp4` sets size and fps from the first video. Use `--preset vertical|square|portrait|uhd` for another shape. For an existing project, run `info` first: it shows one short line per clip, with ids like `c3`, and any problems.
2. **Edit.** Use the small tools: `split`, `trim`, `cut`, `delete`, `move`, `text`, `effect`, `transition`, `set`, `keyframe`. Use `apply` to send many ops in one step, which is also one undo. `keyframe --remove` deletes a key; eases are linear, in, out, in_out, sine, circ, back, expo, bounce, elastic, hold. `animate <clip> --in pop --out fade --loop pulse --text karaoke` adds ready-made animations (`none` removes one; a wrong name lists the valid ones). `ramp <clip> montage|hero|bullet|flash_in|flash_out|speed_up|slow_down|jump_cut|none` sets a speed curve and keeps the same footage (later clips move along). Pro edits: `slip <clip> <seconds>` shows other footage in place, `roll <clip> <seconds>` moves the cut at the end of the clip, `style <from> <to...>` copies transform, effects, animation, blend and text style (`--only effects,blend`), `detach <clip>` moves a video's sound to an audio track for J and L cuts. `html --code '<h1 class="t">Hi</h1><style>…</style>' --at 1 --duration 3` adds an HTML/CSS layer (transparent page at canvas size, CSS animations follow the timeline; `window.fwSeek(t)` for JS timelines, which must draw from `t` alone; needs Edge or Chrome; keep its pictures next to the page, one from the internet makes the render many times slower). `shape <kind> --w 300 --fill none --stroke "#ffcc00" --draw 1` adds a vector rect, ellipse, line, star, polygon or pie that stays sharp at any scale; keyframe `shape.width`, `shape.trim_end` and the other `shape.*` fields like `x`. Effects `mask`, `chroma_key` and `luma_key` cut out parts of a clip; `set <clip> blend overlay` (or soft_light, hard_light, darken, lighten, difference, exclusion, color_dodge, color_burn, add, screen, multiply) mixes it with what is below. `wisply motion schema ops` lists every op.
3. **Smart helpers.**
   - `silence`: cut pauses.
   - `transcribe`, then `cut-words`: edit by text. Use `--phrase "..."`, `--words 12-15` or `--fillers`.
   - `captions`: burn in captions. `--words karaoke` lights up each word as it is spoken.
   - `reframe`: make it vertical. After `setup face` (once) it keeps faces in the crop; `face` shows where the faces are.
   - `beats` and `beatcut`: cut to music. `beats` gives beats, bar starts, the drop and sections; `beats --mark` writes them as markers (a new run replaces only those and keeps yours), and `markers` lists, adds and clears markers. `beatcut --pattern 2,2,1,1` sets shot lengths in beats.
   - `look --style clean|full|velocity|montage|cine`: beat-synced looks. `velocity` cuts every two beats with fast-in speed curves, `montage` punches every beat with whip cuts, `cine` is a dark grade with grain.
   - `social`: all of the above in one step.
   - `sfx <kind> --at 2.4,6`: sound effects made from code (whoosh, hit, riser, pop, ...) with their hit on each time; `beat` makes a demo song. `sfx --list` shows the kinds.
   - `duck`: music dips under speech. A script with music or speech comes out at -14 LUFS by itself, `render --loudness -10.5` sets another target; `loudness` measures it.
4. **Check.** `sheet` returns one image of the whole edit. `frame --at <s>` returns one frame. Look at them before you render.
5. **Render.** Run `render -o out.mp4`. Add `--scale 0.5` for a quick draft. Several projects go in one call: `render a.motion.json b.motion.json -o <folder>`. A render that was stopped goes on where it was when you run it again. Read `warnings` in the report: they say which page was drawn the slow way, and why.

Rules that save time:

- Times are seconds on the timeline. `in` is the start inside the source file.
- `cut` and `silence` close the gap on all tracks, so captions and music stay in sync.
- Ripple cuts keep the saved transcript in sync. Run `transcribe` once, then cut as often as you want.
- Every change can be undone with `undo`, including a whole `apply` batch or a whole `social` step.
- Errors say what to do next. Read them before you retry.
- `plugins` lists the effects and transitions with their parameters. `plugin-new` creates a new one that works without a rebuild.

## Working on the code

- Rust 2024 workspace. The crates are listed in the README.
- The CLI and the MCP tools come from one table: the `tools!` macro in `crates/wisply-motion/src/tools.rs`.
  - A new tool is one `Args` struct and one function. Derive `clap::Args`, `Deserialize` and `JsonSchema` on the struct. Its doc comment becomes the help text and the MCP description, so write it for an agent.
  - Add the tool with one line in the table.
- Edits go through `motion_core::Op` and `Editor`. Never change a `Project` by hand inside a tool. Use `Doc::edit` / `Doc::with` / `Doc::cut` so undo and the transcript sync keep working.
- The editor (`studio/` and `src/studio.rs`) never edits a project itself either. Its page calls the same tools through `/tool`, like an MCP client.
  - One thread owns the preview renderer (`src/studio/frames.rs`), only the newest request is drawn.
  - The play clock is the sound the browser has played.
- An export keeps its parts in `.wisply-motion/export/` until the video is done (`motion-render/src/draft.rs`), and the same export goes on with them.
  - Everything that changes the video has to be in `Film::inputs` (`export.rs`), or a render goes on with old pictures.
  - All frames of a page are drawn in one way, by the painter or in tabs. When that has to change, the video starts over.
- HTML pages are drawn on the graphics card by `motion-media/src/html/painter.rs`, with one screenshot per frame by the tabs in `html.rs`. `check.rs` compares the two while the painter works. A new trick in the painter needs a page in its tests that comes out wrong without it.
- Checks before a PR: `cargo fmt --all`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`.
  - Tests that need FFmpeg or a GPU skip themselves when they are missing.
