# Minecraft fight

A PvP duel in real Minecraft 3D, animated like a fight anime: clash in slow motion, blows, a dive, a crater. No clips needed.

Ask only when it is open: who fights, who wins, where. All other words: `wisply motion guide minecraft:trailer`.

- Rhythm: stare, run, clash, blows, leap, dive, silence. Shots of 0.5 to 1.5 seconds in the fight, longer before and after.
- `a hit b clash` lets the blades meet: sparks, both thrown back, nobody hurt. The other one hits too with `clash power=0`.
- `slow 0.25 at=6-6.4` slows the story from second 6 to 6.4; the video gets longer by 0.4/0.25-0.4. All times inside the scene are story time, lines outside it are video time.
- Two or three slow parts, only on the biggest moments. `flip` is a somersault, `boom ... spare=a` leaves a alive, `fx petals` falls for 14 seconds.
- More blows: `throw ender_pearl x,z` then `tp x,z` 0.8 later behind the other; `totem` right after a deadly hit.

    let hero = QDHShamiro
    let rival = Marlowww
    video 1920x1080 60
    scene 15.9
      minecraft cherry look=film time=sunset seed=4 vol=0.7
        actor a skin=$hero at=-9,0 face=east hold=netherite_sword enchanted
        actor b skin=$rival at=9,0 face=west hold=diamond_sword enchanted
        fx petals 0,5,0 at=0
        sound entity.warden.heartbeat at=0.5 vol=2
        sound entity.warden.heartbeat at=1.7 vol=2
        a run -0.9,0 at=2.5-3.85
        b run 0.9,0 at=2.5-3.85
        a hit b clash power=1.6 at=3.95
        b hit a clash power=0 at=3.95
        slow 0.22 at=4.02-4.42
        a run b at=4.75-5.15
        b hit a at=5.3 power=1.2
        a run b at=5.8-6.05
        a hit b crit at=6.3 power=1.2
        b run a at=6.75-6.95
        b hit a at=7.05 power=1.5
        a fly 0.5,8.5,0 at=7.8-8.5
        a flip at=7.9-8.6
        a face b at=8.3
        b look a at=7.8
        slow 0.22 at=8.35-8.7
        a fly 1.7,0,0 at=8.7-9.2
        a hit b crit at=9.1 power=6
        boom 4,0,0 size=3.5 spare=a at=9.25
        b die at=9.7
        a face west at=10.6
        a walk -5,0 at=10.9-13
        shot free from=-4,8,15>-1,2.4,12 on=0,1.6,0 at=0
        shot face a at=1
        shot face b at=1.8
        shot lead a shake=1 at=2.5
        shot lead b shake=1 at=3.05
        shot two a b dist=0.85 shake=0.6 at=3.55
        shot over a b shake=0.5 at=4.75
        shot low a b shake=0.5 at=5.7
        shot over b a shake=0.5 at=6.7
        shot follow a shake=1 at=7.5
        shot free from=4,1.2,3>3.4,7.6,1.6 on=0.5,9.3,0 fov=62>46 at=8.1
        shot two a b dist=1.25 shake=1 at=9
        shot crane a b at=9.8
        shot free from=-9,1.9,0.9>-10,2.1,1 on=-5,1.3,0 fov=40 at=11
      adjust at=4.25 for=0.05 fx=invert,grade(saturation=0,contrast=1.6)
      adjust at=11.9 for=0.05 fx=invert,grade(saturation=0,contrast=1.6)
      rect w=1920 h=110 y=-485 fill=#000 for=15.9
      rect w=1920 h=110 y=485 fill=#000 for=15.9
