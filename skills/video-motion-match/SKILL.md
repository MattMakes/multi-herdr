---
name: video-motion-match
description: Use when a video scene must rebuild the movement of a reference clip or GIF - decompose it into keyframes, a numbered contact sheet and a motion-spec.json of layers, boxes, opacity, transforms and easing, then rebuild it as a deterministic scene and loop scripts/compare_frames.py until SSIM and box IoU pass.
---

# Reference reanimation

Rebuild the movement of a reference clip as a deterministic scene. First measure the reference. Then build a candidate, render the same moments, and compare numbers. Repeat until the numbers pass. Do not judge a match by eye alone.

`<skill-dir>` means the directory where this SKILL.md sits. Run every command from the video project folder.

"The operator" below is whoever gave you the task: that is who you ask. Ask once, with your recommendation. With nobody to ask, record the question in your result and continue.

Done when:

- `spec.md` names the fidelity level, and `motion-spec.json` holds every keyframe.
- The scene shows any frame on demand.
- The gate of your fidelity level (section 4) passes, or 6 rounds are used and the report says FAIL.
- Every item of "Output" exists.

## When to use

- The operator gives a reference video, GIF or frame folder and asks for "motion like this".
- A storyboard beat (1 planned scene of the video) names a reference clip.

## Before you start

- Read the `video-motion` skill first. It defines the scene page and the seek contract: the page exposes `window.__seekToFrame(frameIndex, fps)` and draws any frame from the frame number alone, with no state from earlier frames. The `video-render` skill has the render command. This skill adds the measuring and the comparison.
- A character in the reference also uses the `video-character` skill.
- Recreate motion and layout ideas only. Use the project's own brand, copy and characters, not the reference's. So the look is yours to decide within the brand. The motion is not: timing, order, easing and layout proportions come from the measurement. The operator decides a fidelity level other than the default, and any looser limit.

## Inputs

- The reference: `ref/clip.mp4`, a GIF, or a folder of PNG frames.
- The target `fps`, width and height from `timeline.json`, the project's scene plan.
- `MOTION.md` and `BRAND.md`: the project's motion rules and brand, with their tokens (named values for colour, type, duration and easing). `video-motion` says what to do when one is absent.

If the reference or `timeline.json` is missing, stop and report which one.

## 1. Decompose the reference

Work in `motion-match/<scene-id>/`.

1. Choose the fidelity level. Then make the folders with the choice in `spec.md`, before any `ffmpeg` command:

   ```sh
   mkdir -p motion-match/<scene-id>/ref/all motion-match/<scene-id>/ref/keyframes
   printf '%s\n' '- Target: <clip and time range>' '- Destination: <scene-id>, <stack>' \
     '- Fidelity: <motion-faithful or pixel-faithful>' > motion-match/<scene-id>/spec.md
   ```

   Choose motion-faithful when the rebuild uses the project's own brand, copy or characters. This is the default. Choose pixel-faithful only when the operator asks for a close recreation of the picture. `references/motion-fidelity.md`, section "Choose the fidelity first", explains the 3 lines.
2. Probe the reference: `ffprobe -v error -show_entries stream=width,height,r_frame_rate:format=duration -of json ref/clip.mp4`.
3. Extract all frames at the target size for inspection:
   `ffmpeg -i ref/clip.mp4 -vf "fps=<fps>,scale=<w>:<h>:flags=area" motion-match/<scene-id>/ref/all/f%05d.png`
4. Find the keyframes, where the motion changes:
   `ffmpeg -i ref/clip.mp4 -vf "select='gt(scene,0.08)',showinfo" -f null -` prints a `pts_time` for each change.
   Always add the first frame, the last frame, and the start and end of each visible move. Use 6-16 keyframes.
