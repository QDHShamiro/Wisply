# Wisply Forge grammar (.forge)

One statement per line, bodies indented under their `part`, `#` = comment (`#c83a2a` is a colour). Metres, degrees, Y is up,
the front faces **+Z**; the model is put on the ground by itself.
**Chapters**, only when the task needs one: `wisply-forge grammar motion` (camera, films, exploded views, pistons), `nature`
(water, plants, weather), `rooms` (walls, doors, houses, streets, scatter), `human` (photo face, exact build, trims),
`photo`, `export` (LODs, viewer, light ..), `prove` (printable, stands, holds a load).

## Statements
```
model name
let w = 0.45                    # math: + - * / ^ ( ) sin cos tan sqrt min max abs pi (degrees), rnd(x) = 0..1
let wood = oak tint=#a06030     # a material: mat=wood
let body = "curve 0,0 0.2,0.1 0,0.5 mirror"   # an outline: ext body 0.1 | "body - circle 0.05"
part name [mat=..] [~k] [parent=other] [pivot x y z] [round r]   # an object of its own in the export
  SHAPE values [modifiers]
  - SHAPE ...                   # cut out of the part (exact)
  & SHAPE ...                   # keep only what is inside
box .. at 0 n/10 0 for n=1..19  # a line once per value (`step 0.5`; a list: n=3,5,7 or m=oak,pine)
for n=1..3 | if n > 2 and m == oak | else   # the same as blocks
def name(a, b=0.1)              # macro, body indented; used like a shape: `name 0.4 at 1 0 0`
use "chair" at 1 0 0 rot 0 90 0 # a model built before (`wisply-forge find chair`) or a file; `use "lib.forge"` = its defs
joint door hinge at=left to=90 | joint drawer slide to=0.3 | joint fan spin turns=3   # moves a part
human anna height=1.68 sex=female age=30 | creature rex horse length=2.4   # a rigged person or animal
origin bottom|center|keep|x y z
style realistic|cartoon|horror|lowpoly   # horror = dark and aged
```
Plain bodies of a part are only added (overlap is fine). `~0.03` on the part line melts them smoothly (heads, trunks, rocks).
`joint`: there and back in `secs=2`; `axis=y at=x,y,z once clip=Open` or a formula `by=30*sin(360*t)` (t 0..1);
`joint b spin with=a` follows a, gears by their teeth.
`human`, `creature`: one line = body, skin and its own Idle, Walk, Run clips, so no shapes and no `joint`; `at=x,y,z turn=deg`.
People: `hair=short|shoulder|long|ponytail|bun|curly|bald:#321 beard=short:#888 top=tshirt|longsleeve|shirt|dress|jacket|coat:#246
inner=#eee tie=#b22` (jacket + tie = suit) `bottom=pants|jeans|shorts|skirt:#333 shoes=shoe|sneaker|boot:#222 bag=#643
glasses=clear hat=beanie:#454 build=slim|broad|heavy pose=sit|wave mood=smile`.
Creatures: `trex raptor longneck triceratops stegosaurus dragon horse dog cat cow bird` (pony, eagle ..), length nose to tail;
`neck= tail= leg= bulk= snout= jaw=` (multipliers), `legs=2|4 wings nowings horns crest`, `color= belly= eyes= mane=
pattern=scales|stripes|spots|plain|coat|patches|saddle[:#mark]`.

