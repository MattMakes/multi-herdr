---
name: video-motion
description: Use when building a video scene as HTML, CSS, SVG or Canvas that a headless browser renders frame by frame - the window.__seekToFrame contract, a zero-dependency seekable timeline, seeded randomness, motion grammar, kinetic typography and step-by-step diagram reveals.
---

# Deterministic video motion

A video scene is a web page that a renderer photographs one frame at a time. The renderer does not let time pass. It calls a function with a frame number, waits, and takes a screenshot. So every pixel of frame `k` must come from `k` and `fps` alone. When this holds, a cold forward render, a reverse render and a re-render of one frame give the same image.

Goal: 1 offline page, `scenes/<scene-id>/index.html`, whose every frame comes from `(frameIndex, fps)` alone and whose motion follows the project's `MOTION.md`. "Done when" lists the proof.

## When to use

- You build `scenes/<scene-id>/index.html` for a video project.
- You add motion, kinetic type, a diagram walkthrough or particles to such a scene.
- A render shows jitter, dropped motion, or frames that differ between 2 renders.

For a character or mascot rig, also use the `video-character` skill. To copy the motion of a reference clip, also use the `video-motion-match` skill. `<skill-dir>` means the directory where this SKILL.md sits.

## Terms

- Beat: a section of a scene with 1 thing to look at. The music beats of the sync sheet (`beats_sec`) are a different thing.
- Focal point: where the viewer should look in a beat, as normalized `x`, `y` in `timeline.json`.
- Raster plate: a bitmap image, exported frame sequence or video that the scene draws as a layer.
- VO: voice-over. Fix round, critic round: 1 pass in which a reviewer returns notes and you fix them.
- PSNR: how close 2 images are, in dB. Higher is closer.
- Requester: whoever gave you the task (the orchestrator in a horch fleet). Ask the requester once, with your recommendation. With nobody to ask, record the question in your result and continue.
- `horch skills read <skill> <file>` prints a file of another bundled skill. `horch skills path <skill> --script <file>` prints the path of one of its scripts.

## Inputs

You read these files. Only `MOTION.md` is yours to change.

- `timeline.json` (required): scene id, `start_sec`, `duration_sec`, `focal_point`, `text_overlays`, transitions.
- `MOTION.md` (required): the motion rule book. Read it in full before you build. When it is missing, create it from `references/motion-md-template.md`.
- `DIRECTION.md` and `BRAND.md` (optional): the project's colour, type and motion direction, written before this step.
- `audio/sync-sheet.json` (required only for word highlights or beat-locked motion): word timings (`vo_segments[].words[]` with `word`, `start_sec`, `end_sec`, in project time) and beats (`beats_sec`, `downbeats_sec`). Subtract the scene `start_sec` for scene time. When `timing` is `estimated`, phrase starts are within about 0.1 s.

## The seek contract

This part is a hard constraint. `references/seek-contract.md` has the full contract, a complete scene template and the self-check.

1. Every scene exposes `window.__seekToFrame = function (frameIndex, fps) { ... }`.
   - Its output depends on `(frameIndex, fps)` only. The same arguments give the same frame, in any call order.
   - It computes `t = frameIndex / fps` in seconds and sets all visual state from `t`.
   - It returns nothing, or a Promise that settles once the frame is painted.
2. Build motion on the timeline in `<skill-dir>/scripts/seek-timeline.js`. Copy that file into the scene folder and load it with `<script src="seek-timeline.js">`.
   - Build it with `SeekTimeline.timeline()`. It has `to`, `fromTo`, `set`, `addLabel`, position offsets, `stagger`, and an `onSeek(t)` callback for Canvas.
   - Seek it with `master.seek(frameIndex / fps)`. It has no clock, so only a seek moves time.
   - Use 1 master timeline per scene. Mark each beat with `master.addLabel(name, atSeconds)`.
   - Eases: `linear`, `power1`-`power4`, `sine`, `expo`, `back`, `elastic` with `.in`, `.out` or `.inOut`, and `cubic-bezier(x1, y1, x2, y2)`.
   - GSAP is an option only when the user project already ships its own GSAP file. Then load that local file, use `gsap.timeline({ paused: true })` and `tl.time(t)`, and the `motion-gsap` skill for API detail.
