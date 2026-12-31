---
name: video-motion-styles
description: Use when a video needs a named motion-graphics style or a launch-film structure - picking 1 of 15 styles (frame-by-frame line boil, isometric, flat vector, line art, 3D render, shape morph, sticker explainer, HUD, collage, aurora glass, Bauhaus, synthwave, pixel art, liquid, variety captions) with its palette, type, frame rate, motion signature and testable features, and laying out a launch film as acts, type beats and product beats on a bar grid with 1 element that carries every scene change.
---

# Motion styles and the launch-film form

A style is a set of rules that can be tested, not a mood word. "Make it bouncy" cannot be checked. "Entrances use `cubic-bezier(0.34, 1.56, 0.64, 1)` with a stagger of 2 to 4 frames" can.

Goal: each film has 1 style written as testable rules, and each rule is checked on rendered frames.

This skill gives the director a catalogue to choose from and gives the animator the rules of the choice. The scene still follows the seek contract of `video-motion`. The numbers of the chosen style go into `MOTION.md` as tokens.

## Before you start

This skill adds only the style layer. Load these first; they define the files and words used here. All files sit in the video project folder.

- `video-direction`: `BRIEF.md`, and `DIRECTION.md` with its 3 directions and their key frames in `qa/directions/`.
- `video-storyboard`: `timeline.json`, its `Format` (`short` or `long`) and the plan gates, the numeric checks that `timeline.json` must pass.
- `video-motion`: the seek contract and `MOTION.md` with its tokens and its "checks" list.
- `video-audio`: `audio/beats.json` and `audio/sync-sheet.json`.
- `video-qa`: the critic's rubric.

Roles. One worker can hold several:

- director: picks the style and writes `DIRECTION.md`.
- animator: builds the scenes and owns `MOTION.md`.
- critic: reviews the render with `video-qa` and gives the verdict.
- operator and orchestrator: who asked for the film, and who hands out the work. For you both are whoever gave you the task. That is who you ask: once, with your recommendation. With nobody to ask, record the question in your result and continue.

Done when:

- director: each direction has a style block and 1 key frame, and the chosen block is at the top of `MOTION.md`.
- animator: each signature feature has "holds" or "broken at <time>" next to it, the rules for every style are checked, and the self-score is 8, or 2 rounds are used and the open fixes are in the hand-off.

## When to use

- The operator names a style ("isometric", "like a HUD", "paper collage"), or asks for "something with character".
- A direction in `DIRECTION.md` needs a style that differs in kind from the other 2 directions.
- The film is a launch, a teaser or an update film and needs its act structure.

## How the director uses it

1. Read the brand first. A style that fights the brand's own shapes, colours and type loses. A brand colour replaces a catalogue colour of the same role.
2. For each of the 3 directions in `DIRECTION.md`, name 1 style from `references/styles.md`, or "house" for the brand's own look. The 3 directions differ in kind: not 3 flat-vector films in 3 palettes.
3. Write the style block of each direction in this form:

   ```text
   Style: <catalogue name>
   Frame rate: <fps> (and the stepped rate, when the style animates on 2s or 3s)
   Palette: 3 to 6 hex colours, each with its role
   Type: <face>, <weight>, <case>
   Signature features: 4 to 6 lines, each one testable
   Renderer: html | webgl | blender | manim
   Seat: <who builds the scenes; leave the line out for the default seat of the renderer>
   ```

   You decide the style and its numbers. A catalogue number is a starting point: change it when the brand or the film needs it, and write the reason next to it. The `Test` line of the style must still hold. When it cannot, the film is not that style: name it "house".

4. Give each style 1 key frame in `qa/directions/` as usual. A style is judged on a still before anyone animates it.
5. After the pick, copy the chosen block into the top of `MOTION.md`, or ask the animator that owns `MOTION.md` to do so.

The `Renderer` and `Seat` lines tell whoever hands out the work which seat (worker role) builds the scenes. The default seat of each renderer:

| Renderer | Default seat | Good at |
|---|---|---|
| `html` | `video-animator` | HTML, SVG and Canvas scenes |
| `webgl` | `video-3d-animator` | three.js, particles, shaders |
| `blender` | `blender-cinematographer` | camera moves, lighting, rendered shots |
| `manim` | `video-math-animator` | formulas, graphs, geometry |

