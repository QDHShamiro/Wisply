# Wisply Forge grammar (.forge) - for AIs

One statement per line. `#` starts a comment (`#c83a2a` colours are kept). Indent bodies under their `part`.
Units: metres. Angles: degrees. Y is up, the front of a model faces **+Z**. The model is put on the ground (min y = 0).

## Statements
```
model name                      # optional, names the model
let w = 0.45                    # variable; math: + - * / ^ ( ) sin cos tan sqrt min max abs pi (degrees)
let wood = oak tint=#a06030     # a material/colour variable: mat=wood
part name [mat=..] [~k] [parent=other] [pivot x y z] [round r]   # starts a node (own object in the export)
  SHAPE values [modifiers]      # body lines of the part (indented)
  - SHAPE ...                   # subtract from the part (exact)
  & SHAPE ...                   # intersect with the part
def name(a, b=0.1)              # macro; body indented (or close with `end`); b has a default
  box a b 0.1 at 0 a/2 0
name 0.4 0.2 at 1 0 0           # call it like a shape, modifiers apply to the whole call (`name 0.4`: b=0.1)
use "lib.forge" | use "std"     # include a file (relative; "lib:x" = ~/.wisply/forge/lib/x.forge) | built-in parts (below)
use "chair" at 1 0 0 rot 0 90 0 # a whole model as a group (chair_seat ..): a .forge next to this file or built before;
                                # takes at rot scale mirror rep ring mat= parent=; `wisply-forge find stuhl` lists names
origin bottom|center|keep|x y z # default bottom
style realistic|cartoon|horror|lowpoly   # one line for the whole model (see Style)
env sunset|noon|studio|overcast|night|"sky.hdr" [turn=deg ev=stops nobg]  # preview light only; use it when a mood/time of day is asked
```
`rnd(x)` gives 0..1 (same x, same number). `seed` is 0, or 1..N with `--variants N`.

## Shapes (centred on their own origin, except ext/lathe)
```
box w h d          sphere r          cyl r h           cone r1 r2 h      capsule r h
torus R r          wedge w h d       tube r wall h     plane w d
ext "PROFILE" depth                  # extrude 2D profile (x,y) along z, centred in z only
lathe "PROFILE"                      # revolve profile (x = radius, y = height) around Y
sweep "PROFILE" path "x,y,z x,y,z .." [smooth] [closed]  # profile along a path (rails, pipes, frames)
cable "x,y,z x,y,z" r=0.006 sag=0.15  # hanging wire/rope between points (world points, no `at`)
text "OPEN 24/7" h=0.2 depth=0.02 [font="x.ttf"]  # 3D letters, h = letter height, centred, facing +Z
mesh "crate.glb" [fit=0.5] [pick=name] [unit=cm]  # .glb/.obj/.stl/.3mf next to the .forge file, fit = biggest size
gear 20 0.002 0.01 [bore=0.006] [spokes=6] [ring=0.005] [helix=20] | rack 20 0.002 0.01  # teeth module width, axis Z;
                                     # distance of two gears = module*(z1+z2)/2, teeth turn into the gaps by themselves
```
ext and lathe keep the profile's own x,y numbers: `poly 0,0 0.05,0 0,0.7` goes from y=0 to y=0.7,
`at` then shifts it (use `at 0 0 0` when the profile is already in place).
**Sizes:** `w h d` are full sizes, `r` is a RADIUS (`sphere 0.2` and `cyl 0.2 0.5` are 0.4 wide); `scale`
multiplies the finished size (`sphere 0.2 scale 2 1 1` is 0.8 wide). Flat things (screens, doors, boards) are `box`.
cyl/cone/capsule/tube run along Y (upright). `torus` stands in the XY plane like a wheel or a mug
handle; `rot 90 0 0` lays it flat (a barrel hoop, a plate rim); `- box` over half of it leaves an arc (a lamp arm).
PROFILE (2D): `rect w h`, `circle r`, `rounded w h r`, `ngon n r`, `star n r1 r2`, `poly x,y x,y x,y ...`,
each optionally `at x y` / `rot a`, joined with `+` / `-`. Example: `"rect 0.4 0.3 - circle 0.05 at 0.1 0"`.

## Modifiers (any order, after the values)
```
at x y z          position (centre of the shape)
rot x y z         rotation in degrees, applied X then Y then Z
scale s | sx sy sz
round r | bevel r rounded edges | flat chamfer (radius in metres), e.g. round 0.01
subd n            subdivision surface 1-4 (Catmull-Clark): a blocky body becomes a smooth organic shape
taper k           top (local +Y) is k times as wide as the bottom; ext narrows only its depth
seg n             circle segments (default: automatic)
mirror x|y|z|xz   adds mirrored copies (x = copy at -x)
rep n dx dy dz    n copies, each shifted by dx dy dz
ring n r [z]      n copies on a circle of radius r around Y (or x, z: wheel bolts)
mat NAME          material for this body only; on a `-` line it colours the cut faces
```
On a `part` line, `round r` / `bevel r` / `seg n` become the default for its bodies.

