# Wisply Forge grammar (.forge) - for AIs

One statement per line, bodies indented under their `part`. `#` starts a comment (`#c83a2a` is a colour).
Metres, degrees, Y is up, the front faces **+Z**; the model is put on the ground by itself.
**Chapters** (print one only when the task needs it): `wisply-forge grammar human` (people), `creature` (animals,
dragons), `motion` (moving parts, camera, films), `rooms` (walls, doors, scatter), `photo`, `export` (LODs, viewer ..),
`prove` (printable, stands, holds a load).

## Statements
```
model name
let w = 0.45                    # math: + - * / ^ ( ) sin cos tan sqrt min max abs pi (degrees)
let wood = oak tint=#a06030     # a material: mat=wood
let body = "curve 0,0 0.2,0.1 0,0.5 mirror"   # an outline: ext body 0.1 | "body - circle 0.05"
part name [mat=..] [~k] [parent=other] [pivot x y z] [round r]   # an object of its own in the export
  SHAPE values [modifiers]
  - SHAPE ...                   # cut out of the part (exact: thin walls and small holes keep their size)
  & SHAPE ...                   # keep only what is inside
box .. at 0 n/10 0 for n=1..19  # any line once per value (`step 0.5`; a list: n=3,5,7 or m=oak,pine)
for n=1..3 | if n > 2 and m == oak | else   # the same as blocks
def name(a, b=0.1)              # macro, body indented; call it like a shape: `name 0.4 at 1 0 0`
use "lib.forge" | use "std"     # include a file next to this one ("lib:x" = ~/.wisply/forge/lib/x.forge)
use "chair" at 1 0 0 rot 0 90 0 # a whole model, also one built before (`wisply-forge find stuhl` lists them)
joint door hinge at=left to=90 | joint drawer slide to=0.3 | joint fan spin turns=3   # moves a part, there and back
                                # [axis=y secs=2 once clip=Open]; gears, pistons, rods, camera, films: chapter motion
origin bottom|center|keep|x y z
human anna height=1.68 sex=female age=30 | creature rex horse length=2.4   # a rigged person or animal with skin and
                                # its own Idle, Walk, Run clips: one line, no shapes, no `joint`; options: their chapter
style realistic|cartoon|horror|lowpoly   # realistic = a little wear and dirt, horror = dark and aged
env sunset|noon|studio|overcast|night|"sky.hdr" [turn=deg ev=stops nobg]  # light of the preview
```
Plain bodies of a part are only added (overlap is fine). `~0.03` on the part line melts them smoothly (heads, trunks,
rocks). `rnd(x)` gives 0..1; `seed` is 1..N with `--variants N`.

## Shapes (centred on their own origin, except ext/lathe)
```
box w h d          sphere r          cyl r h           cone r1 r2 h      capsule r h
torus R r          wedge w h d       tube r wall h     plane w d
ext "PROFILE" depth                  # 2D profile (x,y) made deep along z, centred in z only
lathe "PROFILE"                      # profile (x = radius, y = height) turned around Y
sweep "PROFILE" path "x,y,z x,y,z .." [smooth] [closed]  # along a path (rails, pipes, frames); path body = an outline
cable "x,y,z x,y,z" r=0.006 sag=0.15  # hanging wire between points of the model
text "OPEN 24/7" h=0.2 depth=0.02 [font="x.ttf"]  # letters facing +Z, centred
mesh "crate.glb" [fit=0.5] [pick=name] [unit=cm]  # .glb/.obj/.stl/.3mf, fit = biggest size
gear 20 0.002 0.01 [bore=0.006] [spokes=6] [ring=0.005] [helix=20] | rack 20 0.002 0.01  # teeth module width, axis Z;
                                     # distance of two gears = module*(z1+z2)/2, the teeth find their gaps
```
`w h d` are full sizes, `r` is a RADIUS. cyl/cone/capsule/tube stand upright along Y. `torus` stands like a wheel or a
mug handle, `rot 90 0 0` lays it flat; `- box` over half of it leaves an arc. ext and lathe keep the numbers of the
profile (`poly 0,0 0.05,0 0,0.7` goes from y=0 to 0.7).
PROFILE: `rect w h`, `circle r`, `rounded w h r`, `ngon n r`, `star n r1 r2`, `bent w sag t` (bowed strip), `poly x,y x,y ..`,
`curve x,y x,y ..` (smooth through few points, the same point twice = a corner; `mirror` adds the other half), each
with `at x y` / `rot a`, joined by `+` / `-`: `"rect 0.4 0.3 - circle 0.05 at 0.1 0"`.
A guitar body: `curve 0,0 0.2,0.1 0.13,0.3 0,0.5 mirror`. A vase: `lathe "curve 0,0 0.05,0 0.05,0 0.08,0.1 0,0.25"`.