- A `Seat` line overrides the default. The catalogue gives one where it differs: `video-illustrator` builds the painterly and hand-drawn styles on `html`.
- A style that needs 2 renderers names both and the part of each: `Renderer: html; webgl for the wireframe`, `Seat: video-animator; video-3d-animator for the wireframe`.
- No catalogue style uses `manim`. It fits a "house" look made of formulas, graphs or geometry. For any other "house" look, the director picks the renderer.

These names are teammates of the horch roster, not skills. With horch, `horch teammates` lists them. Without it, name the worker that has the skills of the "Good at" column.

## How the animator uses it

1. Read the style block in `MOTION.md`. Each signature feature becomes a check in the "checks" list of `MOTION.md`.
2. Render poster-worthy stills at 6 to 10 key times before you animate. A still is 1 frame of the scene, rendered the way the project renders every frame. Keep about 5 % of the frame as a safe margin.
3. Build to the features. Then check each one on rendered frames and write "holds" or "broken at <time>" next to it.
4. Do not mix 2 styles in 1 film unless the story is the change of style.

## Rules that hold for every style

The hook and hero numbers below are style targets inside the plan gates of `video-storyboard`, not a second copy of them. The gates `hook_window` and `hero` decide pass or fail; the gate table of `video-storyboard` holds their current values. These targets are stricter.

- A hook within 0.5 s: picture, sound or type. Never more than 0.3 s of empty or black at the start.
- 1 escalation, and 1 hero moment at 60 to 75 % of the runtime. In a launch film the hero is the larger of its 2 peaks and sits at 75 to 90 % instead.
- The end frame holds 0.8 to 1.2 s with a small living motion. A launch, teaser or update film ends on an end card that holds 2 to 3 s instead (`references/launch-film.md`, section "The end"). No plan gate sets the end hold, so these 2 ranges are the limits. Text on the end frame must also pass the `read_hold` gate (its value is in the same gate table), and that gate wins over both ranges.
- 1 cue sheet feeds picture and sound: `timeline.json` with `audio/beats.json` and `audio/sync-sheet.json`.
- Final-frame checks: no fallback font, nothing clipped at an edge, no shimmer on thin lines, no banding in gradients (add 3 to 5 % noise), no black frame.
- Assets are the brand's own, or free to use with their terms recorded in `CREDITS.md` at the project root: 1 line per asset with its source, licence and author. `sound-sourcing` writes the sound lines of the same file. Invented brands only in a sample.

## When blocked

- Whoever gave you the task names a style that fights the brand: the named style wins over step 1 of the director. Write the conflict in `DIRECTION.md` and tell them once, with your recommendation.
- "Something with character" and no brand material: pick from the "must feel" table of `references/styles.md` and write the assumption in `DIRECTION.md`.
- The brief needs a style outside the 15: allowed. Write it in the same block form with 4 to 6 testable features.
- The renderer cannot meet a signature feature: the animator reports it to the director with the frame and a proposal (another renderer, or a replaced feature). The director changes the block. Never drop a feature silently.
- A feature still reads "broken at <time>" after 2 fix rounds: hand off, and list it with the open fixes (section "Scoring a style").

## The launch-film form

`references/launch-film.md` holds the form: the spine sentence, acts, type beats and product beats, the bar grid, the carried element with its handover kinds, the reading holds and the pacing limits. Its first section says which rules must hold and which numbers are starting values. Use it for a launch film, a teaser, a feature update and a logo sting; it says which parts a sting uses.

Precedence, highest first: a plan gate of `video-storyboard`, a signature feature of the style, a motion number of the form. The form owns structure and timing (acts, beats, the grid, holds, the carried element). The style owns how things move and look. The gates that touch this form are `hook_window`, `scene_duration`, `read_hold`, `hero` and `format`.

## Scoring a style

The critic's rubric in `video-qa` owns the verdict. For a style, add these 3 questions to a self-check before hand-off:

1. Style fidelity: would a person who knows the style name it from 1 still?
2. Finish: grain, edges, light and type are those of the style, not of a template under a filter.
3. Is anything generic? A part that could sit in any film is a fault. Name it and replace it.

A score scale for self-notes: 5 is student work, 7 is professional, 8 is agency work, 9 is award level. Aim for 8. Write every fix as timecode, what is seen, why it hurts, and how to change it in numbers.

A self-score below 8 fails the self-check, and so does a feature marked "broken". Make the written fixes, render the stills again and score again. After 2 rounds still below 8, hand off with the score and each open fix written down. The critic of `video-qa` then gives the verdict.
