# 3D models and films

[Back to the front page](../README.md)

Your AI writes a short text file, Forge turns it into a finished model: closed shapes, materials, moving parts, a
preview picture and the files for a game engine, a 3D printer or a CAD program. It is one small Rust program that comes
with Wisply and runs only when it is called.

<p align="center">
  <img src="forge.jpg" alt="Six models built from text: a motorcycle engine, a camera, a shepherd dog, a woman in a jacket, an espresso machine and a house" width="720">
</p>

## Install and first model

Forge comes with Wisply: the one line in [Quick start](../README.md#quick-start) installs both. Save this as
`mug.forge`:

```
model mug
part body mat=ceramic(#2a6ab0) round 0.003
  tube 0.045 0.005 0.1 at 0 0.05 0
  cyl 0.045 0.006 at 0 0.003 0
part handle mat=ceramic(#2a6ab0)
  torus 0.03 0.007 at 0.05 0.05 0
```

Then build it:

```
wisply forge build mug.forge -o mug.glb --png mug.png
```

The answer is one line (triangles, size, time). `mug.png` shows the mug from the front, the side, the top and at an
angle.

## Use it with any AI

| Your AI | How it gets Forge |
|---|---|
| Claude Code | `setup` adds the plugin, its skill `wisply:forge` loads when you ask for a model |
| Codex, Cursor, Gemini CLI, VS Code (Copilot chat), Claude Desktop, LM Studio, Bionic, Cline, Roo Code, Zed, Windsurf, Antigravity | `setup` adds the MCP server, which has the tool `forge` |
| Any other AI that can run commands | tell it: run `wisply forge help` and follow it |

An app without a shell reads the language through the MCP tool `wisply` with `cmd` set to `forge grammar`. If `setup` did
not find your app, `wisply install <app>` adds it ([Install](install.md)).

## What it builds

| | |
|---|---|
| Objects and machines | exact cuts, rounded edges, bolts, gears, springs, text, and more than 80 materials |
| People | `human anna height=1.68 sex=female age=30 hair=long top=tshirt`: rigged, dressed, with clips to stand, walk and run |
| Animals | `creature rex horse`: dogs, cats, horses, cattle, big cats, birds, dinosaurs, a dragon |
| Houses and rooms | `building 9 8 2 style=house` or `room` with doors, stairs, windows, roof and furniture. Copies share their meshes, so a street of twenty houses stays a small file |
| Nature | trees, plants, rocks, water |

A word that Forge doesn't know gets a message with the closest known word, never a silent guess.

## Files

| Ending | For |
|---|---|
| `glb`, `fbx`, `obj` | game engines and other 3D programs, with bones and clips in GLB and FBX |
| `stl`, `3mf` | 3D printers |
| `step` | CAD programs |
| `html` | a page to turn the model, cut it open and measure it, without internet |

It reads STEP, STL, 3MF, OBJ and GLB as well: `mesh "crate.glb" fit=0.5` places a finished file in a scene.

## Why it needs few tokens

- Problems come as text: `warn cup floats 40 cm off top | move it by 0 -0.4 0`. The AI looks at a picture once at
  the end, not after every step.
- `wisply forge patch mug.forge` takes only the changed block. Parts that stayed the same aren't built again.
- `wisply forge find chair` lists what was built before, and `use "chair" at 1 0 0` places it in a new scene.
- The guide (`wisply forge grammar`) is one page. A chapter such as `grammar motion` is read only when the task needs it.
- The same text always gives the same file, byte for byte. Nothing is uploaded, and no graphics card is needed.

## Motion and film

`joint door hinge at=left to=90` opens a door. Drawers, fans, gears, cams and pistons work the same way, and parts that
run into each other give a warning. `--strip moves.png` shows six moments of every clip in one picture.

`camera 0 at 2 1.6 3 look 0 1 0` and a second line starting `camera 1 at` describe a camera move from the start to the
end. `--film out.mp4` writes the film (it needs ffmpeg on the PATH) and `--frames dir` writes single pictures.

## Before you print

`wisply forge prove part.forge` names thin walls and overhangs, and says how far the part can tilt before it falls.
`--load "seat 90kg"` shows where it bends or breaks. These are estimates, not a certificate.

## Licence

Forge is part of Wisply, under the Apache License 2.0 ([LICENSE](../LICENSE), [NOTICE](../NOTICE)). People are built from
the MakeHuman base mesh, which is CC0.