3. Scene code never reads the wall clock, unseeded random state or the network. `references/seek-contract.md` section 6 lists each forbidden API with its reason and its replacement. Section 5 covers CSS animations, `<video>` and `<canvas>`.
4. The scene also sets `window.__videoMeta = { width, height, fps, duration }` with the values of `timeline.json`.
5. Load fonts and images before the first seek. The renderer waits for `document.fonts.ready`. Inline or bundle every asset.

## Motion grammar

This part is craft. Its hard constraints are the seek contract, the linear scan and the rules of `MOTION.md`. Every number below is a starting value with its reason: a `MOTION.md` or `BRAND.md` token, or a rule from `DIRECTION.md` or the task, replaces it. The requester decides the rules. Inside them you decide the motion: when a starting value does not serve the scene, use another, record it as a token in `MOTION.md` and name it in your report. Token names and their single default values are in `references/motion-md-template.md`.

1. Easing. Nothing moves at constant speed unless it is meant to read as mechanical, so use spring or custom bezier curves, not linear or the browser default.
   - Pick a spring preset (`spring-ui`, `spring-camera`, `spring-heavy`, `spring-playful`) by the role of the element. `references/motion-md-template.md` lists the roles. Text never takes `spring-playful` (about 23 % overshoot): the overshoot limit on text is 6 % (`references/seek-contract.md` section 7), so text uses `spring-ui` (about 0.5 %) or the enter bezier.
   - Enter (`ease.enter`, `dur.enter_ms`): `cubic-bezier(0.22, 1, 0.36, 1)`, 400-700 ms. Larger elements take the longer end.
   - Exit (`ease.exit`, `dur.exit_ms`): `cubic-bezier(0.4, 0, 1, 1)`, 200-350 ms. An exit is shorter than its enter.
   - Hard rule, enforced by `scripts/scan_linear_motion.py`: linear is allowed only for constant motion such as a slow camera drift or a progress bar. Mark that line with the comment `motion-ok: linear <reason>`. The scan fails every other linear move.
   - A move lasts at least 100 ms (6 frames at 60 fps).
2. Staggered reveals. The eye takes in a few items in turn, not a long row.
   - Offset items by 40-80 ms each (`stagger.each_ms`).
   - Reveal up to 5 items per group (`stagger.max_items`). Split a longer list into groups, or reveal the rest together.
3. Kinetic typography. Text stays readable while it moves, and the highlight follows the voice. Steps: `references/seek-contract.md` section 8.
   - Hard rule: lock word highlights to `audio/sync-sheet.json` word times, not to guessed times.
   - Highlight 1-3 words at a time: the words spoken now.
   - Keep the rest of the line visible at a lower weight or opacity. Keep a size change at 8 % or less, so the line does not reflow.
4. One focal point per beat. The viewer's eye follows 1 thing per beat.
   - Each beat has 1 `focal_point`. The primary motion of the beat starts there.
   - While the focal element moves, other elements hold still, or they move dimmed to 30-40 % opacity.
   - Between scenes, keep the focal jump at `<= 0.35` of the frame, or bridge it with a camera move.
5. Tokens.
   - Read durations, eases, stagger and colours from `MOTION.md` and `BRAND.md` by name. Do not invent new values when a token exists.
   - Record a new value as a token in `MOTION.md` before you use it twice.

## Diagram and code walkthroughs

The viewer reads 1 new thing per step, in the order the narration names it. The numbers are starting values, as in "Motion grammar".

