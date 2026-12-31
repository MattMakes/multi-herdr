---
name: video-character
description: Use when a video scene needs a character, mascot or expressive icon that moves - layered SVG or Canvas rigs with named pivots, MOTION.md identity tokens, breathing and blinking idle life, anticipation, squash and stretch, follow-through, reaction states and lip-sync driven by the voice-over, all computed from the frame index.
---

# Video character rigs

Goal: an original character that reads as alive, has 1 recognisable personality, looks the same in every scene, never pulls the eye from the scene's focal point, and renders the same image for a frame in any render order.

A character is a rig: a tree of named layers, each with a pivot. All motion is a formula of `t = frameIndex / fps`. Nothing runs on a clock.

Load the `video-motion` skill first. It owns the seek contract (`window.__seekToFrame(frameIndex, fps)` sets every layer on every call), the scene template, `MOTION.md` and `seek-timeline.js`. The `video-render` skill owns the frame render command.

## When to use

- A scene in `timeline.json` has `kind: character`, or any scene has a character, mascot or expressive icon layer.
- `MOTION.md` asks for a character.
- A character looks stiff, twitchy, or out of sync with the voice-over.
- A drawn thing that is not a character (a plant, a flame, a badge) needs idle motion: read only `references/idle-life.md`.

Do not use it for UI motion or type. Use `video-motion` for those.

## Fixed, and yours to decide

- Fixed, because the render depends on it: every value comes from `t`; random numbers are drawn once at load from a seed; the `rig-` prefix and an explicit pivot on every moving group; values live as `MOTION.md` tokens; lip-sync reads precomputed data; the rig check passes.
- Yours: the design, the layers, the state set, the poses, and each token value. The ranges below are a space to choose in, with the reason beside them. You may leave a range: say why in your report.
- The requester's: the look and personality that the task or `MOTION.md` already states.
- Personality drives each choice. A calm character breathes slowly, blends long and anticipates little. An excitable one blinks more often, squashes more and blends short. The token values and the `POSES` table in the reference are 1 example character, not the default answer.

## Inputs and terms

- `MOTION.md`: character identity tokens (palette, proportions, personality, motion tokens). The enter ease is its `ease.enter` token.
- `timeline.json`: `meta.fps` (the project fps, 30 or 60) and each scene's `start_sec`, `duration_sec`, `kind`, `narration` and `focal_point`. The focal point is the spot the viewer should look at: `[x, y]`, each a 0-1 fraction of the frame width and height. You write the reaction cues from these fields.
- `audio/sync-sheet.json` (`vo_segments[].words[]` with `word`, `start_sec`, `end_sec`) and the voice-over WAV files: word timings and the amplitude envelope.
- Project time counts from the start of the film, scene time from the start of the scene: scene time = project time - the scene `start_sec`. The sync sheet uses project time. Cues and lip-sync data use scene time.
- A viseme is a mouth shape that stands for a group of sounds.
- Timings are rules in milliseconds. A frame count is the example at 60 fps.

Owners of the inputs: the `video-storyboard` skill writes `timeline.json`, the `video-audio` skill writes the voice-over files and `audio/sync-sheet.json`, and `MOTION.md` is the rule book of the `video-motion` skill. Of the inputs, this skill changes only the character tokens in `MOTION.md`.

Read `references/rig-and-visemes.md` for the full layer tree, the formulas, the viseme table format and the rig check.

## 1. Rig hierarchy

Build the character as nested SVG groups (or a Canvas draw tree with the same names). The default tree for a character with a body:

```text
rig-root
  rig-torso
    rig-head
      rig-eyes   (rig-eye-l, rig-eye-r, each with rig-lid-*)
      rig-brows  (rig-brow-l, rig-brow-r)
      rig-mouth  (1 child per viseme shape)
    rig-limbs    (rig-arm-l, rig-arm-r, rig-leg-l, rig-leg-r)
  rig-props      (badges, tools, hair, ears)
```

- Keep the layers the character has and drop the ones it lacks. A lightbulb icon can be `rig-root`, `rig-eyes` and `rig-mouth`.
- Every group id starts with `rig-`. Names say what the part is, not how it looks.
- Every group that rotates or scales sets an explicit pivot: `transform-box: fill-box` and `transform-origin` in pixels or percent (for example `rig-head` at the neck, `rig-arm-l` at the shoulder).
- A child moves with its parent. Put motion on the highest group that should move.
- Read colours, line weights, proportions and the personality from `MOTION.md` identity tokens. Do not invent a new look per scene.
- Design an original character for each project. Do not copy an existing mascot.

## 2. Micro-motion from t

Compute every value from `t` in `__seekToFrame`. Starting ranges:

1. Idle breathing.
   - A sine wave on `rig-torso` at 0.25-0.4 Hz (2.5-4 s per breath).
   - Scale Y by 1-2% and translate Y by 1-3 px at 1080p. Pivot at the base of the torso.
2. Eye blink.
   - Blink every 2.5-5.0 s. Draw the intervals once at load from `mulberry32(seed)`.
   - A blink closes in 60 ms and opens in 60 ms (120 ms total, about 7 frames at 60 fps).
   - Scale the lids, not the whole eye.
