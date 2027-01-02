# Minecraft trailer

A short film in real Minecraft, built in 3D from the game on this PC. No clips needed. Only game sounds, nobody talks, unless asked.

Ask only when the sentence leaves it open: who (player names bring their skins), where, what happens, look.

- `look=vanilla` is the real game. `look=film` is animated: low sun, soft shadows, bent joints, faces that move.
- One story in four steps: calm, something is wrong, fight, last picture. A new shot every 1 to 2.5 seconds, never the same twice in a row.
- Show the face before the danger, then what they see. `close` and `face` for feelings, `two` and `low` for hits, `wide` for size.
- Figures stand 2 to 3 blocks apart when they hit. Run first, hit when they arrive.
- No helmet on the hero, so the skin stays visible. Text only at the end and only if asked.

Worlds: plains forest desert snow cherry cave nether end arena flat void. Own places: `build file.schem 0,0,8`.
Header: `time=day|noon|sunset|night|sunrise weather=rain|snow seed=3`.
`actor name skin=Player|zombie|creeper|skeleton|villager at=x,z face=other hold=item off=item armor=diamond count=8 spread=6`.
Does: walk run sneak jump fly (to `x,z` or a figure) look hit shoot throw mine place hold eat hurt die totem block wave point cheer nod no laugh think scared sad sit sleep dance talk flip. `slow 0.3 at=4-4.5` is slow motion, `hit b clash` blade on blade: `guide minecraft:fight`. Free poses, eyes, tied cameras: `guide minecraft:ambush`.
A hit on a group takes the nearest. `look camera` looks at the viewer. `at=2` starts at second 2, `at=2-4` lasts, `at=+0.5` after what that figure did before.
Shots: wide two close face over orbit low top follow lead pov crane, or `free from=x,y,z>x,y,z on=x,y,z`. Options `turn= dist= shake= push=`.
Also `boom x,y,z size=3`, `fx flame x,y,z`, `sound block.bell.use`, `block diamond_ore x,y,z`, `tree oak x,y,z`.

    let hero = QDHShamiro
    let look = vanilla
    video 1920x1080 60
    scene 13
      minecraft plains look=$look time=day seed=3 vol=0.7
        block diamond_ore 2,0,0
        actor hero skin=$hero at=0,0 face=east hold=iron_pickaxe
        actor horde skin=zombie at=-13,0 count=9 spread=6 face=east
        hero mine 2,0,0 at=0.3-2.2
        horde walk -6,0 at=1-5
        hero face horde at=2.9
        hero scared at=3.4-4.4
        hero hold diamond_sword at=4.8
        hero run -3.4,0 at=5.2
        horde run hero at=5.4
        hero hit horde crit at=6.3
        hero hit horde at=7
        hero hit horde crit at=7.7
        boom -7,0,0 size=3 at=8.6
        horde die at=8.7
        hero face south at=9.8
        hero look camera at=10.2
        hero cheer at=10.8-12.6
        sound entity.player.levelup at=10.9
        shot free from=3.6,1.3,3.4>3,1.1,2.7 on=1,0.9,0 at=0
        shot close hero at=1.5
        shot over hero horde at=2.6
        shot face hero at=3.5
        shot wide at=4.7
        shot over hero horde at=6
        shot two hero horde at=7.3
        shot wide at=8.4
        shot orbit hero dist=0.8 at=10.2