## Modifiers (any order, after the values)
```
at x y z | rot x y z | scale s | scale sx sy sz
round r | bevel r rounded edges, flat chamfer: round 0.01
subd n            1-4: a blocky body becomes a smooth organic shape
taper k           the top is k times as wide as the bottom
seg n             circle segments (default: automatic)
mirror x|y|z|xz   adds mirrored copies (x = copy at -x)
rep n dx dy dz    n copies, each shifted by dx dy dz
ring n r [z]      n copies on a circle around Y (or x, z: wheel bolts)
mat NAME          for this body only; on a `-` line it colours the cut faces
```

## Materials
`mat=NAME` on a part, `mat NAME` on a body, options behind it: `tint=#rrggbb scale=2 wear=0.3 dirt=0.3 age=0.5 rough=0.6
metal=0 emit=2 tex=1024`. `tint=#c9a06a>#8a3f6e>#3f4fa6` runs along the body. Coloured: `paint(#3060a0)`, `neon(#ff2a6a)`.
Plain: `mat #c83a2a`, `mat red rough=0.6`. Own picture: `mat "albedo.png" normal="n.png"`. Words like `white_plastic` work.
- wood: oak oak_old pine spruce walnut birch cherry mahogany plywood driftwood
- metal: steel_brushed steel_rusty rust iron gunmetal chrome aluminum copper brass bronze gold silver
- stone: concrete brick marble marble_black stone granite sandstone asphalt plaster tiles_white tiles_blue
- plastic: plastic plastic_glossy rubber silicone; paint: paint paint_chipped paint_matte lacquer_black car_paint enamel
- fabric: fabric_wool fabric_linen denim velvet canvas leather leather_black; ceramic porcelain terracotta
- glass glass_green glass_frosted water juice ice; light: neon screen screen_on lamp led; cardboard paper paper_old
- organic: skin skin_dark hair leaf moss grass bark dough cheese tomato_sauce salami mushroom bone

## Part library (one line replaces ten, use it wherever it fits)
Each stands on y=0, centred, front +Z, every value optional. The first row sits on a surface at z=0 and sticks out to +Z.
```
knob r   handle l r   button r   hinge h r   dial r h   lens r l   gauge r   handwheel r   vent w h n
bolt r l   nut r   flange r t n   bearing r b w   spring r h   hoop R r   pipe_run l r   foot r h   castor r
wheel r w   star_base r h n   grip l r   leg h r   leg_square h s   leg_turned h r   post h s   plank l w t
board w d t   frame w h b t   slats w h n t   drawer w h d   door_panel w h t   cushion w h d   pillow w h d
screen w h t   bulb r   bottle r h   jar r h   can r h   cup r h   saucer r   trunk h r   bush r   tree h r   rock r
table w d h   chair h w   shelf w h d n   cabinet w h d
```

## Example
```
model chair                     # 0.44 w x 0.96 h x 0.42 d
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

## Tips
- First the asked total size as a comment; every part stays inside it, the last top equals the total height.
  A part of height h on top of y0 gets `at 0 y0+h/2 0`. "Upright" means the long side goes along Y.
- Never write a line or an outline twice: `mirror`, `rep`, `ring`, `for`, `def`, `let`. Few, named parts.
- What makes it look real: `round` on almost every edge (0.002-0.02), thin gaps between parts, a second and third
  material, and the small things (screws, seams, feet, buttons, labels, rims), most of all where the eye is near.
- Output: `ok NAME tris=.. size=WxHxD 9ms` or `file:line:col: error: .. | hint: ..`. Warnings name what a picture would
  show (floating, hidden, flickering parts, a wrong size) with the move that repairs it. Without one, one look is enough.