## Shapes (centred on their own origin, except ext/lathe)
```
box w h d          sphere r          cyl r h           cone r1 r2 h      capsule r h
torus R r          wedge w h d       tube r wall h     plane w d
ext "PROFILE" depth                  # outline (x,y) made deep along z, centred in z only
lathe "PROFILE"                      # outline (x = radius, y = height) turned around Y
sweep "PROFILE" path "x,y,z x,y,z .." [smooth] [closed]  # rails, pipes, frames
cable "x,y,z x,y,z" r=0.006 sag=0.15
text "OPEN 24/7" h=0.2 depth=0.02    # letters facing +Z, centred
mesh "crate.glb" [fit=0.5] [pick=name] [unit=cm]  # .glb .obj .stl .3mf .step, fit = biggest size
gear 20 0.002 0.01 [bore=0.006] [spokes=6] [helix=20] | rack 20 0.002 0.01  # teeth module width, axis Z;
                                     # distance of two gears = module*(z1+z2)/2
```
Full sizes, but `r` is a RADIUS. cyl/cone/capsule/tube stand along Y. `torus` stands and faces +Z (a mug handle at the
side +X), `axis=y` lays it flat. ext and lathe keep the numbers of the outline (`poly 0,0 0.05,0 0,0.7` goes from y=0 to 0.7).
PROFILE: `rect w h`, `circle r`, `rounded w h r`, `ngon n r`, `star n r1 r2`, `bent w sag t` (bowed strip), `poly x,y x,y ..`,
`curve x,y x,y ..` (smooth through few points, the same point twice = a corner; `mirror` adds the other half), each
with `at x y` / `rot a`, joined by `+` / `-`: `"rect 0.4 0.3 - circle 0.05 at 0.1 0"`.
A vase: `lathe "curve 0,0 0.05,0 0.05,0 0.08,0.1 0,0.25"`.

## Modifiers (any order, after the values)
```
at x y z | rot x y z | scale s | scale sx sy sz
on 0.7 | on seat    lower edge at y=0.7, or standing on the part `seat` above; then `at x z` is enough
under 0.75          the upper edge there (`under top` = hangs below that part)
axis=x|y|z          a cyl, cone, tube, torus, lathe, gear, text points that way; `ext "PROFILE" 0.5 axis=x` = a side
                    view (z,y), 0.5 wide along x, axis=y = a plan (x,z)
round r | bevel r   rounded edges, flat chamfer
subd n              1-4: a blocky body becomes a smooth organic shape
taper k             the top is k times as wide as the bottom
seg n               circle segments (default: automatic)
mirror x|y|z|xz     adds mirrored copies (x = copy at -x); on its own line: of the whole part
rep n dx dy dz      n copies, each shifted
ring n r [z]        n copies on a circle around Y (or x, z: wheel bolts)
mat NAME            for this body only; on a `-` line it colours the cut faces
```

## Materials
`mat=NAME` on a part, `mat NAME` on a body, then `tint=#rrggbb scale=2 wear=0.3 dirt=0.3 rough=0.6 metal=0 emit=2`.
`tint=#c9a06a>#8a3f6e` runs along the body. Colours: `mat #c83a2a`, `mat red`, `paint(#3060a0)`, `neon(#ff2a6a)`. Picture:
`mat "a.png"`. Common words work: woods, metals, stones, `white_plastic`, `leather`, `glass`, `water`, `gravel`, `grass` ..
Worth knowing: oak_old plywood steel_brushed steel_rusty plaster tiles_white paint_chipped car_paint enamel fabric_wool
fabric_linen denim velvet porcelain terracotta glass_frosted screen_on lamp led cardboard soil moss leaf bark skin hair bone.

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
part seat mat=oak_old
  box 0.44 0.04 0.42 under 0.47 round 0.006
part legs mat=oak_old
  cyl 0.018 0.43 at 0.19 0.18 on 0 mirror xz
part back mat=oak_old
  box 0.44 0.49 0.03 at 0 -0.195 on seat round 0.01
  - box 0.3 0.12 0.05 at 0 -0.195 on 0.77 round 0.02
```

## Tips
- First the asked total size as a comment; every part stays inside it, the last top equals the total height.
  Stack with `on` and `under`: no half heights to add up. "Upright" means the long side goes along Y.
- Never write a line or an outline twice: `mirror`, `rep`, `ring`, `for`, `def`, `let`. Few, named parts.
- What looks real: `round` on almost every edge (0.002-0.02), thin gaps between parts, several materials, and the small
  things (screws, seams, feet, buttons, labels, rims).
- A warning names fault and repair; what was `repaired` is done. No warning: one look is enough.
