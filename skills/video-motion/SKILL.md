---
name: video-motion
description: Use when building a video scene as HTML, CSS, SVG or Canvas that a headless browser renders frame by frame - the window.__seekToFrame contract, a zero-dependency seekable timeline, seeded randomness, motion grammar, kinetic typography and step-by-step diagram reveals.
---

# Deterministic video motion

A video scene is a web page that a renderer photographs one frame at a time. The renderer does not let time pass. It calls a function with a frame number, waits, and takes a screenshot. So every pixel of frame `k` must come from `k` and `fps` alone. When this holds, a cold forward render, a reverse render and a re-render of one frame give the same image.

## When to use

- You build `scenes/<scene-id>/index.html` for a video project.
- You add motion, kinetic type, a diagram walkthrough or particles to such a scene.
- A render shows jitter, dropped motion, or frames that differ between 2 renders.

For a character or mascot rig, also use the `video-character` skill. To copy the motion of a reference clip, also use the `video-motion-match` skill. `<skill-dir>` means the directory where this SKILL.md sits.

## Inputs

- `timeline.json`: scene id, `start_sec`, `duration_sec`, `focal_point`, `text_overlays`, transitions.
- `DIRECTION.md` and `BRAND.md` when present: colour, type and motion tokens.
- `MOTION.md`: the motion rule book. Read it in full before you build. When it is missing, create it from `references/motion-md-template.md`.
- `audio/sync-sheet.json`: word timings (`vo_segments[].words[]` with `word`, `start_sec`, `end_sec`, in project time) and beats (`beats_sec`, `downbeats_sec`). Subtract the scene `start_sec` for scene time. When `timing` is `estimated`, phrase starts are within about 0.1 s.

## The seek contract

Read `references/seek-contract.md` for the full contract, a complete scene template and a self-check.

1. Every scene exposes `window.__seekToFrame = function (frameIndex, fps) { ... }`.
   - Its output depends on `(frameIndex, fps)` only. The same arguments give the same frame, in any call order.
   - It computes `t = frameIndex / fps` in seconds and sets all visual state from `t`.
   - It returns nothing, or a Promise that settles once the frame is painted.
2. Build motion on the timeline in `<skill-dir>/scripts/seek-timeline.js`. Copy that file into the scene folder and load it with `<script src="seek-timeline.js">`.
   - Build it with `SeekTimeline.timeline()`. It has `to`, `fromTo`, `set`, `addLabel`, position offsets, `stagger`, and an `onSeek(t)` callback for Canvas.
   - Seek it with `master.seek(frameIndex / fps)`. It has no clock, so only a seek moves time.
   - Use 1 master timeline per scene. Mark each beat with `master.addLabel(name, atSeconds)`.
   - Eases: `linear`, `power1`-`power4`, `sine`, `expo`, `back`, `elastic` with `.in`, `.out` or `.inOut`, and `cubic-bezier(x1, y1, x2, y2)`.
   - GSAP is an option only when the user project already ships its own GSAP file. Then use `gsap.timeline({ paused: true })` and `tl.time(t)`, and the `motion-gsap` skill for API detail.
3. These APIs are forbidden in scene code, because they read the wall clock or random state:
   - `requestAnimationFrame` loops
   - `setTimeout` and `setInterval`
   - `Date.now()` and `performance.now()`
   - `Math.random()` without a seed. Use a seeded PRNG such as `mulberry32(seed)`.
   - free-running CSS `animation:` or `transition:`. A CSS animation is allowed only when it is paused and you set its time from `t` (negative `animation-delay` or Web Animations `currentTime`).
   - `<video>` or `<audio>` elements that play on their own. Set `currentTime` from `t` and wait for `seeked`.
4. The scene also sets `window.__videoMeta = { width, height, fps, duration }` with the values of `timeline.json`.
5. Load fonts and images before the first seek. The renderer waits for `document.fonts.ready`. Inline or bundle every asset. Do not fetch from the network.

## Motion grammar

Take every value from `MOTION.md` or `BRAND.md` tokens when they exist. These are the defaults when no token exists.

