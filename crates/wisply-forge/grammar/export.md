# Export extras (command line)
`--lod 3` adds `part_LOD1`, `part_LOD2` (half the detail each). `--collider [hull|box]` adds a convex
`UCX_part` collision mesh per part. `--variants 5` builds seed 1..5 as `name_01.glb`.. plus a contact sheet
`name_variants.png`: write `sphere 0.3*(0.8+0.4*rnd(seed))` for shape changes.
`wisply-forge doctor x.glb [--fix -o out.glb]` checks a foreign mesh.
`-o x.html` is a viewer in one file (turn, cut open, measure, clips), `--sheet x.html` a printable building guide.
Light of the preview: `env sunset|noon|studio|overcast|night|"sky.hdr" [turn=deg ev=stops nobg]`. `mat .. tex=1024 age=0.5
normal="n.png"` = finer or own textures, `text .. font="x.ttf"`. `use "std"` is loaded by itself; `lib:x` =
~/.wisply/forge/lib/x.forge.
