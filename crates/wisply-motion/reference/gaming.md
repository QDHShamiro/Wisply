# Gaming edit

Ask: which game and clips, which moments are the best (time in the clip), music, calm or hard, landscape or portrait, name or logo at the end.
Get ready: `wisply motion probe clip.mp4`; `wisply motion sheet` of a clip shows where something happens; `wisply motion beats` finds the beat of the music, put it in `bpm=`.

Rules
- The best moment in the first 2 seconds, the strongest one on the drop.
- Every cut on a beat. Calm part 4b to 8b a shot, after the drop 1b to 2b.
- A hit gets one thing: `shake`, a flash or a zoom, never all three. Slow motion `speed=0.4` only right before a hit.
- Game sound quiet under the music (`vol=0.25`), the one important hit loud.
- Words short, at most three, never over the crosshair.

    video 1920x1080 60 bg=#050507 bpm=140
    let c = #ffd166
    scene 4b
      media clip1.mp4 from=12 fit=cover scale=1>1.08 vol=0.25
      text "ONE LIFE" size=190 font="Anton" motion=pop:0.06 at=1b for=2b
    scene 2b cut=flash:0.15
      media clip2.mp4 from=31.5 fit=cover speed=0.4 vol=0.25
    scene 1b cut=zoom:0.12
      group scale=1.15>1@0-0.25:expo shake=0.02>0@0-0.4
        media clip2.mp4 from=32.4 fit=cover vol=0.6
      sfx hit at=0.02 gain=-12
    scene 2b cut=whip:0.15
      media clip3.mp4 from=4 fit=cover scale=1.1>1 vol=0.25
    scene 4b bg=#050507 cut=rgb:0.2
      text "GG" size=420 font="Anton" color=$c in=zoom_in:0.3 fx=glow:0.4
    music song.mp3 vol=0.7

Check: cuts sit on the beat, no frame without a picture, the key moment is fully visible, loudest point below 0 dB.