1. Easing. Use spring or custom bezier curves, not linear or the browser default.
   - Pick a spring preset by the role of the element: `spring-ui` (buttons, cards, labels), `spring-camera` (pans and zooms, no overshoot), `spring-heavy` (large panels, devices), `spring-playful` (icons, mascots; about 23 % overshoot). Text never takes `spring-playful`: on text the 6 % overshoot limit of `references/seek-contract.md` section 7 wins, so text uses `spring-ui` (about 0.5 %) or the enter bezier. A preset sets the duration when the tween sets none. `references/motion-md-template.md` lists what each is for.
   - Enter: `cubic-bezier(0.22, 1, 0.36, 1)`, 400-700 ms.
   - Exit: `cubic-bezier(0.4, 0, 1, 1)`, 200-350 ms. An exit is shorter than its enter.
   - Linear is allowed only for constant motion such as a slow camera drift or a progress bar. Mark that line with the comment `motion-ok: linear <reason>`. `scripts/scan_linear_motion.py` fails every other linear move.
   - A move lasts at least 100 ms (6 frames at 60 fps).
2. Staggered reveals.
   - Offset items by 40-80 ms each.
   - Reveal at most 5 items per group. Split a longer list into groups, or reveal the rest together.
3. Kinetic typography.
   - Lock word highlights to `audio/sync-sheet.json` word times, not to guessed times.
   - Highlight 1-3 words at a time: the words spoken now.
   - Keep the rest of the line visible at a lower weight or opacity. Do not make words jump in size more than 8%.
4. One focal point per beat.
   - Each beat has 1 `focal_point` (normalized `x`, `y` from `timeline.json`). The primary motion of the beat starts there.
   - Other elements hold still or move at most at 30-40% opacity while the focal element moves.
   - Between scenes, keep the focal jump at `<= 0.35` of the frame, or bridge it with a camera move.
5. Tokens.
   - Read durations, eases, stagger and colours from `MOTION.md` and `BRAND.md` by name. Do not invent new values when a token exists.
   - Record a new value as a token in `MOTION.md` before you use it twice.

## Diagram and code walkthroughs

- Reveal 1 node, edge or code line per step, in narration order.
- Dim context to 30-40% opacity. Keep the active element at 100%.
- Animate a connector by its stroke length (`strokeDashoffset`) from source to target over 300-600 ms.
- Hold each finished step for at least 0.6 s before the next step starts.

For organic chains, result-driven impacts and the 1.2x raster plate gate, read `references/organic-motion.md`.
The `raster-sizes.json` check of a scene with a raster plate is workflow step 7.

## Workflow

1. Read `MOTION.md` in full, then the other inputs. List the beats of the scene, each with a start time, a focal point and its tokens.
2. Copy the template in `references/seek-contract.md` into `scenes/<scene-id>/index.html`. Copy `<skill-dir>/scripts/seek-timeline.js` to `scenes/<scene-id>/seek-timeline.js`.
3. Build all motion as tweens on the master timeline, at times in seconds or at labels.
4. Put any computed motion (noise, particles, character idle) in a function of `t` that `__seekToFrame` calls. For idle life on drawn things (breath, blink, sway, flicker, ripple), use the recipes in `references/idle-life.md` of the `video-character` skill. That file is not in this skill folder: read it with `horch skills read video-character references/idle-life.md`, or open `<skill-dir>/../video-character/references/idle-life.md`.
5. Run the self-check in `references/seek-contract.md`. Search the scene for every forbidden API. Fix each hit.
   Run `python3 <skill-dir>/scripts/scan_linear_motion.py scenes/<scene-id>`. It must exit 0. Run every other check that a `MOTION.md` rule names.
6. Render 3 sample frames twice: forward, then in reverse order. The images must be byte-identical. Only a scene with a GPU-drawn layer (WebGL, or a canvas filter that the GPU rasterises) may pass at PSNR `>= 45 dB` instead; report the measured value.
7. When the scene draws a raster plate, write `render/raster-sizes.json` during the render and run `python3 "<skill-dir>/scripts/scan_linear_motion.py" --raster-sizes render/raster-sizes.json` (`references/organic-motion.md`, section "Plate scale"). It must exit 0: no plate is drawn above 1.2 times its natural size.
8. After you edit `seek-timeline.js` or `scan_linear_motion.py`, run both self-tests: `node "<skill-dir>/scripts/seek-timeline.selftest.mjs"` and `python3 "<skill-dir>/scripts/scan_linear_motion.py" --self-test`. Both must pass.

## Output

- `scenes/<scene-id>/index.html`, with all scripts and styles inline or in that folder.
- New or changed tokens and rules in `MOTION.md`, with a change log line for each fix round.

## Common mistakes

- A tween uses `onComplete` to start the next tween. A seek skips callbacks, so use absolute positions on the timeline instead.
- A `to()` tween on a property with no start value jumps. Give the start state with `fromTo()`.
- Particles call `Math.random()` per frame. Seed the PRNG once per particle index, then compute the position from `t`.
- Text reflows while fonts load. Seek only after `document.fonts.ready`.
