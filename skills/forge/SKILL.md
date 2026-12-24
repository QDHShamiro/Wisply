---
name: forge
description: Builds 3D models from short .forge code with `wisply forge` (Wisply Forge) and shows a preview PNG to check. Use for every 3D model - props, characters, game assets (FBX/GLB for Unity), 3D printing (STL/3MF). Do not model by hand in another tool.
---

# 3D models with Wisply Forge

`wisply forge <args>` passes everything 1:1 to `wisply-forge`. You write a small `.forge` text file, it builds the mesh, the materials and the exports in milliseconds, and one PNG shows the model from 4 sides so you can check it.

## When
- Any 3D model: a prop, a character, a building, a game asset, a part to print.
- Not for photos, 2D art or editing an existing scene in an engine.

## Workflow
1. Read the grammar once: `wisply forge grammar` (provided by the exe, it prints grammar.md: units, parts, materials, examples).
2. Write `x.forge` (units and axes are in the grammar; keep real sizes, e.g. a chair is about 0.45 x 0.9 x 0.45 m).
3. Build: `wisply forge build x.forge -o x.fbx --png x.png`
   - One line comes back: `ok chair tris=1840 parts=4 mats=2 size=0.44x0.97x0.42 9ms`. Warnings are one line each.
   - An error reads `x.forge:7:12: error: ... | hint: ...`; fix that line and build again.
4. Look at `x.png` (front, side, top, 3/4). Compare with what was asked: proportions, missing parts, floating pieces, wrong colours.
5. Improve the code, build again. Repeat until the picture is right (usually 2 to 4 rounds). Then export the formats the user needs.

## Commands
- `wisply forge build f.forge [-o out.glb|fbx|obj|stl|3mf ...] [--png p.png] [--check]`
- `wisply forge check f.forge` (parse and validate only, under 5 ms)
- `wisply forge info model.glb` · `wisply forge mats` (material presets) · `wisply forge grammar`
- Exit code is not 0 on an error. A missing exe prints one line: `err: wisply-forge is not installed -> try: wisply setup`.

## MCP
The `forge` tool takes `code` (source text, no file needed) or `path`, `out` (list of export files) and `png` (default true). It returns the result line and `png: <path>`. Open that PNG to look at it.

## Rules
- Always look at the PNG before you call a model done; the result line alone does not show a wrong shape.
- 3D printing: export STL or 3MF and check `size=` against the wanted size in metres.
- Game assets: export FBX (Unity, Y-up, cm) or GLB; keep the triangle count in `tris=` reasonable for the target.
- Exports are deterministic: the same code gives the same file.
