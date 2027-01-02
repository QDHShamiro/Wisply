# Fortnite

- Build or edit fast, then the shot: that run-up is the clip, 3 beats of it, the shot on beat 4.
- Bright and colourful, never darken. Damage numbers are the star: one big number per clip, same as in the game.
- Flying, looting and healing go out. Cuts follow the movement (`whip`, `slide`), one spin at most.
- `hit1` is the second of the shot in the clip, `dmg1` the real damage.

    let bpm = 145
    let clip1 = clip1.mp4
    let clip2 = clip2.mp4
    let clip3 = clip3.mp4
    let hit1 = 10
    let hit2 = 10
    let hit3 = 10
    let dmg1 = 200
    let dmg2 = 200
    let dmg3 = 200
    let title = VICTORY
    let song = song.mp3
    let c = #ffe14d
    let k = {3*60/bpm}
    video 1920x1080 60 bg=#1b1147 bpm=$bpm
    scene 5b
      group scale=1@$k,1.18@{k+0.05},1@{k+0.4}:back
        media $clip1 from={hit1-k} fit=cover vol=0.4 fx=grade
      text "$dmg1" size=230 font="Anton" color=$c outline=#1b1147,10 x=420 y=-170 rot=-6 at=3b in=pop:0.15 out=rise:0.2
    scene 5b cut=whip:0.15
      group scale=1@$k,1.18@{k+0.05},1@{k+0.4}:back
        media $clip2 from={hit2-k} fit=cover vol=0.4 fx=grade
      text "$dmg2" size=230 font="Anton" color=$c outline=#1b1147,10 x=-420 y=-170 rot=6 at=3b in=pop:0.15 out=rise:0.2
    scene 8b cut=spin:0.2
      group scale=1@$k,1.25@{k+0.05},1@{k+0.6}:back shake=0@$k,0.02@{k+0.02},0@{k+0.4}
        media $clip3 from={hit3-k} fit=cover vol=0.4 fx=grade
      text "$dmg3" size=260 font="Anton" color=$c outline=#1b1147,10 x=420 y=-170 rot=-6 at=3b for=2b in=pop:0.15 out=rise:0.2
      text "$title" size=300 font="Anton" color=#ffffff outline=#1b1147,14 at=5b in=drop:0.25
    music $song vol=0.7
