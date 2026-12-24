# Rooms and scatter
`room shop 5 4 2.6 thick=0.15 wall=plaster floormat=tiles_white trim=0.1 [ceiling]` (inner w d h; floor top
y=0) then `door s 1.0 2.1 at=-1.2`, `window e 1.2 1.0 sill=0.9`, `opening w 2 2.4` (wall n s e w, width, height,
at = offset from the wall centre): parts shop_floor, shop_wall_n.. with exact holes. `scatter cup 6 on table top
spacing=0.15 scale=0.8..1.2 rot=y|any [align]` places a `def` (no parameters) on the surface of a part above.