5. Copy each keyframe to `ref/keyframes/k<NN>.png` in time order.
6. Make `contact-sheet.png`: every keyframe in a grid, each labelled with its frame number, timestamp in seconds and `tau`. Any method that gives this helper picture is fine, except `ffmpeg` labels: its `drawtext` filter depends on how `ffmpeg` was built.
   - The known working way: write `contact-sheet.html`, a CSS grid of `<img>` tiles with an HTML caption under each, and capture it with headless Chrome: `horch browser run-exclusive -- "<chrome>" --headless=new --disable-features=MacAppCodeSignClone --screenshot=contact-sheet.png --window-size=1920,1080 file://$PWD/contact-sheet.html`. If a flag fails, check it against `"<chrome>" --help`.
   - `"<chrome>"` is `CHROME_PATH` when it is set, else the path that `horch browser binary` prints. The prefix `horch browser run-exclusive --` waits for other Chrome runs on the machine; without `horch` on `PATH`, set `CHROME_PATH` and leave the prefix out.
   - With no Chrome to be found, stop this step and report the contact sheet as blocked.
7. Write `motion-spec.json` (format below).
8. Motion-faithful: write the motion table of `references/motion-fidelity.md` (section "The motion table") into `spec.md`, under the 3 lines.

`tau` is normalized time in [0, 1]: `tau = t / duration_sec` of the clip. A rebuilt scene of a different length maps its times by the same `tau`.

## 2. motion-spec.json

```json
{
  "schema_version": 1,
  "source": { "width": 1280, "height": 720, "fps": 30, "duration_sec": 2.4 },
  "keyframes": [
    { "tau": 0.0,  "frame": 0,  "t_sec": 0.0,  "foreground_bbox": [0.31, 0.38, 0.38, 0.24] },
    { "tau": 0.25, "frame": 18, "t_sec": 0.6,  "foreground_bbox": [0.22, 0.30, 0.56, 0.40] }
  ],
  "layers": [
    {
      "id": "card",
      "kind": "shape",
      "z": 2,
      "track": [
        { "tau": 0.0,  "bbox": [0.31, 0.38, 0.38, 0.24], "opacity": 0.0,
          "transform": { "x": 0, "y": 24, "scale": 0.96, "rotate_deg": 0 } },
        { "tau": 0.25, "bbox": [0.22, 0.30, 0.56, 0.40], "opacity": 1.0,
          "transform": { "x": 0, "y": 0, "scale": 1.0, "rotate_deg": 0 },
          "easing": "cubic-bezier(0.22, 1, 0.36, 1)" }
      ]
    }
  ]
}
```

- Every box is normalized `[x, y, w, h]`: left, top, width and height as fractions of the frame.
- `keyframes[].foreground_bbox` is the union box of all moving layers. `compare_frames.py` uses it as the reference box when it is present.
- `layers` is the inventory: 1 entry per visible element, with z order and a track of states.
- `easing` on a track entry describes the curve from the previous entry to this entry. Estimate it from the in-between frames: measure the progress at 25%, 50% and 75% of the move time and pick the closest curve.
- Measure boxes on the frames of `ref/all` and divide by the frame size. Do not guess them from the contact sheet.
  - The union box: run `compare_frames.py --ref <ref/all> --rendered <ref/all> --out <file>` without `--spec`. Each `frames[].ref_bbox` of the report is the foreground box of that frame, measured at 480 px wide or less.
  - A single layer: read its edges to the nearest pixel in an image viewer or a crop of the frame.

## 3. Rebuild

1. Build `scenes/<scene-id>/index.html` so that it follows the seek contract: any frame can be shown on demand and gives the same picture each time. Use the animation stack that the project already has: the seekable timeline of `video-motion`, or a paused GSAP timeline where the project ships GSAP. Do not add a library to copy a move.
2. Place every tween at `tau * duration_sec` of the scene. Use the `motion-spec.json` boxes, opacity, transforms and easing.
3. Use the project's tokens for colour and type. Copy timing, layout, easing and choreography from `motion-spec.json` and the motion table in `spec.md`.

Check: frame 0 matches frame 0 of the reference in layout, and a frame rendered twice gives the same picture.

## 4. Compare and iterate

The gate, by the fidelity level in `spec.md`:

