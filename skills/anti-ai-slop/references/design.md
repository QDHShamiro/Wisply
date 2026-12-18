# Design: directions, visual tells, images and video

## Contents
- Three directions for new work
- Keeping the brand of existing work
- Visual tells and fixes
- Images, icons and logos
- Video
- Done when

The full list of look checks: `wisply slop rules look`.

## Three directions for new work

Pull 5 to 8 facts from the brief first (who uses it, what the product physically is, where it is used, a material,
an era, the tone of the people behind it). Each direction grows from different facts, so the three differ in kind.

Card template, one per direction:

```
Name:        Workshop Ledger
Idea:        the product as a well-kept paper ledger in a busy workshop
Type:        IBM Plex Serif (headings) + IBM Plex Sans (text), scale 1.25
Palette:     #1F2A24 ink, #F4EFE6 paper, #C8553D stamp red, #6B7F6A sage, #D9CBB0 rule
Layout:      left-aligned columns with ruled lines, a real table as the hero
Signature:   stamped section numbers, hairline rules between rows
Motion:      none on load; rows highlight on hover, 120 ms
Avoids:      gradients, cards with icons, centered hero, rounded pills
```

Worked contrast for one brief (a booking tool for small climbing gyms):
1. **Chalk board**: dark slate, hand-set condensed type, route grades as the visual system.
2. **Gym poster**: bold flat colors from hold plastics, big numerals, a timetable as the hero.
3. **Logbook**: paper tones, serif headings, each session as a log entry.

Ask which one. Then write the picked card as tokens (colors, type scale, spacing, radius, shadow) in one place and
use only those.

## Keeping the brand of existing work

- Read colors, fonts, logo, spacing and voice from the code and the live site before touching anything.
- Remove only the tells: default component themes, stock gradients, emoji icons, filler copy, fake proof.
- A purple brand stays purple: mark it in `.slopignore` with the reason (`rule: look.ai-purple` + comment).
- Ask before changing a logo, a brand color or the type family.

## Visual tells and fixes

| Tell | Fix |
|---|---|
| centered hero, subline, two buttons, three feature cards, testimonial row, pricing, FAQ | follow the content: a product shot, a real table, a list, a story or a form first |
| every section the same height and padding | vary rhythm: dense where there is data, air where there is one message |
| cards inside cards, a border plus a shadow plus a radius on everything | one container style; most content needs no card |
| rounded-2xl everywhere, pill buttons by default | a radius from the direction, used the same way everywhere |
| glassmorphism, glow, blurred blobs behind the hero | a solid background with one texture or none |
| gray text on a tinted background below 4.5:1 contrast | check contrast; body text at 16 px or more |
| icons from three sets, emoji as feature icons | one set, one stroke width, or no icons |
| dark mode as the only mode with neon accents | the mode the audience uses; both if you can support both |
| placeholder states: no empty, loading and error views | design the empty list, the slow load and the failed save |
| mobile as an afterthought | check at 375 px and 1440 px; tap targets 44 px |

## Images, icons and logos

- Real photos of the product, the team and the place beat any generated image. Use AI images only for one clearly
  illustrative part, never for people who are said to be real.
- Generated images: no extra fingers, melted text, symmetric faces with the same smile, glossy plastic skin, the
  teal-and-orange look. Crop or redo instead of hoping nobody looks.
- One illustration style across the site. Stock 3D blobs and isometric people are a tell.
- Export images at the size they show (2x for retina), WebP or AVIF, with width and height set.
- A logo needs a real mark at 16 px (favicon) and in one color. Gradient letter logos are a tell.
- Keep C2PA content credentials and AI labels; never strip them.

## Video

- Start with the result in the first second; no logo intro, no stock swoosh.
- Real screen recordings of the real product at a readable zoom, cursor moves slow and on purpose.
- Captions burned in for short videos; spelled right, timed to speech, two lines at most.
- One music bed at a low level, or none; no stock "inspirational" track under a demo.
- AI voice-over only when disclosed; check names and numbers it reads.
- Cut silences and repeats; end on one clear next step.

## Done when

- [ ] One direction was picked, and its tokens are the only colors, fonts and radii in use.
- [ ] `wisply slop` shows no high or medium in `look`.
- [ ] Empty, loading and error states exist and were looked at.
- [ ] The page was looked at in a browser at 375 px and 1440 px.
- [ ] Every image was looked at by a person; AI labels and credentials are kept.
