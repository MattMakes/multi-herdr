# Video pipeline recipe

Use this recipe when the operator asks for a rendered video: a launch film,
a product demo, a CLI walkthrough, a concept explainer or a social cut. 10
`video-*` teammates and `blender-cinematographer` make it: `video-producer`
in wave 0, then 6 build waves. Each wave passes a numeric gate before the
next wave starts. A cutscene that plays inside a Godot game is not a film:
queue `godot-cutscene-director` for it.

For videos of a game made from its git history (a devblog series, new
episodes, or a change to episodes that exist), load the `make-videos` skill
first. It plans the episodes, holds the plan and script gates, and sends each
approved cut through this recipe.

## Production control files

Create these text files before production work starts:

- `CONTEXT.md` contains the brief context and the absolute path to the shared
  media root. Every worker reads it.
- `decisions.md` contains every operator answer and every triage decision with
  its reason. Every worker reads it.
- `plans/<unit>.md` contains one unit's goal, context, prior work, changes,
  owned files, excluded files, checks and report shape. Use 1 plan per unit.

Workers do not commit working media. Commit text sources such as plans,
scripts, timelines, storyboards, scene HTML and audio scripts. Each worker runs in a git
worktree. Its worktree does not contain untracked media from another checkout.
Every plan uses absolute paths to the shared media root from `CONTEXT.md`.

Deliver the finished video. The finished deliverables are the product: an
operator said "The mp4's are missing ... THATS THE MOST IMPORTANT PART". After
the last critic round passes, the orchestrator does these steps:

1. Commit the finished deliverables through git LFS in 1 PR.
2. Check `git lfs ls-files` against the deliverable list. Every deliverable
   must be in the list.
3. Check the PR state before each push. Do not push to a merged or closed PR.
4. Give the operator 1 link to the PR.

### Queue each unit with horch 0.4.6

Horch 0.4.6 refuses `horch spawn <persona> "task"`. Queue each one-off unit
with this command. horch then starts its worker.

```sh
horch ledger task "<title>" --persona <seat> --file <plan> --check none
```

Do not put task text in `horch spawn`. The worker reads its plan from the task
ledger.

## Required order and operator gates

The first production uses this order:

1. The producer writes the production files.
2. The director presents 3 directions, and the operator or producer picks 1.
3. Capture records the selected product proof.
4. Audio makes the measured beat grid.
5. The animators build the scenes.
6. The editor builds the film.
7. A fresh critic scores the film.

Before step 1, the operator runs the script and claims gate. The operator
approves the script and runs the `video-produce` claims check on the ledger:

```sh
python3 "<skill-dir>/scripts/check_claims.py" claims.md
```

Do not start a production unit when this gate fails or the operator has not
approved the script.

Build the brand intro as a separate small unit before the episodes. For each
round of operator notes, queue 1 animator unit and 1 audio unit. Do not make an
episode unit own the intro.

## Wave 0: Production

- Teammate: 1 `video-producer`. Resume it after each wave for its next step.
- Inputs: the operator's request, unchanged.
- Outputs: `PRODUCTION.md` (workflow, reading, project folder, `Format`,
  length, aspects, channel) and `.video/NOTES.md` (the taste notes loaded for
  this film).
- Record `Format: short` or `Format: long` with the length. A `short` film is
  15 s to 90 s. A `long` film is 180 s to 900 s and `16:9` only.
- A request for "N videos and M shorts" gives N `long` productions and M
  `short` productions.
- A short is never a reframe of a long master. Each short is its own
  production with its own script, timeline and review.
- Gate: `python3 "<skill-dir>/scripts/lint_notes.py" .video/NOTES.md`
  (`video-produce`).
- The workflow is `launch-film`, `app-explainer`, `ab` or `batch`. `ab` adds
  the A/B section below. `batch` runs this recipe once per film, see Batch.

## Before wave 1

1. The project folder is the one in `PRODUCTION.md`, for example
   `video/<slug>/`. Every teammate runs its commands from that folder. Put
   its path in `CONTEXT` of every plan.