## Combining
- Plain lines inside a part are just added (no merge, overlap is fine, cheapest, exact).
- `-` and `&` lines make a real, exact boolean: thin walls and small holes keep their size.
- `~k` on the part line (e.g. `~0.03`) blends all bodies smoothly (organic shapes: heads, trunks, rocks).

## Materials
`mat=NAME` on a part, `mat NAME` on a body. `tint=#c9a06a>#8a3f6e>#3f4fa6` runs along the body (burnt pipe).
Options (on the same line): `tint=#rrggbb scale=2 wear=0.3
dirt=0.3 age=0.5 rough=0.6 metal=0 emit=2 tex=1024`. Coloured presets: `mat paint(#3060a0)`, `mat neon(#ff2a6a)`.
Plain colour: `mat #c83a2a` or `mat red rough=0.6`. Own texture: `mat "albedo.png" normal="n.png"`.
Presets (`wisply-forge mats` lists all 87):
- wood: oak oak_old pine spruce walnut birch cherry mahogany plywood driftwood
- metal: steel_brushed steel_rusty rust iron gunmetal chrome aluminum copper brass bronze gold silver
- stone: concrete brick marble marble_black stone granite sandstone asphalt plaster
- plastic: plastic plastic_red/blue/green/yellow/white/black/grey/orange plastic_glossy rubber silicone
- fabric: fabric_wool fabric_linen denim velvet canvas leather leather_black
- ceramic: tiles_white tiles_blue ceramic porcelain terracotta
- glass/liquid: glass glass_green glass_frosted water juice ice
- organic/food: skin skin_dark hair leaf moss grass bark dough cheese tomato_sauce salami mushroom bone
- paper: cardboard paper paper_old
- paint: paint paint_chipped paint_matte lacquer_black car_paint enamel
- light: neon screen screen_on lamp led
Words like `wood`, `metal`, `white_plastic`, `red_paint` are understood.

## Style (one line, anywhere)
- `realistic`: wear 0.25 and dirt 0.2 on everything. `horror`: grey, dark, aged, dirty.
- `cartoon`: brighter colours, no grime, soft rounded edges. `lowpoly`: few polygons, flat shading.
Values you write yourself (`wear=0.1`, `round 0.02`) always win.

## Part library (`use "std"`; calling a name also loads it)
Each stands on y=0, centred, front +Z; every value is optional (`table` = 1.2 x 0.7 x 0.75 m).
Fittings (knob handle button hinge) sit on z=0 and stick out along +Z. Your own def of the same name wins.
```
plank l w t   board w d t   leg h r   leg_square h s   leg_turned h r   post h s
knob r   handle l r   button r   hinge h r   bolt r l   nut r   hoop R r   pipe_run l r
drawer w h d   door_panel w h t   frame w h b t   slats w h n t   cushion w h d   pillow w h d
wheel r w   screen w h t   bottle r h   jar r h   can r h   bulb r   trunk h r   bush r
tree h r   rock r   table w d h   chair h w   shelf w h d n   cabinet w h d
```
Example: `part desk mat=walnut` / `  table 1.4 0.7 0.75` / `  drawer 0.4 0.12 0.5 at 0.4 0.55 0.35`.

## Rooms and scatter
`room shop 5 4 2.6 thick=0.15 wall=plaster floormat=tiles_white trim=0.1 [ceiling]` (inner w d h; floor top
y=0) then `door s 1.0 2.1 at=-1.2`, `window e 1.2 1.0 sill=0.9`, `opening w 2 2.4` (wall n s e w, width, height,
at = offset from the wall centre): parts shop_floor, shop_wall_n.. with exact holes. `scatter cup 6 on table top
spacing=0.15 scale=0.8..1.2 rot=y|any [align]` places a `def` (no parameters) on the surface of a part above.

## Export extras (command line)
`--lod 3` adds `part_LOD1`, `part_LOD2` (half the detail each). `--collider [hull|box]` adds a convex
`UCX_part` collision mesh per part. `--variants 5` builds seed 1..5 as `name_01.glb`.. plus a contact sheet
`name_variants.png`: write `sphere 0.3*(0.8+0.4*rnd(seed))` for shape changes (without rnd only colours vary).
`wisply-forge doctor x.glb [--fix -o out.glb]` checks a foreign mesh (scale, holes, NaN, doubled faces, normals, UVs).

## Photo (`photo "img.jpg" az=0 el=10`, one line per photo)
Projects a real photo onto the model: the object is cut out of the background, the camera (az = angle
around Y, 0 = looking at the +Z front; el = height angle) is fitted to the silhouette, seen faces get the
photo as texture, hidden faces get its mean colour. `crop=x0,y0,x1,y1` (0..1), `nofit`, `noback`, `notint`,
`nowarp` (no outline warp), `norefit` (lathe radii are not fitted to the photo outline).
`--fit sheet.png` shows photo | model | overlap; `--quality game|photo` (game: <=15k tris, people get
Idle/Walk/Run clips, `--lod 3` and `--bake 1024` on, `--bake 0` = off; photo: 2x detail, 2K texture).

