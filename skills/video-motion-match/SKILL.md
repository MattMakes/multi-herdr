---
name: video-motion-match
description: Use when a video scene must rebuild the movement of a reference clip or GIF - decompose it into keyframes, a numbered contact sheet and a motion-spec.json of layers, boxes, opacity, transforms and easing, then rebuild it as a deterministic scene and loop scripts/compare_frames.py until SSIM and box IoU pass.
---

# Reference reanimation

Rebuild the movement of a reference clip as a deterministic scene. First measure the reference. Then build a candidate, render the same moments, and compare numbers. Repeat until the numbers pass. Do not judge a match by eye alone.

`<skill-dir>` means the directory where this SKILL.md sits. Run every command from the video project folder.

## When to use

- The operator gives a reference video, GIF or frame folder and asks for "motion like this".
- A storyboard beat names a reference clip.

The rebuilt scene follows the seek contract of the `video-motion` skill. A character in the reference also uses the `video-character` skill. Recreate motion and layout ideas only. Use the project's own brand, copy and characters, not the reference's.

## Inputs

- The reference: `ref/clip.mp4`, a GIF, or a folder of PNG frames.
- The target `fps`, width and height from `timeline.json`.
- `MOTION.md` and `BRAND.md` tokens.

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
6. Make `contact-sheet.png`: every keyframe in a grid, each labelled with its frame number, timestamp in seconds and `tau`.
   - Warning: do not label tiles with `ffmpeg`. Its `drawtext` filter depends on how `ffmpeg` was built. HTML text keeps the fonts and the style of the scenes.
   - Write `contact-sheet.html`: a CSS grid of `<img>` tiles with an HTML caption under each tile.
   - Capture it with headless Chrome: `horch browser run-exclusive -- "<chrome>" --headless=new --disable-features=MacAppCodeSignClone --screenshot=contact-sheet.png --window-size=1920,1080 file://$PWD/contact-sheet.html`.
   - `"<chrome>"` is `CHROME_PATH` when it is set. Else it is the path that `horch browser binary` prints. `horch browser binary` works on macOS and Linux: with no Chrome set in its config, it installs `chrome-headless-shell` with `npx` and prints its path. Without `horch`, set `CHROME_PATH`. On macOS the default is `/Applications/Google Chrome.app/Contents/MacOS/Google Chrome`. On Linux there is no default path: with no `CHROME_PATH` and no `horch`, stop and report the contact sheet as blocked.
   - `horch browser run-exclusive --` waits until no other dedicated Chrome runs on the machine. If `horch` is not on `PATH`, run the same command without that prefix.
7. Write `motion-spec.json` (format below).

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
- Measure boxes on the extracted frames. Do not guess them from the contact sheet.

## 3. Rebuild

1. Build `scenes/<scene-id>/index.html` with `window.__seekToFrame` and a paused GSAP timeline.
2. Place every tween at `tau * duration_sec` of the scene. Use the `motion-spec.json` boxes, opacity, transforms and easing.
3. Use the project's tokens for colour and type. Copy timing, layout, easing and choreography from the spec.

## 4. Compare and iterate

1. Render the candidate at each keyframe `tau` into `motion-match/<scene-id>/rendered/` with the render step of the pipeline. The frame index is `round(tau * (frame_count - 1))`.
2. Run the check:

```sh
python3 "<skill-dir>/scripts/compare_frames.py" \
  --ref motion-match/<scene-id>/ref/keyframes \
  --rendered motion-match/<scene-id>/rendered \
  --spec motion-match/<scene-id>/motion-spec.json \
  --out qa/motion-match-check.json \
  --diff-strip qa/motion-match-diff-strip.png
```

3. Read `qa/motion-match-check.json`. Fix the frame named by `worst_tau` first.
   - Low IoU means a wrong position or size. Fix the box or transform at that `tau`.
   - Good IoU with low SSIM means a wrong shape, colour, blur or an easing that lags. Compare the in-between frames.
4. Look at `qa/motion-match-diff-strip.png`. Each row shows reference, candidate and the absolute difference. Bright areas are wrong.
5. Change 1 cause per round. Run the check again. Stop when it passes, or after 6 rounds. Then report the numbers and the remaining defect.
6. A motion-faithful rebuild must also pass the pass numbers of `references/motion-fidelity.md` (section "Pass numbers, motion-faithful"). `compare_frames.py` does not check them. Measure them with the activity curve of the same page, and count those rounds in the same limit of 6.
7. After 6 rounds without a pass, the result is FAIL. Report the `pass` value and the exit code of the last run of `qa/motion-match-check.json`, and each failed pass number. Never call a failed gate a pass, and never ship the scene as done.

## The script

`<skill-dir>/scripts/compare_frames.py` needs only Python 3 and `ffmpeg` / `ffprobe`.

- `--ref` and `--rendered` each take a frame folder (PNG or JPEG, name order) or a video file. Frames pair by `tau`.
- Without `--spec`, a folder reference uses all its frames. A video reference uses `--samples` keyframes (default 8).
- For each pair it reports SSIM (from `ffmpeg` `ssim`), pixel accuracy (`1 - mean |difference| / 255`), the share of pixels that differ by more than 25 of 255, both foreground boxes and their IoU.
- The foreground box comes from the alpha channel when the frame has transparency. Otherwise it is the set of pixels that differ from the most common border colour by more than 24 of 255.
- The gate: exit 1 when mean SSIM `< 0.85` or mean IoU `< 0.85`. Exit 0 on pass. Exit 2 on bad input.
- `--self-test` builds synthetic frames in a temp folder, checks pass and fail cases, and checks the size budgets (12288 bytes) of the 3 video motion skills: `video-motion`, `video-character` and this skill. A `FAIL <skill>/SKILL.md < 12288 bytes` line names the skill that is over budget. When that skill is a sibling, shorten that skill's SKILL.md, or report it to its owner. The SSIM and IoU checks of the same run still show if this script works.

The gate is the minimum. For a close recreation, also aim for `mean_mismatch_ratio <= 0.02` and `max_mismatch_ratio <= 0.05`.

## Timing and easing, apart from pixels

A rebuild in the project's own brand cannot match the reference pixel by pixel, and it should not. Judge its motion on its own: `references/motion-fidelity.md` gives the 2 fidelity levels, the per-property motion table, how to fit an easing and a spring from measured frames, the activity curve that compares timing without colour, and the pass numbers for a motion-faithful rebuild.

## Output

- `motion-match/<scene-id>/ref/keyframes/`, `contact-sheet.png` and `motion-spec.json`.
- `scenes/<scene-id>/index.html`.
- `qa/motion-match-check.json` and `qa/motion-match-diff-strip.png` from the last run, with its `pass` value stated in the report.
