---
name: video-storyboard
description: "Use when a video project has BRIEF.md and DIRECTION.md and needs a beat-timed plan before capture, animation, audio or render start. Writes STORYBOARD.md and the canonical timeline.json (meta plus scenes with timing, beats, narration, captions, plates, motion, safe-zone regions and focal points), then proves it with scripts/check_timeline.py: 20 numeric gates, from the hook and captions to sync, hero, format (short or long) and schema. Also plans the rhythm sheet, capture_scale and the pre-capture zoom plan, and runs again when the audio phase changes voice-over timing."
---

# Video Storyboard

The storyboard turns the direction into a plan every later phase can run
without a question. `timeline.json` holds scene ids, order and timing for the
whole film. Every later phase reads it. Only this phase and the audio timing
reconciliation change it.

Inputs: `BRIEF.md`, `DIRECTION.md` (from `video-direction`).
Outputs: `STORYBOARD.md`, `timeline.json`, `qa/plan-check.json`.

`<skill-dir>` means the directory where this SKILL.md sits. Run every command from
the video project folder.

## Order of work

1. Read `BRIEF.md` and `DIRECTION.md`. Copy its `Format:` line to `meta.format`.
   Scale the archetype beats to `meta.duration_sec`. Plan `long` chapter by
   chapter. Each chapter opens on its `hook` caption (`references/formats.md`).
2. Split each beat into scenes of 2 s to 8 s. Snap every cut to the music
   beat grid: at `bpm` B, 1 beat is `60 / B` s.
3. Write narration and the caption for each scene. Count words. Give
   every shown text its read hold.
4. List the key terms. With music, write `rhythm` and the hero. Do not
   plan silence before the payoff.
5. Write `STORYBOARD.md`, then `timeline.json` from it.
6. Run the checker. Fix every error. Run it again until it passes.
7. Compare `STORYBOARD.md` with `timeline.json`: each heading names the same scene id, kind, start and end, in the same order. The checker reads only `timeline.json`, so this step is the only check of `STORYBOARD.md`.

```bash
python3 "<skill-dir>/scripts/check_timeline.py" timeline.json
# writes qa/plan-check.json next to timeline.json; exit 0 = pass
# also checks DIRECTION.md, the qa/directions/*.png key frames it names (gate 13) and materials/ (gate 14) in the same folder
python3 "<skill-dir>/scripts/check_timeline.py" timeline.json --out qa/plan-check.json
python3 "<skill-dir>/scripts/check_timeline.py" --self-test
```

Do not hand off with a failing `qa/plan-check.json`.

## STORYBOARD.md

Write 1 section per scene, in order, in the form of `references/storyboard-md.md`, section "STORYBOARD.md sections": heading, frame, narration, caption, motion, critical regions, transition out and capture notes.

## timeline.json schema

1 file, 1 JSON object. Times are seconds as numbers. Boxes and points
are normalized: `0.0` is the left or top edge and `1.0` is the right or
bottom edge.

```json
{
  "meta": {
    "id": "acme-launch",
    "title": "Acme launch film",
    "format": "short",
    "aspect": "16:9",
    "fps": 60,
    "width": 1920,
    "height": 1080,
    "duration_sec": 30.0,
    "lufs_target": -14,
    "allow_dark_intro": false
  },
  "scenes": [
    {
      "id": "s01-hook",
      "kind": "hook",
      "start_sec": 0.0,
      "duration_sec": 2.5,
      "beat_in": 0,
      "beat_out": 5,
      "narration": "Your build broke again.",
      "caption": "Your build broke again",
      "plate": "scenes/s01-hook/index.html",
      "motion": {"template": "slam-in", "reveal_sec": 0.6},
      "transition_out": "cut",
      "critical_regions": [[0.12, 0.3, 0.76, 0.3]],
      "focal_point": [0.5, 0.45]
    }
  ]
}
```

### meta