- Motion-faithful: every pass number of `references/motion-fidelity.md` (section "Pass numbers, motion-faithful") is within its limit. `compare_frames.py` measures here and is not the gate: a rebuild in the project's own brand differs in every pixel, so its exit 1 is expected. Use its IoU and the diff strip for position and size. Report its SSIM, and do not tune colours to raise it.
- Pixel-faithful: `compare_frames.py` exits 0, and the mismatch limits of the same file (table "Choose the fidelity first") hold.

Each round:

1. Render every frame of the scene into `motion-match/<scene-id>/rendered/` with the render command of `video-render` and a folder as `--out`. Check: the folder holds 1 PNG per frame of the scene, named by frame index.
2. Run the check:

```sh
python3 "<skill-dir>/scripts/compare_frames.py" \
  --ref motion-match/<scene-id>/ref/all \
  --rendered motion-match/<scene-id>/rendered \
  --spec motion-match/<scene-id>/motion-spec.json \
  --out qa/motion-match-check.json \
  --diff-strip qa/motion-match-diff-strip.png
```

   Pass the full frame folders, not `ref/keyframes`: for each `tau` of the spec the script takes file `round(tau * (count - 1))` of a folder in name order, which is right only for evenly spaced frames. Check: `frames[].ref` and `frames[].rendered` of the report name the frame that each keyframe means. If one is off, correct that `tau` in the spec.
3. Read `qa/motion-match-check.json`. Fix the frame named by `worst_tau` first.
   - Low IoU means a wrong position or size. Fix the box or transform at that `tau`.
   - Good IoU with low SSIM means a wrong shape, colour, blur or an easing that lags. Compare the in-between frames. In a motion-faithful rebuild, colour and art are no defect.
4. Look at `qa/motion-match-diff-strip.png`. Each row shows reference, candidate and the absolute difference. Bright areas are wrong.
5. Motion-faithful: measure the pass numbers of the candidate as `references/motion-fidelity.md` says (section "Pass numbers, motion-faithful").
6. Change 1 cause per round, then start the next round. Stop when the gate of your level passes, or after 6 rounds.

When blocked:

- After 6 rounds without a pass, the result is FAIL. Report to the operator the `pass` value and the exit code of the last run, each failed pass number, and the remaining defect. Never call a failed gate a pass, and never ship the scene as done.
- Exit 2 is bad input, not a round: fix the path or the spec that the message names. If the same message comes back, or `ffmpeg` or the renderer is missing, stop and report the message.

## The script

`<skill-dir>/scripts/compare_frames.py` needs only Python 3 and `ffmpeg` / `ffprobe`.

- `--ref` and `--rendered` each take a frame folder (PNG or JPEG, name order) or a video file.
- Without `--spec`, a folder reference uses all its frames. A video reference uses `--samples` keyframes (default 8).
- For each pair it reports SSIM (from `ffmpeg` `ssim`), pixel accuracy (`1 - mean |difference| / 255`), the share of pixels that differ by more than 25 of 255 (`mismatch_ratio`), both foreground boxes and their IoU.
- The foreground box comes from the alpha channel when the frame has transparency. Otherwise it is the set of pixels that differ from the most common border colour by more than 24 of 255.
- Exit 1 when mean SSIM `< 0.85` or mean IoU `< 0.85`. Exit 0 on pass. Exit 2 on bad input.
- `--self-test` builds synthetic frames in a temp folder and checks that the script passes and fails where it must. A `FAIL <skill>/SKILL.md` line is about the size of a skill file, not your match: report it to the operator.

## Timing and easing, apart from pixels

`references/motion-fidelity.md` holds the method: the 2 fidelity levels, the motion table, the easing and spring fit, the activity curve that compares timing without colour, and the pass numbers.

## Output

- In `motion-match/<scene-id>/`: `spec.md` (the 3 lines and, for motion-faithful, the motion table), `ref/keyframes/`, `contact-sheet.png` and `motion-spec.json`.
- `scenes/<scene-id>/index.html`.
- `qa/motion-match-check.json` and `qa/motion-match-diff-strip.png` from the last run.
- The report: PASS or FAIL for the gate of your level, the `pass` value and exit code of the last run, the remaining defect and, for motion-faithful, the table of pass numbers.