2. Put the request, the audience, the `Format`, the length in seconds, the
   aspects (`16:9`, `9:16`, `1:1`) and any brand files from `PRODUCTION.md`
   in the wave 1 plan. The timeline carries the format as `meta.format`.
3. Each teammate checks its host tools first (`ffmpeg`, `ffprobe`, `node`,
   `python3`, Chrome, macOS `say`). A `BLOCKED:` line names the install
   step. Take it to the human. Do not install tools yourself.

`<skill-dir>` in a gate command is the folder of the named skill in the
teammate's skill bundle. The teammate finds it. Copy the command into the
plan as it is.

## Project layout

```text
<project>/
  CONTEXT.md  decisions.md  claims.md  PRODUCTION.md  BRIEF.md  DIRECTION.md
  STORYBOARD.md  timeline.json  MOTION.md
  plans/      <unit>.md
  .video/     NOTES.md, ab-labels.json (producer only)
  directions/ d<n>/index.html (key frame pages)
  materials/  materials.md, first-screen.png, full-page.png, colors.json, ...
  captures/   <scene-id>.mp4, <scene-id>.json, src/
  plates/     <clip>.mp4 or <clip>/f%05d.png, <clip>.json (rendered and
              recorded plates with their sidecars)
  shots/      <scene-id>/ (Blender file and shot script)
  audio/      vo-<scene-id>.wav, beats.json, sync-sheet.json, sfx-cues.json,
              sfx/, sfx-bus.wav, bed.wav, mix.wav
  scenes/     <scene-id>/index.html, look.json (WebGL), scene.py (Manim)
  motion-match/  <scene-id>/ (reference keyframes, motion-spec.json)
  render/     master.mp4, 16x9.mp4, 9x16.mp4, 1x1.mp4, captions.srt,
              captions.vtt, chapters.txt, cover.jpg, preview.gif,
              share.md, ab/A.mp4, ab/B.mp4
  qa/         plan-check.json, directions/, audio-check.json, self-notes.md,
              render-check.json, contact-sheet-360p.png, hook-strip.png,
              probe/, critique-round-<N>.md, accepted-exceptions.md, ab-rank.md
```

## File ownership

| Teammate | Writes | Never writes |
|---|---|---|
| `video-producer` | `PRODUCTION.md`, `.video/`, `render/ab/`, `render/share.md`, the batch manifest and summary | the brief, the plan, scenes, captures, audio, render |
| `video-director` | `BRIEF.md`, `DIRECTION.md` (you or the operator write its `chosen:` line), `STORYBOARD.md`, `timeline.json`, `qa/plan-check.json`, `directions/`, `qa/directions/` | scenes, captures, audio, render |
| `video-capture` | `captures/`, `materials/` | `timeline.json` |
| `video-audio` | `audio/`, `qa/audio-check.json`; in `timeline.json` only `start_sec`, `duration_sec`, `meta.duration_sec`, `meta.allowed_silences`; `qa/plan-check.json` after a reconciliation | scenes, captures, render |
| `video-animator` | `scenes/<scene-id>/` of its task, `MOTION.md`, `motion-match/`, `qa/motion-match-*` | `timeline.json` |
| `video-illustrator` | `scenes/<scene-id>/` of its task; `MOTION.md` only when its plan names it as owner | `timeline.json` |
| `video-3d-animator` | `scenes/<scene-id>/` of its task with `look.json`; `plates/<clip>` for a scene handed over as a plate | `timeline.json`, `MOTION.md` |
| `video-math-animator` | `scenes/<scene-id>/scene.py`, `plates/<clip>` of its task | `timeline.json`, `MOTION.md` |
| `blender-cinematographer` | `shots/<scene-id>/`, `plates/<clip>` of its task | `timeline.json`, `MOTION.md` |
| `video-editor` | `render/` except the producer's files (layer composites go in `render/comp/`), `qa/probe/`, `qa/self-notes.md` | `timeline.json`, scenes, `plates/` |
| `video-critic` | `qa/render-check.json`, `qa/contact-sheet-360p.png`, `qa/hook-strip.png`, `qa/critique-round-<N>.md`; a ranker: `qa/ab-rank.md`, `qa/ab-*` | every other file |

