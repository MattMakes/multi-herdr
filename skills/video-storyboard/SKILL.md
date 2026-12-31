---
name: video-storyboard
description: "Use when a video project has BRIEF.md and DIRECTION.md and needs a beat-timed plan before capture, animation, audio or render start. Writes STORYBOARD.md and the canonical timeline.json (meta plus scenes with timing, beats, narration, captions, plates, motion, safe-zone regions and focal points), then proves it with scripts/check_timeline.py: numeric gates, from the hook and captions to sync, hero, format (short or long) and schema. Also plans the rhythm sheet, capture_scale and the pre-capture zoom plan, and runs again when the audio phase changes voice-over timing."
---

# Video Storyboard

The storyboard turns the direction into a plan every later phase can run
without a question. `timeline.json` holds scene ids, order and timing for the
whole film. Every later phase reads it. Only this phase and the audio timing
reconciliation change it.

Inputs: `BRIEF.md`, `DIRECTION.md` (from `video-direction`).
Outputs: `STORYBOARD.md`, `timeline.json`, `qa/plan-check.json`, and `zoom-plan.json` when a scene zooms.

`<skill-dir>` means the directory where this SKILL.md sits. Run every command from
the video project folder.

- A story beat is 1 row of the "Archetype and beats" table of `DIRECTION.md` (hook, problem, proof, CTA). The row names its scene `kind`.
- A music beat is `60 / bpm` s. `bpm` is in the Audio mood section of `DIRECTION.md`.
- Who gave you the task is who you ask and report to. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

## What a good storyboard does

The gates are the floor: a plan can pass them all and be flat. The story is the job. You decide the scenes, the hook, the words and where the payoff lands. `DIRECTION.md` decides the tone, `BRIEF.md` the format.

- 1 idea per scene, and 1 payoff for the film: the hero moment.
- The hook headline is 3 to 5 words that make the viewer stay.
- A caption is a headline, not the narration.
- Cut words before you add seconds. Plan narration at 2.2 to 2.5 words/s: it sounds calm and keeps the retiming after audio small. 2.7 is the limit, not the goal.

## Order of work

1. Read `BRIEF.md` and `DIRECTION.md`. Copy the `Format:` line of `BRIEF.md`
   to `meta.format`. Scale the story beats to `meta.duration_sec`. Plan `long`
   chapter by chapter (`references/formats.md`).
2. Split each story beat into scenes of 2 s to 8 s. With a `bpm`, write
   `meta.bpm`, snap every cut to the music beat grid, and set `beat_in` and
   `beat_out` to the cut times divided by `60 / bpm`. With no `bpm` (no
   music), omit `meta.bpm` and `rhythm`, and write `0` for both.
3. Write the caption for each scene and, for `short`, the narration. `long`
   leaves `narration` empty: its captions carry the story. Count words. Give
   every shown text its read hold.
4. For `short`, list the key terms. Write `meta.hero_sec` for every film, and `rhythm`
   with music. Do not plan silence before the payoff.
5. Write `STORYBOARD.md`: 1 section per scene, in order, in the form of
   `references/storyboard-md.md`. Then write `timeline.json` from it.
6. Run the checker. Fix every error (`references/fix-gates.md`: 1 fix per `rule`). Run it again until it exits 0.
7. Compare `STORYBOARD.md` with `timeline.json`: each heading names the same scene id, kind, start and end, in the same order. The checker reads only `timeline.json`, so this is the only check of `STORYBOARD.md`.
8. When a scene has a `reframe` or `gauge_inset` scale above 1.0, write the zoom plan before capture starts: run the checker with `--zoom-plan zoom-plan.json`. It has 1 row per zoomed scene (`references/scene-fields.md`).

```bash
python3 "<skill-dir>/scripts/check_timeline.py" timeline.json
# exit 0 = pass; writes qa/plan-check.json (--out <path> moves it)
python3 "<skill-dir>/scripts/check_timeline.py" --self-test
```

## When blocked

