# Explainer

Ask: the one thing people should know afterwards, for whom, which numbers and where they are from, voice or only text, length.

Rules
- Question, picture, answer. One new idea per scene.
- Show it, do not write it: numbers as `count` or `bars`, steps as shapes that appear in order.
- The thing that changes has the strong colour, all the rest is quiet.
- A word stays on screen for at least 0.3 seconds per word, plus one second.
- Numbers only with a source; a small line at the bottom names it.

    video 1920x1080 60 bg=#f6f4ee
    let ink = #1d2433
    let c = #1f7a6d
    voice f1
    captions box y=440
    scene auto
      text "Why is the sky blue?" size=140 font="Poppins Bold" color=$ink motion=rise:0.07 y=-60
      say "Why is the sky blue, and not green?"
    scene auto cut=push_in:0.5
      circle 260 fill=#ffc94d x=-620 y=-220 in=pop loop=pulse:3
      repeat i 5
        rect h=10 w=0>760@0-0.8:out x=-80 y={(i-2)*70-60} rot=14 fill=$ink round=5 at={0.4+i*0.15}
      say "Sunlight looks white, but it is made of every colour."
    scene auto cut=slide:0.45
      bars 1,2,4,9 labels=Red,Yellow,Green,Blue fill=#d1495b,#edae49,#66a182,#2e6fd8 w=1000 h=480 y=-60 round=12 font="Poppins Regular" color=$ink size=34
      say "Air scatters blue light far more than red light."
    scene 2.5 bg=$c cut=circle:0.5
      text "Blue wins." size=220 font="Poppins Bold" in=rise
    sfx auto

Check: someone who knows nothing about it can repeat the one thing, each number has a source, nothing is read and shown in different words.