Give each unit `own` and `do not touch` from this table. The scene builders
of wave 4 split `scenes/` and `plates/` by scene id. Only 1 of them owns
`MOTION.md`, and it is a `video-animator` or a `video-illustrator`.

Assign exactly 1 owner to each output folder in each round. Before a new owner
starts, tell the old owner that its ownership ended. A new owner does not move
or replace the old owner's files without this notice.

Rename or delete a superseded build script as soon as its replacement passes.
Name the superseded script and its replacement in every later unit plan. This
prevents a worker from running the old script.

A project tool must resolve each skill script from the installed skill root at
run time with `"$(horch skills path <id> --script <rel>)"`. It must never store
a temporary `skill-bundles` path, and it must exit non-zero when resolution or
the resolved script fails. For example, resolve the audio gate with
`"$(horch skills path video-audio --script scripts/check_audio.py)"`. Treat a
gate that did not run as a failure, not a pass. `qa_video.py` also fails when a
required gate result is missing.

## Wave 1: Direction & Storyboard

- Teammates: 1 `video-director`, and 1 `video-capture` for the materials.
- Inputs: the operator prompt, the product code, the brand files,
  `.video/NOTES.md` (read only; `BRIEF.md` gets a "Loaded notes" line).
- Outputs: `BRIEF.md`, `DIRECTION.md`, `STORYBOARD.md`, `timeline.json`,
  `directions/`, `qa/directions/`, `materials/`, `qa/plan-check.json`.
- Materials, before the plan gate: when the film shows a product site or
  has a `capture` scene, `video-capture` runs
  `node "<skill-dir>/scripts/materials.mjs" . '<url>'` and then
  `node "<skill-dir>/scripts/materials.mjs" --check .` (`video-capture`).
  Add `--allow-network` only for a site the operator allows. The plan gate
  fails a `capture` scene when `materials/materials.md` is missing.
- Direction pick, before wave 2: the director renders 3 directions in
  `DIRECTION.md`, each with 1 key frame in `qa/directions/`, and stops.
  `video-producer` (or the operator, when present) picks 1, or 2 for `ab`.
  You or the operator write the `chosen: D<n>` line in `DIRECTION.md`.
  For `ab`, write the 1st pick. Then resume the director to finish
  `STORYBOARD.md` and `timeline.json` for the pick.
- Style: each direction in `DIRECTION.md` has a style block from
  `video-motion-styles`: a named style or "house", its frame rate, palette,
  type, 4 to 6 testable features and a `Renderer` line. After the pick, the
  chosen block goes to the top of `MOTION.md`. The `Renderer` line and the
  scene kinds decide the wave 4 seats (see Wave 4).
- Gate: `python3 "<skill-dir>/scripts/check_timeline.py" timeline.json`
  (`video-storyboard`).
- Pass rule: exit 0, and `qa/plan-check.json` has no errors. The 15 plan
  gates include a hook by 3.0 s, scenes of 2.0 s to 8.0 s, 2.7 words/s or
  less of narration, 3 directions with 1 `chosen:` line, and materials for
  each `capture` scene.

## Wave 2: Capture & Voice-Over

Run the 2 teammates at the same time. Skip `video-capture` when no scene has
kind `capture`.

- Teammate: `video-capture`.
  - Inputs: `timeline.json`, `STORYBOARD.md`, the app or CLI under test.
  - Outputs: `captures/<scene-id>.mp4`, `captures/<scene-id>.json`.
  - Gate: the plate gate of the `video-capture` skill, for each capture
    scene.
  - Pass rule: every plate passes, at `meta.fps` and the timeline size,
    with no blank or error screen.