3. Anticipation.
   - Before a primary action, move in the opposite direction for 35-70 ms (2-4 frames at 60 fps).
   - Keep the counter-move small: 10-20% of the main move.
4. Squash and stretch.
   - On an impact or a jump, deform at most 12%.
   - Preserve volume: when scale Y is `1 + s`, scale X is `1 / (1 + s)`.
5. Follow-through.
   - Hair, ears, badges and secondary limbs lag the main part by 50-100 ms (3-6 frames at 60 fps).
   - Use the main part's motion at `t - lag`, damped by 30-60%.
6. Minimum move. No pose change lasts less than 100 ms. Exempt, because they are not pose changes: mouth shapes (section 4), blinks, and the anticipation counter-move, which is part of the move it precedes.

## 3. Reaction states

The character has a small named set of states, fixed per project in the `states` token. A state sets the target pose of each layer. Start from these 6. Add or drop states to fit the script.

| State | Use for | Pose notes |
| --- | --- | --- |
| `idle` | Default | Breathing and blinks only |
| `point` | Direct the eye to a focal point | Arm and gaze toward `focal_point` |
| `celebrate` | Success, a reveal | Arms up, squash on landing |
| `think` | A question, loading | Head tilt 6-10 degrees, eyes up |
| `warn` | An error, a risk | Brows down, lean back |
| `talk` | Voice-over plays | Mouth follows visemes |

- A character with no arms shows `point` with a lean and its gaze, and `celebrate` with a whole-body squash and stretch.
- Put state changes in a cue list with times in seconds of scene time: `[{ "t": 1.2, "state": "point" }]`.
- Blend between states over 150-300 ms with the enter ease. Add anticipation before the blend.
- Idle life (breathing, blinks) runs in every state.

## 4. Lip-sync

The mouth is driven by data that exists before the render. Never analyse audio in the browser.

- Option A, amplitude envelope. Precompute the RMS amplitude of the voice-over per frame with `ffmpeg` into a JSON array indexed by `frameIndex`. Map amplitude to `rest`, `open` and `wide` by 2 thresholds.
- Option B, viseme table. Write a table of `{frame, viseme}` from word timings, with visemes `rest`, `open`, `wide`, `round`, `closed`.
- Choose B when the sync sheet has measured word timings and the mouth is large enough on screen to read its shapes. Choose A when the sheet says `"timing": "estimated"`, has no word timings, or the mouth is small.
- In `__seekToFrame`, look up the entry for `frameIndex`. Show 1 mouth shape. Hold each shape for at least 2 frames at any fps: a shape of 1 frame is flicker.
- Lead the mouth by 15-35 ms (1-2 frames at 60 fps): a late mouth looks wrong sooner than an early one.
- Close the mouth (`closed` or `rest`) within 50 ms (3 frames at 60 fps) after a word ends.

## Workflow

1. Read `MOTION.md`. Add the character identity tokens if they are missing. Check: its `## Character` section holds every token the formulas read.
2. Draw the rig as SVG with the `rig-` hierarchy. Set every pivot. Check: rig check 1 and 2.
3. Write `renderCharacter(t, frameIndex)` with idle life, state blends and the mouth lookup. Call it from `__seekToFrame`. Check: rig check 3.
4. Precompute the lip-sync data and the cue list into JSON files beside the scene. Option A: offset `envelope.json` by the voice-over start in scene time. Option B: subtract the scene `start_sec` from each word time; when the sync sheet says `"timing": "estimated"`, let the amplitude envelope decide open or closed inside a phrase. Shift the data early by the lead. The recipes are in `references/rig-and-visemes.md`. Check: rig check 7.
5. Run the whole rig check in `references/rig-and-visemes.md`.
6. After your last edit, render 3 frames forward and in reverse (rig check 4 has the command). Check: the files are byte-identical.

## Done when

- Every rig check item passes, or is skipped with its reason (no voice-over, 1 scene only).
- The forward and the reverse frames of the final files are byte-identical.
- The Output files exist.
- Your report names the option and the state set you chose, each value outside a range with its reason, and anything pending.

## When blocked

Who gave you the task is who you ask. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

- No `MOTION.md`: `video-motion` says how to create it. Then add the character tokens.
- The scene has no voice-over (`narration` is empty): skip section 4 and the `talk` state.
- The voice-over files or the sync sheet do not exist yet: build the rig and the cues, and report lip-sync as pending. Do not invent timings.
- Forward and reverse frames differ: run rig check 3 and look for state kept between seek calls. Fix the scene. After 3 failed fixes, stop and report the frames that differ.
- The mouth still looks wrong after 3 rounds of tuning: try the other option once, then report the frame numbers.
- A fault in `timeline.json` or the sync sheet: report it and name the owner skill. Do not edit the file.

## Output

- The rig inside `scenes/<scene-id>/index.html`. A character in several scenes is 1 `character.svg` that each scene loads: put it in the project's shared asset folder, or in the folder of the first scene that uses it, and name the path in your report.
- `scenes/<scene-id>/visemes.json` or `envelope.json`, and `cues.json`.
- Updated character tokens in `MOTION.md`.
