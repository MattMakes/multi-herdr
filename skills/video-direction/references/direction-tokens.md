# Direction tokens: palette, type, motion and audio

## Palette

- 5 colors or fewer, each as a hex value with a role: `background`,
  `surface`, `text`, `accent`, `signal` (success or alert). Fewer is
  better.
- Every text-on-background pair the video uses must reach a WCAG AA
  contrast ratio of 4.5:1 or more. Write the ratio next to each pair, for
  example `text #F5F5F2 on background #111318 = 17.0:1`.
- Compute the ratio with WCAG relative luminance:
  `L = 0.2126 R + 0.7152 G + 0.0722 B` on linearized channels, and
  `ratio = (L_light + 0.05) / (L_dark + 0.05)`.
- Captions sit on a scrim (a dark band at 60% to 80% opacity) when the
  plate behind them is busy. Give the scrim color and opacity.
- A dark first frame looks like a broken video in a feed. Start on a lit
  frame unless the archetype needs a dark open. Then the storyboard sets
  `meta.allow_dark_intro: true`.

## Typography

- 2 font families or fewer: 1 display family for headlines, 1 text family
  for captions and labels. A monospace family for code counts as 1 of the
  2 unless it is the product's own UI in a capture.
- Sizes at `1080p` (the short side of the frame is 1080 px):
  headline 64 px or more, body and captions 36 px or more, labels 36 px
  or more. Scale linearly for other heights.
- Give weight, line height and letter spacing for each level.
- Fonts must be local files or system fonts. Give the file path or the
  system name. No runtime font download.
- All on-screen text (captions, labels, titles, cards) renders in Chrome
  as HTML and is composited as frames. The ffmpeg text filters depend on
  how ffmpeg was built, so name fonts Chrome can load.

## Motion grammar

- 2 easing curves or fewer for the whole video. Name each with its
  cubic-bezier values and its use, for example
  `enter: cubic-bezier(0.16, 1, 0.3, 1)` for things that arrive and
  `move: cubic-bezier(0.65, 0, 0.35, 1)` for things that travel.
- Scene transitions last 250 ms to 450 ms. Pick 1 default and at most 2
  other transition types.
- Element entrances: 200 ms to 600 ms. Stagger related elements by 40 ms
  to 80 ms.
- Hold every text element long enough to read, after it settles: 1.0 s plus
  0.3 s for each word, and never under 1.5 s. The plan gate checks it.
- Cursor motion in captures follows the `move` curve. No teleporting
  cursor.
- State what never moves (logo position, caption band) so the eye has an
  anchor.

## Audio mood

| Token | Rule |
|---|---|
| `bpm` | 1 tempo, for example `112`. Scene cuts snap to its beat grid. |
| `key` | 1 musical key, for example `D minor`, for any generated bed or stingers. |
| `voice_persona` | `short` only. `long` has no voice-over: write `none`. Age range, pace, tone and 1 sentence of what it is not ("not a radio announcer"). |
| `voice_wpm` | `short` only. 130 to 160 WPM. The plan checker rejects more than 2.7 words/s. |
| `lufs_target` | `-14` LUFS integrated for the final mix. Narration sits 8 dB to 12 dB above the music bed. |
| `sfx` | The sound for clicks, key presses, reveals and transitions. Quiet, short, consistent. |
| `sound_off` | What carries the story with no sound (captions, on-screen text). `short`: assume a feed plays muted. `long`: captions carry the story, and game or product audio and music play under them. |

## Reuse existing tokens

- Copy each reused value into `DIRECTION.md` with its source file and
  token name, for example `accent #4F7CFF (BRAND.md: color.primary)`.
- Keep brand easing curves and durations when they fit the 2-curve and
  250 ms to 450 ms rules. When a brand value breaks a rule, keep the rule,
  and write the brand value and the reason for the change.
- Add new tokens only where the brand has none. Mark them `new`.
- A brand palette over 5 colors is cut down for the video. List which
  colors you keep and why.
- Brand contrast pairs still need 4.5:1. A brand pair that fails is not
  used for text.