- Teammate: `video-audio`, voice-over only (step 1 of its skill).
  - Inputs: `timeline.json`, `DIRECTION.md`.
  - Outputs: `audio/vo-<scene-id>.wav`.
  - Gate: none in this wave. Wave 3 checks the voice.

## Wave 3: Beat Grid, Audio Mix & Reconciled Timing

- Teammate: `video-audio` (resume it, or spawn fresh with `PRIOR WORK`).
- Inputs: `timeline.json`, `audio/vo-*.wav`, `captures/*.json`, an optional
  music bed.
- Outputs: the reconciled `timeline.json`, `audio/beats.json`,
  `audio/sync-sheet.json`, `audio/sfx-cues.json`, `audio/sfx-bus.wav`,
  `audio/bed.wav`, `audio/mix.wav`, `qa/audio-check.json`.
- Measured routes, only with tools the host already has: librosa for the
  beat grid of a music bed, and WhisperX word files in `audio/words/` that
  `sync_sheet.py --words-dir audio/words` reads. `video-audio` reports
  which route each segment used. Do not ask a worker to install either.
- Step 3b: after the reconciliation and the beat grid,
  `python3 "<skill-dir>/scripts/sync_sheet.py" --timeline timeline.json --audio-dir audio --beats audio/beats.json --out audio/sync-sheet.json`
  writes the word times that waves 4 and 6 read.
- Gate 1: `python3 "<skill-dir>/../video-storyboard/scripts/check_timeline.py" timeline.json`.
  Pass rule: exit 0 after the reconciliation.
- Gate 2: `python3 "<skill-dir>/scripts/check_audio.py" audio/mix.wav --timeline timeline.json --beats audio/beats.json --sync-sheet audio/sync-sheet.json --sfx-cues audio/sfx-cues.json --sfx-bus audio/sfx-bus.wav --bed audio/bed.wav --out qa/audio-check.json`
  (`video-audio`). Add `--music audio/music.wav` for a supplied music bed.
  `--measure-sfx audio/sfx` prints the sync point of each effect for the
  cue placement.
- Pass rule: exit 0. Integrated loudness is -15.0 to -13.0 LUFS, true peak
  is -1.0 dBTP or lower, `48000` Hz stereo, the length is within 0.05 s of
  `meta.duration_sec`, and no unplanned silence is longer than 0.80 s.

If the reconciliation moves a scene by more than 1 beat, send the new
timing to `video-director` before wave 4.

## Wave 4: Parallel Scene Animation

- Teammates: 1 to 3 scene builders, each with its own scene ids. Pick the
  seat per scene:

  | The scene is | Seat | It delivers |
  |---|---|---|
  | HTML, SVG, Canvas or GSAP motion, type, diagrams, characters, a reference match | `video-animator` | `scenes/<scene-id>/index.html` |
  | painted or hand-drawn: a living painting, a doodle, line boil, a loop | `video-illustrator` | `scenes/<scene-id>/index.html` |
  | real-time 3D, particles, a shader look, a post-processing finish | `video-3d-animator` | `scenes/<scene-id>/index.html`, or a plate when it is too slow to seek |
  | a formula, a graph, geometry, an algorithm | `video-math-animator` | `plates/<clip>` with its sidecar |
  | a rendered 3D shot | `blender-cinematographer` | `plates/<clip>` with its sidecar |

  A plate scene names its plate in the `plate` field of `timeline.json`.
  The director sets that field; a builder never edits `timeline.json`. A
  shot that needs a model nobody made is a task for `blender-builder`
  first. A Remotion composition is a plate too, and only after the operator
  answers its licence question (`references/remotion.md` of `video-plates`).
- Inputs: `timeline.json`, `DIRECTION.md`, `STORYBOARD.md`, `MOTION.md`,
  `audio/beats.json`, reference clips for a motion-match scene.
- Outputs: `scenes/<scene-id>/index.html` for every non-capture scene,
  `MOTION.md`, `motion-match/`, `qa/motion-match-check.json`.
- Gate 1: each scene exposes `window.__seekToFrame(frameIndex, fps)`. 3
  sample frames rendered forward and then in reverse are byte-identical.
