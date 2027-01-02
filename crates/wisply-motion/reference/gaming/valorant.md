# Valorant

- Every kill is a shot of 2 beats, the shot lands on beat 1 of it. An ace stays in order, the fifth kill gets 4 beats.
- Zoom only into the middle: the crosshair never leaves it. Kill feed (top right) and abilities stay uncovered.
- Hard cuts between kills, one big cut before the last one. Headshot sound loud, voices out.
- `kill1` is the second of the shot in the clip.

    let bpm = 150
    let clip1 = clip1.mp4
    let clip2 = clip2.mp4
    let clip3 = clip3.mp4
    let clip4 = clip4.mp4
    let kill1 = 10
    let kill2 = 10
    let kill3 = 10
    let kill4 = 10
    let title = ACE
    let song = song.mp3
    let c = #ff4655
    let b = {60/bpm}
    video 1920x1080 60 bg=#0f1923 bpm=$bpm
    scene 2b
      group scale=1@$b,1.15@{b+0.04},1.03@{b+0.35}:out
        media $clip1 from={kill1-b} fit=cover vol=0.5
      rect 1920x1080 fill=$c blend=screen opacity=0@{b-0.01},0.45@$b,0@{b+0.2}
    scene 2b
      group scale=1@$b,1.15@{b+0.04},1.03@{b+0.35}:out
        media $clip2 from={kill2-b} fit=cover vol=0.5
      rect 1920x1080 fill=$c blend=screen opacity=0@{b-0.01},0.45@$b,0@{b+0.2}
    scene 2b
      group scale=1@$b,1.15@{b+0.04},1.03@{b+0.35}:out
        media $clip3 from={kill3-b} fit=cover vol=0.5
      rect 1920x1080 fill=$c blend=screen opacity=0@{b-0.01},0.45@$b,0@{b+0.2}
    scene 5b cut=glitch_cut:0.15
      group scale=1@$b,1.3@{b+0.05},1.1@{b+0.6}:out shake=0@$b,0.02@{b+0.02},0@{b+0.4}
        media $clip4 from={kill4-b} fit=cover vol=0.6
      rect 1920x1080 fill=$c blend=screen opacity=0@{b-0.01},0.7@$b,0@{b+0.3}
      text "$title" size=330 font="Anton" color=#ece8e1 shadow=#000000cc y=260 at=2b in=wipe_right:0.15 out=fade:0.3
    music $song vol=0.7
