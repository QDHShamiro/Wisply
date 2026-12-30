# Rooms, houses, streets, scatter
`room shop 5 4 2.6 thick=0.15 wall=plaster floormat=tiles_white trim=0.1 [ceiling]` (inner w d h; floor top
y=0) then `door s 1.0 2.1 at=-1.2 fill` (fill = with frame and leaf), `window e 1.2 1.0 sill=0.9` (comes with frame and
glass), `opening w 2 2.4` = a plain hole (wall n s e w, width, height, at = offset from the wall centre): parts
shop_floor, shop_wall_n.., shop_windows, shop_glass, shop_doors. `scatter cup 6 on table top
spacing=0.15 scale=0.8..1.2 rot=y|any [align]` places a `def` (no parameters) on the surface of a part above.
```
building home 9 8 2 style=house|town|shop at 0 0 0 [roof=gable|hip|flat seed=3 wall=MAT inside]  # width depth floors, front +Z; inside = floors, stairs
road -34,0 34,0 w=6 walk=2.4 [lines=off props=off]     # points x,z; pavement, zebras, lamps, benches, bins, signs
terrain 120 62 h=5 seed=4 [hill=18 map="h.png"]        # with `pad x z w d` level ground; `tree at 3 9 on terrain` stands on it
decal crack|blood|dirt|poster|sign "TEXT"|"pic.png" on PART at x y z size 1 [rot= color= dir=-z]
```
Many equal houses: one `def` used often, the file holds its meshes once.
