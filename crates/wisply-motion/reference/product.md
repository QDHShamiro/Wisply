# Product video

Ask: what it is in one sentence, for whom, the 3 things it does best, real screenshots or photos, colours and logo, where the viewer goes at the end.
Use real pictures of the product. Never invent numbers, reviews or customers.

Rules
- Scene 1 shows the problem or the result, not the logo.
- One benefit per scene: short line, then the picture that proves it.
- Screens big, in depth with `ry=` and `thick=`, zoomed onto the part that matters.
- The colours of the product and nothing else. The end names one thing to do.

    video 1920x1080 60 bg=#f4f1ea bpm=110
    let ink = #16181d
    let c = #e4572e
    scene 3
      text "Three tools for one video?" size=110 font="Poppins Bold" color=$ink motion=rise:0.06
    scene 4 bg=$ink cut=push_in:0.5
      camera orbit=-16>10 tilt=6 zoom=0.95>1.05
      group thick=18 side=#2b2f38
        rect 1180x700 fill=#ffffff round=22
        media screenshot.png fit=contain scale=0.58
      text "Everything in one window" size=64 font="Poppins Bold" y=440 flat in=rise at=0.5
    scene 3.5 cut=slide:0.45
      text "One line." size=150 font="Poppins Bold" color=$ink y=-70 in=rise
      text "One finished scene." size=150 font="Poppins Bold" color=$c y=100 in=rise at=0.6
    scene 3 bg=$c cut=circle:0.5
      text "Name" size=230 font="Poppins Bold" y=-40 in=blur
      text "name.com" size=64 font="Poppins Regular" y=140 in=fade at=0.6
    sfx auto

Check: every claim is true, the product is seen within 4 seconds, the last line stays 2 seconds.