- Reveal 1 node, edge or code line per step, in narration order.
- Dim context to 30-40 % opacity (`dim.context_opacity`). Keep the active element at 100 %.
- Animate a connector by its stroke length (`strokeDashoffset`) from source to target over 300-600 ms.
- Hold each finished step for at least 0.6 s (`hold.step_ms`) before the next step starts.

For organic chains, result-driven impacts and the 1.2x raster plate gate, read `references/organic-motion.md`.

## Workflow

1. Read `MOTION.md` in full, then the other inputs. List the beats of the scene, each with a start time, a focal point and its tokens. Check: every beat in the list has all 3.
2. Copy the template in `references/seek-contract.md` into `scenes/<scene-id>/index.html`. Copy `<skill-dir>/scripts/seek-timeline.js` to `scenes/<scene-id>/seek-timeline.js`. Check: both files exist.
3. Build all motion as tweens on the master timeline, at times in seconds or at labels. Check: no tween starts from a callback.
4. Put any computed motion (noise, particles, character idle) in a function of `t` that `__seekToFrame` calls. For idle life on drawn things (breath, blink, sway, flicker, ripple), use the recipes in `references/idle-life.md` of the `video-character` skill: `horch skills read video-character references/idle-life.md`. Check: no random number is drawn inside `__seekToFrame`.
5. Search the scene for every forbidden API (self-check step 1 in `references/seek-contract.md` section 9) and fix each hit. Run `python3 <skill-dir>/scripts/scan_linear_motion.py scenes/<scene-id>`. It must exit 0. Run every other check that a `MOTION.md` rule names.
6. Run the rest of that self-check. Its step 3 is the main proof: 3 sample frames rendered forward, then in reverse order, must match. That step has the render command, the compare command and the pass bar.
7. When the scene draws a raster plate, run the raster gate of `references/organic-motion.md`, section "Plate scale". That section says who writes `render/raster-sizes.json` and what it holds. The gate must exit 0.
8. After you edit `seek-timeline.js` or `scan_linear_motion.py`, run both self-tests: `node "<skill-dir>/scripts/seek-timeline.selftest.mjs"` and `python3 "<skill-dir>/scripts/scan_linear_motion.py" --self-test`. Both must pass.

## Done when

All of these hold, and your report to the requester (the `DONE:` line in a horch fleet) names each check with its result:

- The forbidden-API search has 0 hits outside library files.
- `scan_linear_motion.py scenes/<scene-id>` exits 0.
- The forward and reverse sample frames are byte-identical, or the report gives the measured PSNR of a scene with a GPU-drawn layer.
- Frame 0 shows designed content.
- The raster gate exits 0, when the scene draws a raster plate.
- Every check that a `MOTION.md` rule names was run.
- The files of "Output" exist.

## When blocked

- `timeline.json` is missing or has no entry for the scene: stop. This input has no fallback.
- `DIRECTION.md` or `BRAND.md` is missing: keep the template defaults and say so in the report.
- `audio/sync-sheet.json` is missing: build no word-locked highlight and no beat-locked motion. When the task asks for one, that is a blocker.
- A font or image is not in the project: do not fetch it. Name the item.
- The task and `MOTION.md` disagree: ask before you build.
- A check still fails after 3 fix attempts, or a command or `horch skills` read fails: stop. Do not guess the content and do not weaken the check.

To report a blocker, tell the requester (a `BLOCKED:` line in a horch fleet): the missing file or the failed command with its output, what you tried, and what you recommend.

## Output

- `scenes/<scene-id>/index.html`, with all scripts and styles inline or in that folder.
- New or changed tokens and rules in `MOTION.md`, with a change log line for each fix round.

## Common mistakes

- A tween uses `onComplete` to start the next tween. A seek skips callbacks, so use absolute positions on the timeline instead.
- A `to()` tween on a property with no start value jumps. Give the start state with `fromTo()`.
- Particles call `Math.random()` per frame. Seed the PRNG once per particle index, then compute the position from `t`.
- Text reflows while fonts load. Seek only after `document.fonts.ready`.
