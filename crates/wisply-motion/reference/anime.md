# Anime edit

Ask: which character or series and which clips (the user's own files), sad, hype or cold, song and its drop, landscape or portrait, words from the song.
Get ready: `wisply motion probe clip.mp4`, `wisply motion sheet` of a clip to find the strong faces and moves; `wisply motion beats` for `bpm`. `a1` to `a4` are seconds in the clips.

Rules
- Build-up: slow, dark, close on eyes, one word at a time. Drop: the strongest move, then a cut every beat.
- On each hit one impact frame: 2 to 3 pictures inverted, then back. At most three in a second.
- Slow motion only on real movement; anime repeats pictures, below `speed=0.5` it stutters.
- No subtitles or logos of other editors in the clips: zoom past them. One colour mood for everything (the `adjust` line).

    let bpm = 130
    let clip1 = clip1.mp4
    let clip2 = clip2.mp4
    let clip3 = clip3.mp4
    let clip4 = clip4.mp4
    let a1 = 0
    let a2 = 0
    let a3 = 0
    let a4 = 0
    let word1 = YOU
    let word2 = LOST
    let song = song.mp3
    let drop = 0
    let c = #ff2d55
    video 1920x1080 60 bg=#000000 bpm=$bpm
    scene 4b
      media $clip1 from=$a1 fit=cover speed=0.6 scale=1.1>1.25 mute
      text "$word1" size=300 font="Anton" in=blur:0.3 out=blur:0.2 at=1b
      adjust fx=grade(exposure=-0.9,contrast=1.2,saturation=0.45,temperature=-0.4,vignette=0.5),letterbox
    scene 4b cut=luma_fade:0.4
      media $clip2 from=$a2 fit=cover speed=0.6 scale=1.3>1.15 mute
      text "$word2" size=300 font="Anton" color=$c in=blur:0.3 at=1b
      adjust fx=grade(exposure=-0.9,contrast=1.2,saturation=0.45,temperature=-0.4,vignette=0.5),letterbox
    repeat i 4
      scene 1b
        group scale=1.25>1.05@0-0.3:expo shake=0.03>0@0-0.3
          media $clip3 from={a3+i*0.9} fit=cover scale=1.1 mute
        adjust for=0.05 fx=invert
        adjust fx=grade(contrast=1.15,saturation=1.25,vignette=0.3),glow:0.3
    scene 4b cut=flash:0.12
      group scale=1.4>1.05@0-0.5:expo shake=0.03>0@0-0.5
        media $clip4 from=$a4 fit=cover speed=0.7 mute
      adjust for=0.05 fx=invert
      adjust fx=grade(contrast=1.15,saturation=1.25,vignette=0.3),glow:0.3
    music $song from=$drop vol=0.9

`drop`: second in the song where the build-up starts, 8 beats before its drop.
Check: the drop shot sits on the drop, no face is cut off, no foreign logo, no stutter in the slow parts.