- Gates 13 and 14 check files that other phases own: `DIRECTION.md`, its key frames and `materials/`. Do not edit them. Report the `rule` and `message`, and stop.
- A missing `Format:` line, or a format that does not fit the film: ask. Do not guess.
- A gate of your own still fails after 3 fix rounds: stop. Report the `rule`, the `message` and what you tried.
- Never hand off with a failing `qa/plan-check.json`.

## timeline.json schema

1 file, 1 JSON object. Times are seconds as numbers. Boxes and points
are normalized: `0.0` is the left or top edge and `1.0` is the right or
bottom edge.

```json
{
  "meta": {
    "id": "acme-launch", "title": "Acme launch film", "format": "short",
    "aspect": "16:9", "fps": 60, "width": 1920, "height": 1080,
    "duration_sec": 30.0, "lufs_target": -14
  },
  "scenes": [
    {
      "id": "s01-hook", "kind": "hook",
      "start_sec": 0.0, "duration_sec": 2.5, "beat_in": 0, "beat_out": 5,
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
| `chapters`, `end_screen_sec` | list, number | Required for `long`; no `chapters` for `short` (`references/formats.md`). |
| `aspect` | string | `16:9`, `9:16` or `1:1`. |
| `fps` | integer | `30` or `60`. |
| `width`, `height` | integer | Must match the aspect: `1920x1080`, `1080x1920`, `1080x1080`. |
| `duration_sec` | number | The sum of scene durations (gate 7), in the range of the format (gate 20). |
| `lufs_target` | number | `-14` unless the brief says otherwise. |
| `bpm` | number | Optional. Greater than 0. Present means the film has music. Then `rhythm` and `hero_sec` are required. 1 bar is 4 music beats: `240 / bpm` s. |
| `terms` | list | Optional. Key terms as non-empty strings (gate 9). |
| `hero_sec` | list | `[start_sec, end_sec]` of the hero moment, the payoff the film builds to. |

### scenes[]

| Field | Type | Rule |
|---|---|---|
| `id` | string | Non-empty, unique. Use `sNN-slug`. Other phases name files by it: `captures/<id>.mp4`, `audio/vo-<id>.wav`, `scenes/<id>/`. |
| `kind` | string | `hook`, `capture`, `motion`, `character`, `diagram`, `callout`, `ui`, `menu` or `cta`. Scene 1 is `hook`. `capture` shows the real product (gate 14). `ui` and `menu` are product screens (gate 18). |
| `start_sec` | number | 0.0 for scene 1. Then the end of the scene before. |
| `duration_sec` | number | 2.0 s to 8.0 s (gate 2). |
| `beat_in`, `beat_out` | integer | Music beat index at the scene start and end. `0 <= beat_in <= beat_out`. |
| `narration` | string | Spoken words. Empty string for none. |
| `caption` | string | On-screen text. Empty string for none. `\n` splits 2 lines. |
| `plate` | string | Non-empty path of the base layer, relative to the project root. Name the file a later phase makes, by scene `id`. |
| `motion` | object | `template` (non-empty string) names the motion recipe. Any name passes: take one `DIRECTION.md` uses, or describe your own in `STORYBOARD.md`. Optional `reveal_sec`: seconds from scene start until motion and headline have landed. Without it, text counts as shown from the scene start. |
| `transition_out` | string | Non-empty. `cut`, `crossfade`, `push-left`, `wipe`, or a type named in `DIRECTION.md`. |
| `critical_regions` | list | `[x, y, w, h]` boxes that must stay visible in every crop and above the caption band. May be empty. |
| `focal_point` | list | `[x, y]`, each 0.0 to 1.0. The reframe for other aspects centers on it. |

The checker ignores extra fields. Add them only when a
later phase reads them, and write them into `STORYBOARD.md` too.

`references/scene-fields.md` holds the rest: top-level `rhythm[]` (required with `meta.bpm`), 3 optional `meta` fields (dark intro, planned silences, payoff breakdown) and the optional scene fields: `duration_override_reason`, `on_screen_text`, reframes, proof insets, holds, crops, `capture_scale` and the zoom plan.

## The plan gates

`check_timeline.py` checks these. Each error in `qa/plan-check.json` has a
`rule`, a `message` and, when it applies, a `scene` id. The script is the
authority: when a number here differs from the constants at the top of the
script, follow the script and report the difference.

| # | `rule` | Pass rule |
|---|---|---|
| 1 | `hook_window` | Scene 1 starts at 0.0 s, has kind `hook` and a caption (the headline), and `start_sec + motion.reveal_sec` is 3.0 s or less, so the film never opens empty. Without `reveal_sec`, the scene ends by 3.0 s. |
| 2 | `scene_duration` | 2.0 s to 8.0 s, or 1.0 s to 12.0 s with a non-empty `duration_override_reason`. |
| 3 | `caption_density` | 1 line: 7 words or fewer. 2 lines: 14 words or fewer. Each line 42 characters or fewer. 3 or more lines fail. |
| 4 | `speaking_rate` | Narration words divided by `(duration_sec - 0.25)` is 2.7 words/s or less (160 WPM). The 0.25 s is the breath pad at the scene edge. |
| 5 | `visual_variety` | At most 2 scenes in a row share a kind. Adjacent scenes differ in kind, plate, `motion.template`, or a focal point shift of 0.25 or more. |
| 6 | `safe_zone` | Every region is inside the frame with area. Bottom edge `y + h` is 0.82 or less (caption band). In `9:16`, right edge `x + w` is 0.85 or less (platform buttons). |
| 7 | `contiguous_timing` | Scene 1 starts at 0.0 s. Each start equals the previous start plus duration, within 0.001 s. Durations sum to `meta.duration_sec` within 0.05 s. |
| 8 | `read_hold` | Each caption and `on_screen_text` item holds `duration_sec - motion.reveal_sec` of at least 1.0 s plus 0.3 s for each word, and never under 1.5 s. |
| 9 | `terms` | Each `meta.terms` entry is said in a narration and shown in a caption or `on_screen_text`. Whole words, any case. |
| 10 | `rhythm` | The `rhythm[]` rules of `references/scene-fields.md`. With `meta.bpm`, the sheet is not empty. |
| 11 | `event_gap` | With `meta.bpm`: no part of the film longer than 2 bars has no event (a scene start or an `events_sec` time), except inside a `stop` stretch. |
| 12 | `hero` | With `meta.bpm`, `hero_sec` exists. When present, in either format, it is inside 30 % to 90 % of `meta.duration_sec`. `payoff_breakdown_sec`, when present, ends at or before the hero start. |
| 13 | `directions` | `DIRECTION.md` passes the direction rules of `video-direction` (3 directions, 1 `chosen:` line), and each key frame it names is a `.png` file under `qa/directions/`. |
| 14 | `materials` | With a `capture` scene, `materials/materials.md` exists (written by `materials.mjs` of `video-capture`) and so does every file in its table, in `materials/`. |
| 15 | `schema` | Every field has the right type. IDs are non-empty and unique. A schema error stops the other gates, so fix it first. |
| 16 | `caption_place` | A supplied `caption_box` stays in the aspect safe area. |
| 17 | `sync` | With music, cuts are within 0.020 s of a music beat and locked actions are within 0.070 s. |
| 18 | `menu_time` | UI and menu scenes total at most 8 s per 80 s of film, scaled by duration: product footage proves more. |
| 19 | `zoom` | The largest reframe or inset scale divided by `capture_scale` is at most 1.2: more upscales the plate (`references/scene-fields.md`). |
| 20 | `format` | The `short` and `long` rules of `references/formats.md`. |

## Timing after audio

When the audio phase (`video-audio`) lengthens a scene to fit its voice-over, it moves every later time and reports a changed `timeline.json`. Then this skill runs again: update the times in `STORYBOARD.md`, run steps 6 and 7 of "Order of work", and send the hand-off again. Only on this re-run, add each story beat whose start moved as `<beat>: <before> s -> <after> s`.

## Done when

- The checker exits 0.
- Step 7 found no difference.
- `zoom-plan.json` exists when a scene zooms.
- The hand-off went to the capture, audio and animation phases, or to who gave you the task: the paths of `timeline.json`, `qa/plan-check.json` and the zoom plan, plus each scene with an override reason or a capture risk, or "none".
