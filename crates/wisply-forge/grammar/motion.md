# Motion (clips in GLB and FBX; `--strip s.png` shows them, parts that collide are a warning)
Besides hinge, slide and spin of the core: `joint door hinge at=left to=90 from=10`, `ratio=-0.5` with `with=a`, cam follower
`joint valve slide axis=y with=cam lift=0.01 [lobes=2]`, piston `joint p slide axis=y with=crank pin=x,y,z`, rod
`joint rod link crank p pin=x,y,z end=x,y,z`.
Film: `camera orbit secs=6` goes once around the model and finds its own distance. Lines run one after the other, each
goes on where the last one stopped: `orbit push pull rise sink pan hold`, with `turn=90 up=30 zoom=2 look=PART|x,y,z
fov=30 secs=4`, the first also `from=-40` (degrees from the front to the right). Own places instead:
`camera 0 at 2 1 3 look 0 0.5 0 fov=40`, `camera 1 at ..`. `explode by=0.8 secs=4` pulls all parts apart and back
(`axis=y`: one above the other, `once`: stays open). `--strip s.png` to look, `--frames dir` for the film.