- Gate 2, for a reference scene only:
  `python3 "<skill-dir>/scripts/compare_frames.py" --ref motion-match/<scene-id>/ref/keyframes --rendered motion-match/<scene-id>/rendered --spec motion-match/<scene-id>/motion-spec.json --out qa/motion-match-check.json`
  (`video-motion-match`).
- Gate 3, every HTML scene: the 6 gates of `video-motion-craft`, with
  their counts in the `DONE:` report. A painted or drawn scene adds the 6
  gates of `video-art-motion`.
- Gate 4, for a plate only: the 5 checks of `video-plates` (frame count,
  frame rate, freezes, black frames, determinism), and a sidecar
  `plates/<clip>.json`. The capture plate gate (`check_plate.py`) is for
  recordings: do not run it on a rendered plate that holds or steps by
  design.
- Pass rule: every gate that applies passes. No `Math.random()`, `Date.now()`,
  `performance.now()`, `setTimeout` or `setInterval` in render code. A
  WebGL scene may install a seeded replacement of the built-in generator
  for a library that calls it, declared in a comment.
- All scenes and plates of 1 film share 1 blur grammar, 1 finish and 1 GPU
  mode. `MOTION.md` names each. Put that in every wave 4 plan.

## Wave 5: Frame-Stepping Render, Composite & Publish Pack

- Teammate: `video-editor`.
- Inputs: `timeline.json`, `scenes/`, `captures/`, `plates/`,
  `audio/mix.wav`, `audio/beats.json`.
- Plates: the editor checks every plate against the contract of
  `video-plates` before the assembly. A failed plate goes back to its
  owner as a fix plan. The editor does not pad, stretch or re-time it.
- Outputs: `render/master.mp4`, the aspect variants, `captions.srt`,
  `captions.vtt`, `chapters.txt`, `cover.jpg`, the preview, and the
  determinism probe in `qa/probe/forward/` and `qa/probe/reverse/`.
- Steps: render each scene with `render_frames.mjs --scene`, render the
  text overlays in Chrome with `--transparent`, assemble the master with the
  master mode of `render_frames.mjs`, then make the pack with `--package`.
  Do not hand-build an `ffmpeg` command for the master.
- Probe: the editor renders frames `0`, `K` and `2K` of the hook scene cold
  forward to `qa/probe/forward/`, then the same frames with `--reverse` to
  `qa/probe/reverse/`. Without the probe, the determinism check reports
  skip. A check reports pass, fail or skip. A skip of a check that applies
  is a FAIL.
- Gate: `ffprobe` on `render/master.mp4`, as the `video-render` skill shows.
- Pass rule: `h264` High level `42`, `yuv420p`, CFR at `meta.fps`, frame
  count equal to `meta.duration_sec` x fps, AAC `48000` Hz stereo.
- Self-notes, before the critic: the editor watches its own master and
  writes `qa/self-notes.md` with 3 timestamped notes that a demanding
  director would give. Send each note to its owner as 1 fix round. Then
  render again. The critic never reads `qa/self-notes.md`.

## Wave 6: Numeric QA + Fresh-Session Blind Critic Loop

- Teammate: a new `video-critic` for each round. Never resume one.
- Inputs: `BRIEF.md`, `DIRECTION.md`, `STORYBOARD.md`, `timeline.json`,
  `render/`, `scenes/`, `qa/accepted-exceptions.md`. Do not put builder notes,
  earlier critiques or the fix history in its plan. The critic reads accepted
  exceptions before it scores.
- Outputs: `qa/render-check.json`, `qa/contact-sheet-360p.png`,
  `qa/hook-strip.png`, `qa/critique-round-<N>.md`.
- Gate: `python3 "<skill-dir>/scripts/qa_video.py" --video render/master.mp4 --timeline timeline.json --probe-forward qa/probe/forward --probe-reverse qa/probe/reverse`
  (`video-qa`).
