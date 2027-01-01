# Fix a failing plan gate

Each line names a `rule` of `check_timeline.py` and the usual fix.

- `hook_window`: cut the hook text to 3 to 5 words, or set
  `motion.reveal_sec` lower and make the motion land sooner.
- `scene_duration`: split a long scene at a music beat, or merge a short one
  into its neighbor. Use an override reason only for a deliberate choice.
- `caption_density`: cut the caption to the 1 idea of the scene.
- `caption_place`: move `caption_box` into the safe band for the aspect.
- `speaking_rate`: cut words before you add seconds.
- `visual_variety`: change the framing (zoom, new plate, new template)
  or move the focal point to the other third of the frame.
- `safe_zone`: move content up, or for `9:16` move it left. Captions own
  the bottom 18%.
- `contiguous_timing`: recompute every `start_sec` from scene 1 in order.
  Do not edit 1 start by hand.
- `sync`: move the cut or locked action to the nearest music beat.
- `read_hold`: cut words, land the motion sooner (`reveal_sec`), or give
  the scene more time.
- `terms`: say the term in the narration and put the same words on screen.
  A `long` film has no narration, so omit `meta.terms`.
- `event_gap`: add an event (a reveal, a cut, a hit), or declare the
  stretch a `stop` when the stillness is the point.
- `hero`: move the payoff into the middle part of the film, and end the
  breakdown before the hero starts.
- `menu_time`: shorten UI and menu scenes, or replace them with product
  footage that proves the same point.
- `rhythm`: put the stretches in time order with no overlap, inside the
  film. Move each event inside its stretch. Make `energy` an integer from 0
  to 10. With `meta.bpm`, write at least 1 stretch.
- `zoom`: raise `capture_scale` of the scene to the value the message names
  (the zoom plan has the same value), or lower the reframe or inset scale.
- `schema`: fix the field the message names. The other gates do not run
  until it passes. For `meta.format must be "short" or "long"`, copy the
  `Format:` line of `BRIEF.md` into `meta.format`. Ask when it is missing.
- `format`: the message starts with `short:` or `long:` and names the field.
  Apply the matching rule of `references/formats.md`. When the film does
  not fit its format (a `short` over 90 s, a `long` under 180 s), ask before
  you change `meta.format`: a film of 3 min or more is `long`. A `long` film
  is `16:9`, so plan a vertical cut as a separate `short` film.
- `directions` and `materials` check files that other phases own. Do not
  edit them: report the `rule` and its `message` (SKILL.md, "When blocked").
  The usual fix on their side: `video-direction` repairs `DIRECTION.md` and
  its key frames, and `materials.mjs` of `video-capture` is run on the
  product page, or its `--check` fixes the list. A capture scene shows the
  real product, so it is rebuilt from captured material, never invented.

"Ask" means: ask who gave you the task (in a fleet, the producer or the
orchestrator), once, with your recommendation.
