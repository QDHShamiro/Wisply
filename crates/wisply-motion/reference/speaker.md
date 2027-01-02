# Speaker video (TikTok, Reels, Shorts)

Ask: the recording or the text to speak, which voice, caption look, pictures for which words, music, length.
Recording: `talk file.mp4` cuts the pauses and writes the captions (`wisply motion setup whisper` once). No recording: `say` with a voice and pictures behind it.

Rules
- The first sentence is the reason to stay; no greeting.
- A new picture or a closer view every 2 to 3 seconds, and the picture shows exactly the word being said.
- Captions in the lower middle, never over a face, 1 to 4 words.
- Keep 250 px at the bottom and 120 px at the right free: the app puts its buttons there.
- Music at `vol=0.1` under speech.

    video 1080x1920 60 bg=#101216
    voice m2
    captions clean y=330
    talk recording.mp4 zoom=1.12
      text "3 MISTAKES" size=150 font="Anton" y=-620 in=pop at=0.2 for=2
    scene auto cut=whip:0.25 bg=linear(#1c2430,#101216,90)
      media picture.jpg fit=cover scale=1>1.08
      say "Number one: the picture never changes."
    scene auto cut=slide:0.3 bg=#e9b949
      text "2" size=700 font="Anton" color=#101216 y=-160 in=zoom_in
      say "Number two: the captions are too small to read."
    music song.mp3 vol=0.1
    sfx auto

Check: every spoken word is in the captions and spelled right, no face is covered, no gap longer than half a second.
