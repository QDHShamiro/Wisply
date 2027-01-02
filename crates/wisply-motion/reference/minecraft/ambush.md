# Minecraft ambush

Five hard seconds like in animated PvP shorts: rush through a cave, eyes, a stab from behind, the victim falls over the camera. No clips needed.

Ask only when it is open: who attacks, who falls. All other words: `wisply motion guide minecraft:trailer`.

- Sun rays through a roof: openings one block thick and two wide, `sun=150,60 haze=0.3:#ffc890`. A dark haze colour puts the rays out.
- Faces fill the picture. `brows=#0d0c10` adds thick brows, `eyes=#ff2d6a` colours the pupils, `angry` `scared` `sad` move lids and brows. No helmets.
- `a pose arm=90,0,0 head=-10,20,0 at=1-1.3 ease=in` sets joints by hand until the next pose or `pose off`: head body arm off leg leg2 (forward, side, out), elbow=right,left knee tip lift lid brow gaze mouth grip. Ease: soft line in out back.
- `actor a skin=my.png big brows=#111 eyes=#222` draws a clean film face: large eyes with lids, solid brows, a mouth that follows the voice. Shots from the face filling half the picture up.
- Without `arm=` in a pose the arms swing with the walk. Move the face first, the head 0.03 s later, the arms 0.05 s later: everything at once looks stiff.
- `actor t head skin=b.png at=0,1,0` is a lone head. `a carry t at=1-5` puts it between the hands, face to the carrier; `present` turns the face away from them. Arms: `arm=56,0,0 off=56,0,0 elbow=26,26`.
- `shot free with=a from=0.3,1.6,1.4 on=0,1.64,0` ties the camera to a walking figure (z forward).
- A sword points straight ahead when grip = arm + 18 + body; a bigger grip lowers it.
- `shot free with=a` ties the camera to a: from and on are right, up, ahead of the feet. `roll=-10>-14` tilts it, `fov=60>40` pushes in.
- World `cave` with `light=#a3b0ff`. `fx blood`, `fx cloud`, `drop golden_apple x,z`.

    let hero = QDHShamiro
    let rival = Marlowww
    video 1920x1080 24
    scene 5.3
      minecraft cave look=film seed=4 steps=off vol=0.78 light=#a3b0ff
        actor a skin=$hero at=-30,0 face=east hold=diamond_sword enchanted eyes=#ff2d6a
        actor b skin=$rival at=0,0 face=east hold=golden_apple off=totem_of_undying
        a run -10,0 at=0-2
        a angry at=0-5.3
        a pose arm=100,62,0 elbow=0 off=-40,0,25 body=24,-20,0 head=-20,14,16 grip=106 at=0-0.01
        a pose arm=40,88,0 body=24,12,0 head=-22,-6,16 at=0.55-0.85 ease=in
        sound entity.player.attack.sweep at=0.62
        sound entity.warden.heartbeat at=1.15 vol=2
        b pose arm=34,16,0 elbow=52 off=30,0,12 head=-4,-10,-6 at=1.5-1.55
        b pose head=-10,14,4 gaze=0.9,0.3 lid=-0.6 brow=-0.8 at=1.95-2.1
        a run -1.6,-0.1 at=1.74-1.75
        a run -0.52,-0.1 at=1.95-2.14
        a pose arm=36,4,0 body=16,10,0 head=14,-14,14 lift=0.62 grip=80 at=2.08-2.16 ease=in
        sound item.trident.hit at=2.16 vol=1.5
        sound entity.player.hurt at=2.2
        fx blood 0.35,1.3,-0.1 size=1.3 at=2.3
        b pose body=-14,10,0 head=-24,10,-14 arm=50,-30,40 off=40,0,50 mouth=0.9 at=2.14-2.22 ease=out
        b pose tip=88 lift=0.14 body=0,0,0 arm=150,0,30 off=130,0,40 lid=1 at=2.52-2.86 ease=in
        sound entity.player.big_fall at=2.84
        a run -2.3,0.1 at=2.62-2.64
        a pose body=4,0,0 head=10,-12,10 lift=0 arm=6,0,12 off=4,0,8 grip=20 at=2.56-3.2
        a face east at=2.84
        fx cloud 0.6,0.1,-0.4 at=4.08
        fx cloud 1.1,0.15,-0.1 at=4.1
        b hide at=4.14
        drop golden_apple 0.5,-0.1 at=4.14
        drop totem_of_undying 0.7,-0.6 at=4.16
        shot free with=a from=-0.35,1.5,2.15>-0.2,1.5,1.95 on=-0.75,1.3,0>-0.6,1.35,0 fov=62>58 roll=-10>-14 shake=0.7 at=0
        shot free with=a from=-0.2,1.5,1.9>0,1.55,1.05 on=-0.36,1.45,0>-0.1,1.56,0.1 fov=68>50 roll=-14>-9 ease=out at=0.85
        shot free from=1.35,0.75,0.5>1.25,0.7,0.45 on=0,1.5,-0.1 fov=70 roll=6>9 at=1.75
        shot free from=1.5,0.85,0.5>1.35,0.95,0.6 on=-0.2,1.5,-0.25 fov=74 roll=12>8 shake=1 at=2.16
        shot free from=1.9,0.3,0.55>2.3,0.3,0.75 on=0,1.1,-0.1>-1.5,1,-0.2 fov=72>62 roll=6 at=2.56
        shot free from=2.3,0.3,0.75>2.2,0.34,0.8 on=-1.5,1,-0.2 fov=62>58 roll=6>4 at=2.86
      adjust for=0.85 fx=zoom_blur(strength=0.14,x=0.27,y=0.4),chromatic(amount=0.006)
      adjust at=2.16 for=0.083 fx=grade(saturation=0,contrast=2.2,exposure=1)
      adjust at=2.243 for=0.084 fx=invert,grade(saturation=0,contrast=2.2)
      adjust for=5.3 fx=grade(vignette=0.5)
