## Print, stand, hold (estimates, not a certificate)
```
wisply-forge prove f.forge                       # print check (models up to 0.5 m) and standing
wisply-forge prove f.forge --print fdm bed=220,220,250 nozzle=0.4        (or resin)
wisply-forge prove f.forge --stand
wisply-forge prove f.forge --load "seat 90kg" --load "back 200N at 0,0.8,-0.2 back" fix=bottom --heat out.png
```
- `--load "PART 50N|5kg [at x,y,z] [down|up|left|right|front|back|x,y,z]"`, repeatable; `fix=bottom|back|PART`.
- `mat=pla|petg|abs|resin|plywood|pine|oak|steel|aluminium`, `infill=20`, `cells=10000` (more = finer, slower), `--json`.
- Answer: thin walls, overhangs, joint gaps, best turn and filament; tipping angle; peak stress, safety, bending.
  Touching parts count as one solid piece: screws and glue are not checked.
