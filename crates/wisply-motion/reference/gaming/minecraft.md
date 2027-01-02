# Minecraft PvP

- One whole fight per kill at normal speed, never cut inside a fight; too long means a later start.
- Effects only on the kill: pale until then, the colours open on it. Hotbar and hearts stay visible, no open chest or chat in the picture.
- The real game sounds carry it: clips at `vol=0.5`, nothing added on top.
- `kill1` is the second in the clip where the enemy dies; the fight starts 6 beats earlier by itself.

    let bpm = 140
    let clip1 = clip1.mp4
    let clip2 = clip2.mp4
    let clip3 = clip3.mp4
    let kill1 = 10
    let kill2 = 10
    let kill3 = 10
    let player = PLAYER
    let song = song.mp3
    let c = #7dd3fc
    let k = {6*60/bpm}
    video 1920x1080 60 bg=#050507 bpm=$bpm
    scene 8b
      group scale=1@$k,1.12@{k+0.05},1@{k+0.5}:out
        media $clip1 from={kill1-k} fit=cover vol=0.5
      adjust for=$k fx=grade(saturation=0.55,contrast=1.1)
      adjust at=$k for=0.12 fx=grade(exposure=1.2),chromatic
      text "$player" size=170 font="Anton" motion=pop:0.05 for=3b y=-250 out=fade:0.3
    scene 8b cut=whip:0.15
      group scale=1@$k,1.12@{k+0.05},1@{k+0.5}:out
        media $clip2 from={kill2-k} fit=cover vol=0.5
      adjust for=$k fx=grade(saturation=0.55,contrast=1.1)
      adjust at=$k for=0.12 fx=grade(exposure=1.2),chromatic
    scene 10b cut=zoom:0.15
      group scale=1@$k,1.18@{k+0.05},1@{k+0.7}:out shake=0@$k,0.02@{k+0.02},0@{k+0.4}
        media $clip3 from={kill3-k} fit=cover vol=0.5
      adjust for=$k fx=grade(saturation=0.55,contrast=1.1)
      adjust at=$k for=0.12 fx=grade(exposure=1.2),chromatic
      text "GG" size=380 font="Anton" color=$c at=7b in=zoom_in:0.2 out=fade:0.4
    music $song vol=0.6