## Human (`human anna height=1.68 sex=female age=30`)
A rigged, clothed person (Unity Humanoid skeleton). Options: `muscle= weight= prop=` (0..1), `african=
asian= caucasian=` (mix), `skin=#c99 eyes=#543`, `shoes=shoe|sneaker|dress|boot|flat:#222`, `hair=short|shoulder|long|ponytail|braid|bun|curly|bald:#321`,
`top=tshirt|longsleeve|tank|crop|dress|shirt|jacket|coat|frock:#246` (frock = mid-thigh coat; jacket/coat open over `inner=#eee`; `tie=#222`
makes it a suit; fabric `:pinstripe|plaid|denim|knit|linen|leather`), `bottom=pants|jeans|skinny|shorts|skirt|longskirt|gown:#333`,
`beard=stubble|short|full:#321`, `collar=#fff cuffs=#fff belt=#222` (trims), `necklace=#db5[:long] bow=#c22[:neck] bag=#643` (crossbody), `hat=beanie:#454`, `glasses=sun|clear:#111`, `arms=45` (0 = T-pose), `at=x,y,z
turn=deg`, `face=photo.png@lx,ly,rx,ry,mx,my` (photo face on the head; eye, eye, mouth as fractions of the photo). `morph nose-scale-vert 0.4` after it shapes one region (list: `wisply-forge morphs`).

## Creature (`creature rex trex length=12`) - rigged animal, painted bump-mapped skin
Kinds `trex raptor longneck horse dragon`; `length=` nose to tail (m); `neck= tail= leg= bulk= snout= jaw=` (multipliers); `legs=2|4
wings[=s] nowings horns[=s] crest[=s]`; `color= belly= eyes= mane= hornc= pattern=scales|stripes|spots|plain|coat[:#mark] at=x,y,z turn=deg`.

## Motion (clips in GLB and FBX; `--strip s.png` shows them, parts that collide are a warning)
`joint door hinge at=left to=90` (axis=y, at=x,y,z), `joint drawer slide to=0.3` (axis=z), `joint fan spin turns=3`:
there and back in `secs=2`; `once`, `clip=Open`, or any formula `by=30*sin(360*t)` with t 0..1. `joint b spin with=a`
follows a (gears by their teeth), `lift=0.01` = cam; piston `joint p slide axis=y with=crank pin=x,y,z`, rod
`joint rod link crank p pin=x,y,z end=x,y,z`. Film: `camera 0 at 2 1 3 look 0 0.5 0 fov=40`, `camera 1 at ..`, `--frames dir`.

## Forgiving
Synonyms work (cylinder, cube, ball, pipe, pos, position, rotate, color, material, ...). `at(0, 0.5, 0)` and
commas are fine. Missing values get defaults with a warning (`box 0.3` = cube). Typos are corrected with a warning.

## Example 1: chair
```
model chair
let h = 0.45
part seat mat=oak_old
  box 0.44 0.04 0.42 at 0 h 0 round 0.006
part legs mat=oak_old
  cyl 0.018 h at 0.19 h/2 0.18 mirror xz
part back mat=oak_old
  box 0.44 0.5 0.03 at 0 h+0.27 -0.2 round 0.01
  - box 0.3 0.12 0.05 at 0 h+0.38 -0.2 round 0.02
part cushion mat=fabric_wool tint=#7a2020 ~0.02
  box 0.4 0.03 0.38 at 0 h+0.035 0 round 0.015
```

## Example 2: mug (lathe + handle)
```
model mug
part body mat=ceramic(#2a6ab0) round 0.003
  tube 0.045 0.005 0.1 at 0 0.05 0
  cyl 0.045 0.006 at 0 0.003 0
part handle mat=ceramic(#2a6ab0)
  torus 0.03 0.007 at 0.05 0.05 0                 # handle
```

## Tips
- First write the asked total size as a comment (`# 0.5 w x 0.45 h x 0.45 d`) and keep every part inside it.
- Think in real sizes (a chair seat is 0.45 m high). Stack parts from the ground up: a part of height h
  on top of y0 gets `at 0 y0+h/2 0`; its top is y0+h. The last top must equal the total height asked for.
- Height is always Y. "Standing upright" / "point up" means the long side goes along Y (a sword: `box 0.05 0.8 0.008`).
- Use `round` on almost everything (0.002-0.02): real objects have soft edges. Prefer `mirror`, `rep`, `ring` over
  copied lines (`box ... rep 4 0.1 0 0`). Keep parts few and named (seat, legs, back).
- Output: `ok NAME tris=.. parts=.. mats=.. size=WxHxD 9ms` or `file:line:col: error: ... | hint: ...`.
