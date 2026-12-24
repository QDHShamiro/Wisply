---
name: forge
description: Builds 3D models, animations and short films from short .forge code with `wisply forge` (Wisply Forge) and shows a preview PNG to check. Use for every 3D model - props, characters, moving parts, camera films, game assets (FBX/GLB for Unity), 3D printing (STL/3MF), CAD (STEP). Do not model by hand in another tool.
---

# 3D models with Wisply Forge

`wisply forge <args>` passes everything 1:1 to `wisply-forge`. You write a small `.forge` text file, it builds the mesh, the materials and the exports in milliseconds, and one PNG shows the model from 4 sides so you can check it.

## When
- Any 3D model: a prop, a character, a building, a game asset, a part to print. Also moving parts and a film of a model.
- Not for photos, 2D art or editing an existing scene in an engine.

## Workflow
1. Read the grammar once: `wisply forge grammar` prints the core (units, shapes, materials, finished parts). People, animals, motion and films, rooms, photos and exports have their own chapter, print it only when needed: `wisply forge grammar human`.
2. Write `x.forge` (units and axes are in the grammar; keep real sizes, e.g. a chair is about 0.45 x 0.9 x 0.45 m).
3. Build: `wisply forge build x.forge -o x.fbx`
   - One line comes back: `ok chair tris=1840 parts=4 mats=2 size=0.44x0.97x0.42 9ms`. Warnings are one line each and name what a picture would show: `x.forge:6: warn cup floats 1.5 cm off top | hint: move it by 0 -0.015 0`.
   - An error reads `x.forge:7:12: error: ... | hint: ...`.
4. Change only what is wrong. Never write the whole file again: send the changed blocks, `wisply forge patch x.forge -o x.fbx <<'E'` followed by the new `part`, `def` or `let` (same name = replaced, `drop NAME` = removed) and `E`.
5. No warning left: add `--png x.png` once and look at it (front, side, top, 3/4). Compare with what was asked: proportions, missing parts, wrong colours. Patch, and look again only when the change can be seen.

## Write little
- A finished part first (`lens`, `wheel`, `chair` ..), then `def` for what comes twice, `for`, `ring`, `rep` and `mirror` for rows.
- A round outline is a `curve` through a few points with `mirror`, not a long `poly`. Used twice: `let`.
- No long numbers: 3 decimals are 1 mm. Let `n` and formulas do the arithmetic, do not write results out.

## Animation and film
1. Build the still model first until it is right. Then `wisply forge grammar motion` and add one `joint` line per moving part, one `camera` line per shot, by `patch`.
2. `--strip s.png` shows six moments of every clip in one picture. Look at it once; parts that collide come as a warning.
3. `--frames dir fps=24 size=1280x720` writes the film as pictures, `ffmpeg -framerate 24 -i dir/%04d.png -pix_fmt yuv420p film.mp4` joins them. Do this last, once the strip is right.

## Will it print, stand and hold?
- `wisply forge prove x.forge` checks walls, overhangs and joint gaps for printing and the tipping angle.
- `wisply forge prove x.forge --load "seat 90kg" --heat h.png` estimates stress, bending and safety. More: `wisply forge grammar prove`.

## Commands
- `wisply forge build f.forge [-o out.glb|fbx|obj|stl|3mf|step|html ...] [--png p.png] [--check]` (`html` = a viewer to turn and measure)
- `wisply forge patch f.forge [-o ..] [--png p.png]` (changed blocks on stdin, or `--with change.forge`)
- `wisply forge check f.forge` (parse and validate only, under 5 ms)
- `wisply forge info model.glb` · `wisply forge mats` (material presets) · `wisply forge find WORDS` (models built before, place one with `use NAME at x y z`)
- Exit code is not 0 on an error. A missing exe prints one line: `err: wisply-forge is not installed -> try: wisply setup`.

## MCP
The `forge` tool takes `code` (source text, no file needed) or `path`, `out` (list of export files) and `png` (default true). It returns the result line, `png: <path>` and `path: <file>`. To change the model call it with that `path` and as `code` only the changed blocks. Open the PNG once no warning is left.

## Rules
- Look at the PNG before you call a model done, once the text has no warning; the result line alone does not show a wrong shape.
- Use the finished parts of the grammar (`knob`, `wheel`, `lens`, `castor` ..) before you build one by hand: one line, more detail.
- 3D printing: run `prove`, then export STL or 3MF and check `size=` against the wanted size in metres.
- Game assets: export FBX (Unity, Y-up, cm) or GLB; keep the triangle count in `tris=` reasonable for the target.
- Exports are deterministic: the same code gives the same file.
