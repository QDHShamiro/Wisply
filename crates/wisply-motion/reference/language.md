# Wisply Motion language

One line per layer. Indented lines belong to the line above. Later lines lie on top.
`wisply motion make x.motion --sheet x.png` builds `x.motion.json` and shows it; add `--render x.mp4` for the video.

    video 1920x1080 60 bg=#0b0f1a bpm=120
    let c = #38bdf8
    scene 3 bg=linear(#0b0f1a,#1e293b,90)
      text "Wisply Motion" size=150 y=-40 in=blur motion=reveal
      rect w=0>700@0.3-0.9 h=8 fill=$c y=70 round=4
      sfx hit at=0.3
    scene 4b cut=whip:0.3
      media shot.png fit=cover scale=1>1.1
      count 0>12500 "{} users" size=120 y=300
    music song.mp3 vol=0.6

## Time
Seconds, or beats with `bpm`: `4b`. `scene` takes its length and follows the one before.
`at=` start inside the scene (default 0), `for=` length (default: to the end). Outside a scene `for=` is needed.

## Moving values
`x=5` still, `x=0>200` over the whole layer, `x=0>200@0.2-1:out` from 0.2 to 1 s, keys `x=0@0,200@1:back,0@2`.
Times count from the start of the layer. Curves: linear in out in_out hold back expo bounce elastic sine circ easy_ease.

## Layers
text "words" size= font= color= fill= outline=#000,8 shadow= glow= box= align= wrap= motion=reveal:0.05 lit= caps
count 0>500 "{} km" digits= group=. (1.234,5) and everything text has
rect ellipse line star polygon pie triangle hexagon: 300x80 fill= stroke=#fff,6 round= draw=0.8 trim= points= inner= soft= dash=20,10
bars 12,40,75 labels=A,B,C fill=#38f,#f83 w= h= x= y= max= step= round= size= font= color=
media file fit=cover|contain|stretch from= speed= vol= mute cutout (people without their background, video or photo; `object` instead: a product, an animal, anything that stands out)
bg colour or gradient; adjust: its fx change everything below
group: indented lines as one layer

All of them: x y (pixels from the middle, y down) scale rot opacity shake ax ay crop=l,t,r,b blend= in= out= loop= fx= name=, and for depth rx ry (degrees) z (closer is positive) thick=30 side=#222

in, out: fade pop zoom_in zoom_out slide_left slide_right slide_up slide_down whip spin drop rise blur swing wipe_right wipe_left wipe_up wipe_down flip fold, like `in=rise:0.6(amount=0.5)`
loop: pulse heartbeat float swing wiggle shake flicker spin turn hover
motion: typewriter words pop rise karaoke highlight blur_in reveal wave glitch bounce
Colours: #rrggbb #rrggbbaa linear(#a,#b,degrees) radial(#a,#b)

## Minecraft
`minecraft plains look=vanilla|film time=day` with indented lines makes a 3D scene from the installed game, sounds included. All its words: `wisply motion guide minecraft:trailer`.

## Camera
`camera orbit=-20>20 tilt=10 zoom=1>1.4 blur=12` inside a scene or group films its lines in 3D; the ground (bg) and lines with the word `flat` stay on the screen.
x y z the point it looks at, orbit tilt roll in degrees, zoom 1 = whole picture, lens=40 (15 flat, 90 deep), blur= out of focus, focus= depth that is sharp, light=0.5 darker when turned away.

## Effects and cuts
`fx=glow:0.8(radius=30),grain` and `cut=zoom:0.4(strength=0.5)`. The value after `:` is the first setting of an effect, the seconds of a cut. A colour setting takes `color=#rrggbb`. `wisply motion plugins <name>` shows the settings.
Light and colour: glow shine light_rays flare neon bevel outline shadow grade levels hue duotone invert posterize thermal spotlight strobe
Lens and motion: blur motion_blur zoom_blur tilt_shift fisheye wave twirl shake chromatic glitch mirror kaleidoscope tile glass frost
Look: grain old_film vhs crt halftone pixels sketch paint hologram letterbox dissolve sharpen deband mask chroma_key luma_key
Drawn on top, also alone on a bg: snow rain sparks bokeh confetti stars fog aurora grid_floor speed_lines
Cuts: fade dip flash slide cover uncover push_in stretch whip roll zoom spin cube flip doors wipe clock circle diamond blinds grid tiles pixelate blur_cut luma_fade burn ink light_leak ripple swirl rgb glitch_cut

## Sound
music file (ends with the video), audio file: at= from= for= vol= fade_in= fade_out=
sfx whoosh swish hit boom riser pop click glitch tick snare flash: at= is the moment it hits; gain= pitch= pan= for=
sfx glass shatter at=2: any other words take one of 2000 recorded free sounds (`sounds glass` lists them, `sfx 245372` takes one by number)
say "words" voice=f1 at= speed= vol= lang=de: spoken on this PC, one line after the other; f1-f5 women, m1-m5 men, qwen, gemini:Kore paid (own key, only after the user said yes). `voice m2` sets it for all lines below
`scene auto` lasts as long as its say lines. `captions clean` at the left edge writes every spoken word: clean bold karaoke box single film type, size= y= words=3 color= lit= font=
Music or speech comes out at -14 LUFS, as loud as video sites play; `loud=-10.5` or `loud=off` on the video line changes that.
sfx auto: quiet sounds for all cuts and quick movements

## Someone speaking to the camera
`talk video.mp4 zoom=1.1 pause=0.35 from= for= x= y= lang=` is a scene as long as the speech: pauses are cut out, every second piece is closer. Indented lines lie on top. With `captions` its words are written too.

## AI pictures
`wisply motion imagine x.motion.json "a red car at night"` makes `media/ai-....png` on this PC; use it with `media`.

## Repeat and sums
    repeat i 5
      rect 60 x={(i-2)*90} at={i*0.1} in=pop
`let name = value`, then `$name`. Sums in `{}`: + - * / % sin cos abs round min max rnd(i).

Give layers you want to change by hand a `name=`. Edits made by hand stay when the script is built again.