- Pass rule: `VERDICT: PASS` in `qa/critique-round-<N>.md`. That needs
  `qa/render-check.json` with `passed: true` (all 11 numeric checks), an
  average of 4.0 or more over the 8 axes (1 to 5 each), and no axis below 3.

The loop:

1. Round `N` starts at 1. Queue a fresh `video-critic` and give it `N`.
2. On `VERDICT: FAIL`, resolve each fix to the owner of the file that must
   change. Ignore the seat name that the critic suggests when file ownership
   identifies a different owner.
3. Reject a fix that breaks the brief or asks for content that does not exist.
   Write the fix and its rejection reason in `qa/accepted-exceptions.md`.
4. Write 1 fix plan per owner. Tell an old folder owner before a new owner
   starts.
5. Run the round in this order: director and capture in parallel; audio and
   scenes in parallel; editor; then a fresh critic. Start at the earliest
   owner that has an accepted fix.
6. The next critic reads `qa/accepted-exceptions.md` before it scores. It does
   not receive builder notes, earlier critiques or the accepted fix history.
7. Stop after round 3. If round 3 fails, give all 3 critiques to the operator.
   Do not start round 4.

## Rules for every unit plan

- Do not point a production tool at a temporary skill-bundle path. Follow the
  run-time resolution and failure rule in **File ownership**.
- Put each changed time in the DONE report as
  `<scene or beat>: <before> s -> <after> s`.

Use the seat skill for the remaining media rules.
[video-produce](../../video-produce/SKILL.md) owns the audience rules, insider
content and the caption claims ledger. [video-capture](../../video-capture/SKILL.md)
owns capture staging and plate quality. [video-audio](../../video-audio/SKILL.md)
owns music continuity and the single continuous mix.
[video-render](../../video-render/SKILL.md) owns frame selection, master
assembly and package length. Do not copy those rules into an orchestrator plan.

## Harvest and share kit

After the loop ends, resume `video-producer`. It adds the round results to
`PRODUCTION.md`, harvests the taste notes into `.video/NOTES.md` and the
fleet copy (gate: `lint_notes.py` on both), and after a `VERDICT: PASS`
writes `render/share.md`. Gate:
`python3 "<skill-dir>/scripts/check_share.py" render/share.md --brief BRIEF.md`
(`video-produce`).

## A/B on 1 brief

For workflow `ab`. The steps and commands are in the `video-produce`
skill, `references/ab-and-batch.md`.

1. Waves 1 to 3 run once. The producer picks 2 directions in wave 1.
2. The producer forks the folder after wave 3: `video/<slug>-<id>/` for
   each direction id `D<n>`. In each fork, `DIRECTION.md` keeps all 3
   directions, and its `chosen:` line names that fork's direction. Waves 4
   and 5 run in each fork, each with its own gates.
3. The producer copies the 2 masters to `render/ab/A.mp4` and
   `render/ab/B.mp4` by a seeded shuffle. Only it keeps the label map.
4. A fresh `video-critic` ranks A and B with the ranking mode of the
   `video-qa` rubric into `qa/ab-rank.md`. Its plan holds `BRIEF.md`,
   `STORYBOARD.md`, `timeline.json` and `render/ab/`, never `DIRECTION.md`,
   a fork or `.video/`. The producer runs `ab_blind.py lint-plan` on the
   plan before you send it.
5. Gate: `ab_blind.py check-rank qa/ab-rank.md --map .video/ab-labels.json`
   exits 0 and names the preferred direction. Its fork goes on to wave 6.

A new version of a film replaces the old master only when a blind rank of
the 2 prefers it.

## Batch

For workflow `batch`. The producer writes a manifest of N films with a
shared brand, voice and notes path. Gate:
`python3 "<skill-dir>/scripts/validate_batch.py" <batch>.json`
(`video-produce`). Run waves 0 to 6 per film; films may run side by side
when seats are free. After each film the producer writes the table again
with `--summary <batch>-summary.md`: 1 row per film. Report that table to
the human. The operator's own scheduler starts a weekly batch.
