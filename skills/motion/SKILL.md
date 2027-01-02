---
name: motion
argument-hint: "[minecraft:trailer | minecraft:fight | gaming:minecraft | gaming:valorant | gaming:fortnite | anime | product | speaker | explainer] what it is about"
description: Builds and edits videos with `wisply motion` (Wisply Motion) from a short script, one line per layer, and shows a contact sheet to check. Use for every video made from text, shapes, pictures, clips and sound - explainers, product videos, captions, intros, edits like in After Effects or CapCut - and to change a *.motion.json project.
effort: medium
---

# Videos with Wisply Motion

You write a small `.motion` file, `wisply motion` builds a project, one picture shows the whole video. People edit the same project by hand; their edits stay when you build again.

## Before the first build
Ask 5 to 7 short questions, one at a time, with a recommended answer: what it is for, format, length, look, text, pictures or clips, sound. Skip what is already known.

## Workflow
1. Read the language once: `wisply motion language`. Start from a template when one fits: `wisply motion guide gaming:valorant --to x.motion` writes the script and prints its rules and values; fill them in with `--to x.motion --set clip1=a.mp4 kill1=12.4`, change lines only for more. Words like `gaming:valorant` after the skill name are the template. There are minecraft:trailer (3D scenes in real Minecraft, no clips needed), minecraft:fight (a PvP duel), gaming, gaming:minecraft, gaming:valorant, gaming:fortnite, anime, product, speaker, explainer; `wisply motion guide` also lists those the user kept.
2. Write `x.motion` (or take the template) and build: `wisply motion make x.motion --sheet x.png`
   - One line comes back: `ok 14.00s 1920x1080@60 4 scenes 41 layers -> x.motion.json`, then one `warn:` line per problem (text outside the picture, too fast to read, nothing to see).
   - A mistake names the line and what is allowed: `line 7: ... unknown effect 'glo' | blur glow ...`.
3. No warning left: look at the sheet once. Compare with what was asked. Change only the lines that are wrong and build again.
4. Render: `wisply motion make x.motion --render x.mp4`. Say where the file is.

## Change an existing project
- Made from a script: change the script and build again. `--fresh` throws edits made by hand away, only on request.
- Any other project: `wisply motion info x.motion.json` lists the clips, `wisply motion set`, `keyframe`, `effect`, `split`, `trim` change one. `wisply motion undo` takes it back. Clips inside scenes work the same, by their id.

## Good videos
- One idea per scene, 2 to 4 seconds each, at most 7 words at once.
- Two fonts and three colours at most. The same entrance for the same kind of thing.
- Something moves all the time, but only one thing asks for attention.
- Cuts and hits on the beat (`bpm=`, times like `4b`). Sounds quiet, `gain=-20`, only where something happens.

## Sound, voices, pictures
- `sounds <word>` searches 2000 free sounds, `grab <link>` fetches a video or its sound, `learn <link>` measures tempo, cuts and look of a video to copy the style.
- `say` speaks on this PC. `imagine` makes pictures on this PC. Big downloads and everything that costs money: tell the user the size or price, wait for a yes, only then `setup ...` or `--paid`.
- Photos and videos of real people: no changed faces, bodies or actions.

## Keep a style
"Remember this style": `wisply motion guide <name> --save x.motion --note "<what makes it>"`. A name like `gaming:minecraft:mine` takes the rules of the wider ones along. Later `wisply motion guide <name>`.

## New effects
`wisply motion plugin-new` writes an effect or transition to fill in, `wisply motion plugin-check` tests it. Put it in the folder `plugins` next to the project.