| Field | Type | Rule |
|---|---|---|
| `id` | string | Non-empty. The project slug. |
| `title` | string | Non-empty. |
| `format` | string | Required. `short` or `long`. |
| `chapters` | list | Required for `long`, absent for `short`. `{id, title, start_sec, hook}` items. |
| `end_screen_sec` | number | Required for `long`. 5 to 20. |
| `aspect` | string | `16:9`, `9:16` or `1:1`. |
| `fps` | integer | `30` or `60`. |
| `width`, `height` | integer | Must match the aspect: `1920x1080`, `1080x1920`, `1080x1080`. |
| `duration_sec` | number | `short`: 15 to 90. `long`: 180 to 900. The sum of scene durations, within 0.05 s. |
| `lufs_target` | number | `-14` unless the brief says otherwise. |
| `allow_dark_intro` | boolean | Optional. `true` only when the direction asks for a dark open. Render QA reads it. |
| `allowed_silences` | list | Optional. Planned silent ranges as `[start_sec, end_sec]` pairs, `0 <= start_sec < end_sec <= duration_sec`. `check_audio.py` does not flag a silence inside one. |
| `bpm` | number | Optional. Greater than 0. Present means the film has music. Then `rhythm` and `hero_sec` are required. 1 bar is 4 beats: `240 / bpm` s. |
| `terms` | list | Optional. Key terms as non-empty strings. Each must be said in some narration and shown in some caption or `on_screen_text`. |
| `hero_sec` | list | Optional, required with `bpm`. `[start_sec, end_sec]` of the hero moment, the payoff the film builds to. |
| `payoff_breakdown_sec` | list | Optional. `[start_sec, end_sec]` of a breakdown before the payoff: the music dips by at most 12 dB and is never silent. It ends at or before `hero_sec` start. Needs `hero_sec`. `check_audio.py` checks the dip. The old `payoff_silence_sec` is rejected. |

### scenes[]

| Field | Type | Rule |
|---|---|---|
| `id` | string | Non-empty, unique. Use `sNN-slug`. Other phases name files by it: `captures/<id>.mp4`, `audio/vo-<id>.wav`, `scenes/<id>/`. |
| `kind` | string | `hook`, `capture`, `motion`, `character`, `diagram`, `callout`, `ui`, `menu` or `cta`. Scene 1 is `hook`. |
| `start_sec` | number | 0.0 for scene 1. Then the end of the scene before. |
| `duration_sec` | number | 2.0 s to 8.0 s. |
| `duration_override_reason` | string | Optional. When non-empty, the bounds widen to 1.0 s to 12.0 s. Say why (a beat-matched stinger, a long live run). |
| `static_hold` | boolean | Optional, default `false`. `true` marks a planned freeze (a held still, a paused terminal), so render QA does not flag it as a frozen frame. |
| `static_hold_reason` | string | Required and non-empty when `static_hold` is `true`. Says why the frame holds. |
| `beat_in`, `beat_out` | integer | Music beat index at the scene start and end. `beat_in <= beat_out`. |
| `narration` | string | Spoken words. Empty string for none. |
| `caption` | string | On-screen text. Empty string for none. `\n` splits 2 lines. |
| `on_screen_text` | list | Optional. Other text shown in the scene (titles, labels, numbers) as non-empty strings. Read holds and terms count it. |
| `plate` | string | Non-empty path of the base layer, relative to the project root. |
| `motion` | object | `template` (non-empty string) names the motion recipe. Optional `reveal_sec`: seconds from scene start until motion and headline have landed. Without it, text counts as shown from the scene start. |
| `transition_out` | string | Non-empty. `cut`, `crossfade`, `push-left`, `wipe`, or a type named in `DIRECTION.md`. |
| `critical_regions` | list | `[x, y, w, h]` boxes that must stay visible in every crop and above the caption band. May be empty. |
| `focal_point` | list | `[x, y]`, each 0.0 to 1.0. The reframe for other aspects centers on it. |

### rhythm[]

Optional top-level list, required with `meta.bpm`. See `references/scene-fields.md`.

Extra fields are allowed. The checker ignores them. Add them only when a
later phase reads them, and write them into `STORYBOARD.md` too.

See `references/scene-fields.md` for optional reframes, proof insets, plate
holds, UI crops, declared static holds, `capture_scale`, and the pre-capture zoom plan.

## The 20 plan gates

`check_timeline.py` checks these. Each error in `qa/plan-check.json` has a
`rule`, a `message` and, when it applies, a `scene` id.

