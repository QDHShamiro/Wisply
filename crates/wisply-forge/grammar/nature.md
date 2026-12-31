# Nature and films (moving parts and camera: chapter motion)
Film: `wisply-forge build scene.forge --frames dir [fps= size=WxH secs= at=S] [--film out.mp4] [draft|good|best]`.
Frames already there are kept; `--film` needs ffmpeg on the PATH. `env studio` = softboxes, dark mirror floor.
```
water 6 4 at 0 0.1 0 [wave=0.03 len=1 wind=30 color=#2a6f7a deep=#06232c foam=0.15]
river path=0,0,0,4,0,6 w=2.5 [flow=1.2]        # path = x,y,z points
waterfall 1.2 3 at 0 0 0 [rot=0 spray=1]       # width height, foot at `at`, falls towards +Z
plant grass 3 2 at x y z [rot= seed= color=]   # also: bush r | fern r | flowers w d | tree h | ivy w h (flat, faces +Z). A lawn is mat=grass, blades only at its edges
crag 2 3 1.5 at x y z [seed= rot= color=]      # broken rock, width height depth, stands on `at`
fur dog len=0.035 [droop= n= seed=]            # after the thing it grows on; feathers bird len=0.09
emit snow at x y z [r= n= h= size= seed=]      # smoke fire sparks dust snow rain leaves
fog 0.03 height=4 [base= color=]
clouds cover=0.5 at=30 [thick= size= seed=]
rays 1                                         # shafts of sunlight
travel dragon path=0,3,0,8,4,0 [secs= loop flap=1]   # after the thing it moves; legs walk or run with the speed, what stands breathes
ride rider on dragon                           # sits the figure on its back and takes it along
shot name [secs=3 fade=0.5 out=0.5]            # its camera lines follow: `camera orbit secs=4` or places, T 0..1 inside
focus 0,1,0 blur=1 | focus 6                   # depth of field: a point or metres; per shot
```
Water and plants are meshes in GLB/FBX; particles, fog, fur, wind and travel show in films only.
