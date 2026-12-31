# Optional fields

## Optional `meta` fields

| Field | Type | Rule |
|---|---|---|
| `allow_dark_intro` | boolean | Optional. `true` only when the direction asks for a dark open. Render QA reads it. |
| `allowed_silences` | list | Optional. Planned silent ranges as `[start_sec, end_sec]` pairs, `0 <= start_sec < end_sec <= duration_sec`. `check_audio.py` does not flag a silence inside one. |
| `payoff_breakdown_sec` | list | Optional. `[start_sec, end_sec]` of a breakdown before the payoff: the music dips by at most 12 dB and is never silent. It ends at or before `hero_sec` start. Needs `hero_sec`. `check_audio.py` checks the dip. The old `payoff_silence_sec` is rejected. |

## Optional scene fields

Use these fields in a `timeline.json` scene when the shot needs them. All
times are seconds from the scene start. All rectangles use normalized values
from `0.0` to `1.0`.

| Field | Type | Rule |
|---|---|---|
| `duration_override_reason` | string | Optional. When non-empty, the bounds widen to 1.0 s to 12.0 s. Say why (a beat-matched stinger, a long live run). |
| `on_screen_text` | list | Optional. Other text shown in the scene (titles, labels, numbers) as non-empty strings. Read holds and terms count it. |

## `capture_scale` and the zoom plan

`capture_scale` is the effective plate resolution available to a scene. It is
a number of at least `1.0` and defaults to `1.0`. Set it high enough that the
largest `reframe.scale` or `gauge_inset.scale`, divided by `capture_scale`, is
no more than `1.2`.

The storyboard writes the zoom plan before any capture unit starts:

```sh
python3 "<skill-dir>/scripts/check_timeline.py" timeline.json --zoom-plan zoom-plan.json
```

The plan contains 1 row for each scene whose zoom need is above `1.0`. Each
row names `scene_id`, `plate`, `zoom_need`, and `required_capture_scale`. The
required scale is `zoom_need / 1.2`, rounded up to `0.5` steps.

```json
[
  {
    "scene_id": "s02-proof",
    "plate": "plates/s02-proof.mp4",
    "zoom_need": 2.0,
    "required_capture_scale": 2.0
  }
]
```

## `reframe`

`reframe` defines a push-in on a wide plate. It has `scale`, `focal_point`,
`from_sec` and `to_sec`.

```json
"reframe": {"scale": 1.5, "focal_point": [0.55, 0.42], "from_sec": 0.0, "to_sec": 1.2}
```

## `gauge_inset`

`gauge_inset` defines a proof inset: a magnified copy of a small part of the
plate (a counter, a gauge) that proves a number changed. It has `source_rect`,
`scale`, `event_sec`, `lead_sec`, `tail_sec` and `anchor`. A caption that
states the change of a number needs a `gauge_inset` from `0.3` s before the
event to `1.2` s after the event.

```json
"gauge_inset": {"source_rect": [0.7, 0.05, 0.2, 0.12], "scale": 2.0, "event_sec": 1.1, "lead_sec": 0.3, "tail_sec": 1.2, "anchor": "top-right"}
```

## `plate_hold`

`plate_hold` holds 1 plate frame. It has `at_sec` and `duration_sec`.

```json
"plate_hold": {"at_sec": 2.0, "duration_sec": 0.5}
```

## `hud_crop`

`hud_crop` is a normalized region of product UI to crop or cover.

```json
"hud_crop": [0.72, 0.0, 0.28, 0.18]
```

## `static_hold`

`static_hold: true` marks a planned freeze (a held still, a paused terminal).
It needs a non-empty `static_hold_reason` that says why the frame holds. Render
QA then does not flag the scene as a frozen frame.

```json
"static_hold": true,
"static_hold_reason": "The end card must stay still for the final read."
```

## Caption and action timing

`caption_box` is an optional normalized `[x, y, w, h]` rectangle. Use it
when the storyboard fixes the caption position.

```json
"caption_box": [0.1, 0.86, 0.8, 0.08]
```

`locked_actions_sec` is an optional list of scene-relative seconds: actions in
the footage that must land on a music beat (gate `sync`). The values come
from `key_actions_sec` in the capture sidecar, minus the clip in-point. No
sidecar exists when the plan is first written, so leave the field out then.
Add it when the capture has written its sidecar, and run the checker again.

```json
"locked_actions_sec": [0.5, 1.5]
```

## Top-level `rhythm[]`

Optional top-level list, required with `meta.bpm`. 1 entry per stretch of
the film, in time order, with no overlap.

| Field | Type | Rule |
|---|---|---|
| `start_sec`, `end_sec` | number | The stretch, inside `0` to `meta.duration_sec`. |
| `energy` | integer | 0 (still) to 10 (peak). A lift after the hook, a dip before the payoff, the peak on the hero. |
| `events_sec` | list | Optional. Times of planned events inside the stretch: a reveal, a hit, a text landing. Scene starts count as events already. |
| `stop` | boolean | Optional. `true` marks a declared stop, a planned still part with no events. |