| # | `rule` | Pass rule |
|---|---|---|
| 1 | `hook_window` | Scene 1 starts at 0.0 s, has kind `hook`, has a caption (the headline), and `start_sec + motion.reveal_sec` is 3.0 s or less. Without `reveal_sec`, the whole scene must end by 3.0 s. |
| 2 | `scene_duration` | 2.0 s to 8.0 s, or 1.0 s to 12.0 s with a non-empty `duration_override_reason`. |
| 3 | `caption_density` | 1 line: 7 words or fewer. 2 lines: 14 words or fewer. Each line 42 characters or fewer. 3 or more lines fail. |
| 4 | `speaking_rate` | Narration words divided by `(duration_sec - 0.25)` is 2.7 words/s or less (160 WPM). The 0.25 s is the breath pad at the scene edge. |
| 5 | `visual_variety` | At most 2 scenes in a row share a kind. Adjacent scenes differ in kind, plate, `motion.template`, or a focal point shift of 0.25 or more (distance in normalized units). |
| 6 | `safe_zone` | Every region is inside the frame with area. Bottom edge `y + h` is 0.82 or less (caption band). In `9:16`, right edge `x + w` is 0.85 or less (platform buttons). |
| 7 | `contiguous_timing` | Scene 1 starts at 0.0 s. Each start equals the previous start plus duration, within 0.001 s. Durations sum to `meta.duration_sec` within 0.05 s. |
| 8 | `read_hold` | Each caption and `on_screen_text` item holds `duration_sec - motion.reveal_sec` of at least 1.0 s plus 0.3 s for each word, and never under 1.5 s. |
| 9 | `terms` | Each `meta.terms` entry is said in a narration and shown in a caption or `on_screen_text`. Whole words, any case. |
| 10 | `rhythm` | Energy is an integer 0 to 10. Stretches are in order, do not overlap, and stay inside the film. Each event is inside its stretch. With `meta.bpm`, the sheet is not empty. |
| 11 | `event_gap` | With `meta.bpm`: no part of the film longer than 2 bars has no event (a scene start or an `events_sec` time), except inside a `stop` stretch. |
| 12 | `hero` | Both formats: `meta.hero_sec` is inside 30 % to 90 % of `meta.duration_sec`. With `meta.bpm`, `hero_sec` exists. `payoff_breakdown_sec`, when present, ends at or before the hero start. |
| 13 | `directions` | `DIRECTION.md` next to `timeline.json` passes the direction rules of `video-direction` (3 directions, 1 `chosen:` line), and each key frame it names is a file under `qa/directions/` that ends in `.png`. |
| 14 | `materials` | When a scene has kind `capture`, `materials/materials.md` exists (written by `materials.mjs` of `video-capture`) and every file in its table exists in `materials/`. |
| 15 | `schema` | Every field in the tables above has the right type. IDs are non-empty and unique. A schema error stops the other gates, so fix it first. |
| 16 | `caption_place` | A supplied `caption_box` stays in the aspect safe area. |
| 17 | `sync` | With music, cuts are within 0.020 s of a beat and locked actions are within 0.070 s. |
| 18 | `menu_time` | UI and menu scenes total at most 8 s per 80 s of film, scaled by duration. |
| 19 | `zoom` | The largest reframe or inset scale divided by `capture_scale` is at most 1.2. See `references/scene-fields.md`. |
| 20 | `format` | The duration range. `short`: no `chapters`. `long`: `16:9`, `end_screen_sec`, 3+ chapters of 30 s to 180 s. |

A `long` film has no narration. The `read_hold` rule carries the story.

## Fix a failing gate

See `references/fix-gates.md`: 1 fix per `rule`.

## Timing after audio

The audio phase measures each voice-over file. When a file plus the 0.25 s
pad is longer than its scene, it sets
`duration_sec = max(planned, vo + 0.25)`, recomputes every later
`start_sec` and `meta.duration_sec`, and runs the checker again. Plan
narration at 2.2 to 2.5 words/s so this change stays small. The same step
moves `rhythm`, `hero_sec`, `payoff_breakdown_sec` and `allowed_silences` with
the scenes. A time inside a scene that grew scales with that scene.

When the audio phase reports a changed `timeline.json`, this skill runs again: update the times in `STORYBOARD.md`, run steps 6 and 7 of "Order of work", and send the hand-off again with each moved beat.

## Hand-off

Send the capture, audio and animation phases the path of `timeline.json`
and the passing `qa/plan-check.json`. List any scene with an override
reason and any scene with a capture risk.

Every DONE report lists each moved beat as `<beat>: <before> s -> <after> s`.
